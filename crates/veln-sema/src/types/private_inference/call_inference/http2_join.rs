use super::fixed_arguments::{check_fixed_private_arguments, finish_private_monomorphic_arguments};
use super::*;
use crate::effects::{HTTP2_JOIN_ARITY, concurrency_signature, http2_join_signature};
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
    let failures = *context.failures;
    context.bindings.begin_inference_transaction();
    let first = args.first().map(|arg| infer_worker(arg.borrow(), context));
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
    if let Some(incomplete) = &mut bindings.incomplete_http2_workers
        && outcome.is_some_and(|outcome| {
            matches!(&outcome.ty, Type::Unknown)
                || matches!(&outcome.ty, Type::Named { name, args, .. }
                    if name == "Task" && args.len() == 1 && args[0].contains_unknown())
        })
    {
        incomplete.insert(worker.borrow().node_id);
    }
}

fn infer_worker(
    expr: &Expr,
    context: &mut PrivateSignatureInferContext<'_, '_>,
) -> PrivateExprInference {
    let previous = std::mem::replace(&mut context.infer_http2_worker, true);
    // The ordinary shape cache has no worker mode in its key. Do not consume
    // or retain those entries when deriving an adapter-specific operand type.
    let ordinary_shapes = context.independent_shapes.take();
    let outcome = context.infer_outcome(expr, None);
    context.independent_shapes = ordinary_shapes;
    context.infer_http2_worker = previous;
    outcome
}

// Called after declaration lookup, only for implicit builtin spawn calls
// encountered while computing the adapter's worker argument.
pub(super) fn infer_worker_spawn(
    segments: &[String],
    args: &[Expr],
    context: &mut PrivateSignatureInferContext<'_, '_>,
) -> PrivateExprInference {
    let failures = *context.failures;
    context.bindings.begin_inference_transaction();
    let job = args.first().map(|arg| context.infer_outcome(arg, None));
    let (params, result) = concurrency_signature(
        segments,
        None,
        job.as_ref().map(|outcome| &outcome.ty),
        None,
        None,
    )
    .expect("builtin task::spawn has a signature");
    let recovery =
        finish_private_monomorphic_arguments(&params, None, args, context, failures, job);
    PrivateExprInference::successful(result).with_required_input_refusal(recovery)
}
