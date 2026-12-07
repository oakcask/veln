use std::collections::{BTreeSet, HashMap};

mod function_values;
pub(crate) use function_values::*;

use super::*;
use crate::semantic_model::GenericCallInstance;
use crate::types::TypeParameterIdentityContext;
use veln_ast::Function;
use veln_diagnostics::{JsonValue, source_span_to_json};

// Substitution keys are declaration-owned identities, never source spellings.
// This operation owns its result and cannot mutate a reusable signature.
pub(crate) fn instantiate(function: &FunctionSignature, arguments: &[Type]) -> (TypeArgs, Type) {
    let substitutions = function
        .type_parameters
        .iter()
        .zip(arguments)
        .map(|(parameter, argument)| (parameter.identity.as_str(), argument))
        .collect::<HashMap<_, _>>();
    (
        function
            .params
            .iter()
            .map(|ty| substitute(ty, &substitutions))
            .collect(),
        substitute(&function.return_type, &substitutions),
    )
}

fn substitute(ty: &Type, substitutions: &HashMap<&str, &Type>) -> Type {
    if let Type::Named { identity, args, .. } = ty
        && args.is_empty()
        && let Some(replacement) = substitutions.get(identity.as_ref())
    {
        return (*replacement).clone();
    }
    ty.map_structure(
        &mut |child| substitute(child, substitutions),
        &mut |alternatives| substitute_unresolved_alternatives(alternatives, substitutions),
    )
}

fn substitute_unresolved_alternatives(
    alternatives: &[(String, Vec<Type>, String)],
    substitutions: &HashMap<&str, &Type>,
) -> Vec<(String, Vec<Type>, String)> {
    alternatives
        .iter()
        .map(|(name, args, reason)| {
            (
                name.clone(),
                args.iter()
                    .map(|ty| substitute(ty, substitutions))
                    .collect(),
                reason.clone(),
            )
        })
        .collect()
}

impl GenericCallInstance {
    pub(crate) fn core_signature(&self) -> CoreCallSignature {
        CoreCallSignature {
            target: core_target_from_signature_name(&self.target_name),
            params: self.params.iter().map(core_type).collect(),
            variadic: None,
            return_type: core_type(&self.result),
            callsite: self.callsite,
        }
    }
}

pub(crate) fn direct_function<'a>(
    callee: &Expr,
    caller: &'a Function,
    environment: &'a TypeEnvironment,
) -> Option<&'a FunctionSignature> {
    let ExprKind::NamePath { segments, .. } = &callee.kind else {
        return None;
    };
    resolve_function(
        segments,
        CallResolutionContext {
            environment,
            current_module: caller.module_name.as_deref(),
            current_package: caller.package_name.as_deref(),
        },
    )
}

pub(crate) fn constraint_templates(function: &FunctionSignature) -> (TypeArgs, Type) {
    let parameters = (0..function.type_parameters.len())
        .map(|index| Type::named(format!("$param{index}"), vec![]))
        .collect::<Vec<_>>();
    instantiate(function, &parameters)
}

pub(crate) fn explicit_function<'a>(
    callee: &Expr,
    caller: &'a Function,
    environment: &'a TypeEnvironment,
) -> Option<&'a FunctionSignature> {
    let ExprKind::TypeApply { callee: base, .. } = &callee.kind else {
        return None;
    };
    let ExprKind::NamePath { segments, .. } = &base.kind else {
        return None;
    };
    resolve_function(
        segments,
        CallResolutionContext {
            environment,
            current_module: caller.module_name.as_deref(),
            current_package: caller.package_name.as_deref(),
        },
    )
}

pub(crate) fn in_direct_scope(function: &FunctionSignature, environment: &TypeEnvironment) -> bool {
    // Resolution has already selected the visible declaration through the caller's
    // imports, including source-loaded dependencies. Instantiate that owner; never
    // select a namesake or change declaration-owned binder identities here.
    environment.supports_explicit_generic_call(function)
        && function.variadic.is_none()
        && crate::effect_rows::call_bound_effect_row(
            &function.params,
            None,
            &function.return_type,
            &function.effects,
        )
        .is_none()
}

