mod effect_argument_types;
mod explicit_calls;

pub(super) use explicit_calls::{explicit_effect_instance, instantiate_explicit_call_effects};

use super::effect_inference::EffectsByFunction;
use super::*;
use effect_argument_types::{inferred_ordinary_call_effects, type_for_effect_call_argument};

use crate::effect_rows::{
    call_bound_effect_row, instantiate_effect_rows, instantiate_effect_rows_in_type,
    solve_call_bound_effect_row,
};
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

// An accepted invocation supplies both parameter contexts and the lexical
// monotypes completed while checking its arguments. Parameters alone cannot
// describe a non-tail initializer or a match scrutinee inside an argument.
pub(super) struct EffectCallContext {
    pub(super) params: crate::semantic_model::TypeArgs,
    pub(super) bindings: Option<PrivateBindings>,
}

impl EffectCallContext {
    pub(super) fn parameters(params: crate::semantic_model::TypeArgs) -> Self {
        Self {
            params,
            bindings: None,
        }
    }

    pub(super) fn complete_bindings(&self, target: &mut PrivateBindings) {
        if let Some(bindings) = &self.bindings {
            for binding in bindings.iter() {
                if binding.generic_scheme.is_none()
                    && let Some(index) = target.iter().rposition(|local| local.name == binding.name)
                    && monotype_needs_context(&target[index].ty)
                {
                    // Keep transparent aliases equivalent even when only one
                    // of their names was captured by this invocation.
                    target.set_inferred_type(index, binding.ty.clone());
                }
            }
        }
    }
}

pub(super) fn instantiate_call_effect_rows(
    signature: &FunctionSignature,
    args: EffectCallArguments<'_>,
    expected: Option<&Type>,
    context: &ExprEffectContext<'_>,
) -> Option<(Vec<String>, EffectCallContext)> {
    if !signature.type_parameters.is_empty()
        && context.explicit_calls.supports_inference(signature)
        && args.len() == signature.params.len()
    {
        // This scope excludes call-bound rows: ordinary substitution cannot
        // change the declaration's concrete effect set. Argument effects are
        // collected independently by the caller even when its type is rejected.
        return inferred_ordinary_call_effects(signature, args, expected, context);
    }
    instantiate_callable_effect_rows(
        &signature.params,
        signature.variadic.as_ref(),
        &signature.return_type,
        &signature.effects,
        args,
        context,
    )
    .map(|effects| {
        (
            effects,
            EffectCallContext::parameters(signature.params.clone()),
        )
    })
}

pub(super) fn instantiate_local_call_effect_rows(
    name: &str,
    args: EffectCallArguments<'_>,
    context: &ExprEffectContext<'_>,
) -> Option<Vec<String>> {
    let binding = context
        .bindings
        .iter()
        .rev()
        .find(|binding| binding.name == name)?;
    let row = binding.call_bound_effect_row.as_deref()?;
    let Type::Function {
        params,
        variadic,
        effects,
        ..
    } = &binding.ty
    else {
        return None;
    };
    instantiate_callable_effect_rows_with_row(
        params,
        variadic.as_deref(),
        effects,
        Some(row),
        args,
        context,
    )
}

pub(super) fn local_call_has_bound_effect_row(name: &str, context: &ExprEffectContext<'_>) -> bool {
    context
        .bindings
        .iter()
        .rev()
        .find(|binding| binding.name == name)
        .is_some_and(|binding| binding.call_bound_effect_row.is_some())
}

fn instantiate_callable_effect_rows(
    params: &[Type],
    variadic: Option<&Type>,
    return_type: &Type,
    effects: &[String],
    args: EffectCallArguments<'_>,
    context: &ExprEffectContext<'_>,
) -> Option<Vec<String>> {
    let row = call_bound_effect_row(params, variadic, return_type, effects);
    instantiate_callable_effect_rows_with_row(
        params,
        variadic,
        effects,
        row.as_deref(),
        args,
        context,
    )
}

fn instantiate_callable_effect_rows_with_row(
    params: &[Type],
    variadic: Option<&Type>,
    effects: &[String],
    row: Option<&str>,
    args: EffectCallArguments<'_>,
    context: &ExprEffectContext<'_>,
) -> Option<Vec<String>> {
    let arity_matches =
        args.len() >= params.len() && (variadic.is_some() || args.len() == params.len());
    if !arity_matches {
        return None;
    }
    if pure_row_free_call_wraps_call(row, effects, args) {
        // The expression-effect collector visits argument calls separately.
        // A pure, row-free callee contributes no additional effects, so
        // recursively reconstructing a nested call's type here only repeats
        // the body check at every enclosing call.
        return Some(Vec::new());
    }
    let mut comparisons = Vec::new();
    for (index, arg) in args.iter().enumerate() {
        let param = params.get(index).or(variadic)?;
        let Some(actual) = type_for_effect_call_argument(arg, param, context) else {
            if row.is_some() {
                return None;
            }
            continue;
        };
        comparisons.push((param, actual));
    }
    let row_substitutions = solve_call_bound_effect_row(
        row,
        comparisons
            .iter()
            .map(|(expected, actual)| (*expected, actual)),
    );
    if comparisons.iter().any(|(expected, actual)| {
        !crate::type_relations::is_assignable_with_registry(
            &instantiate_effect_rows_in_type(expected, &row_substitutions),
            actual,
            context.adts,
        )
    }) {
        return None;
    }
    Some(instantiate_effect_rows(effects, &row_substitutions))
}

