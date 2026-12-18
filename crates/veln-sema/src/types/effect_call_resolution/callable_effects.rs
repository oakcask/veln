use super::effect_argument_types::{
    callable_argument_comparisons, checked_callable_row_substitutions,
    inferred_ordinary_call_effects,
};
use super::*;
use crate::effect_rows::{
    instantiate_effect_rows, instantiate_effect_rows_in_type, mask_call_bound_effect_row,
};

pub(in crate::types) fn instantiate_call_effect_rows(
    signature: &FunctionSignature,
    args: EffectCallArguments<'_>,
    expected: Option<&Type>,
    context: &ExprEffectContext<'_>,
) -> Option<(Vec<String>, EffectCallContext)> {
    if signature.refused_divisor_return {
        return Some((
            Vec::new(),
            independent_argument_context(
                &signature.params,
                signature.variadic.as_ref(),
                None,
                args.len(),
            ),
        ));
    }
    if !signature.type_parameters.is_empty() {
        // Keeping a scheme does not admit omitted joint calls. Do not let
        // recovery of an ordinary inference failure bypass this scope gate.
        if !context.explicit_calls.supports_inference(signature) {
            return None;
        }
        if args.len() == signature.params.len()
            && let Some(admitted) =
                inferred_ordinary_call_effects(signature, args, expected, context)
        {
            return Some(admitted);
        }
        // Failed inference (including arity rejection) contributes neither
        // invocation effects nor tentative bindings. Only the original fixed
        // structure is independent evidence; a rejected ordinary solution is
        // not. Erase declaration-owned binders before traversing arguments.
        return Some((
            Vec::new(),
            rejected_scheme_argument_context(signature, args.len()),
        ));
    }
    instantiate_callable_effect_rows(
        &signature.params,
        signature.variadic.as_ref(),
        &signature.return_type,
        &signature.effects,
        args,
        context,
    )
}

pub(in crate::types) fn instantiate_local_call_effect_rows(
    name: &str,
    args: EffectCallArguments<'_>,
    context: &ExprEffectContext<'_>,
) -> Option<(Vec<String>, EffectCallContext)> {
    let binding = context
        .bindings
        .iter()
        .rev()
        .find(|binding| binding.name == name)?;
    let row = binding.call_bound_effect_row.as_deref();
    let Type::Function {
        params,
        variadic,
        return_type,
        ..
    } = &binding.ty
    else {
        return None;
    };
    // A concrete payload declaration supplies a recovery callable shape, not
    // permission to invoke a value rejected at its initializer/selection.
    if effect_binding_is_rejected(binding) {
        return Some((
            Vec::new(),
            independent_argument_context(params, variadic.as_deref(), row, args.len()),
        ));
    }
    let effects = lexical_effects_for_bare_callee(
        name,
        context.bindings,
        context.effects_by_function,
        context.current_package,
    )?;
    let inferred_row = call_bound_effect_row(params, variadic.as_deref(), return_type, effects);
    instantiate_callable_effect_rows_with_row(
        params,
        variadic.as_deref(),
        effects,
        row.or(inferred_row.as_deref()),
        args,
        context,
        None,
    )
}

pub(super) fn instantiate_callable_effect_rows(
    params: &crate::semantic_model::TypeArgs,
    variadic: Option<&Type>,
    return_type: &Type,
    effects: &[String],
    args: EffectCallArguments<'_>,
    context: &ExprEffectContext<'_>,
) -> Option<(Vec<String>, EffectCallContext)> {
    let row = call_bound_effect_row(params, variadic, return_type, effects);
    instantiate_callable_effect_rows_with_row(
        params,
        variadic,
        effects,
        row.as_deref(),
        args,
        context,
        None,
    )
}

pub(super) fn instantiate_callable_effect_rows_with_row(
    params: &crate::semantic_model::TypeArgs,
    variadic: Option<&Type>,
    effects: &[String],
    row: Option<&str>,
    args: EffectCallArguments<'_>,
    context: &ExprEffectContext<'_>,
    result_context: Option<(&Type, &Type)>,
) -> Option<(Vec<String>, EffectCallContext)> {
    let arity_matches =
        args.len() >= params.len() && (variadic.is_some() || args.len() == params.len());
    if !arity_matches {
        return Some((
            Vec::new(),
            independent_argument_context(params, variadic, row, args.len()),
        ));
    }
    let arguments = args.iter().collect::<Vec<_>>();
    let bindings = incomplete_effect_call_bindings(&arguments, context.bindings);
    let pure_wrapper =
        result_context.is_none() && pure_row_free_call_wraps_call(row, effects, args);
    if pure_wrapper && bindings.is_none() {
        // The expression-effect collector visits argument calls separately.
        // A pure, row-free callee contributes no additional effects, so
        // recursively reconstructing a nested call's type here only repeats
        // the body check at every enclosing call.
        return Some((
            Vec::new(),
            independent_argument_context(params, variadic, row, args.len()),
        ));
    }
    Some(checked_callable_effect_context(
        params,
        variadic,
        row,
        &arguments,
        bindings,
        context,
        result_context,
        effects,
    ))
}