pub(crate) fn explicit_arguments(
    callee: &Expr,
    caller: &Function,
    environment: &TypeEnvironment,
) -> Option<Vec<Type>> {
    let ExprKind::TypeApply {
        type_args,
        type_arg_paths,
        ..
    } = &callee.kind
    else {
        return None;
    };
    let context = TypeParameterIdentityContext::for_function(caller);
    if !type_arg_paths.iter().flatten().all(|path| {
        let name = path.segments.join("::");
        (path.segments.len() == 1
            && path.type_argument_count == 0
            && context.identity(&name).is_some())
            || environment.annotation_type_path_is_resolved_in_owner(
                &name,
                path.type_argument_count,
                caller.module_name.as_deref(),
                caller.package_name.as_deref(),
            )
    }) {
        return None;
    }
    type_args
        .iter()
        .map(|argument| {
            let ty = parse_type_annotation(argument).ok()?;
            Some(
                environment.canonicalize_type_annotation_in_owner_with_context(
                    ty,
                    caller.module_name.as_deref(),
                    caller.package_name.as_deref(),
                    &context,
                ),
            )
        })
        .collect()
}

// Keep semantic and checked-lowering failures tied to the resolved owner.
pub(crate) fn declaration_note(function: &FunctionSignature) -> JsonValue {
    JsonValue::object([
        ("kind", JsonValue::string("generic_declaration")),
        (
            "message",
            JsonValue::string(format!(
                "Function `{}` declares {} ordinary type parameter(s).",
                function.name,
                function.type_parameters.len()
            )),
        ),
        ("span", source_span_to_json(&function.span)),
    ])
}

pub(crate) fn call_origin(function: &FunctionSignature) -> CallOrigin {
    CallOrigin {
        node_id: function.node_id,
        span: function.span.clone(),
        declaration_span: Some(function.span.clone()),
        symbol: function.name.clone(),
        effects: function.effects.clone(),
        schema_encode: false,
    }
}

// A silent query for a complete explicit instance. Both semantic queries and
// checked lowering use the same scope, arity, identity and substitution rules.
pub(crate) fn type_signature(
    callee: &Expr,
    caller: &Function,
    environment: &TypeEnvironment,
) -> Option<TypeCallSignature> {
    let (function, params, result) = instantiated_signature(callee, caller, environment)?;
    Some(TypeCallSignature {
        params,
        variadic: None,
        return_type: result,
        origin: call_origin(function),
    })
}

pub(crate) fn core_signature(
    callee: &Expr,
    caller: &Function,
    environment: &TypeEnvironment,
) -> Option<CoreCallSignature> {
    let (function, params, result) = instantiated_signature(callee, caller, environment)?;
    Some(CoreCallSignature {
        target: core_target_from_signature_name(&function.target_name),
        params: params.iter().map(core_type).collect(),
        variadic: None,
        return_type: core_type(&result),
        callsite: function.callsite,
    })
}

fn instantiated_signature<'a>(
    callee: &Expr,
    caller: &'a Function,
    environment: &'a TypeEnvironment,
) -> Option<(&'a FunctionSignature, TypeArgs, Type)> {
    let function = explicit_function(callee, caller, environment)?;
    let (params, result) = instance_types(function, callee, caller, environment)?;
    Some((function, params, result))
}

fn instance_types(
    function: &FunctionSignature,
    callee: &Expr,
    caller: &Function,
    environment: &TypeEnvironment,
) -> Option<(TypeArgs, Type)> {
    if !in_direct_scope(function, environment)
        || function.type_parameters.is_empty()
        || function.return_type.contains_unknown()
        || function.params.iter().any(Type::contains_unknown)
    {
        return None;
    }
    let arguments = explicit_arguments(callee, caller, environment)?;
    if arguments.len() != function.type_parameters.len() {
        return None;
    }
    Some(instantiate(function, &arguments))
}

// Immutable declaration/owner facts available before private signature and effect
// inference. Building this index does not recursively construct a TypeEnvironment.
#[derive(Clone, Default)]
pub(crate) struct ExplicitCallTypes {
    calls: HashMap<ExplicitCallSite, ExplicitCallType>,
    arguments: HashMap<ExplicitCallSite, Vec<Type>>,
    inferred_declarations: std::collections::HashSet<crate::semantic_model::FunctionKey>,
}

// Source paths are package-relative, not globally unique. Use caller ownership
// for both insertion and lookup; a callee target cannot distinguish instances.
#[derive(Clone, PartialEq, Eq, Hash)]
struct ExplicitCallSite {
    package: Option<String>,
    module: Option<String>,
    file: veln_source::SourcePath,
    offset: usize,
}

