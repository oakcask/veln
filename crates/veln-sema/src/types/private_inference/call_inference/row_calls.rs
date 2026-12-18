use super::fixed_arguments::{check_fixed_private_arguments, private_arity_matches};
use super::*;
use crate::effect_rows::{instantiate_effect_rows_in_type, solve_call_bound_effect_row};

pub(super) enum RowCallExpectation<'a> {
    Final,
    Explicit(Option<&'a Type>),
}

// A row-bearing callable uses the same admission order as body checking and
// the read-only effect query. Mask only the call-bound row while gathering real
// argument evidence, solve across all arguments, then check substituted types.
// Completion belongs to the whole call, never to a tentative argument probe.
pub(super) fn infer_private_row_call(
    params: &[Type],
    variadic: Option<&Type>,
    return_type: &Type,
    row: &str,
    args: &[Expr],
    expectation: RowCallExpectation<'_>,
    context: &mut PrivateSignatureInferContext<'_, '_>,
) -> PrivateExprInference {
    let before = *context.failures;
    context.bindings.begin_inference_transaction();
    let mut arguments = check_fixed_private_arguments(params, variadic, Some(row), args, context);
    if let Some(first) = args.first() {
        replay_private_row_comparisons(first, Some(row), &mut arguments.comparisons, context);
    }
    let arity_matches = private_arity_matches(params, variadic, args);
    let arguments_complete = arguments.complete && *context.failures == before;
    let substitutions = solve_call_bound_effect_row(Some(row), arguments.types());
    let admission = crate::types::admission::admit(
        arity_matches,
        arity_matches && arguments_complete,
        arguments.types(),
        &substitutions,
        context.adts,
    );
    #[cfg(test)]
    {
        let accepted = arity_matches
            && arguments_complete
            && substituted_arguments_are_assignable(
                &arguments.comparisons,
                &substitutions,
                context.adts,
            );
        crate::types::admission::assert_agreement("private row query", accepted, &admission);
    }
    // Known arguments must already fit the partial solution. Any remaining
    // row constraints and argument types will be checked again from scratch.
    if let RowCallExpectation::Explicit(expected) = expectation
        && arity_matches
        && *context.failures == before
        && arguments.awaiting_private_return()
        && private_explicit_result_may_wait(return_type, Some(row), expected, context)
        && substituted_arguments_are_assignable(
            &arguments.comparisons,
            &substitutions,
            context.adts,
        )
    {
        context.bindings.rollback_inference_transaction();
        context.accepted = false;
        return PrivateExprInference::awaiting_private_return();
    }
    PrivateExprInference::successful(finish_row_call_inference(
        return_type,
        admission.as_ref(),
        context,
    ))
    .with_rejected_result(arguments.rejected_value)
}

// Commit completion and the instantiated result together, or roll both back.
fn finish_row_call_inference(
    return_type: &Type,
    admission: Option<&crate::types::admission::Admission>,
    context: &mut PrivateSignatureInferContext<'_, '_>,
) -> Type {
    if let Some(admission) = admission {
        context.bindings.commit_inference_transaction();
        instantiate_effect_rows_in_type(return_type, admission.rows())
    } else {
        context.bindings.rollback_inference_transaction();
        *context.failures += 1;
        context.accepted = false;
        Type::Unknown
    }
}

pub(in crate::types::private_inference) fn replay_private_row_comparisons(
    expr: &Expr,
    row: Option<&str>,
    comparisons: &mut [(&Type, Type)],
    context: &PrivateSignatureInferContext<'_, '_>,
) {
    if let Some(signatures) = context.signatures_by_path {
        crate::types::call_query_facts::replay_row_comparisons(
            expr,
            row,
            comparisons,
            context.current_module,
            context.current_package,
            &signatures.cyclic_effect_arguments,
            signatures.effect_observations.as_deref(),
            context.adts,
        );
    }
}

fn substituted_arguments_are_assignable(
    comparisons: &[(&Type, Type)],
    substitutions: &crate::effect_rows::EffectRowSubstitutions,
    adts: &AdtRegistry,
) -> bool {
    comparisons.iter().all(|(param, actual)| {
        crate::type_relations::is_assignable_with_registry(
            &instantiate_effect_rows_in_type(param, substitutions),
            actual,
            adts,
        )
    })
}
