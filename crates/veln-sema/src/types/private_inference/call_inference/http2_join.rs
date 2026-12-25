use super::fixed_arguments::{check_fixed_private_arguments, finish_private_monomorphic_arguments};
use super::*;
use crate::call_resolution::{TypeCallSignature, type_effect_call_signature};
use crate::effects::{
    HTTP2_JOIN_ARITY, concurrency_effects, http2_join_signature, is_binary_select,
    receive_evidence, runtime_task_item, task_creation_call,
};
use std::borrow::Borrow;

// Infer the worker without a result-derived expectation. Publish neither
// scratch binding completions nor invocation evidence on a rejected call.
pub(in crate::types::private_inference) fn infer_private_http2_join_call(
    args: &[impl Borrow<Expr>],
    has_type_arguments: bool,
    context: &mut PrivateSignatureInferContext<'_, '_>,
) -> (
    PrivateExprInference,
    Option<(Vec<Type>, crate::types::admission::Admission)>,
) {
    let outer = std::mem::replace(&mut context.in_http2_join_arguments, true);
    let outer_calls = isolate_argument_call_evidence(context);
    // Shape caches have no adapter scope in their keys. Do not read or retain
    // entries across the boundary, including for rejected invocations.
    let ordinary_shapes = context.independent_shapes.take();
    let numeric_shapes = std::mem::take(&mut context.numeric_shapes);
    let (outcome, admission) = check_arguments(args, has_type_arguments, context);
    context.independent_shapes = ordinary_shapes;
    context.numeric_shapes = numeric_shapes;
    context.in_http2_join_arguments = outer;
    restore_argument_call_evidence(context, outer_calls);
    (outcome, admission)
}

fn check_arguments(
    args: &[impl Borrow<Expr>],
    has_type_arguments: bool,
    context: &mut PrivateSignatureInferContext<'_, '_>,
) -> (
    PrivateExprInference,
    Option<(Vec<Type>, crate::types::admission::Admission)>,
) {
    if has_type_arguments || args.len() != HTTP2_JOIN_ARITY {
        // Invalid call syntax supplies no parameter context, but the value
        // operands still carry their own evaluation effects.
        collect_independent_argument_calls(args, &[], context);
        context.accepted = false;
        return (PrivateExprInference::rejected(Type::Unknown), None);
    }
    let failures = *context.failures;
    context.bindings.begin_inference_transaction();
    let first = args
        .first()
        .map(|arg| context.infer_outcome(arg.borrow(), None));
    let worker_type = first.as_ref().map(|outcome| &outcome.ty);
    let (params, result) = http2_join_signature(worker_type);
    record_incomplete_worker(&args[0], first.as_ref(), context.bindings);
    let runtime_worker = worker_type.and_then(runtime_task_item).is_some();
    let arguments = check_fixed_private_arguments(&params, None, None, args, context, first);
    let admission = crate::types::admission::admit(
        true,
        runtime_worker
            && arguments.complete
            && *context.failures == failures
            && arguments
                .types()
                .all(|(_, actual)| !actual.contains_unknown()),
        arguments.types(),
        &Default::default(),
        context.adts,
    );
    let recovery_only = arguments.result_refusal();
    finish_argument_transaction(args, &params, admission.is_some(), context);
    let outcome = PrivateExprInference {
        recovery_only,
        ..PrivateExprInference::successful(result)
    };
    (outcome, admission.map(|admission| (params, admission)))
}

fn finish_argument_transaction(
    args: &[impl Borrow<Expr>],
    params: &[Type],
    admitted: bool,
    context: &mut PrivateSignatureInferContext<'_, '_>,
) {
    if admitted {
        context.bindings.commit_inference_transaction();
        return;
    }
    let changed = context.bindings.inference_transaction_has_changes();
    context.bindings.rollback_inference_transaction();
    if changed
        && context
            .checked_http2_argument_calls
            .as_ref()
            .is_some_and(|calls| !calls.is_empty())
    {
        collect_independent_argument_calls(args, params, context);
    }
    context.accepted = false;
}

// After rollback, effects of a valid sibling still count, but not evidence
// that required a different argument's uncommitted binding completion.
fn collect_independent_argument_calls(
    args: &[impl Borrow<Expr>],
    params: &[Type],
    context: &mut PrivateSignatureInferContext<'_, '_>,
) {
    if let Some(calls) = &mut context.checked_http2_argument_calls {
        calls.clear();
    }
    let failures = *context.failures;
    let divisor_refusals = context.divisor_refusals;
    for (index, arg) in args.iter().enumerate() {
        let expected = if index == 0 { None } else { params.get(index) };
        infer_independent_argument(arg.borrow(), expected, context);
    }
    *context.failures = failures;
    context.divisor_refusals = divisor_refusals;
}

// The effect query needs admission facts for evaluations beneath a missing
// callee. It must not let any of them complete bindings in the caller.
pub(super) fn record_independent_operand_effects(
    args: &[impl Borrow<Expr>],
    context: &mut PrivateSignatureInferContext<'_, '_>,
) {
    if context.checked_http2_argument_calls.is_some() {
        for arg in args {
            infer_independent_argument(arg.borrow(), None, context);
        }
    }
}

