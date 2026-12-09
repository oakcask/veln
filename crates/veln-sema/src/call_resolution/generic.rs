use std::collections::{BTreeSet, HashMap};

mod function_values;
mod inference;
pub(crate) use function_values::*;
pub(crate) use inference::*;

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
    environment.supports_ordinary_generic_call(function)
        && function.variadic.is_none()
        && crate::effect_rows::call_bound_effect_row(
            &function.params,
            None,
            &function.return_type,
            &function.effects,
        )
        .is_none()
}

// Keeping a scheme does not grant ordinary inference or monotype selection.
// Joint local and public aliases use the same explicit instance boundary as
// their source-loaded declarations, retaining the original owner and binders.
pub(crate) fn in_local_scheme_scope(
    function: &FunctionSignature,
    environment: &TypeEnvironment,
) -> bool {
    in_direct_scope(function, environment)
        || (environment
            .explicit_generic_effect_binder(function)
            .is_some()
            && in_explicit_direct_scope(function, environment))
}

pub(crate) fn in_explicit_direct_scope(
    function: &FunctionSignature,
    environment: &TypeEnvironment,
) -> bool {
    environment.supports_explicit_generic_call(function) && function.variadic.is_none()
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
    let function = function.declaration();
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
    let declaration = function.declaration();
    CallOrigin {
        node_id: declaration.node_id,
        span: declaration.span.clone(),
        declaration_span: Some(declaration.span.clone()),
        symbol: declaration.name.clone(),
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
    let ExprKind::TypeApply { type_args, .. } = &callee.kind else {
        return None;
    };
    if !accepts_complete_explicit_instance(function, type_args.len(), environment) {
        return None;
    }
    let arguments = explicit_arguments(callee, caller, environment)?;
    Some(instantiate(function, &arguments))
}

// Silent queries and the pre-inference index admit the same complete signature.
// Diagnostic-producing body checking retains its own validation and recovery.
fn accepts_complete_explicit_instance(
    function: &FunctionSignature,
    argument_count: usize,
    environment: &TypeEnvironment,
) -> bool {
    in_explicit_direct_scope(function, environment)
        && !function.type_parameters.is_empty()
        && !function.return_type.contains_unknown()
        && !function.params.iter().any(Type::contains_unknown)
        && argument_count == function.type_parameters.len()
}

// Immutable declaration/owner facts available before private signature and effect
// inference. Building this index does not recursively construct a TypeEnvironment.
#[derive(Clone, Default)]
pub(crate) struct ExplicitCallTypes {
    calls: HashMap<ExplicitCallSite, ExplicitCallType>,
    arguments: HashMap<ExplicitCallSite, Vec<Type>>,
    // The same immutable owner-validation snapshot feeds private type queries
    // and both effect collectors. Recovery types never stand in for this fact.
    pub(crate) local_annotations: std::sync::Arc<crate::types::LocalAnnotationAcceptance>,
    inferred_declarations: std::collections::HashSet<crate::semantic_model::FunctionKey>,
    joint_schemes: HashMap<crate::semantic_model::FunctionKey, String>,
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
    pub(crate) call_bound_row: Option<String>,
}

pub(crate) const EXPLICIT_CALL_ROW: &str = "$explicit_call_row";

fn explicit_row_renaming(
    function: &FunctionSignature,
    environment: &TypeEnvironment,
) -> crate::effect_rows::EffectRowSubstitutions {
    row_renaming(
        environment
            .explicit_generic_effect_binder(function)
            .map(|binder| binder.name.as_str()),
    )
}

fn row_renaming(binder: Option<&str>) -> crate::effect_rows::EffectRowSubstitutions {
    binder
        .map(|name| vec![(name.to_owned(), vec![format!("...{EXPLICIT_CALL_ROW}")])])
        .unwrap_or_default()
}

pub(crate) fn explicit_call_origin(
    function: &FunctionSignature,
    environment: &TypeEnvironment,
) -> CallOrigin {
    let mut origin = call_origin(function);
    origin.effects = crate::effect_rows::instantiate_effect_rows(
        &origin.effects,
        &explicit_row_renaming(function, environment),
    );
    origin
}

// Rename only the declaration-bound row before inserting caller types. A fixed
// ordinary argument may itself contain a rigid row, even one with the same source
// spelling as the callee binder. That row must never become call-bound.
pub(crate) fn explicit_instance(
    function: &FunctionSignature,
    arguments: &[Type],
    environment: &TypeEnvironment,
) -> ExplicitCallType {
    explicit_instance_with_row(
        function,
        arguments,
        environment
            .explicit_generic_effect_binder(function)
            .map(|binder| binder.name.as_str()),
    )
}

fn explicit_instance_with_row(
    function: &FunctionSignature,
    arguments: &[Type],
    binder: Option<&str>,
) -> ExplicitCallType {
    use crate::effect_rows::instantiate_effect_rows_in_type;
    if binder.is_none() {
        let (params, result) = instantiate(function, arguments);
        return ExplicitCallType {
            target_name: function.target_name.clone(),
            params,
            result,
            call_bound_row: None,
        };
    }
    let call_bound_row = Some(EXPLICIT_CALL_ROW.to_string());
    let rows = row_renaming(binder);
    let substitutions = function
        .type_parameters
        .iter()
        .zip(arguments)
        .map(|(parameter, argument)| (parameter.identity.as_str(), argument))
        .collect::<HashMap<_, _>>();
    ExplicitCallType {
        target_name: function.target_name.clone(),
        params: function
            .params
            .iter()
            .map(|param| {
                substitute(
                    &instantiate_effect_rows_in_type(param, &rows),
                    &substitutions,
                )
            })
            .collect(),
        result: substitute(
            &instantiate_effect_rows_in_type(&function.return_type, &rows),
            &substitutions,
        ),
        call_bound_row,
    }
}

fn joint_scheme_binders(
    functions: &[FunctionSignature],
    environment: &TypeEnvironment,
) -> HashMap<crate::semantic_model::FunctionKey, String> {
    functions
        .iter()
        .filter_map(|function| {
            if function.type_parameters.is_empty() || !in_local_scheme_scope(function, environment)
            {
                return None;
            }
            let binder = environment.explicit_generic_effect_binder(function)?;
            Some((
                (
                    function.package_name.clone(),
                    function.module_name.clone(),
                    function.name.clone(),
                ),
                binder.name.clone(),
            ))
        })
        .collect()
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
        let aliases = crate::types::public_aliases::function_alias_signatures(module, functions);
        let with_aliases;
        let functions = if aliases.is_empty() {
            functions
        } else {
            with_aliases = functions.iter().cloned().chain(aliases).collect::<Vec<_>>();
            &with_aliases
        };
        Self::from_signatures(module, functions, environment)
    }

    fn from_signatures(
        module: &veln_ast::SurfaceModule,
        functions: &[FunctionSignature],
        environment: &TypeEnvironment,
    ) -> Self {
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
            joint_schemes: joint_scheme_binders(functions, environment),
            ..Self::default()
        };
        for caller in &module.functions {
            let type_parameters = TypeParameterIdentityContext::for_function(caller);
            index.body(
                &caller.body,
                caller,
                environment,
                &signatures,
                &type_parameters,
            );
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
                        let type_parameters = TypeParameterIdentityContext::for_function(&caller);
                        index.body(
                            &caller.body,
                            &caller,
                            environment,
                            &signatures,
                            &type_parameters,
                        );
                    }
                }
            }
        }
        index
    }

    pub(crate) fn local_annotation_accepted(
        &self,
        span: &veln_source::SourceSpan,
        module: Option<&str>,
        package: Option<&str>,
    ) -> Option<bool> {
        self.local_annotations.get(span, module, package)
    }

    pub(crate) fn supports_inference(&self, function: &FunctionSignature) -> bool {
        self.inferred_declarations.contains(&(
            function.package_name.clone(),
            function.module_name.clone(),
            function.name.clone(),
        ))
    }

    pub(crate) fn supports_scheme(&self, function: &FunctionSignature) -> bool {
        self.supports_inference(function) || self.joint_binder(function).is_some()
    }

    fn joint_binder(&self, function: &FunctionSignature) -> Option<&str> {
        self.joint_schemes
            .get(&(
                function.package_name.clone(),
                function.module_name.clone(),
                function.name.clone(),
            ))
            .map(String::as_str)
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
        if !self.supports_scheme(function) {
            return None;
        }
        let arguments = self
            .arguments
            .get(&ExplicitCallSite::new(callee, module, package))?;
        if arguments.len() != function.type_parameters.len() {
            return None;
        }
        Some(explicit_instance_with_row(
            function,
            arguments,
            self.joint_binder(function),
        ))
    }

    fn body(
        &mut self,
        body: &[veln_ast::BodyLine],
        caller: &Function,
        environment: &TypeEnvironment,
        signatures: &HashMap<(Option<&str>, Option<&str>, &str), &FunctionSignature>,
        type_parameters: &TypeParameterIdentityContext<'_>,
    ) {
        for line in body {
            match &line.kind {
                veln_ast::BodyLineKind::Let {
                    annotation,
                    annotation_structure,
                    expr,
                    ..
                } => {
                    if let Some(annotation) = annotation {
                        let accepted = parse_type_annotation(annotation).is_ok_and(|ty| {
                            environment.annotation_is_accepted(
                                &ty,
                                &annotation_structure.variant_refinements,
                                &annotation_structure.paths,
                                caller.module_name.as_deref(),
                                caller.package_name.as_deref(),
                                type_parameters,
                            )
                        });
                        std::sync::Arc::make_mut(&mut self.local_annotations).insert(
                            &line.span,
                            caller.module_name.as_deref(),
                            caller.package_name.as_deref(),
                            accepted,
                        );
                    }
                    self.expr(expr, caller, environment, signatures, type_parameters)
                }
                veln_ast::BodyLineKind::Expr { expr } => {
                    self.expr(expr, caller, environment, signatures, type_parameters)
                }
                veln_ast::BodyLineKind::Defer { body, .. } => {
                    self.body(body, caller, environment, signatures, type_parameters)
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
        type_parameters: &TypeParameterIdentityContext<'_>,
    ) {
        let arguments = explicit_arguments(expr, caller, environment);
        if let Some(arguments) = &arguments
            && let Some(declaration) = explicit_function(expr, caller, environment)
            && let Some(function) = signatures.get(&(
                declaration.package_name.as_deref(),
                declaration.module_name.as_deref(),
                declaration.name.as_str(),
            ))
            && accepts_complete_explicit_instance(function, arguments.len(), environment)
        {
            self.calls.insert(
                ExplicitCallSite::new(
                    expr,
                    caller.module_name.as_deref(),
                    caller.package_name.as_deref(),
                ),
                explicit_instance(function, arguments, environment),
            );
        }

        // Local schemes need resolved arguments even without a complete direct
        // declaration instance. Move the parsed vector only after borrowing it.
        if let Some(arguments) = arguments {
            self.arguments.insert(
                ExplicitCallSite::new(
                    expr,
                    caller.module_name.as_deref(),
                    caller.package_name.as_deref(),
                ),
                arguments,
            );
        }

        match &expr.kind {
            ExprKind::Begin { body, .. } | ExprKind::BranchBody { body, .. } => {
                self.body(body, caller, environment, signatures, type_parameters)
            }
            _ => expr.for_each_child(&mut |child| {
                self.expr(child, caller, environment, signatures, type_parameters)
            }),
        }
    }
}

#[cfg(test)]
mod explicit_index_tests;
#[cfg(test)]
mod inference_tests;
#[cfg(test)]
pub(crate) mod inference_work;
#[cfg(test)]
mod substitution_tests;
