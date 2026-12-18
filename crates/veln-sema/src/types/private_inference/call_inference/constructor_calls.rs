use super::*;
use crate::adt::descriptors::AdtPayloadField;
use crate::aggregate_type_join::ConstructorTypeArgConstraints;

pub(super) fn infer_private_constructor_call(
    constructor: AdtConstructor<'_>,
    args: &[Expr],
    expected: Option<&Type>,
    context: &mut PrivateSignatureInferContext<'_, '_>,
) -> PrivateExprInference {
    let failure_count = *context.failures;
    context.bindings.begin_inference_transaction();
    if args.len() != constructor.variant.payload_fields.len() {
        *context.failures += 1;
    }
    let mut type_args = ConstructorTypeArgConstraints::new(constructor);
    let mut payloads = ConstructorPayloadFacts::default();
    let mut evaluations = RequiredInputs::new(context);
    for (index, arg) in args.iter().enumerate() {
        let facts = infer_private_constructor_payload(
            constructor,
            index,
            arg,
            expected,
            &mut type_args,
            &mut evaluations,
            context,
        );
        payloads.record(
            index,
            index < constructor.variant.payload_fields.len(),
            facts,
        );
    }
    let inferred_type_args = type_args.finish(expected, constructor);
    if !payloads.refused_input && !evaluations.is_pending() && *context.failures == failure_count {
        context.bindings.commit_inference_transaction();
    } else {
        context.bindings.rollback_inference_transaction();
    }
    let ty = adt::refined_constructed_type_from_args(constructor, &inferred_type_args);
    let independent_result = evaluations.can_wait(context)
        && !payloads.refused_input
        && payloads.independent_pending_payload
        && !ty.contains_unknown()
        && payloads.witnesses_type_args(constructor, &inferred_type_args, &ty, context.adts);
    evaluations.defer_result(payloads.finish(ty), independent_result, context)
}

#[derive(Default)]
struct ConstructorPayloadFacts {
    recovered: Vec<(usize, crate::semantic_model::ResultRecovery)>,
    rejected_constraints: Vec<(usize, crate::semantic_model::ResultRecovery)>,
    refused_prefixes: Vec<(usize, crate::semantic_model::ResultRecovery)>,
    refused_input: bool,
    independent_pending_payload: bool,
    independent_bounds: Vec<(usize, Type)>,
}

impl ConstructorPayloadFacts {
    fn record(&mut self, index: usize, declared: bool, facts: PayloadResultFacts) {
        self.refused_input |= facts.refused_input;
        if !declared {
            return;
        }
        self.independent_pending_payload |= facts.independent_pending;
        if let Some(ty) = facts.independent_bound {
            self.independent_bounds.push((index, ty));
        }
        if facts.selection_prefix_refusal.has_recovery() {
            self.refused_prefixes
                .push((index, facts.selection_prefix_refusal));
        }
        if facts.recovery.has_recovery() {
            self.recovered.push((index, facts.recovery));
        }
        if facts.constraints.has_recovery() {
            self.rejected_constraints.push((index, facts.constraints));
        }
    }

    fn witnesses_type_args(
        &self,
        constructor: AdtConstructor<'_>,
        inferred: &[Type],
        result: &Type,
        adts: &AdtRegistry,
    ) -> bool {
        if inferred.is_empty() {
            return true;
        }
        // Solve without fallback first: context must not supply any missing
        // argument. The fully independent construction need not be identical
        // to the contextual result, but it must be assignable to that result.
        let mut bounds = ConstructorTypeArgConstraints::new(constructor);
        for (index, ty) in &self.independent_bounds {
            if bounds
                .contribute_payload(constructor, *index, ty, None, adts)
                .is_err()
            {
                return false;
            }
        }
        let independent = bounds.finish(None, constructor);
        !independent.iter().any(Type::contains_unknown)
            && (independent == inferred
                || crate::type_relations::is_assignable_with_registry(
                    result,
                    &adt::refined_constructed_type_from_args(constructor, &independent),
                    adts,
                ))
    }

