use super::*;

pub(super) fn infer_private_ordinary_call(
    signature: &FunctionSignature,
    args: &[Expr],
    expected: Option<&Type>,
    context: &mut PrivateSignatureInferContext<'_, '_>,
) -> PrivateExprInference {
    let arguments = args.iter().collect::<Vec<_>>();
    let (progress, arguments, _) =
        infer_private_ordinary_instance(signature, &arguments, expected, false, context);
    let mut refusal = arguments.refusal;
    let ty = if let Some(progress) = progress {
        if arguments.awaiting_private_return {
            // A checked instance shape can seed rechecking without admitting
            // the call or publishing argument-local completions.
            let ty = progress.instance.result;
            return PrivateExprInference {
                may_contribute: arguments.independent_type && !ty.contains_unknown(),
                ty,
                contextual_type: arguments.contextual_result,
                ..PrivateExprInference::awaiting_private_return()
            };
        }
        context.accepted &= progress.arguments_accepted();
        if context.retry_generic_arguments {
            progress.into_result_type()
        } else {
            progress.instance.result
        }
    } else {
        // A failed fixed-result call has no selected value. In particular a
        // nonzero arithmetic operator may still report an Int shape, but it
        // cannot turn this failed evaluation into a private return constraint.
        if refusal == ValueRefusal::None
            && args.len() == signature.params.len()
            && crate::call_resolution::generic::fixed_refused_result_type(signature, context.adts)
                .is_some()
        {
            refusal = ValueRefusal::Recovery;
        }
        Type::Unknown
    };
    PrivateExprInference {
        contextual_type: arguments.contextual_result,
        ..PrivateExprInference::successful(ty).with_rejected_result(refusal)
    }
}

#[derive(Clone, Copy, Default)]
pub(in super::super) struct OrdinaryArgumentStatus {
    refusal: ValueRefusal,
    complete: bool,
    awaiting_private_return: bool,
    independent_type: bool,
    contextual_result: bool,
}

impl OrdinaryArgumentStatus {
    pub(in super::super) fn refuses_divisor(self) -> bool {
        self.refusal == ValueRefusal::ZeroDivisor
    }

    fn for_invocation(arguments: &[Self], has_progress: bool) -> Self {
        let refusal = arguments
            .iter()
            .map(|status| status.refusal)
            .max()
            .unwrap_or_default();
        let awaiting_private_return = refusal == ValueRefusal::None
            && has_progress
            && arguments
                .iter()
                .any(|status| status.awaiting_private_return)
            && arguments
                .iter()
                .all(|status| status.complete || status.awaiting_private_return);
        Self {
            refusal,
            complete: false,
            awaiting_private_return,
            independent_type: awaiting_private_return
                && arguments
                    .iter()
                    .any(|status| status.awaiting_private_return && status.independent_type),
            ..Self::default()
        }
    }
}

// One call owns one binding journal across argument queries and retries. Both
// private result inference and effect acceptance must see the same completed
// monotypes, including transparent alias groups.
pub(in super::super) fn infer_private_ordinary_instance(
    signature: &FunctionSignature,
    args: &[&Expr],
    expected: Option<&Type>,
    retain_argument_context: bool,
    context: &mut PrivateSignatureInferContext<'_, '_>,
) -> (
    Option<crate::call_resolution::generic::InstanceProgress>,
    OrdinaryArgumentStatus,
    Option<(crate::semantic_model::TypeArgs, ScopedArgumentCompletions)>,
) {
    if args.len() != signature.params.len() {
        let status = refused_required_arguments(args, signature.params.len(), context);
        return (None, status, None);
    }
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
    let (attempt, argument_statuses, refused) = query_private_arguments(
        signature,
        args,
        expected,
        retain_argument_context,
        &local_completion,
        context,
    );
    let (progress, recovery) = match attempt {
        attempt if refused && retain_argument_context => {
            let params = attempt.into_recovery_params();
            // Try arguments once in source order under the independently
            // discovered parameter types. The solver's retry order is not an
            // evaluation order and its tentative lexical writes are not facts.
            context.bindings.rollback_inference_transaction();
            let completions = recover_ordered_argument_completions(
                args,
                &params,
                retry,
                &local_completion,
                context,
            );
            (None, Some((params, completions)))
        }
        attempt => {
            let instance = attempt.into_progress();
            let progress = finish_private_ordinary_instance(
                instance.filter(|_| *context.failures == before),
                signature,
                retry,
                &local_completion,
                context,
            );
            (progress, None)
        }
    };
    if owns_shapes {
        context.independent_shapes = None;
    }
    let invocation = summarize_private_ordinary_arguments(
        signature,
        expected,
        &argument_statuses,
        progress.is_some(),
        context,
    );
    (progress, invocation, recovery)
}