impl ExplicitCallSite {
    fn new(callee: &Expr, module: Option<&str>, package: Option<&str>) -> Self {
        Self {
            package: package.map(str::to_owned),
            module: module.map(str::to_owned),
            file: callee.span.file.clone(),
            offset: callee.span.start.offset,
        }
    }
}

#[derive(Clone)]
pub(crate) struct ExplicitCallType {
    pub(crate) target_name: String,
    pub(crate) params: TypeArgs,
    pub(crate) result: Type,
}

fn inferred_declarations(
    functions: &[FunctionSignature],
    environment: &TypeEnvironment,
) -> std::collections::HashSet<crate::semantic_model::FunctionKey> {
    functions
        .iter()
        .filter(|function| {
            !function.type_parameters.is_empty() && in_direct_scope(function, environment)
        })
        .map(|function| {
            (
                function.package_name.clone(),
                function.module_name.clone(),
                function.name.clone(),
            )
        })
        .collect()
}

impl ExplicitCallTypes {
    pub(crate) fn new(
        module: &veln_ast::SurfaceModule,
        functions: &[FunctionSignature],
        environment: &TypeEnvironment,
    ) -> Self {
        if functions
            .iter()
            .all(|function| function.type_parameters.is_empty())
        {
            return Self::default();
        }
        let signatures = functions
            .iter()
            .map(|function| {
                (
                    (
                        function.package_name.as_deref(),
                        function.module_name.as_deref(),
                        function.name.as_str(),
                    ),
                    function,
                )
            })
            .collect::<HashMap<_, _>>();
        let mut index = Self {
            inferred_declarations: inferred_declarations(functions, environment),
            ..Self::default()
        };
        for caller in &module.functions {
            index.body(&caller.body, caller, environment, &signatures);
        }
        for handler in &module.handlers {
            if let Some(effect) = environment.user_effect_path_in_owner(
                &handler.effect,
                handler.module_name.as_deref(),
                handler.package_name.as_deref(),
            ) {
                for clause in &handler.operation_clauses {
                    if let Some(operation) = effect.operations.iter().find(|operation| {
                        Some(operation.name.as_str()) == clause.operation.as_deref()
                    }) {
                        let caller = crate::lowering::lower_handler_clause_function(
                            handler, clause, operation,
                        );
                        index.body(&caller.body, &caller, environment, &signatures);
                    }
                }
            }
        }
        index
    }

    pub(crate) fn supports_inference(&self, function: &FunctionSignature) -> bool {
        self.inferred_declarations.contains(&(
            function.package_name.clone(),
            function.module_name.clone(),
            function.name.clone(),
        ))
    }

    pub(crate) fn get(
        &self,
        callee: &Expr,
        current_module: Option<&str>,
        current_package: Option<&str>,
    ) -> Option<&ExplicitCallType> {
        self.calls.get(&ExplicitCallSite::new(
            callee,
            current_module,
            current_package,
        ))
    }

    pub(crate) fn scheme_instance(
        &self,
        callee: &Expr,
        function: &FunctionSignature,
        module: Option<&str>,
        package: Option<&str>,
    ) -> Option<ExplicitCallType> {
        if !self.supports_inference(function) {
            return None;
        }
        let arguments = self
            .arguments
            .get(&ExplicitCallSite::new(callee, module, package))?;
        if arguments.len() != function.type_parameters.len() {
            return None;
        }
        let (params, result) = instantiate(function, arguments);
        Some(ExplicitCallType {
            target_name: function.target_name.clone(),
            params,
            result,
        })
    }

    fn body(
        &mut self,
        body: &[veln_ast::BodyLine],
        caller: &Function,
        environment: &TypeEnvironment,
        signatures: &HashMap<(Option<&str>, Option<&str>, &str), &FunctionSignature>,
    ) {
        for line in body {
            match &line.kind {
                veln_ast::BodyLineKind::Let { expr, .. }
                | veln_ast::BodyLineKind::Expr { expr } => {
                    self.expr(expr, caller, environment, signatures)
                }
                veln_ast::BodyLineKind::Defer { body, .. } => {
                    self.body(body, caller, environment, signatures)
                }
            }
        }
    }