    fn finish(self, ty: Type) -> PrivateExprInference {
        // A recursive payload can carry the same evidence in both channels.
        // Preserve one root so the next constructor does not have to rejoin
        // separate copies of that evidence at every level.
        let shared = self.recovered.len() == self.rejected_constraints.len()
            && self.recovered.iter().zip(&self.rejected_constraints).all(
                |((recovered_index, recovered), (selected_index, selected))| {
                    recovered_index == selected_index && recovered.shares_root(selected)
                },
            );
        let mut outcome = PrivateExprInference::successful(ty);
        outcome.recovery_only = private_constructor_constraints(self.recovered);
        if !self.rejected_constraints.is_empty() {
            outcome.selected_constraints = Some(if shared {
                outcome.recovery_only.clone()
            } else {
                private_constructor_constraints(self.rejected_constraints)
            });
        }
        outcome.selection_prefix_refusal = private_constructor_constraints(self.refused_prefixes);
        outcome
    }
}

fn infer_private_constructor_payload(
    constructor: AdtConstructor<'_>,
    index: usize,
    arg: &Expr,
    expected: Option<&Type>,
    type_args: &mut ConstructorTypeArgConstraints,
    evaluations: &mut RequiredInputs,
    context: &mut PrivateSignatureInferContext<'_, '_>,
) -> PayloadResultFacts {
    let payload_context =
        private_constructor_payload_context(constructor, index, arg, expected, type_args, context);
    let field = payload_context.field;
    let plan = PrivatePayloadInferencePlan::new(
        expected.is_some() && !context.expected_is_admitted,
        field,
        &payload_context.expected,
    );
    // Waiting is possible only while scanning omitted private returns. Keep
    // raw payload bounds in that pass; ordinary queries need no second solution.
    let track_independent_bounds = !constructor.descriptor.type_parameters.is_empty()
        && context
            .signatures_by_path
            .is_some_and(|signatures| signatures.body_return_reads.is_some());
    let (inferred_actual, facts) = plan.infer(
        arg,
        &payload_context.expected,
        track_independent_bounds,
        evaluations,
        context,
    );
    let Some(inferred_actual) = inferred_actual else {
        return facts;
    };
    if !admitted_payload_accepts_inferred(
        payload_context.admitted_direct.as_ref(),
        &inferred_actual,
        context.adts,
    ) {
        *context.failures += 1;
        return facts;
    }
    if expected.is_some()
        && !context.expected_is_admitted
        && !crate::type_relations::is_assignable_nested_with_registry(
            &payload_context.expected,
            &inferred_actual,
            context.adts,
        )
        && !unification::is_direct_variant_carrier(&payload_context.expected, &inferred_actual)
    {
        *context.failures += 1;
        return facts;
    }
    let merge_invariant =
        crate::type_relations::is_assignable_nested_with_registry(
            &payload_context.expected,
            &inferred_actual,
            context.adts,
        ) || unification::is_direct_variant_carrier(&payload_context.expected, &inferred_actual);
    if plan.unresolved_concrete_carrier
        && !merge_invariant
        && !type_args.payload_can_infer_without_context(constructor, index, context.adts)
    {
        *context.failures += 1;
        return facts;
    }
    if field.is_some()
        && type_args
            .contribute_payload(constructor, index, &inferred_actual, expected, context.adts)
            .is_err()
    {
        *context.failures += 1;
    }
    facts
}

struct PrivatePayloadContext<'a> {
    field: Option<&'a AdtPayloadField>,
    expected: Type,
    admitted_direct: Option<Type>,
}

