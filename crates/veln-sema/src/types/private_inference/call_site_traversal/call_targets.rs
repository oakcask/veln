use super::argument_admission::{
    CallSiteTarget, call_site_arguments_refused, caller_can_refuse_divisor,
    collect_private_omitted_call_constraints,
};
use super::*;

pub(super) fn collect_private_call_site_call_constraints(
    callee: &Expr,
    piped: Option<&Expr>,
    args: &[Expr],
    expected: CallSiteExpected<'_>,
    context: &mut PrivateCallSiteExprContext<'_, '_>,
) {
    if let Some([name]) = callee.callee_name_path()
        && let Some(index) = context.bindings.visible_index(name)
    {
        collect_lexical_call_argument_constraints(index, callee, piped, args, expected, context);
        return;
    }
    let Some(target_key) = private_same_module_call_target(
        callee,
        context.current_module,
        context.current_package,
        context.constraints.function_by_path,
    ) else {
        collect_private_call_site_non_target_call_args(callee, piped, args, expected, context);
        return;
    };

    if let Some((omitted_params, omitted_return)) =
        context.constraints.omitted_private_slots.get(&target_key)
    {
        if context.caller_key != Some(&target_key) {
            collect_private_omitted_call_constraints(
                &target_key,
                piped.into_iter().chain(args),
                expected.map(|(ty, _)| ty),
                omitted_params,
                *omitted_return,
                context,
            );
        } else if let Some(piped) = piped {
            collect_private_call_site_expr_constraints(piped, expected, context);
        }
        return;
    }
    collect_declared_fixed_call_constraints(&target_key, piped, args, expected, context);
}

// A shadowing binding, even a non-callable one, excludes the declaration.
// Only a selected monomorphic callable supplies fixed parameter context.
fn collect_lexical_call_argument_constraints(
    index: usize,
    callee: &Expr,
    piped: Option<&Expr>,
    args: &[Expr],
    expected: CallSiteExpected<'_>,
    context: &mut PrivateCallSiteExprContext<'_, '_>,
) {
    let binding = &context.bindings[index];
    let callee_refused = binding.private_recovery_only.has_recovery()
        || binding
            .private_selected_constraints
            .as_ref()
            .is_some_and(|fact| fact.has_recovery());
    let arity = args.len() + usize::from(piped.is_some());
    let (params, variadic) = lexical_call_parameter_context(index, callee, arity, context);
    let parameters = |index| params.get(index).or(variadic.as_ref());
    let pipe_fallback = piped.and(expected);
    let has_context = parameters(0).is_some() || pipe_fallback.is_some();
    let arguments = piped.into_iter().chain(args);
    let refused = callee_refused
        || (has_context
            && call_site_arguments_refused(
                arguments.clone(),
                parameters,
                CallSiteTarget::Fixed,
                context,
            ));
    // Use the same argument order and parameter lookup for the probe and
    // publication. The implicit pipe input occupies slot zero.
    for (index, arg) in arguments.enumerate() {
        let arg_expected = if refused {
            None
        } else {
            let fallback = if index == 0 { pipe_fallback } else { None };
            parameters(index)
                .map(|ty| (ty, ParameterBoundOrigin::LexicalFallback))
                .or(fallback)
                .filter(|(ty, _)| private_expected_can_constrain(ty))
        };
        collect_private_call_site_expr_constraints(arg, arg_expected, context);
    }
}

fn lexical_call_parameter_context(
    index: usize,
    callee: &Expr,
    arity: usize,
    context: &PrivateCallSiteExprContext<'_, '_>,
) -> (Vec<Type>, Option<Type>) {
    let binding = &context.bindings[index];
    match &binding.ty {
        Type::Function {
            params, variadic, ..
        } if binding.generic_scheme.is_none()
            && matches!(callee.kind, ExprKind::NamePath { .. })
            && (arity == params.len() || (variadic.is_some() && arity >= params.len())) =>
        {
            (params.to_vec(), variadic.as_deref().cloned())
        }
        _ => (Vec::new(), None),
    }
}

fn collect_declared_fixed_call_constraints(
    target_key: &FunctionKey,
    piped: Option<&Expr>,
    args: &[Expr],
    expected: CallSiteExpected<'_>,
    context: &mut PrivateCallSiteExprContext<'_, '_>,
) {
    let Some(signature) = context.constraints.signatures_by_path.get(target_key) else {
        if let Some(piped) = piped {
            collect_private_call_site_expr_constraints(piped, expected, context);
        }
        return;
    };
    let params = signature.params.to_vec();
    let variadic = signature.variadic.clone();
    let refused = call_site_arguments_refused(
        piped.into_iter().chain(args),
        |index| params.get(index).or(variadic.as_ref()),
        CallSiteTarget::Fixed,
        context,
    );
    collect_fixed_call_argument_constraints(piped, args, expected, &params, refused, context);
}

fn collect_private_call_site_non_target_call_args(
    callee: &Expr,
    piped: Option<&Expr>,
    args: &[Expr],
    expected: CallSiteExpected<'_>,
    context: &mut PrivateCallSiteExprContext<'_, '_>,
) {
    let ExprKind::NamePath { segments, .. } = &callee.kind else {
        // This traversal has no declared parameter context to publish.
        collect_fixed_call_argument_constraints(piped, args, expected, &[], false, context);
        return;
    };

    // This pass historically visits the piped value before resolving the
    // non-target call's explicit argument context. Probe a possible refusal
    // without changing that order on the admitted path.
    let refused = if piped.is_some() && caller_can_refuse_divisor(context) {
        let signature = private_call_site_declared_signature(
            segments,
            context.current_module,
            context.current_package,
            context.constraints.uses,
            context.constraints.signatures_by_path,
        );
        call_site_arguments_refused(
            piped.into_iter().chain(args),
            |index| {
                signature.and_then(|signature| {
                    signature.params.get(index).or(signature.variadic.as_ref())
                })
            },
            CallSiteTarget::Fixed,
            context,
        )
    } else {
        false
    };
    if let Some(piped) = piped {
        collect_private_call_site_expr_constraints(
            piped,
            (!refused).then_some(expected).flatten(),
            context,
        );
    }
    let params = if refused {
        Vec::new()
    } else {
        private_call_site_non_target_params(segments, args, expected.map(|(ty, _)| ty), context)
    };
    let refused = refused
        || (piped.is_none()
            && !params.is_empty()
            && call_site_arguments_refused(
                args.iter(),
                |index| params.get(index),
                CallSiteTarget::Fixed,
                context,
            ));
    collect_fixed_call_argument_constraints(None, args, None, &params, refused, context);
}

fn collect_fixed_call_argument_constraints(
    piped: Option<&Expr>,
    args: &[Expr],
    expected: CallSiteExpected<'_>,
    params: &[Type],
    refused: bool,
    context: &mut PrivateCallSiteExprContext<'_, '_>,
) {
    if let Some(piped) = piped {
        collect_private_call_site_expr_constraints(
            piped,
            if refused { None } else { expected },
            context,
        );
    }
    for (index, arg) in args.iter().enumerate() {
        let arg_expected = if refused {
            None
        } else {
            params
                .get(index)
                .filter(|ty| private_expected_can_constrain(ty))
                .map(|ty| (ty, ParameterBoundOrigin::Ordinary))
        };
        collect_private_call_site_expr_constraints(arg, arg_expected, context);
    }
}
