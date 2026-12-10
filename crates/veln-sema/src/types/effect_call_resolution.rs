mod call_context;
mod callable_effects;
mod constructor_context;
mod effect_argument_types;
mod explicit_calls;
mod function_resolution;
mod module_values;
pub(crate) use module_values::EffectModuleValues;

pub(super) use function_resolution::{
    EffectFunctionIndex, EffectFunctionResolver, effect_function_signature_path,
};

pub(super) use call_context::EffectCallContext;
pub(super) use callable_effects::{
    instantiate_call_effect_rows, instantiate_local_call_effect_rows,
    recovered_explicit_argument_context,
};
pub(super) use constructor_context::effect_constructor_call;
pub(super) use explicit_calls::{explicit_effect_instance, instantiate_explicit_call_effects};

use super::effect_inference::EffectsByFunction;
use super::*;

use crate::effect_rows::call_bound_effect_row;
use crate::effects::concurrency_effects;

#[derive(Clone, Copy)]
pub(super) struct EffectCallArguments<'a> {
    pub(super) piped: Option<&'a Expr>,
    pub(super) positional: &'a [Expr],
}

impl<'a> EffectCallArguments<'a> {
    pub(super) fn positional(args: &'a [Expr]) -> Self {
        Self {
            piped: None,
            positional: args,
        }
    }

    pub(super) fn len(self) -> usize {
        usize::from(self.piped.is_some()) + self.positional.len()
    }

    pub(super) fn iter(self) -> impl Iterator<Item = &'a Expr> {
        self.piped.into_iter().chain(self.positional.iter())
    }
}

pub(super) enum EffectValueType<'a> {
    Binding(&'a Binding),
    Function(&'a FunctionSignature),
}

struct EffectCallableType<'a> {
    params: &'a [Type],
    variadic: Option<&'a Type>,
    return_type: &'a Type,
    call_bound_effect_row: Option<String>,
}

impl<'a> EffectValueType<'a> {
    fn callable(self) -> Option<EffectCallableType<'a>> {
        match self {
            Self::Binding(binding) => {
                let Type::Function {
                    params,
                    variadic,
                    return_type,
                    effects,
                } = &binding.ty
                else {
                    return None;
                };
                let call_bound_effect_row = binding.call_bound_effect_row.clone().or_else(|| {
                    call_bound_effect_row(params, variadic.as_deref(), return_type, effects)
                });
                Some(EffectCallableType {
                    params,
                    variadic: variadic.as_deref(),
                    return_type,
                    call_bound_effect_row,
                })
            }
            Self::Function(signature) => Some(EffectCallableType {
                params: &signature.params,
                variadic: signature.variadic.as_ref(),
                return_type: &signature.return_type,
                call_bound_effect_row: call_bound_effect_row(
                    &signature.params,
                    signature.variadic.as_ref(),
                    &signature.return_type,
                    &signature.effects,
                ),
            }),
        }
    }
}

pub(super) fn effect_value_type_for_expr<'a>(
    expr: &Expr,
    context: &ExprEffectContext<'a>,
) -> Option<EffectValueType<'a>> {
    let segments = expr.callee_name_path()?;
    match segments {
        [name] => context
            .bindings
            .iter()
            .rev()
            .find(|binding| binding.name == *name)
            .map(|binding| {
                binding
                    .generic_scheme
                    .as_deref()
                    .map(EffectValueType::Function)
                    .unwrap_or(EffectValueType::Binding(binding))
            })
            .or_else(|| {
                effect_function_signature_path(segments, context, context.companion_access_targets)
                    .map(EffectValueType::Function)
            }),
        _ => {
            let public_or_same_module_access = BTreeMap::new();
            effect_function_signature_path(segments, context, &public_or_same_module_access)
                .map(EffectValueType::Function)
        }
    }
}

// Resolve operation parameters with the same owner and visibility rules as
// performed result types, never from the expected type of the perform itself.
pub(super) fn effect_operation_for_path<'a>(
    effect: &[String],
    operation: &str,
    context: &ExprEffectContext<'a>,
) -> Option<&'a EffectOperationSignature> {
    effect_inference::user_effect_signature_for_path(
        effect,
        context.uses,
        context.current_module,
        context.current_package,
        context.user_effects,
        context.companion_effect_access_targets,
    )?
    .operations
    .iter()
    .find(|candidate| candidate.name == operation)
}