fn private_constructor_payload_context<'a>(
    constructor: AdtConstructor<'a>,
    index: usize,
    arg: &Expr,
    expected: Option<&Type>,
    type_args: &ConstructorTypeArgConstraints,
    context: &PrivateSignatureInferContext<'_, '_>,
) -> PrivatePayloadContext<'a> {
    let field = constructor.variant.payload_fields.get(index);
    let payload_infers_without_context =
        type_args.payload_can_infer_without_context(constructor, index, context.adts);
    let immediately_independent = (expected.is_none() || context.expected_is_admitted)
        && field.is_some()
        && payload_infers_without_context
        && crate::aggregate_type_join::expression_is_immediately_context_free(
            arg,
            context.adts,
            context.current_module,
            context.uses,
            &|name| context.projection_local_context(name),
        );
    let admitted_payload_context = admitted_private_payload_context(
        immediately_independent,
        constructor,
        index,
        expected,
        type_args,
        context,
    );
    let sole_direct_payload = index == 0
        && constructor.variant.payload_fields.len() == 1
        && field.is_some_and(|field| matches!(field.ty, AdtPayloadType::TypeParameter(_)));
    let projected_payload_context =
        if expected.is_some() && (!context.expected_is_admitted || sole_direct_payload) {
            admitted_payload_context.clone()
        } else {
            crate::aggregate_type_join::expression_admitted_context(
                arg,
                &admitted_payload_context,
                context.adts,
                context.current_module,
                context.uses,
                &|name| context.projection_local_context(name),
            )
        };
    let direct_payload_joins_independently = immediately_independent
        || (field.is_some()
            && payload_infers_without_context
            && projected_payload_context == Type::Unknown);
    let admitted_direct = (context.expected_is_admitted
        && matches!(
            field.map(|field| &field.ty),
            Some(AdtPayloadType::TypeParameter(_))
        )
        && projected_payload_context == Type::Unknown
        && admitted_payload_context != Type::Unknown)
        .then(|| admitted_payload_context.clone());
    let expected = if direct_payload_joins_independently {
        Type::Unknown
    } else if projected_payload_context == Type::Unknown {
        admitted_payload_context
    } else {
        projected_payload_context
    };
    PrivatePayloadContext {
        field,
        expected,
        admitted_direct,
    }
}

fn admitted_private_payload_context(
    immediately_independent: bool,
    constructor: AdtConstructor<'_>,
    index: usize,
    expected: Option<&Type>,
    type_args: &ConstructorTypeArgConstraints,
    context: &PrivateSignatureInferContext<'_, '_>,
) -> Type {
    if immediately_independent {
        Type::Unknown
    } else if context.expected_is_admitted {
        let mut local = type_args.payload_expected(None, constructor, index);
        if local.contains_unknown() {
            let admitted = type_args.payload_expected(expected, constructor, index);
            adt::merge_type_holes(&mut local, &admitted);
        }
        local
    } else {
        type_args.payload_expected(expected, constructor, index)
    }
}

fn admitted_payload_accepts_inferred(
    admitted: Option<&Type>,
    inferred: &Type,
    adts: &AdtRegistry,
) -> bool {
    admitted.is_none_or(|admitted| {
        inferred == admitted
            || crate::aggregate_type_join::AggregateTypeJoin::new(adts, admitted).is_some_and(
                |mut joined| joined.try_join(adts, inferred) && joined.has_resolved_result(),
            )
    })
}

struct PayloadResultFacts {
    refused_input: bool,
    independent_pending: bool,
    independent_bound: Option<Type>,
    recovery: crate::semantic_model::ResultRecovery,
    constraints: crate::semantic_model::ResultRecovery,
    selection_prefix_refusal: crate::semantic_model::ResultRecovery,
}

struct PrivatePayloadInferencePlan {
    widens_aggregate_member: bool,
    direct_joining_parameter: bool,
    unresolved_concrete_carrier: bool,
}

impl PrivatePayloadInferencePlan {
    fn new(
        has_expected_type: bool,
        field: Option<&AdtPayloadField>,
        payload_expected: &Type,
    ) -> Self {
        let direct_joining_parameter =
            field.is_some_and(|field| matches!(field.ty, AdtPayloadType::TypeParameter(_)));
        let concrete_payload =
            field.is_some_and(|field| matches!(field.ty, AdtPayloadType::Concrete(_)));
        let payload_has_unknown = payload_expected.contains_unknown();
        Self {
            widens_aggregate_member: has_expected_type
                || (field.is_some() && !direct_joining_parameter && !payload_has_unknown),
            direct_joining_parameter,
            unresolved_concrete_carrier: concrete_payload && payload_has_unknown,
        }
    }

