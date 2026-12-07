use std::collections::HashMap;

use super::*;
use crate::types::TypeParameterIdentityContext;
use veln_ast::Function;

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
    match ty {
        Type::Unknown => Type::Unknown,
        Type::Named {
            name,
            identity,
            args,
        } => {
            if args.is_empty()
                && let Some(replacement) = substitutions.get(identity.as_ref())
            {
                return (*replacement).clone();
            }
            Type::Named {
                name: name.clone(),
                identity: identity.clone(),
                args: substitute_types(args, substitutions),
            }
        }
        Type::VariantRefinement {
            name,
            identity,
            args,
            variants,
            unresolved_alternatives,
        } => Type::VariantRefinement {
            name: name.clone(),
            identity: identity.clone(),
            variants: variants.clone(),
            args: substitute_types(args, substitutions),
            unresolved_alternatives: substitute_unresolved_alternatives(
                unresolved_alternatives,
                substitutions,
            ),
        },
        Type::Record(fields) => Type::Record(
            fields
                .iter()
                .map(|(name, ty)| (name.clone(), substitute(ty, substitutions)))
                .collect(),
        ),
        Type::Function {
            params,
            variadic,
            return_type,
            effects,
        } => Type::Function {
            params: substitute_types(params, substitutions),
            variadic: variadic
                .as_deref()
                .map(|ty| Box::new(substitute(ty, substitutions))),
            return_type: Box::new(substitute(return_type, substitutions)),
            effects: effects.clone(),
        },
    }
}

fn substitute_types<Collection: FromIterator<Type>>(
    types: &[Type],
    substitutions: &HashMap<&str, &Type>,
) -> Collection {
    types
        .iter()
        .map(|ty| substitute(ty, substitutions))
        .collect()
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
                substitute_types(args, substitutions),
                reason.clone(),
            )
        })
        .collect()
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

pub(crate) fn in_direct_scope(
    function: &FunctionSignature,
    caller: &Function,
    environment: &TypeEnvironment,
) -> bool {
    environment.supports_explicit_generic_call(function)
        && function.module_name == caller.module_name
        && function.package_name == caller.package_name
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
    if !in_direct_scope(function, caller, environment)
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
    calls: HashMap<(veln_source::SourcePath, usize), ExplicitCallType>,
}

#[derive(Clone)]
pub(crate) struct ExplicitCallType {
    pub(crate) target_name: String,
    pub(crate) params: TypeArgs,
    pub(crate) result: Type,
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
        let mut index = Self::default();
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

    pub(crate) fn get(&self, callee: &Expr) -> Option<&ExplicitCallType> {
        self.calls
            .get(&(callee.span.file.clone(), callee.span.start.offset))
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
        if let Some(declaration) = explicit_function(expr, caller, environment)
            && let Some(function) = signatures.get(&(
                declaration.package_name.as_deref(),
                declaration.module_name.as_deref(),
                declaration.name.as_str(),
            ))
            && let Some((params, result)) = instance_types(function, expr, caller, environment)
        {
            self.calls.insert(
                (expr.span.file.clone(), expr.span.start.offset),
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