// Handler construction uses declared parameters, not the handled body's type.
// Export context only after all arguments pass the shared admission boundary.
pub(super) fn effect_handler_context(
    entry: &veln_ast::HandlerApplication,
    context: &ExprEffectContext<'_>,
) -> Option<EffectCallContext> {
    let handler = expression_effects::handler_for_path(&entry.handler, context)?;
    effect_argument_types::checked_declared_arguments(&handler.params, &entry.args, context)
}

pub(super) fn effect_perform_context(
    effect: &[String],
    operation: &str,
    args: &[Expr],
    context: &ExprEffectContext<'_>,
) -> Option<EffectCallContext> {
    let operation = effect_operation_for_path(effect, operation, context)?;
    effect_argument_types::checked_declared_arguments(&operation.params, args, context)
}

// Patterns and schema declarations supply input context, independently of the
// enclosing expression's result. Publish completion only after input admission,
// just as for declared call parameters.
pub(super) fn effect_match_scrutinee_context(
    scrutinee: &Expr,
    arms: &[veln_ast::MatchArm],
    context: &ExprEffectContext<'_>,
) -> Option<EffectCallContext> {
    let MatchScrutineePatternInference::Inferred(expected) =
        infer_match_scrutinee_type_from_constructor_patterns(
            arms,
            context.current_module,
            context.uses,
            context.adts,
        )
    else {
        return None;
    };
    let arguments = [scrutinee];
    let mut bindings = incomplete_effect_call_bindings(&arguments, context.bindings);
    let params = [expected];
    let comparisons = effect_argument_types::callable_argument_comparisons(
        &params,
        None,
        None,
        &arguments,
        bindings.as_mut(),
        context,
    )?;
    effect_argument_types::checked_callable_row_substitutions(None, &comparisons, context.adts)?;
    // Patterns may leave holes (Some(n)); retain the scrutinee's actual
    // payload, not the partial pattern context, for arm-local bindings.
    let actual = comparisons.into_iter().next()?.1;
    Some(EffectCallContext {
        params: vec![actual].into(),
        bindings,
    })
}

pub(super) fn effect_schema_encode_context(
    schema: &[String],
    value: &Expr,
    context: &ExprEffectContext<'_>,
) -> Option<EffectCallContext> {
    let signature =
        EffectFunctionResolver::new(context).schema_helper(schema, schema_encode_function_name)?;
    effect_argument_types::checked_declared_arguments(
        &signature.params,
        std::slice::from_ref(value),
        context,
    )
}

// Independent monomorphic evidence, including stored aggregates and lexical
// regions. Scheme retention is handled separately by initializer_scheme.
pub(super) fn value_type_for_effect_expr(
    expr: &Expr,
    context: &ExprEffectContext<'_>,
) -> Option<Type> {
    effect_argument_types::type_for_effect_call_argument(expr, &Type::Unknown, context)
}

// Result provenance is value-dependent, unlike whole-expression admission.
// Use the shared disposable private query so nominal payload declarations do
// not certify a rejected callback when its containing value is saved or matched.
pub(super) fn result_facts_for_effect_expr(
    expr: &Expr,
    expected: Option<&Type>,
    context: &ExprEffectContext<'_>,
) -> EffectExpressionResultFacts {
    infer_effect_expression_result_facts(
        expr,
        expected,
        context.current_module,
        context.current_package,
        context.uses,
        context.bindings,
        context.argument_types.get_or_init(|| {
            CheckedEffectArgumentTypes::new(context.functions, context.explicit_calls)
        }),
        context.adts,
        context.retry_generic_arguments,
        EffectArgumentDeclarations {
            in_defer: context.in_defer,
            value_environment: context.value_environment,
            functions: EffectFunctionResolver::new(context),
            effects: context.user_effects,
            handlers: context.handlers,
            companion_access_targets: context.companion_effect_access_targets,
        },
    )
}