// Forget evidence that may depend on a sibling's rolled-back completion.
// Only operands of this invocation are replayed; earlier statements keep
// their facts. This runs only if the rejected call changed a binding.
pub(super) fn recheck_rolled_back_operand_calls(
    args: &[impl Borrow<Expr>],
    params: &[Type],
    variadic: Option<&Type>,
    context: &mut PrivateSignatureInferContext<'_, '_>,
) {
    let Some(calls) = &mut context.checked_http2_argument_calls else {
        return;
    };
    fn forget(expr: &Expr, calls: &mut CheckedHttp2ArgumentCalls) {
        calls.remove(&expr.node_id);
        expr.for_each_child(&mut |child| forget(child, calls));
    }
    for arg in args {
        forget(arg.borrow(), calls);
    }
    let failures = *context.failures;
    let divisor_refusals = context.divisor_refusals;
    for (index, arg) in args.iter().enumerate() {
        infer_independent_argument(arg.borrow(), params.get(index).or(variadic), context);
    }
    *context.failures = failures;
    context.divisor_refusals = divisor_refusals;
}

fn infer_independent_argument(
    arg: &Expr,
    expected: Option<&Type>,
    context: &mut PrivateSignatureInferContext<'_, '_>,
) {
    context.bindings.begin_inference_transaction();
    context.infer_outcome(arg, expected);
    context.bindings.rollback_inference_transaction();
}

fn isolate_argument_call_evidence(
    context: &mut PrivateSignatureInferContext<'_, '_>,
) -> Option<CheckedHttp2ArgumentCalls> {
    let parent = context.checked_http2_argument_calls.take();
    context.checked_http2_argument_calls = parent.as_ref().map(|_| Default::default());
    parent
}

fn restore_argument_call_evidence(
    context: &mut PrivateSignatureInferContext<'_, '_>,
    parent: Option<CheckedHttp2ArgumentCalls>,
) {
    if let Some(mut parent) = parent {
        parent.append(
            context
                .checked_http2_argument_calls
                .as_mut()
                .expect("adapter argument call evidence scope"),
        );
        context.checked_http2_argument_calls = Some(parent);
    }
}

fn record_incomplete_worker(
    worker: &impl Borrow<Expr>,
    outcome: Option<&PrivateExprInference>,
    bindings: &mut PrivateBindings,
) {
    // Only a known Task shape proves an independently incomplete item. A
    // missing result shape in the replay cannot override the checked type.
    if let Some(incomplete) = &mut bindings.incomplete_http2_workers
        && outcome
            .and_then(|outcome| runtime_task_item(&outcome.ty))
            .is_some_and(Type::contains_unknown)
    {
        incomplete.insert(worker.borrow().node_id);
    }
}

pub(super) fn infer_argument_builtin(
    segments: &[String],
    callee: &Expr,
    args: &[Expr],
    expected: Option<&Type>,
    context: &mut PrivateSignatureInferContext<'_, '_>,
) -> Option<PrivateExprInference> {
    if task_creation_call(segments) {
        return Some(infer_spawn_argument_call(
            callee,
            args,
            context,
            |job, _| {
                type_effect_call_signature(callee, segments, expected, job)
                    .expect("builtin task creation has a signature")
            },
        ));
    }

    // Endpoints give the shared signature a shape, not admission. Check
    // operands with the resolved parameters, even when the shape is known.
    // Detached shape queries must not recursively probe other endpoints.
    let evidence = if concurrency_effects(segments).is_some() {
        concurrency_argument_evidence(segments, args, context)
    } else {
        None
    };
    let signature = type_effect_call_signature(callee, segments, expected, evidence.as_ref())?;
    Some(infer_fixed_argument_builtin(
        callee, args, signature, context,
    ))
}

fn concurrency_argument_evidence(
    segments: &[String],
    args: &[Expr],
    context: &PrivateSignatureInferContext<'_, '_>,
) -> Option<Type> {
    let (first, second) = if !context.numeric_shape_only {
        let probe = |arg| context.probe_operand_shape(arg, true);
        (
            args.first().map(probe),
            args.get(1)
                .filter(|_| is_binary_select(segments))
                .map(probe),
        )
    } else {
        (None, None)
    };
    receive_evidence(segments, first.as_ref(), second.as_ref()).cloned()
}

// Share the fixed-call check with private inference, retaining the selected
// signature only when this invocation, not just its result shape, is admitted.
pub(super) fn infer_fixed_argument_builtin(
    callee: &Expr,
    args: &[Expr],
    signature: TypeCallSignature,
    context: &mut PrivateSignatureInferContext<'_, '_>,
) -> PrivateExprInference {
    let failures = *context.failures;
    context.bindings.begin_inference_transaction();
    let (recovery_only, admitted) = finish_private_monomorphic_arguments(
        &signature.params,
        signature.variadic.as_ref(),
        args,
        context,
        failures,
        None,
    );
    let outcome = PrivateExprInference {
        recovery_only,
        ..PrivateExprInference::successful(signature.return_type.clone())
    };
    record_argument_call(callee, signature, admitted, context);
    outcome
}

