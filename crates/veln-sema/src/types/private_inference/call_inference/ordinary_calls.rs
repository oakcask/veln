use super::*;

pub(super) fn infer_private_ordinary_call(
    signature: &FunctionSignature,
    args: &[Expr],
    expected: Option<&Type>,
    context: &mut PrivateSignatureInferContext<'_, '_>,
) -> Type {
    let arguments = args.iter().collect::<Vec<_>>();
    if let Some(progress) =
        infer_private_ordinary_instance(signature, &arguments, expected, context)
    {
        context.accepted &= progress.complete || progress.result_only_pending;
        if context.retry_generic_arguments {
            progress.into_result_type()
        } else {
            progress.instance.result
        }
    } else {
        Type::Unknown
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
) -> Option<crate::call_resolution::generic::InstanceProgress> {
    // Even a shape query must be able to complete a referenced lexical
    // monotype from sibling bounds. This permission belongs to this call,
    // not to independent argument subtrees (which retain the no-retry budget).
    let retry = context.retry_generic_arguments;
    let local_completion = if retry {
        Vec::new()
    } else {
        args.iter()
            .map(|arg| incomplete_effect_call_bindings(&[arg], context.bindings).is_some())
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
    let instance = (args.len() == signature.params.len())
        .then(|| {
            crate::call_resolution::generic::infer_instance_with_local_completion(
                signature,
                expected,
                adts,
                retry,
                &local_completion,
                |index, param, retry| {
                    infer_private_instance_argument(args[index], param, retry, context)
                },
            )
        })
        .flatten();
    if owns_shapes {
        context.independent_shapes = None;
    }
    if let Some(mut progress) = instance
        && *context.failures == before
    {
        if let Some(signatures) = context.signatures_by_path {
            signatures.explicit_calls.restrict_recursive_progress(
                context.bindings.caller(),
                signature,
                &mut progress,
            );
        }
        if progress.complete && (retry || local_completion.iter().any(|needed| *needed)) {
            context.bindings.commit_inference_transaction();
        } else {
            context.bindings.rollback_inference_transaction();
        }
        Some(progress)
    } else {
        context.bindings.rollback_inference_transaction();
        *context.failures += 1;
        None
    }
}

// A probe owns its tentative binding completion and failure state. Keep this
// argument-level rollback separate from the enclosing call's acceptance journal.
fn infer_private_instance_argument(
    arg: &Expr,
    param: &Type,
    retry: bool,
    context: &mut PrivateSignatureInferContext<'_, '_>,
) -> Option<crate::call_resolution::generic::InstanceArgument> {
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
    outcome
        .may_contribute
        .then_some(crate::call_resolution::generic::InstanceArgument {
            ty: outcome.ty,
            accepted: outcome.accepted,
        })
}
