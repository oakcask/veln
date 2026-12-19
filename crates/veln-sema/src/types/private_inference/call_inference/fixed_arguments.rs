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
    let admission = infer_private_monomorphic_arguments(params, variadic, args, context);
    if admission.awaiting_private_return {
        return PrivateExprInference {
            ty: return_type,
            may_contribute: true,
            pending_types_checked: admission.parameter_checks_passed,
            ..PrivateExprInference::awaiting_private_return()
        };
    }
    PrivateExprInference::successful(return_type).with_rejected_result(admission.refusal)
}

pub(super) struct MonomorphicArgumentAdmission {
    pub(super) admitted: bool,
    pub(super) awaiting_private_return: bool,
    pub(super) parameter_checks_passed: bool,
    pub(super) refusal: ValueRefusal,
}

// A pending or refused signature still checks its inputs, but even a
// compatible argument cannot publish the local type completions it inferred.
pub(super) fn check_private_unadmitted_arguments(
    signature: &FunctionSignature,
    args: &[Expr],
    context: &mut PrivateSignatureInferContext<'_, '_>,
) -> MonomorphicArgumentAdmission {
    context.bindings.begin_inference_transaction();
    let admission = infer_private_monomorphic_arguments(
        &signature.params,
        signature.variadic.as_ref(),
        args,
        context,
    );
    context.bindings.rollback_inference_transaction();
    context.accepted = false;
    admission
}

// Argument admission owns the transaction independently of fixed-result shape
// discovery. A rejected argument must not complete a preceding scratch local.
pub(super) fn infer_private_monomorphic_arguments(
    params: &[Type],
    variadic: Option<&Type>,
    args: &[Expr],
    context: &mut PrivateSignatureInferContext<'_, '_>,
) -> MonomorphicArgumentAdmission {
    let failures = *context.failures;
    context.bindings.begin_inference_transaction();
    let arity_matches = private_arity_matches(params, variadic, args);
    if !arity_matches {
        *context.failures += 1;
    }
    let arguments = check_fixed_private_arguments(params, variadic, None, args, context);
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
    let admitted = admission.is_some();
    if admitted {
        context.bindings.commit_inference_transaction();
    } else {
        context.bindings.rollback_inference_transaction();
        context.accepted = false;
    }
    MonomorphicArgumentAdmission {
        admitted,
        awaiting_private_return: arity_matches
            && *context.failures == failures
            && arguments.awaiting_private_return(),
        parameter_checks_passed: arguments.parameter_checks_passed,
        refusal: arguments.rejected_value,
    }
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
    complete_or_awaiting_return: bool,
    parameter_checks_passed: bool,
    pub(super) rejected_value: ValueRefusal,
}

impl FixedPrivateArguments<'_> {
    pub(super) fn awaiting_private_return(&self) -> bool {
        !self.complete
            && self.complete_or_awaiting_return
            && self.rejected_value == ValueRefusal::None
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
) -> FixedPrivateArguments<'a> {
    let mut checked = FixedPrivateArguments {
        comparisons: Vec::with_capacity(args.len()),
        complete: true,
        complete_or_awaiting_return: true,
        parameter_checks_passed: true,
        rejected_value: ValueRefusal::None,
    };
    for (index, arg) in args.iter().enumerate() {
        let Some(param) = params.get(index).or(variadic) else {
            checked.rejected_value |= context.infer_outcome(arg, None).argument_refusal();
            continue;
        };
        let expected = if let Some(row) = row {
            std::borrow::Cow::Owned(crate::effect_rows::mask_call_bound_effect_row(param, row))
        } else {
            std::borrow::Cow::Borrowed(param)
        };
        let outcome = context.infer_expected_outcome(arg, &expected);
        checked.rejected_value |= outcome.argument_refusal();
        let complete = outcome.is_complete_argument();
        checked.complete &= complete;
        // The expected query clears the wait if its known shape is incompatible.
        let can_wait = outcome.awaiting_private_return;
        checked.complete_or_awaiting_return &= complete || can_wait;
        checked.parameter_checks_passed &= complete || (can_wait && outcome.has_argument_type());
        checked.comparisons.push((param, outcome.ty));
    }
    checked
}
