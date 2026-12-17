use super::*;
use crate::effect_rows::{
    instantiate_effect_rows_in_type, mask_call_bound_effect_row, solve_call_bound_effect_row,
};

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
    context: &mut PrivateSignatureInferContext<'_, '_>,
) -> PrivateExprInference {
    let before = *context.failures;
    context.bindings.begin_inference_transaction();
    let mut accepted =
        args.len() >= params.len() && (variadic.is_some() || args.len() == params.len());
    let mut rejected_argument_value = false;
    let mut comparisons = Vec::with_capacity(args.len());
    for (index, arg) in args.iter().enumerate() {
        let Some(param) = params.get(index).or(variadic) else {
            rejected_argument_value |= context.infer_outcome(arg, None).has_rejected_value();
            continue;
        };
        let masked = mask_call_bound_effect_row(param, row);
        let outcome = context.infer_expected_outcome(arg, &masked);
        rejected_argument_value |= outcome.has_rejected_value();
        accepted &= outcome.is_complete_argument();
        comparisons.push((param, outcome.ty));
    }
    if let Some(first) = args.first() {
        replay_private_row_comparisons(first, Some(row), &mut comparisons, context);
    }
    let substitutions = solve_call_bound_effect_row(
        Some(row),
        comparisons.iter().map(|(param, actual)| (*param, actual)),
    );
    let admission = crate::types::admission::admit(
        args.len() >= params.len() && (variadic.is_some() || args.len() == params.len()),
        accepted && *context.failures == before,
        comparisons
            .iter()
            .map(|(expected, actual)| (*expected, actual)),
        &substitutions,
        context.adts,
    );
    #[cfg(test)]
    {
        accepted &= *context.failures == before
            && substituted_arguments_are_assignable(&comparisons, &substitutions, context.adts);
        crate::types::admission::assert_agreement("private row query", accepted, &admission);
    }
    PrivateExprInference::successful(finish_row_call_inference(
        return_type,
        admission.as_ref(),
        context,
    ))
    .with_rejected_result(rejected_argument_value)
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

#[cfg(test)]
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