fn summarize_private_ordinary_arguments(
    signature: &FunctionSignature,
    expected: Option<&Type>,
    arguments: &[OrdinaryArgumentStatus],
    has_progress: bool,
    context: &PrivateSignatureInferContext<'_, '_>,
) -> OrdinaryArgumentStatus {
    let mut invocation = OrdinaryArgumentStatus::for_invocation(arguments, has_progress);
    invocation.contextual_result = (expected.is_some() || invocation.awaiting_private_return)
        && has_progress
        && context
            .signatures_by_path
            .is_some_and(|map| map.body_return_reads.is_some())
        && crate::call_resolution::generic::result_uses_unwitnessed_parameter(
            signature,
            signature
                .params
                .iter()
                .zip(arguments)
                .filter_map(|(param, status)| status.independent_type.then_some(param)),
        );
    invocation.independent_type &= !invocation.contextual_result;
    invocation
}

fn refused_required_arguments(
    args: &[&Expr],
    required: usize,
    context: &mut PrivateSignatureInferContext<'_, '_>,
) -> OrdinaryArgumentStatus {
    // Wrong arity precludes solving an instance. Still check required inputs
    // for divisor refusal so an enclosing call does not publish its result.
    // The body checker diagnoses surplus arguments separately.
    context.bindings.begin_inference_transaction();
    let mut refusal = ValueRefusal::None;
    for arg in args.iter().take(required) {
        let (outcome, _) = probe_private_instance_argument(arg, &Type::Unknown, false, context);
        if outcome.argument_refusal() == ValueRefusal::ZeroDivisor {
            refusal = ValueRefusal::ZeroDivisor;
        }
    }
    context.bindings.rollback_inference_transaction();
    *context.failures += 1;
    OrdinaryArgumentStatus {
        refusal,
        ..Default::default()
    }
}

fn query_private_arguments(
    signature: &FunctionSignature,
    args: &[&Expr],
    expected: Option<&Type>,
    retain_argument_context: bool,
    local_completion: &[bool],
    context: &mut PrivateSignatureInferContext<'_, '_>,
) -> (
    crate::call_resolution::generic::InstanceAttempt,
    Vec<OrdinaryArgumentStatus>,
    bool,
) {
    let retry = context.retry_generic_arguments;
    let mut statuses = vec![OrdinaryArgumentStatus::default(); args.len()];
    let refused_with_lexical_writes = std::cell::Cell::new(false);
    let mut refused = false;
    let attempt = crate::call_resolution::generic::infer_instance_attempt(
        signature,
        expected,
        context.adts,
        retry,
        local_completion,
        retain_argument_context.then_some(&refused_with_lexical_writes),
        |index, param, retry| {
            let (argument, status) =
                infer_private_instance_argument(args[index], param, retry, context);
            statuses[index] = status;
            refused |= status.refuses_divisor();
            // The first pass visits slots in order. Once the call is
            // refused, do not let later writes supply inferred bounds on
            // a retry of an earlier slot. Replay with independent context.
            if retain_argument_context
                && refused
                && context.bindings.inference_transaction_has_changes()
            {
                refused_with_lexical_writes.set(true);
            }
            argument
        },
    );
    (attempt, statuses, refused)
}

