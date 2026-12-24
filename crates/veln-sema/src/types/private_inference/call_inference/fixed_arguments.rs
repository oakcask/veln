use super::*;

// A fixed result type is useful for diagnostics, but the value depends on
// its argument computations. Retain refusal separately from the result shape.
pub(super) fn infer_private_fixed_call(
    params: &[Type],
    variadic: Option<&Type>,
    return_type: Type,
    args: &[Expr],
    context: &mut PrivateSignatureInferContext<'_, '_>,
) -> PrivateExprInference {
    let refusals = infer_private_monomorphic_arguments(params, variadic, args, context);
    PrivateExprInference {
        recovery_only: refusals,
        ..PrivateExprInference::successful(return_type)
    }
}

// Infer the evidence operand once, without a result-derived expectation.
// The entire call, including this operand, commits only after admission.
pub(super) fn infer_private_input_call(
    args: &[Expr],
    context: &mut PrivateSignatureInferContext<'_, '_>,
    signature: impl FnOnce(Option<&Type>) -> (Vec<Type>, Type),
) -> PrivateExprInference {
    let failures = *context.failures;
    context.bindings.begin_inference_transaction();
    let first = args.first().map(|arg| context.infer_outcome(arg, None));
    let (params, result) = signature(first.as_ref().map(|outcome| &outcome.ty));
    let recovery_only =
        finish_private_monomorphic_arguments(&params, None, args, context, failures, first);
    PrivateExprInference {
        recovery_only,
        ..PrivateExprInference::successful(result)
    }
}

// Argument admission owns the transaction independently of fixed-result shape
// discovery. A rejected argument must not complete a preceding scratch local.
pub(super) fn infer_private_monomorphic_arguments(
    params: &[Type],
    variadic: Option<&Type>,
    args: &[Expr],
    context: &mut PrivateSignatureInferContext<'_, '_>,
) -> crate::semantic_model::ResultRecovery {
    let failures = *context.failures;
    context.bindings.begin_inference_transaction();
    finish_private_monomorphic_arguments(params, variadic, args, context, failures, None)
}

fn finish_private_monomorphic_arguments(
    params: &[Type],
    variadic: Option<&Type>,
    args: &[Expr],
    context: &mut PrivateSignatureInferContext<'_, '_>,
    failures: usize,
    first: Option<PrivateExprInference>,
) -> crate::semantic_model::ResultRecovery {
    let arity_matches = private_arity_matches(params, variadic, args);
    if !arity_matches {
        *context.failures += 1;
    }
    let arguments = check_fixed_private_arguments(params, variadic, None, args, context, first);
    let accepted = arity_matches && arguments.complete && *context.failures == failures;
    // A refusal already diagnosed by name/type-application validation may not
    // increment this query's failure counter. It still rejects the whole call
    // and cannot complete a preceding operand's scratch monotype.
    let admission = crate::types::admission::admit(
        arity_matches,
        accepted,
        arguments.types(),
        &Default::default(),
        context.adts,
    );
    #[cfg(test)]
    crate::types::admission::assert_agreement("private monomorphic", accepted, &admission);
    if admission.is_some() {
        context.bindings.commit_inference_transaction();
    } else {
        context.bindings.rollback_inference_transaction();
        context.accepted = false;
    }
    arguments.result_refusal()
}

pub(super) fn private_arity_matches(
    params: &[Type],
    variadic: Option<&Type>,
    args: &[Expr],
) -> bool {
    args.len() >= params.len() && (variadic.is_some() || args.len() == params.len())
}

pub(super) struct FixedPrivateArguments<'a> {
    pub(super) comparisons: Vec<(&'a Type, Type)>,
    pub(super) complete: bool,
    rejected_value: bool,
    divisor_refused: bool,
}

impl FixedPrivateArguments<'_> {
    fn note_refusal(&mut self, actual: &PrivateExprInference) {
        self.rejected_value |= actual.has_rejected_value();
        self.divisor_refused |= actual.value_has_divisor_refusal()
            || (!actual.accepted && actual.divisor_refusals.present);
    }

    pub(super) fn result_refusal(&self) -> crate::semantic_model::ResultRecovery {
        if self.divisor_refused {
            crate::semantic_model::ResultRecovery::divisor()
        } else {
            crate::semantic_model::ResultRecovery::whole(self.rejected_value)
        }
    }

    pub(super) fn types(&self) -> impl Iterator<Item = (&Type, &Type)> {
        self.comparisons
            .iter()
            .map(|(param, actual)| (*param, actual))
    }
}

// Monomorphic and row-bound calls both retain value rejection independently
// of whether argument types fully establish admission. Keep the original
// parameter for comparison after any call-bound row has been substituted.
pub(super) fn check_fixed_private_arguments<'a>(
    params: &'a [Type],
    variadic: Option<&'a Type>,
    row: Option<&str>,
    args: &[Expr],
    context: &mut PrivateSignatureInferContext<'_, '_>,
    mut first: Option<PrivateExprInference>,
) -> FixedPrivateArguments<'a> {
    let mut checked = FixedPrivateArguments {
        comparisons: Vec::with_capacity(args.len()),
        complete: true,
        rejected_value: false,
        divisor_refused: false,
    };
    for (index, arg) in args.iter().enumerate() {
        let Some(param) = params.get(index).or(variadic) else {
            checked.note_refusal(&context.infer_outcome(arg, None));
            continue;
        };
        let outcome = if let Some(outcome) = first.take() {
            context.check_expected_outcome(outcome, param)
        } else if let Some(row) = row {
            let masked = crate::effect_rows::mask_call_bound_effect_row(param, row);
            context.infer_expected_outcome(arg, &masked)
        } else {
            context.infer_expected_outcome(arg, param)
        };
        checked.note_refusal(&outcome);
        checked.complete &= outcome.is_complete_argument();
        checked.comparisons.push((param, outcome.ty));
    }
    checked
}