    fn infer(
        &self,
        arg: &Expr,
        payload_expected: &Type,
        track_independent_bounds: bool,
        evaluations: &mut RequiredInputs,
        context: &mut PrivateSignatureInferContext<'_, '_>,
    ) -> (Option<Type>, PayloadResultFacts) {
        let outcome = if self.direct_joining_parameter
            || payload_expected == &Type::Unknown
            || self.unresolved_concrete_carrier
        {
            context.infer_outcome(arg, item_type_unknown_as_none(payload_expected))
        } else {
            context.infer_nested_expected_outcome(arg, payload_expected)
        };
        evaluations.observe_evaluation(&outcome);
        let contribution_constraints = outcome.signature_constraint_recovery();
        // A declared payload type can retain the recovery shape of a refused
        // producer. Transport only value-dependent negative evidence by path;
        // independently admitted sibling payloads stay eligible for selection.
        let refused_input = outcome.argument_refusal() != ValueRefusal::None;
        let selection_prefix_refusal = outcome.selection_prefix_for_binding();
        let independent = !refused_input
            && (track_independent_bounds || outcome.awaiting_private_return)
            && outcome.has_independent_type();
        let constraints = context.bindings.recovery_joins.borrow_mut().union(
            &outcome.recovery_only,
            &outcome.selected_constraints.unwrap_or_default(),
        );
        let facts = PayloadResultFacts {
            refused_input,
            independent_pending: outcome.awaiting_private_return && independent,
            independent_bound: (track_independent_bounds && independent)
                .then(|| outcome.ty.clone()),
            recovery: outcome.recovery_only,
            constraints,
            selection_prefix_refusal,
        };
        if !outcome.may_contribute || facts.recovery.is_whole() {
            return (None, facts);
        }
        // Substitution is a Type-only boundary just like a collection join.
        // Withhold refused leaves, not independently eligible record fields.
        let actual = independent_selected_payload_type(&outcome.ty, &contribution_constraints);
        if actual == Type::Unknown {
            return (None, facts);
        }
        let actual = if self.widens_aggregate_member && !contribution_constraints.has_recovery() {
            inferred_private_aggregate_member_type(actual, payload_expected, context.adts)
        } else {
            actual
        };
        (Some(actual), facts)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::semantic_model::ResultRecovery;

    #[test]
    fn constructor_channels_share_only_matching_payload_roots() {
        let child = |field: &str| {
            ResultRecovery::record(vec![(
                field.into(),
                ResultRecovery::whole(ValueRefusal::ZeroDivisor),
            )])
        };
        let refusal = child("left");
        let other = child("right");
        for (name, selected, shares) in [
            ("same ordinal and root", vec![(0, refusal.clone())], true),
            ("different ordinal", vec![(1, refusal.clone())], false),
            ("different path", vec![(0, other.clone())], false),
            (
                "equal path, different root",
                vec![(0, child("left"))],
                false,
            ),
            (
                "extra selected payload",
                vec![(0, refusal.clone()), (1, other.clone())],
                false,
            ),
        ] {
            eprintln!("{name}");
            let outcomes = ConstructorPayloadFacts {
                recovered: vec![(0, refusal.clone())],
                rejected_constraints: selected.clone(),
                ..Default::default()
            }
            .finish(Type::Unknown);
            let constraints = outcomes.selected_constraints.unwrap();
            assert_eq!(
                outcomes.recovery_only.shares_root(&constraints),
                shares,
                "{name}"
            );
            assert!(
                outcomes.recovery_only.field("0").shares_root(&refusal),
                "{name}"
            );
            assert!(!outcomes.recovery_only.field("1").has_recovery(), "{name}");
            for (index, ordinal) in ["0", "1"].into_iter().enumerate() {
                let child = constraints.field(ordinal);
                let expected = selected.iter().find(|(i, _)| *i == index);
                assert!(
                    expected.map_or_else(
                        || !child.has_recovery(),
                        |(_, fact)| child.shares_root(fact),
                    ),
                    "{name}, ordinal {ordinal}"
                );
            }
        }
    }
}