fn recover_ordered_argument_completions(
    args: &[&Expr],
    params: &[Type],
    retry: bool,
    local_completion: &[bool],
    context: &mut PrivateSignatureInferContext<'_, '_>,
) -> ScopedArgumentCompletions {
    let failures = *context.failures;
    context.bindings.begin_inference_transaction();
    let mut before = Vec::with_capacity(args.len());
    for (index, (arg, param)) in args.iter().zip(params).enumerate() {
        before.push(Some(context.bindings.inference_change_count()));
        context.bindings.begin_inference_transaction();
        let retry =
            (retry || local_completion.get(index) == Some(&true)) && !param.contains_unknown();
        let (argument, status) = infer_private_instance_argument(arg, param, retry, context);
        if status.complete
            && argument.is_some_and(|actual| {
                crate::type_relations::is_assignable_with_registry(param, &actual.ty, context.adts)
            })
        {
            context.bindings.commit_inference_transaction();
        } else {
            context.bindings.rollback_inference_transaction();
        }
    }
    *context.failures = failures;
    context.bindings.scoped_argument_completions(args, &before)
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

fn infer_private_instance_argument(
    arg: &Expr,
    param: &Type,
    retry: bool,
    context: &mut PrivateSignatureInferContext<'_, '_>,
) -> (
    Option<crate::call_resolution::generic::InstanceArgument>,
    OrdinaryArgumentStatus,
) {
    let (outcome, failures_unchanged) = probe_private_instance_argument(arg, param, retry, context);
    // A partial selection can also describe a contextual hole in a record:
    // keep its independent fields available for the next query. Recovery-only
    // evidence, or refusal of the whole selected value, is not a bound.
    let rejected_value = outcome.recovery_only.refusal()
        | outcome
            .selected_constraints
            .as_ref()
            .filter(|fact| fact.is_whole())
            .map_or(ValueRefusal::None, |fact| fact.refusal());
    let complete = outcome.is_complete_argument() && !outcome.ty.contains_unknown();
    let awaiting_private_return = outcome.awaiting_private_return
        && failures_unchanged
        && crate::type_relations::is_assignable_with_registry(param, &outcome.ty, context.adts);
    let independent_type = (complete || awaiting_private_return) && outcome.has_independent_type();
    // An independent bound from a refused argument may still contextualize
    // its siblings. The enclosing invocation itself cannot donate a result.
    let call_refusal = if outcome.divisor_refused {
        ValueRefusal::ZeroDivisor
    } else if awaiting_private_return {
        // A pending selected path can lack a bound without refusing the
        // evaluation. Only real recovery or divisor refusal is negative here.
        outcome.value_refusal()
    } else {
        rejected_value
    };
    let (ty, independent) = if outcome.divisor_refused {
        let recovery = outcome.selected_argument_recovery(context.bindings);
        let ty = independent_argument_type(outcome.ty, &recovery);
        let independent = ty != Type::Unknown;
        (ty, independent)
    } else {
        (outcome.ty, rejected_value == ValueRefusal::None)
    };
    let argument = (outcome.may_contribute && independent).then_some(
        crate::call_resolution::generic::InstanceArgument {
            ty,
            accepted: outcome.accepted,
        },
    );
    (
        argument,
        OrdinaryArgumentStatus {
            refusal: call_refusal,
            complete,
            awaiting_private_return,
            independent_type,
            ..Default::default()
        },
    )
}

// A probe owns its tentative binding completion and failure state. Keep this
// argument-level rollback separate from the enclosing call's acceptance journal.
fn probe_private_instance_argument(
    arg: &Expr,
    param: &Type,
    retry: bool,
    context: &mut PrivateSignatureInferContext<'_, '_>,
) -> (PrivateExprInference, bool) {
    // A local-completion retry may revisit this argument under a new bound,
    // but does not grant independent descendants a fresh contextual budget.
    // Nested calls decide their own local-completion needs from their captures.
    let nested_retry = context.retry_generic_arguments && retry;
    let previous = std::mem::replace(&mut context.retry_generic_arguments, nested_retry);
    let before = *context.failures;
    let accepted = std::mem::replace(&mut context.accepted, true);
    let saved_divisor_refused = std::mem::take(&mut context.divisor_refused);
    context.bindings.begin_inference_transaction();
    let outcome = context.infer_outcome(arg, (param != &Type::Unknown).then_some(param));
    context.retry_generic_arguments = previous;
    context.accepted = accepted;
    context.divisor_refused = saved_divisor_refused;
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
    (outcome, *context.failures == before)
}