// A rejected inferred solution supplies no ordinary substitution evidence.
// Recover fixed structure while erasing its binders and unaccepted row.
pub(in crate::types) fn rejected_scheme_argument_context(
    signature: &FunctionSignature,
    count: usize,
) -> EffectCallContext {
    let unknowns = vec![Type::Unknown; signature.type_parameters.len()];
    recovered_explicit_argument_context(signature, &unknowns, count)
}

// Explicit recovery preserves each independently canonicalized written type;
// unresolved parts stay Unknown, and no row solution or completion is exported.
pub(in crate::types) fn recovered_explicit_argument_context(
    signature: &FunctionSignature,
    arguments: &[Type],
    count: usize,
) -> EffectCallContext {
    let (params, result) = crate::call_resolution::generic::instantiate(signature, arguments);
    let row = call_bound_effect_row(
        &params,
        signature.variadic.as_ref(),
        &result,
        &signature.effects,
    );
    independent_argument_context(&params, None, row.as_deref(), count)
}

// Admission controls invocation effects and tentative completions, not
// independently known parameter context. Both effect collectors must retain
// that context even for an effectful consumer or a block argument; otherwise a
// nested call rejected by its result type is re-admitted. This context excludes
// call-bound rows, whether unsolved or from a rejected solution, and bindings.
fn independent_argument_context(
    params: &[Type],
    variadic: Option<&Type>,
    row: Option<&str>,
    count: usize,
) -> EffectCallContext {
    EffectCallContext::parameters(independent_argument_params(params, variadic, row, count))
}

pub(super) fn refused_argument_context(
    params: &[Type],
    variadic: Option<&Type>,
    row: Option<&str>,
    count: usize,
    bindings: Option<PrivateBindings>,
    completions: ScopedArgumentCompletions,
) -> EffectCallContext {
    EffectCallContext::refused(
        independent_argument_params(params, variadic, row, count),
        bindings,
        completions,
    )
}

fn independent_argument_params(
    params: &[Type],
    variadic: Option<&Type>,
    row: Option<&str>,
    count: usize,
) -> crate::semantic_model::TypeArgs {
    let params = argument_params(params, variadic, count);
    match row {
        Some(row) => params
            .iter()
            .map(|param| mask_call_bound_effect_row(param, row))
            .collect(),
        None => params,
    }
}

// Admit arguments, row bounds, and the result as one transaction. Only an
// accepted instance exports completed bindings and row-substituted parameters.
#[allow(clippy::too_many_arguments)]
fn checked_callable_effect_context(
    params: &[Type],
    variadic: Option<&Type>,
    row: Option<&str>,
    arguments: &[&Expr],
    mut bindings: Option<PrivateBindings>,
    context: &ExprEffectContext<'_>,
    result_context: Option<(&Type, &Type)>,
    effects: &[String],
) -> (Vec<String>, EffectCallContext) {
    let checked =
        callable_argument_comparisons(params, variadic, row, arguments, bindings.as_mut(), context);
    if checked.refused_divisor {
        return (
            Vec::new(),
            refused_argument_context(
                params,
                variadic,
                row,
                arguments.len(),
                bindings,
                checked.completions,
            ),
        );
    }
    if let Some(comparisons) = checked.types
        && let Some(admission) = checked_callable_row_substitutions(row, &comparisons, context.adts)
        && result_context.is_none_or(|(result, expected)| {
            crate::type_relations::is_assignable_with_registry(
                expected,
                &instantiate_effect_rows_in_type(result, &admission),
                context.adts,
            )
        })
    {
        let call_context = EffectCallContext::admitted(
            // The accepted row instance is also the argument-effect context.
            comparisons
                .iter()
                .map(|(param, _)| instantiate_effect_rows_in_type(param, &admission))
                .collect(),
            bindings,
            &admission,
        );
        return (instantiate_effect_rows(effects, &admission), call_context);
    }
    (
        Vec::new(),
        independent_argument_context(params, variadic, row, arguments.len()),
    )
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

// Match only supplied arguments: truncate missing fixed parameters, expand a
// variadic tail, and leave extra arguments without a fabricated parameter.
// Both collectors use get(index), so a known prefix also represents bad arity.
fn argument_params(
    params: &[Type],
    variadic: Option<&Type>,
    count: usize,
) -> crate::semantic_model::TypeArgs {
    (0..count)
        .map_while(|index| params.get(index).or(variadic).cloned())
        .collect()
}