pub(super) fn function_type_for_expr(expr: &Expr, context: &ExprEffectContext<'_>) -> Option<Type> {
    if matches!(expr.kind, ExprKind::Call { .. }) {
        return effect_argument_types::type_for_effect_call_argument(expr, &Type::Unknown, context);
    }
    if let ExprKind::NamePath { segments, .. } = &expr.kind
        && !matches!(segments.as_slice(), [name] if context.bindings.visible_index(name).is_some())
    {
        match context.value_environment.module_value_path_in_owner(
            segments,
            context.current_module,
            context.current_package,
        ) {
            ModuleValueLookup::Available(value) => {
                return Some(
                    context
                        .bindings
                        .match_refinements
                        .for_module_value(&value.identity())
                        .map_or_else(
                            || value.ty.clone(),
                            |fact| private_refinement_presentation(&value.ty, fact),
                        ),
                );
            }
            ModuleValueLookup::Unavailable | ModuleValueLookup::Ambiguous => return None,
            ModuleValueLookup::Missing => {}
        }
    }
    effect_value_type_for_expr(expr, context).map(|value| match value {
        EffectValueType::Binding(binding) => context
            .bindings
            .visible_index(&binding.name)
            .and_then(|index| context.bindings.match_refinements.for_binding(index))
            .map(|fact| private_refinement_presentation(&binding.ty, fact))
            .unwrap_or_else(|| binding.ty.clone()),
        EffectValueType::Function(signature) => signature.ty(),
    })
}

pub(super) fn call_bound_effect_row_for_expr(
    expr: &Expr,
    context: &ExprEffectContext<'_>,
) -> Option<String> {
    let segments = expr.callee_name_path()?;
    if let [name] = segments
        && let Some(binding) = context
            .bindings
            .iter()
            .rev()
            .find(|binding| binding.name == *name)
    {
        return binding.call_bound_effect_row.clone();
    }
    let signature =
        effect_function_signature_path(segments, context, context.companion_access_targets)?;
    call_bound_effect_row(
        &signature.params,
        signature.variadic.as_ref(),
        &signature.return_type,
        &signature.effects,
    )
}

pub(super) fn concurrency_effects_for_call(
    segments: &[String],
    args: EffectCallArguments<'_>,
    context: &ExprEffectContext<'_>,
) -> Option<Vec<String>> {
    let mut effects = concurrency_effects(segments)?
        .iter()
        .map(|effect| (*effect).to_string())
        .collect::<Vec<_>>();
    if matches!(segments, [module, name] if module == "task" && matches!(name.as_str(), "spawn" | "spawn_with"))
        && let Some(job_effects) = args
            .iter()
            .next()
            .and_then(Expr::callee_name_path)
            .and_then(|segments| {
                effects_for_callee_path(
                    segments,
                    context.uses,
                    context.current_module,
                    context.current_package,
                    context.bindings,
                    context.effects_by_function,
                    context.companion_access_targets,
                )
            })
    {
        for effect in job_effects {
            push_unique_effect(&mut effects, effect);
        }
    }
    Some(effects)
}

#[allow(clippy::too_many_arguments)]
pub(super) fn effects_for_callee_path<'a>(
    segments: &[String],
    uses: &[UseDecl],
    current_module: Option<&str>,
    current_package: Option<&str>,
    bindings: &'a [Binding],
    effects_by_function: &'a EffectsByFunction,
    companion_access_targets: &'a BTreeMap<String, String>,
) -> Option<&'a [String]> {
    match segments {
        [name] => effects_for_bare_callee(
            name,
            current_module,
            current_package,
            bindings,
            effects_by_function,
        ),
        [_, .., name] => {
            let use_decl = imported_use_for_path_in_owner(
                uses,
                &segments[..segments.len() - 1],
                current_module,
                current_package,
            )?;
            effects_by_function
                .get(&(
                    use_decl.resolved_target().package,
                    Some(use_decl.name.clone()),
                    name.clone(),
                ))
                .filter(|fact| {
                    imported_effects_are_visible(
                        use_decl,
                        current_module,
                        use_decl.name.as_str(),
                        fact.visibility,
                        companion_access_targets,
                    )
                })
                .map(|fact| fact.effects.as_slice())
        }
        _ => None,
    }
}

pub(super) fn lexical_effects_for_bare_callee<'a>(
    name: &str,
    bindings: &'a [Binding],
    effects_by_function: &'a EffectsByFunction,
    _current_package: Option<&str>,
) -> Option<&'a [String]> {
    let binding = bindings.iter().rev().find(|binding| binding.name == name)?;
    if let Some(target) = &binding.private_function_value {
        return effects_by_function
            .get(target)
            .map(|fact| fact.effects.as_slice());
    }
    Some(binding.ty.function_effects().unwrap_or(&[]))
}

