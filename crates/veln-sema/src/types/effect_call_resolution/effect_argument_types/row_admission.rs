use super::*;
use crate::effect_rows::{mask_call_bound_effect_row, solve_call_bound_effect_row};

// Solve and admit the row against every argument before publishing effects or
// parameter context. Contextual completion remains separate from this check.
pub(in crate::types::effect_call_resolution) fn checked_callable_row_substitutions(
    row: Option<&str>,
    comparisons: &[(&Type, Type)],
    adts: &AdtRegistry,
) -> Option<crate::types::admission::Admission> {
    let row_substitutions = solve_call_bound_effect_row(
        row,
        comparisons
            .iter()
            .map(|(expected, actual)| (*expected, actual)),
    );
    let admission = crate::types::admission::admit(
        true,
        true,
        comparisons
            .iter()
            .map(|(expected, actual)| (*expected, actual)),
        &row_substitutions,
        adts,
    );
    #[cfg(test)]
    let accepted = !comparisons.iter().any(|(expected, actual)| {
        !crate::type_relations::is_assignable_with_registry(
            &instantiate_effect_rows_in_type(expected, &row_substitutions),
            actual,
            adts,
        )
    });
    #[cfg(test)]
    crate::types::admission::assert_agreement("shared effect collectors", accepted, &admission);
    admission
}

// Keep contextual argument completion separate from row solving and admission.
// Both paths compare the same parameter/actual pairs; only incomplete lexical
// monotypes need the binding journal and shared checked-argument inference.
pub(in crate::types) struct ArgumentComparisons<'a> {
    pub(in crate::types) types: Option<Vec<(&'a Type, Type)>>,
    pub(in crate::types) refused_divisor: bool,
    pub(in crate::types) completions: ScopedArgumentCompletions,
}

pub(in crate::types::effect_call_resolution) fn callable_argument_comparisons<'a>(
    params: &'a [Type],
    variadic: Option<&'a Type>,
    row: Option<&str>,
    arguments: &[&Expr],
    bindings: Option<&mut PrivateBindings>,
    context: &ExprEffectContext<'_>,
) -> ArgumentComparisons<'a> {
    let mut comparisons = Vec::new();
    if let Some(bindings) = bindings {
        let (actuals, refused_divisor, completions) = infer_checked_effect_call_arguments(
            params,
            variadic,
            row,
            arguments,
            context.current_module,
            context.current_package,
            context.uses,
            bindings,
            context.argument_types.get_or_init(|| {
                CheckedEffectArgumentTypes::new(
                    context
                        .functions
                        .iter()
                        .map(crate::types::FunctionPublication::from),
                    context.explicit_calls,
                )
            }),
            context.adts,
            context.retry_generic_arguments,
            EffectArgumentDeclarations {
                in_defer: context.in_defer,
                value_environment: context.value_environment,
                functions: crate::types::effect_call_resolution::EffectFunctionResolver::new(
                    context,
                ),
                effects: context.user_effects,
                handlers: context.handlers,
                companion_access_targets: context.companion_effect_access_targets,
            },
        );
        let Some(actuals) = actuals else {
            return ArgumentComparisons {
                types: None,
                refused_divisor,
                completions,
            };
        };
        for (index, actual) in actuals.into_iter().enumerate() {
            // Checked inference only returns complete evidence with a parameter.
            comparisons.push((params.get(index).or(variadic).unwrap(), actual));
        }
        if let Some(first) = arguments.first() {
            replay_row_arguments(first, row, &mut comparisons, context);
        }
        ArgumentComparisons {
            types: Some(comparisons),
            refused_divisor,
            completions,
        }
    } else {
        let refused_divisor = std::cell::Cell::new(false);
        let query = ExprEffectContext {
            divisor_refusal: Some(&refused_divisor),
            ..context.clone()
        };
        let types = effect_call_argument_comparisons(
            arguments.iter().copied(),
            params,
            variadic,
            row,
            &query,
        );
        ArgumentComparisons {
            types,
            refused_divisor: refused_divisor.get(),
            completions: Vec::new(),
        }
    }
}

pub(in crate::types::effect_call_resolution) fn effect_call_argument_comparisons<'a, 'e>(
    args: impl Iterator<Item = &'e Expr>,
    params: &'a [Type],
    variadic: Option<&'a Type>,
    row: Option<&str>,
    context: &ExprEffectContext<'_>,
) -> Option<Vec<(&'a Type, Type)>> {
    let mut first = None;
    let mut comparisons = args
        .enumerate()
        .map(|(index, arg)| {
            first.get_or_insert(arg);
            let expected = params.get(index).or(variadic)?;
            // The call-bound row is not evidence for an independent ordinary
            // instance inside this argument. Gather its actual type without
            // that row, then let the caller solve and check the original
            // parameter. Rigid enclosing rows remain in the expected type.
            let masked = row.map(|row| mask_call_bound_effect_row(expected, row));
            let actual =
                type_for_effect_call_argument(arg, masked.as_ref().unwrap_or(expected), context)?;
            Some((expected, actual))
        })
        .collect::<Option<Vec<_>>>()?;
    if let Some(first) = first {
        replay_row_arguments(first, row, &mut comparisons, context);
    }
    Some(comparisons)
}

fn replay_row_arguments(
    first: &Expr,
    row: Option<&str>,
    comparisons: &mut [(&Type, Type)],
    context: &ExprEffectContext<'_>,
) {
    let observations = context
        .argument_types
        .get()
        .and_then(|types| types.effect_observations());
    crate::types::call_query_facts::replay_row_comparisons(
        first,
        row,
        comparisons,
        context.current_module,
        context.current_package,
        &context.explicit_calls.cyclic_effect_arguments,
        observations,
        context.adts,
    );
}
