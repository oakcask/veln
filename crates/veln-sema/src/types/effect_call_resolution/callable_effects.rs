use super::effect_argument_types::{
    effect_call_argument_comparisons, inferred_ordinary_call_effects,
};
use super::*;
use crate::adt::registry::AdtRegistry;
use crate::effect_rows::{
    EffectRowSubstitutions, instantiate_effect_rows, instantiate_effect_rows_in_type,
    solve_call_bound_effect_row,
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
    let row_substitutions = checked_callable_row_substitutions(row, &comparisons, context.adts)?;
    Some((
        instantiate_effect_rows(effects, &row_substitutions),
        EffectCallContext {
            // Argument-effect traversal must use the admitted row instance,
            // not send the unresolved declaration row back into nested calls.
            params: params
                .iter()
                .map(|param| instantiate_effect_rows_in_type(param, &row_substitutions))
                .collect(),
            bindings,
        },
    ))
}

// Operations have declared, monomorphic parameters. Admit every argument
// before exporting contextual selection or completed lexical monotypes. Unlike
// a pure function wrapper, a perform also supplies type evidence to its caller.
pub(super) fn checked_operation_arguments(
    params: &[Type],
    args: &[Expr],
    context: &ExprEffectContext<'_>,
) -> Option<EffectCallContext> {
    if params.len() != args.len() {
        return None;
    }
    let arguments = args.iter().collect::<Vec<_>>();
    let mut bindings = incomplete_effect_call_bindings(&arguments, context.bindings);
    let comparisons =
        callable_argument_comparisons(params, None, None, &arguments, bindings.as_mut(), context)?;
    checked_callable_row_substitutions(None, &comparisons, context.adts)?;
    Some(EffectCallContext {
        params: params.to_vec().into(),
        bindings,
    })
}

// Solve and admit the row against every argument before publishing effects or
// parameter context. Contextual completion remains separate from this check.
fn checked_callable_row_substitutions(
    row: Option<&str>,
    comparisons: &[(&Type, Type)],
    adts: &AdtRegistry,
) -> Option<EffectRowSubstitutions> {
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
            adts,
        )
    }) {
        return None;
    }
    Some(row_substitutions)
}

// Keep contextual argument completion separate from row solving and admission.
// Both paths compare the same parameter/actual pairs; only incomplete lexical
// monotypes need the binding journal and shared checked-argument inference.
fn callable_argument_comparisons<'a>(
    params: &'a [Type],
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
        // Type and invocation-effect queries must gather the same row-masked
        // evidence. Missing evidence rejects the call, never skips a parameter.
        return effect_call_argument_comparisons(
            arguments.iter().copied(),
            params,
            variadic,
            row,
            context,
        );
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
