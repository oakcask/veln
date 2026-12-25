use super::fixed_arguments::{check_fixed_private_arguments, finish_private_monomorphic_arguments};
use super::*;
use crate::call_resolution::type_effect_call_signature;
use crate::effects::{
    HTTP2_JOIN_ARITY, concurrency_effects, http2_join_signature, is_binary_select,
    receive_evidence, task_creation_call,
};
use std::borrow::Borrow;

// Infer the worker without a result-derived expectation. Publish neither
// scratch binding completions nor invocation evidence on a rejected call.
pub(in crate::types::private_inference) fn infer_private_http2_join_call(
    args: &[impl Borrow<Expr>],
    context: &mut PrivateSignatureInferContext<'_, '_>,
) -> (
    PrivateExprInference,
    Option<(Vec<Type>, crate::types::admission::Admission)>,
) {
    let outer = std::mem::replace(&mut context.in_http2_join_arguments, true);
    // Shape caches have no adapter scope in their keys. Do not read or retain
    // entries across the boundary, including for rejected invocations.
    let ordinary_shapes = context.independent_shapes.take();
    let numeric_shapes = std::mem::take(&mut context.numeric_shapes);
    let (outcome, admission) = check_arguments(args, context);
    context.independent_shapes = ordinary_shapes;
    context.numeric_shapes = numeric_shapes;
    context.in_http2_join_arguments = outer;
    (outcome, admission)
}

fn check_arguments(
    args: &[impl Borrow<Expr>],
    context: &mut PrivateSignatureInferContext<'_, '_>,
) -> (
    PrivateExprInference,
    Option<(Vec<Type>, crate::types::admission::Admission)>,
) {
    let failures = *context.failures;
    context.bindings.begin_inference_transaction();
    let first = args
        .first()
        .map(|arg| context.infer_outcome(arg.borrow(), None));
    let (params, result) = http2_join_signature(first.as_ref().map(|outcome| &outcome.ty));
    let arity_matches = args.len() == HTTP2_JOIN_ARITY;
    if arity_matches {
        record_incomplete_worker(&args[0], first.as_ref(), context.bindings);
    } else {
        *context.failures += 1;
    }
    let arguments = check_fixed_private_arguments(&params, None, None, args, context, first);
    let admission = crate::types::admission::admit(
        arity_matches,
        arguments.complete
            && *context.failures == failures
            && arguments
                .types()
                .all(|(_, actual)| !actual.contains_unknown()),
        arguments.types(),
        &Default::default(),
        context.adts,
    );
    let recovery_only = arguments.result_refusal();
    if admission.is_some() {
        context.bindings.commit_inference_transaction();
    } else {
        context.bindings.rollback_inference_transaction();
        context.accepted = false;
    }
    let outcome = PrivateExprInference {
        recovery_only,
        ..PrivateExprInference::successful(result)
    };
    (outcome, admission.map(|admission| (params, admission)))
}

fn record_incomplete_worker(
    worker: &impl Borrow<Expr>,
    outcome: Option<&PrivateExprInference>,
    bindings: &mut PrivateBindings,
) {
    // Only a known Task shape proves an independently incomplete item. A
    // missing result shape in the replay cannot override the checked type.
    if let Some(incomplete) = &mut bindings.incomplete_http2_workers
        && outcome.is_some_and(|outcome| {
            matches!(&outcome.ty, Type::Named { name, args, .. }
                if name == "Task" && args.len() == 1 && args[0].contains_unknown())
        })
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
            segments, callee, args, expected, context,
        ));
    }

    // Endpoints give the shared signature a shape, not admission. Check
    // operands with the resolved parameters, even when the shape is known.
    // Detached shape queries must not recursively probe other endpoints.
    let (first, second) = if !context.numeric_shape_only && concurrency_effects(segments).is_some()
    {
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
    let evidence = receive_evidence(segments, first.as_ref(), second.as_ref());
    let signature = type_effect_call_signature(callee, segments, expected, evidence)?;
    Some(infer_private_fixed_call(
        &signature.params,
        signature.variadic.as_ref(),
        signature.return_type,
        args,
        context,
    ))
}

fn infer_spawn_argument_call(
    segments: &[String],
    callee: &Expr,
    args: &[Expr],
    expected: Option<&Type>,
    context: &mut PrivateSignatureInferContext<'_, '_>,
) -> PrivateExprInference {
    // A job determines both the callable's types and its effect row. Use
    // the checked operand, not a pure function-shaped default, and retain
    // its admission and refusal facts when checking the whole spawn.
    let failures = *context.failures;
    context.bindings.begin_inference_transaction();
    let job = args.first().map(|arg| context.infer_outcome(arg, None));
    let signature = type_effect_call_signature(
        callee,
        segments,
        expected,
        job.as_ref().map(|outcome| &outcome.ty),
    )
    .expect("builtin task creation has a signature");
    let recovery = finish_private_monomorphic_arguments(
        &signature.params,
        signature.variadic.as_ref(),
        args,
        context,
        failures,
        job,
    );
    PrivateExprInference::successful(signature.return_type).with_required_input_refusal(recovery)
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