pub(super) fn infer_applied_argument_builtin(
    segments: &[String],
    callee: &Expr,
    args: &[Expr],
    expected: Option<&Type>,
    context: &mut PrivateSignatureInferContext<'_, '_>,
) -> Option<Type> {
    let signature = |job: Option<&Type>, context: &PrivateSignatureInferContext<'_, '_>| {
        crate::call_resolution::type_applied_concurrency_signature(callee, expected, job, |ty| {
            context.canonicalize_annotation_type(ty)
        })
    };
    let outcome = if task_creation_call(segments) {
        // The annotation index validates each written type; the call shape
        // also needs a supported number of type arguments.
        signature(None, context)?;
        infer_spawn_argument_call(callee, args, context, |job, context| {
            signature(job, context).expect("validated task type application has a signature")
        })
    } else {
        let evidence = concurrency_argument_evidence(segments, args, context);
        let signature = signature(evidence.as_ref(), context)?;
        infer_fixed_argument_builtin(callee, args, signature, context)
    };
    Some(outcome.ty)
}

fn infer_spawn_argument_call(
    callee: &Expr,
    args: &[Expr],
    context: &mut PrivateSignatureInferContext<'_, '_>,
    signature_for_job: impl Fn(
        Option<&Type>,
        &PrivateSignatureInferContext<'_, '_>,
    ) -> TypeCallSignature,
) -> PrivateExprInference {
    let failures = *context.failures;
    context.bindings.begin_inference_transaction();
    let (job, signature) = select_spawn_job(args.first(), context, signature_for_job);
    let (recovery, admitted) = finish_private_monomorphic_arguments(
        &signature.params,
        signature.variadic.as_ref(),
        args,
        context,
        failures,
        job,
    );
    let outcome = PrivateExprInference::successful(signature.return_type.clone())
        .with_required_input_refusal(recovery);
    record_argument_call(callee, signature, admitted, context);
    outcome
}

fn record_argument_call(
    callee: &Expr,
    signature: TypeCallSignature,
    admitted: bool,
    context: &mut PrivateSignatureInferContext<'_, '_>,
) {
    if let Some(calls) = &mut context.checked_http2_argument_calls {
        if admitted {
            calls.insert(callee.node_id, signature);
        } else {
            calls.remove(&callee.node_id);
        }
    }
}

fn select_spawn_job(
    job: Option<&Expr>,
    context: &mut PrivateSignatureInferContext<'_, '_>,
    signature_for_job: impl Fn(
        Option<&Type>,
        &PrivateSignatureInferContext<'_, '_>,
    ) -> TypeCallSignature,
) -> (Option<PrivateExprInference>, TypeCallSignature) {
    let Some(job) = job else {
        return (None, signature_for_job(None, context));
    };
    let failures = *context.failures;
    let accepted = context.accepted;
    let divisor_refusals = context.divisor_refusals;
    context.bindings.begin_inference_transaction();
    let parent_calls = isolate_argument_call_evidence(context);
    let mut selected = context.infer_outcome(job, None);
    let provisional = signature_for_job(Some(&selected.ty), context);
    let retry = (!selected.is_complete_argument() || selected.ty.contains_unknown())
        .then(|| &provisional.params[0])
        .filter(|param| crate::call_resolution::generic::complete_function_context(param));
    let signature = if let Some(param) = retry {
        // A local Task annotation or explicit type application can select a
        // generic job. The unselected probe is not argument evidence; check
        // again with the complete parameter, keeping the job's own effect row.
        context.bindings.rollback_inference_transaction();
        *context.failures = failures;
        context.accepted = accepted;
        context.divisor_refusals = divisor_refusals;
        if let Some(calls) = &mut context.checked_http2_argument_calls {
            calls.clear();
        }
        selected = context.infer_outcome(job, Some(param));
        signature_for_job(Some(&selected.ty), context)
    } else {
        context.bindings.commit_inference_transaction();
        provisional
    };
    restore_argument_call_evidence(context, parent_calls);
    (Some(selected), signature)
}

// The diagnostic replay recognizes the Task carrier from an earlier implicit
// spawn, but must not use its job to complete the item. This fallback changes
// neither ordinary private inference nor the checked local in the caller.
pub(super) fn replay_unresolved_spawn(
    segments: &[String],
    callee: &Expr,
    args: &[Expr],
    expected: Option<&Type>,
    context: &mut PrivateSignatureInferContext<'_, '_>,
) -> PrivateExprInference {
    let signature = type_effect_call_signature(callee, segments, expected, None)
        .expect("builtin task creation has a signature");
    infer_private_fixed_call(
        &signature.params,
        signature.variadic.as_ref(),
        signature.return_type,
        args,
        context,
    )
}