    fn expr(
        &mut self,
        expr: &Expr,
        caller: &Function,
        environment: &TypeEnvironment,
        signatures: &HashMap<(Option<&str>, Option<&str>, &str), &FunctionSignature>,
    ) {
        if let Some(arguments) = explicit_arguments(expr, caller, environment) {
            self.arguments.insert(
                ExplicitCallSite::new(
                    expr,
                    caller.module_name.as_deref(),
                    caller.package_name.as_deref(),
                ),
                arguments,
            );
        }
        if let Some(declaration) = explicit_function(expr, caller, environment)
            && let Some(function) = signatures.get(&(
                declaration.package_name.as_deref(),
                declaration.module_name.as_deref(),
                declaration.name.as_str(),
            ))
            && let Some((params, result)) = instance_types(function, expr, caller, environment)
        {
            self.calls.insert(
                ExplicitCallSite::new(
                    expr,
                    caller.module_name.as_deref(),
                    caller.package_name.as_deref(),
                ),
                ExplicitCallType {
                    target_name: function.target_name.clone(),
                    params,
                    result,
                },
            );
        }
        match &expr.kind {
            ExprKind::Begin { body, .. } | ExprKind::BranchBody { body, .. } => {
                self.body(body, caller, environment, signatures)
            }
            _ => {
                expr.for_each_child(&mut |child| self.expr(child, caller, environment, signatures))
            }
        }
    }
}

#[cfg(test)]
mod inference_tests;
#[cfg(test)]
pub(crate) mod inference_work;
#[cfg(test)]
mod substitution_tests;

pub(crate) struct InstanceProgress {
    pub(crate) instance: GenericCallInstance,
    pub(crate) complete: bool,
    // All arguments are concrete; only binders occurring in the result remain.
    // This may initialize a pending monotype, unlike an unselected callback.
    pub(crate) result_only_pending: bool,
}

impl InstanceProgress {
    pub(crate) fn into_result_type(self) -> Type {
        // An unused, unresolved binder must not look like a completed concrete
        // result. Unknown-bearing results expose only independent sibling facts.
        if self.complete || self.instance.result.contains_unknown() {
            self.instance.result
        } else {
            Type::Unknown
        }
    }
}

// Bare-binder arguments already retry independently. Probe only composite
// unknown-bearing contexts, where a sibling's progress would otherwise cause
// the whole argument (including context-independent children) to be revisited.
pub(crate) fn needs_independent_probe(params: &[Type]) -> bool {
    params
        .iter()
        .any(|param| param != &Type::Unknown && param.contains_unknown())
}

// Pending is distinct from invalid: concrete sibling fields can constrain an
// enclosing call, but only a complete instance may be published to consumers.
pub(crate) fn infer_instance(
    function: &FunctionSignature,
    expected: Option<&Type>,
    adts: &crate::adt::registry::AdtRegistry,
    retry: bool,
    mut infer: impl FnMut(usize, &Type, bool) -> Option<Type>,
) -> Option<InstanceProgress> {
    use crate::aggregate_type_join::GenericTypeConstraints;
    #[cfg(test)]
    inference_work::record_instance_query();
    let (templates, result_template) = constraint_templates(function);
    let mut constraints = GenericTypeConstraints::new(function.type_parameters.len());
    if let Some(expected) = expected {
        constraints.contribute(&result_template, expected, None, adts);
    }
    let mut solution = constraints.solve(adts).ok()?;
    let mut arguments = PendingInstanceArguments::new(templates.len());
    let (initial_params, _) = instantiate(function, &solution);
    if retry && needs_independent_probe(&initial_params) {
        arguments.probe(
            &initial_params,
            &templates,
            &mut constraints,
            adts,
            &mut infer,
        );
        constraints.solve(adts).ok()?;
        // A probe's partial answer is not a fixed parameter context. Query all
        // arguments with the written result context before completing holes
        // with a candidate selected from the full set of independent bounds.
    }
    loop {
        let (params, _) = instantiate(function, &solution);
        arguments.contribute(
            &params,
            &templates,
            &mut constraints,
            adts,
            // Gather under holes without recursively completing nested calls.
            // Independent siblings may change only one field of this parameter;
            // recursive retries here would multiply whole-subtree queries.
            &mut |index, param| infer(index, param, retry && !param.contains_unknown()),
        );
        let next = constraints.solve(adts).ok()?;
        if !retry || arguments.pending.is_empty() || next == solution {
            solution = next;
            break;
        }
        solution = next;
    }
    validated_instance_progress(function, expected, adts, &solution, &arguments.actuals)
}

