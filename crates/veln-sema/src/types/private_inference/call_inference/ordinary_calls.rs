use super::*;
use crate::semantic_model::ResultRecovery;

pub(super) fn infer_private_ordinary_call(
    signature: &FunctionSignature,
    args: &[Expr],
    expected: Option<&Type>,
    context: &mut PrivateSignatureInferContext<'_, '_>,
) -> PrivateExprInference {
    let arguments = args.iter().collect::<Vec<_>>();
    let (progress, recovery) =
        infer_private_ordinary_instance(signature, &arguments, expected, context);
    let ty = if let Some(progress) = progress {
        context.accepted &= progress.arguments_accepted();
        if context.retry_generic_arguments {
            progress.into_result_type()
        } else {
            progress.instance.result
        }
    } else {
        Type::Unknown
    };
    PrivateExprInference {
        recovery_only: recovery,
        ..PrivateExprInference::successful(ty)
    }
}

// One call owns one binding journal across argument queries and retries. Both
// private result inference and effect acceptance must see the same completed
// monotypes, including transparent alias groups.
pub(in super::super) fn infer_private_ordinary_instance(
    signature: &FunctionSignature,
    args: &[&Expr],
    expected: Option<&Type>,
    context: &mut PrivateSignatureInferContext<'_, '_>,
) -> (
    Option<crate::call_resolution::generic::InstanceProgress>,
    ResultRecovery,
) {
    // Even a shape query must be able to complete a referenced lexical
    // monotype from sibling bounds. This permission belongs to this call,
    // not to independent argument subtrees (which retain the no-retry budget).
    let retry = context.retry_generic_arguments;
    let local_completion = if retry {
        Vec::new()
    } else {
        args.iter()
            .map(|arg| effect_call_needs_local_completion(&[arg], context.bindings))
            .collect::<Vec<_>>()
    };
    // Retain no-retry evidence for this whole call, not just for one local-
    // completion probe. A later argument retry can reuse read-only descendants
    // under identical inputs without reopening them. This is not a retry budget:
    // contextual queries still run and completing queries still journal writes.
    let owns_shapes = context.independent_shapes.is_none();
    if owns_shapes {
        context.independent_shapes = Some(Default::default());
    }
    let before = *context.failures;
    context.bindings.begin_inference_transaction();
    let adts = context.adts;
    let mut rejected_arguments = vec![ResultRecovery::default(); args.len()];
    let instance = (args.len() == signature.params.len())
        .then(|| {
            crate::call_resolution::generic::infer_instance_with_local_completion(
                signature,
                expected,
                adts,
                retry,
                &local_completion,
                |index, param, retry| {
                    let (argument, recovery) =
                        infer_private_instance_argument(args[index], param, retry, context);
                    rejected_arguments[index] = recovery;
                    argument
                },
            )
        })
        .flatten();
    if owns_shapes {
        context.independent_shapes = None;
    }
    let progress = finish_private_ordinary_instance(
        instance.filter(|_| *context.failures == before),
        signature,
        retry,
        &local_completion,
        context,
    );
    (
        progress,
        rejected_arguments
            .into_iter()
            .fold(ResultRecovery::default(), |result, arg| result.union(&arg)),
    )
}

// Only the completed instance may publish local binding completions.
fn finish_private_ordinary_instance(
    instance: Option<crate::call_resolution::generic::InstanceProgress>,
    signature: &FunctionSignature,
    retry: bool,
    local_completion: &[bool],
    context: &mut PrivateSignatureInferContext<'_, '_>,
) -> Option<crate::call_resolution::generic::InstanceProgress> {
    let Some(mut progress) = instance else {
        context.bindings.rollback_inference_transaction();
        *context.failures += 1;
        return None;
    };
    if let Some(signatures) = context.signatures_by_path {
        signatures.explicit_calls.restrict_recursive_progress(
            context.bindings.caller(),
            signature,
            &mut progress,
        );
    }
    if progress.is_complete() && (retry || local_completion.iter().any(|needed| *needed)) {
        context.bindings.commit_inference_transaction();
    } else {
        context.bindings.rollback_inference_transaction();
    }
    Some(progress)
}

// A probe owns its tentative binding completion and failure state. Keep this
// argument-level rollback separate from the enclosing call's acceptance journal.
fn infer_private_instance_argument(
    arg: &Expr,
    param: &Type,
    retry: bool,
    context: &mut PrivateSignatureInferContext<'_, '_>,
) -> (
    Option<crate::call_resolution::generic::InstanceArgument>,
    ResultRecovery,
) {
    // A local-completion retry may revisit this argument under a new bound,
    // but does not grant independent descendants a fresh contextual budget.
    // Nested calls decide their own local-completion needs from their captures.
    let nested_retry = context.retry_generic_arguments && retry;
    let previous = std::mem::replace(&mut context.retry_generic_arguments, nested_retry);
    let before = *context.failures;
    let accepted = std::mem::replace(&mut context.accepted, true);
    context.bindings.begin_inference_transaction();
    let outcome = context.infer_outcome(arg, (param != &Type::Unknown).then_some(param));
    context.retry_generic_arguments = previous;
    context.accepted = accepted;
    // Accepted independent evidence may include a concrete same-scope use
    // (for example, an annotated read in a sibling block). Keep those writes
    // in the enclosing call's journal even for a no-retry probe. Discarding
    // them would leave block locals incomplete while retaining the call shape.
    // The parent still rolls all writes back if its instance is rejected.
    if !outcome.accepted || (outcome.ty.contains_unknown() && *context.failures == before) {
        context.bindings.rollback_inference_transaction();
    } else {
        context.bindings.commit_inference_transaction();
    }
    if !retry {
        *context.failures = before;
    }
    // A partial selection can also describe a contextual hole in a record:
    // keep its independent fields available for the next query. Recovery-only
    // evidence, or refusal of the whole selected value, is not a bound.
    let rejected_value = outcome.recovery_only.has_recovery()
        || outcome
            .selected_constraints
            .as_ref()
            .is_some_and(|fact| fact.is_whole());
    let recovery = if outcome.required_value_has_divisor_refusal() {
        ResultRecovery::divisor()
    } else {
        ResultRecovery::whole(rejected_value)
    };
    let argument = (outcome.may_contribute && !rejected_value).then_some(
        crate::call_resolution::generic::InstanceArgument {
            ty: outcome.ty,
            accepted: outcome.accepted,
        },
    );
    (argument, recovery)
}