pub(super) fn imported_effects_are_visible(
    use_decl: &UseDecl,
    current_module: Option<&str>,
    target_module: &str,
    visibility: Visibility,
    companion_access_targets: &BTreeMap<String, String>,
) -> bool {
    visibility == Visibility::Public
        || (use_decl.package.is_none()
            && current_module.is_some_and(|current_module| {
                (use_decl.importing_package.as_deref() == Some(veln_stdlib::PACKAGE_NAME)
                    && target_module.starts_with("std::"))
                    || companion_access_targets
                        .get(current_module)
                        .is_some_and(|allowed| allowed == target_module)
            }))
}

pub(super) fn imported_handler_is_visible(
    handler: &HandlerSignature,
    use_decl: &UseDecl,
    current_module: Option<&str>,
    companion_access_targets: &BTreeMap<String, CompanionAccessTarget>,
) -> bool {
    handler.visibility == Visibility::Public
        || (use_decl.package.is_none()
            && current_module.is_some_and(|current_module| {
                handler.module_name.as_deref().is_some_and(|target_module| {
                    (use_decl.importing_package.as_deref() == Some(veln_stdlib::PACKAGE_NAME)
                        && target_module.starts_with("std::"))
                        || companion_access_targets
                            .get(current_module)
                            .is_some_and(|access| access.target_module == target_module)
                })
            }))
}

pub(crate) fn companion_access_targets(module: &SurfaceModule) -> BTreeMap<String, String> {
    collect_companion_access_targets(
        module
            .functions
            .iter()
            .map(|function| (function.span.file.as_str(), function.module_name.as_deref()))
            .chain(
                module
                    .schemas
                    .iter()
                    .map(|schema| (schema.span.file.as_str(), schema.module_name.as_deref())),
            ),
    )
}

pub(super) fn companion_module_value_access_targets(
    module: &SurfaceModule,
) -> HashMap<ResolvedImportOwner, ResolvedImportOwner> {
    module
        .uses
        .iter()
        .filter_map(|use_decl| {
            let (_, target_module) = companion_access_target(
                use_decl.span.file.as_str(),
                use_decl.module_name.as_deref(),
            )?;
            Some((
                use_decl.resolved_owner(),
                ResolvedImportOwner {
                    package: use_decl.importing_package.clone(),
                    module: Some(target_module),
                },
            ))
        })
        .collect()
}

pub(super) fn companion_access_target_infos(
    module: &SurfaceModule,
) -> BTreeMap<String, CompanionAccessTarget> {
    module
        .functions
        .iter()
        .filter_map(|function| {
            companion_access_target_info(
                function.span.file.as_str(),
                function.module_name.as_deref(),
            )
        })
        .chain(module.handlers.iter().filter_map(|handler| {
            companion_access_target_info(handler.span.file.as_str(), handler.module_name.as_deref())
        }))
        .chain(module.effects.iter().filter_map(|effect| {
            companion_access_target_info(effect.span.file.as_str(), effect.module_name.as_deref())
        }))
        .collect()
}

pub(super) fn companion_access_target_info(
    path: &str,
    module_name: Option<&str>,
) -> Option<(String, CompanionAccessTarget)> {
    let companion = classify_companion_source(path)?;
    let companion_module = module_name?.to_string();
    let target_module = companion
        .target_path
        .strip_suffix(".veln")?
        .replace('/', "::");
    Some((
        companion_module,
        CompanionAccessTarget {
            companion_path: companion.companion_path,
            target_module,
        },
    ))
}

pub(super) fn companion_function_access_targets(
    module: &SurfaceModule,
) -> BTreeMap<String, String> {
    collect_companion_access_targets(
        module
            .functions
            .iter()
            .map(|function| (function.span.file.as_str(), function.module_name.as_deref())),
    )
}

pub(super) fn companion_access_targets_for_signatures(
    functions: &[FunctionSignature],
) -> BTreeMap<String, String> {
    collect_companion_access_targets(
        functions
            .iter()
            .map(|function| (function.span.file.as_str(), function.module_name.as_deref())),
    )
}

fn collect_companion_access_targets<'a>(
    declarations: impl IntoIterator<Item = (&'a str, Option<&'a str>)>,
) -> BTreeMap<String, String> {
    declarations
        .into_iter()
        .filter_map(|(path, module_name)| companion_access_target(path, module_name))
        .collect()
}

