use super::effect_argument_types::{inferred_ordinary_call_effects, type_for_effect_call_argument};
use super::*;
use crate::effect_rows::{
    instantiate_effect_rows, instantiate_effect_rows_in_type, solve_call_bound_effect_row,
};

pub(in crate::types) fn instantiate_call_effect_rows(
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
    )
}

fn instantiate_callable_effect_rows_with_row(
    params: &crate::semantic_model::TypeArgs,
    variadic: Option<&Type>,
    effects: &[String],
    row: Option<&str>,
    args: EffectCallArguments<'_>,
    context: &ExprEffectContext<'_>,
) -> Option<(Vec<String>, EffectCallContext)> {
    let arity_matches =
        args.len() >= params.len() && (variadic.is_some() || args.len() == params.len());
    if !arity_matches {
        return None;
    }
    let arguments = args.iter().collect::<Vec<_>>();
    let mut bindings = incomplete_effect_call_bindings(&arguments, context.bindings);
    if bindings.is_none() && pure_row_free_call_wraps_call(row, effects, args) {
        // The expression-effect collector visits argument calls separately.
        // A pure, row-free callee contributes no additional effects, so
        // recursively reconstructing a nested call's type here only repeats
        // the body check at every enclosing call.
        return Some((Vec::new(), EffectCallContext::parameters(params.clone())));
    }
    let comparisons = callable_argument_comparisons(
        params,
        variadic,
        row,
        &arguments,
        bindings.as_mut(),
        context,
    )?;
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
    Some((
        instantiate_effect_rows(effects, &row_substitutions),
        EffectCallContext {
            params: params.clone(),
            bindings,
        },
    ))
}

// Keep contextual argument completion separate from row solving and admission.
// Both paths compare the same parameter/actual pairs; only incomplete lexical
// monotypes need the binding journal and shared checked-argument inference.
fn callable_argument_comparisons<'a>(
    params: &'a crate::semantic_model::TypeArgs,
    variadic: Option<&'a Type>,
    row: Option<&str>,
    arguments: &[&Expr],
    bindings: Option<&mut PrivateBindings>,
    context: &ExprEffectContext<'_>,
) -> Option<Vec<(&'a Type, Type)>> {
    let mut comparisons = Vec::new();
    if let Some(bindings) = bindings {
        let actuals = infer_checked_effect_call_arguments(
            params,
            variadic,
            row,
            arguments,
            context.current_module,
            context.current_package,
            context.uses,
            bindings,
            context.argument_types.get_or_init(|| {
                CheckedEffectArgumentTypes::new(context.functions, context.explicit_calls)
            }),
            context.adts,
            context.retry_generic_arguments,
            EffectArgumentDeclarations {
                functions: crate::types::effect_call_resolution::EffectFunctionResolver::new(
                    context,
                ),
                effects: context.user_effects,
                companion_access_targets: context.companion_effect_access_targets,
            },
        )?;
        for (index, actual) in actuals.into_iter().enumerate() {
            comparisons.push((params.get(index).or(variadic)?, actual));
        }
    } else {
        for (index, arg) in arguments.iter().enumerate() {
            let param = params.get(index).or(variadic)?;
            // Missing argument evidence is rejection, not permission to omit
            // that parameter from the acceptance check (even without a row).
            let actual = type_for_effect_call_argument(arg, param, context)?;
            comparisons.push((param, actual));
        }
    }
    Some(comparisons)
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
