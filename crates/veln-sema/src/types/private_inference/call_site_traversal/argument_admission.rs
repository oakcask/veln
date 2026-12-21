use super::*;

pub(super) fn collect_private_omitted_call_constraints<'a>(
    target_key: &FunctionKey,
    args: impl Iterator<Item = &'a Expr> + Clone,
    expected: Option<&Type>,
    omitted_params: &[bool],
    omitted_return: bool,
    context: &mut PrivateCallSiteExprContext<'_, '_>,
) {
    let Some(signature) = context.constraints.signatures_by_path.get(target_key) else {
        return;
    };
    let target_params = signature.params.to_vec();
    let variadic = signature.variadic.clone();
    let return_bound = expected.filter(|ty| omitted_return && !ty.contains_unknown());
    let arg_expected = |index| {
        target_params
            .get(index)
            .or(variadic.as_ref())
            .filter(|ty| private_expected_can_constrain(ty))
    };
    // Decide whether this *application* can publish anything before walking
    // its arguments. On success, keep the original interleaving of parameter
    // contributions and child calls; deferring writes until after the walk
    // would let a nested call take priority over an earlier argument.
    let refused = omitted_call_arguments_can_refuse(omitted_params, return_bound, context)
        && args.clone().enumerate().any(|(index, arg)| {
            context
                .constraints
                .divisor_candidates
                .may_carry_recovery(arg, context.bindings)
                && private_argument_refuses_call_constraints(
                    arg,
                    arg_expected(index),
                    return_bound.is_some(),
                    context,
                )
        });
    for (index, arg) in args.enumerate() {
        if !refused && omitted_params.get(index) == Some(&true) {
            constrain_omitted_call_parameter(target_key, index, arg, context);
        }
        // Child calls do not inherit refusal or an expected type from the
        // outer application. They can still contribute independently.
        collect_private_call_site_expr_constraints(
            arg,
            if refused { None } else { arg_expected(index) },
            context,
        );
    }
    if !refused && let Some(expected) = return_bound {
        update_private_signature_return(
            context.constraints.functions,
            target_key,
            expected.clone(),
            context.constraints.changed,
        );
    }
}

fn omitted_call_arguments_can_refuse(
    omitted_params: &[bool],
    return_bound: Option<&Type>,
    context: &mut PrivateCallSiteExprContext<'_, '_>,
) -> bool {
    let function_can_refuse = context
        .caller_key
        .and_then(|key| context.constraints.function_by_path.get(key))
        .is_some_and(|function| {
            context
                .constraints
                .divisor_candidates
                .in_body(&function.body)
        });
    return_bound.is_some() || (function_can_refuse && omitted_params.iter().any(|omitted| *omitted))
}

fn constrain_omitted_call_parameter(
    target_key: &FunctionKey,
    index: usize,
    arg: &Expr,
    context: &mut PrivateCallSiteExprContext<'_, '_>,
) {
    let actual = infer_private_call_site_argument(arg, None, context);
    if !actual.signature_constraint_recovery().has_recovery() && !actual.ty.contains_unknown() {
        update_private_signature_param(
            context.constraints.functions,
            target_key,
            index,
            actual.ty,
            context.constraints.changed,
        );
    }
}

fn private_argument_refuses_call_constraints(
    arg: &Expr,
    expected: Option<&Type>,
    has_return_bound: bool,
    context: &mut PrivateCallSiteExprContext<'_, '_>,
) -> bool {
    #[cfg(test)]
    private_inference_counters::record_call_argument_recheck();
    let actual = probe_private_call_site_expr(arg, expected, context);
    // A clean selected value can supply its own type despite an unrelated
    // error, but a contextual result bound needs an admitted application.
    // Do not treat ordinary type errors as confirmed divisor refusals just
    // because the argument passed the syntactic prefilter.
    actual.has_rejected_value()
        || (has_return_bound && actual.contains_divisor_refusal && !actual.accepted)
}

pub(super) fn probe_private_call_site_expr(
    expr: &Expr,
    expected: Option<&Type>,
    context: &mut PrivateCallSiteExprContext<'_, '_>,
) -> expression_outcome::PrivateExprInference {
    context.bindings.begin_inference_transaction();
    let outcome = infer_private_call_site_argument(expr, expected, context);
    context.bindings.rollback_inference_transaction();
    outcome
}

fn infer_private_call_site_argument(
    arg: &Expr,
    expected: Option<&Type>,
    context: &mut PrivateCallSiteExprContext<'_, '_>,
) -> expression_outcome::PrivateExprInference {
    infer_private_signature_expr_type_with_failures(
        arg,
        expected,
        context.current_module,
        context.current_package,
        context.constraints.uses,
        context.bindings,
        Some(context.constraints.signatures_by_path),
        context.constraints.returns_by_path,
        context.constraints.adts,
        &mut 0,
    )
}