pub(super) fn effects_for_bare_callee<'a>(
    name: &str,
    current_module: Option<&str>,
    current_package: Option<&str>,
    bindings: &'a [Binding],
    effects_by_function: &'a EffectsByFunction,
) -> Option<&'a [String]> {
    if let Some(effects) =
        lexical_effects_for_bare_callee(name, bindings, effects_by_function, current_package)
    {
        return Some(effects);
    }
    if let Some(current_module) = current_module {
        return effects_by_function
            .get(&(
                current_package.map(str::to_string),
                Some(current_module.to_string()),
                name.to_string(),
            ))
            .map(|fact| fact.effects.as_slice());
    }
    effects_by_function
        .get(&(current_package.map(str::to_string), None, name.to_string()))
        .map(|fact| fact.effects.as_slice())
}

pub(super) fn push_unique_effect(effects: &mut Vec<String>, effect: &str) {
    if !effects.iter().any(|existing| existing == effect) {
        effects.push(effect.to_string());
    }
}

// Only effects change during inference. Keep every identity collision in source
// order so visibility filtering retains the original first-match behavior.

// Both expression and lexical-region effect traversals use the body's operand
// context. These read-only shape queries select context, not invocation effects.
pub(super) fn effect_operator_operand_type(
    expr: &Expr,
    expected: Option<&Type>,
    context: &ExprEffectContext<'_>,
    lexical: Option<&crate::operator_rules::LexicalNumericShapes>,
) -> Option<Type> {
    let ordered = lexical.is_some_and(|shapes| shapes.needs_ordered_discovery(&[expr]));
    crate::operator_rules::operator_operand_type(expr, expected, |operand| {
        if ordered
            && let Some(ty) = lexical.and_then(|shapes| {
                shapes.shape_in_source_order(operand, |leaf| {
                    Some(effect_numeric_operand_shape(leaf, context))
                })
            })
        {
            return Some(ty);
        }
        if let Some(ty) = lexical.and_then(|shapes| {
            shapes.shape_with_stable_leaves(operand, |leaf| {
                effect_stable_numeric_leaf_shape(leaf, context)
            })
        }) {
            return Some(ty);
        }
        Some(effect_numeric_operand_shape_cached(
            operand,
            context,
            lexical.map(|shapes| shapes.fallback_cache()),
        ))
    })
}

// Shape only: callers still perform ordinary argument admission and effects.
pub(super) fn effect_numeric_operand_shape(
    operand: &Expr,
    context: &ExprEffectContext<'_>,
) -> Type {
    effect_numeric_operand_shape_cached(operand, context, None)
}

fn effect_numeric_operand_shape_cached(
    operand: &Expr,
    context: &ExprEffectContext<'_>,
    mut cache: Option<std::cell::RefMut<'_, Option<Box<NumericShapeCache>>>>,
) -> Type {
    infer_effect_numeric_operand_shape(
        operand,
        context.current_module,
        context.current_package,
        context.uses,
        context.bindings,
        context.argument_types.get_or_init(|| {
            CheckedEffectArgumentTypes::new(context.functions, context.explicit_calls)
        }),
        context.adts,
        EffectArgumentDeclarations {
            in_defer: context.in_defer,
            value_environment: context.value_environment,
            functions: EffectFunctionResolver::new(context),
            effects: context.user_effects,
            handlers: context.handlers,
            companion_access_targets: context.companion_effect_access_targets,
        },
        cache.as_deref_mut(),
    )
}

// A stable leaf query uses a detached snapshot, not admission state. The
// ordinary fallback retains source-order sharing of defer capture positions.
// Capture-independent structured leaves also use detached snapshots in defer.
// Colliding declarations and nested cleanups retain the ordered fallback; real
// traversal still records every source reference and checks every invocation.
pub(super) fn effect_stable_numeric_leaf_shape(
    leaf: &Expr,
    context: &ExprEffectContext<'_>,
) -> Option<Type> {
    if (context.in_defer || context.bindings.defer_capture_boundary().is_some())
        && !crate::operator_rules::capture_independent_numeric_leaf(leaf, |name| {
            context.bindings.visible_index(name).is_some()
        })
    {
        return None;
    }
    let local = |name: &str| {
        context
            .bindings
            .visible_index(name)
            .map(|index| context.bindings[index].ty.clone())
    };
    if let ExprKind::NamePath { segments, .. } = &leaf.kind
        && let [name] = segments.as_slice()
    {
        return local(name);
    }
    let mut bindings = referenced_private_bindings(leaf, context.bindings);
    bindings.detach_numeric_shape_captures();
    let isolated = ExprEffectContext {
        bindings: &bindings,
        ..*context
    };
    Some(effect_numeric_operand_shape(leaf, &isolated))
}