// Each argument is queried again only when its parameter context changes.
// Keep the retry context and retained independent facts under the same owner.
struct PendingInstanceArguments {
    actuals: Vec<Type>,
    pending: Vec<usize>,
    contexts: Vec<Option<Type>>,
}

impl PendingInstanceArguments {
    fn new(count: usize) -> Self {
        Self {
            actuals: vec![Type::Unknown; count],
            pending: (0..count).collect(),
            contexts: vec![None; count],
        }
    }

    // The query callback's no-retry answer is already an independent
    // collection pass. Retain that answer instead of querying the same tree
    // again under holes. A declined probe still gets the normal fallback;
    // an incomplete answer waits for the full set of sibling bounds.
    fn probe(
        &mut self,
        params: &[Type],
        templates: &[Type],
        constraints: &mut crate::aggregate_type_join::GenericTypeConstraints,
        adts: &crate::adt::registry::AdtRegistry,
        infer: &mut impl FnMut(usize, &Type, bool) -> Option<Type>,
    ) {
        self.pending.retain(|&index| {
            let Some(actual) = infer(index, &params[index], false) else {
                return true;
            };
            constraints.contribute(&templates[index], &actual, Some(index), adts);
            self.contexts[index] = Some(params[index].clone());
            let incomplete = actual.contains_unknown();
            self.actuals[index] = actual;
            incomplete
        });
    }

    fn contribute(
        &mut self,
        params: &[Type],
        templates: &[Type],
        constraints: &mut crate::aggregate_type_join::GenericTypeConstraints,
        adts: &crate::adt::registry::AdtRegistry,
        infer: &mut impl FnMut(usize, &Type) -> Option<Type>,
    ) {
        let mut deferred = Vec::new();
        for index in std::mem::take(&mut self.pending) {
            if self.contexts[index].as_ref() == Some(&params[index]) {
                deferred.push(index);
                continue;
            }
            self.contexts[index] = Some(params[index].clone());
            let actual = infer(index, &params[index]).unwrap_or(Type::Unknown);
            if actual.contains_unknown() {
                deferred.push(index);
            }
            constraints.contribute(&templates[index], &actual, Some(index), adts);
            self.actuals[index] = actual;
        }
        self.pending = deferred;
    }
}

fn validated_instance_progress(
    function: &FunctionSignature,
    expected: Option<&Type>,
    adts: &crate::adt::registry::AdtRegistry,
    solution: &[Type],
    actuals: &[Type],
) -> Option<InstanceProgress> {
    let complete =
        !solution.iter().any(Type::contains_unknown) && !actuals.iter().any(Type::contains_unknown);
    let (params, result) = instantiate(function, solution);
    if params.iter().zip(actuals).any(|(param, actual)| {
        !crate::type_relations::is_assignable_with_registry(param, actual, adts)
    }) || expected.is_some_and(|expected| {
        !crate::type_relations::is_assignable_with_registry(expected, &result, adts)
    }) {
        return None;
    }
    Some(InstanceProgress {
        instance: GenericCallInstance {
            target_name: function.target_name.clone(),
            params,
            result,
            callsite: function.callsite,
        },
        complete,
        result_only_pending: !complete
            && !actuals.iter().any(Type::contains_unknown)
            && unresolved_parameters_occur_in_result(function, solution),
    })
}

pub(crate) fn unresolved_parameters_occur_in_result(
    function: &FunctionSignature,
    solution: &[Type],
) -> bool {
    let mut result_identities = BTreeSet::new();
    collect_result_identities(&function.return_type, &mut result_identities);
    function
        .type_parameters
        .iter()
        .zip(solution)
        .all(|(parameter, ty)| {
            !ty.contains_unknown() || result_identities.contains(parameter.identity.as_str())
        })
}

fn collect_result_identities<'a>(ty: &'a Type, identities: &mut BTreeSet<&'a str>) {
    match ty {
        Type::Named { identity, args, .. } | Type::VariantRefinement { identity, args, .. } => {
            identities.insert(identity.as_ref());
            for arg in args.iter() {
                collect_result_identities(arg, identities);
            }
        }
        Type::Record(fields) => {
            for (_, ty) in fields {
                collect_result_identities(ty, identities);
            }
        }
        Type::Function {
            params,
            variadic,
            return_type,
            ..
        } => {
            for param in params.iter().chain(variadic.as_deref()) {
                collect_result_identities(param, identities);
            }
            collect_result_identities(return_type, identities);
        }
        Type::Unknown => {}
    }
}