fn pure_row_free_call_wraps_call(
    row: Option<&str>,
    effects: &[String],
    args: EffectCallArguments<'_>,
) -> bool {
    row.is_none()
        && effects.is_empty()
        && args
            .iter()
            .any(|arg| matches!(arg.kind, ExprKind::Call { .. }))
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

// Independent monomorphic evidence, including stored aggregates and lexical
// regions. Scheme retention is handled separately by initializer_scheme.
pub(super) fn value_type_for_effect_expr(
    expr: &Expr,
    context: &ExprEffectContext<'_>,
) -> Option<Type> {
    effect_argument_types::type_for_effect_call_argument(expr, &Type::Unknown, context)
}

pub(super) fn function_type_for_expr(expr: &Expr, context: &ExprEffectContext<'_>) -> Option<Type> {
    if matches!(expr.kind, ExprKind::Call { .. }) {
        return effect_argument_types::type_for_effect_call_argument(expr, &Type::Unknown, context);
    }
    effect_value_type_for_expr(expr, context).map(|value| match value {
        EffectValueType::Binding(binding) => binding.ty.clone(),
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
pub(super) struct EffectFunctionIndex {
    by_identity: EffectFunctionPackages,
}

type EffectFunctionNames = HashMap<String, Vec<usize>>;

#[derive(Default)]
struct EffectFunctionModules {
    moduleless: EffectFunctionNames,
    modules: HashMap<String, EffectFunctionNames>,
}

#[derive(Default)]
struct EffectFunctionPackages {
    unpackaged: EffectFunctionModules,
    packages: HashMap<String, EffectFunctionModules>,
}

impl EffectFunctionIndex {
    pub(super) fn new(functions: &[FunctionSignature]) -> Self {
        let mut by_identity = EffectFunctionPackages::default();
        for (index, function) in functions.iter().enumerate() {
            #[cfg(test)]
            effect_inference_counters::record_function_lookup_work();
            let modules = match &function.package_name {
                Some(package) => by_identity.packages.entry(package.clone()).or_default(),
                None => &mut by_identity.unpackaged,
            };
            let names = match &function.module_name {
                Some(module) => modules.modules.entry(module.clone()).or_default(),
                None => &mut modules.moduleless,
            };
            names.entry(function.name.clone()).or_default().push(index);
        }
        Self { by_identity }
    }

    fn candidates<'a>(
        &'a self,
        functions: &'a [FunctionSignature],
        package: Option<&str>,
        module: Option<&str>,
        name: &str,
    ) -> impl Iterator<Item = &'a FunctionSignature> {
        #[cfg(test)]
        effect_inference_counters::record_function_lookup_work();
        let modules = match package {
            Some(package) => self.by_identity.packages.get(package),
            None => Some(&self.by_identity.unpackaged),
        };
        let names = modules.and_then(|modules| match module {
            Some(module) => modules.modules.get(module),
            None => Some(&modules.moduleless),
        });
        names
            .and_then(|names| names.get(name))
            .into_iter()
            .flatten()
            .map(|&index| {
                #[cfg(test)]
                effect_inference_counters::record_function_lookup_work();
                &functions[index]
            })
    }
}

/// Resolve inference call targets without dropping the importing owner package.
pub(super) fn effect_function_signature_path<'a>(
    segments: &[String],
    context: &ExprEffectContext<'a>,
    companion_access_targets: &BTreeMap<String, String>,
) -> Option<&'a FunctionSignature> {
    match segments {
        [name] => context
            .function_lookup
            .candidates(
                context.functions,
                context.current_package,
                context.current_module,
                name,
            )
            .next(),
        [_, .., name] => {
            let use_decl = imported_use_for_path_in_owner(
                context.uses,
                &segments[..segments.len() - 1],
                context.current_module,
                context.current_package,
            )?;
            context
                .function_lookup
                .candidates(
                    context.functions,
                    use_decl.resolved_target().package.as_deref(),
                    Some(use_decl.name.as_str()),
                    name,
                )
                .find(|function| {
                    imported_function_is_visible(
                        function,
                        use_decl,
                        context.current_module,
                        context.current_package,
                        companion_access_targets,
                    )
                })
        }
        _ => None,
    }
}
