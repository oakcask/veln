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
    let mut rejected_payloads = Vec::new();
    for (index, arg) in args.iter().enumerate() {
        let constraints = infer_private_constructor_payload(
            constructor,
            index,
            arg,
            expected,
            &mut type_args,
            context,
        );
        if index < constructor.variant.payload_fields.len() && constraints.has_recovery() {
            rejected_payloads.push((index, constraints));
        }
    }
    let inferred_type_args = type_args.finish(expected, constructor);
    if *context.failures == failure_count {
        context.bindings.commit_inference_transaction();
    } else {
        context.bindings.rollback_inference_transaction();
    }
    let ty = adt::refined_constructed_type_from_args(constructor, &inferred_type_args);
    let mut outcome = PrivateExprInference::successful(ty);
    if !rejected_payloads.is_empty() {
        outcome.selected_constraints = Some(private_constructor_constraints(rejected_payloads));
    }
    outcome
}

fn infer_private_constructor_payload(
    constructor: AdtConstructor<'_>,
    index: usize,
    arg: &Expr,
    expected: Option<&Type>,
    type_args: &mut ConstructorTypeArgConstraints,
    context: &mut PrivateSignatureInferContext<'_, '_>,
) -> crate::semantic_model::ResultRecovery {
    let payload_context =
        private_constructor_payload_context(constructor, index, arg, expected, type_args, context);
    let field = payload_context.field;
    let plan = PrivatePayloadInferencePlan::new(
        expected.is_some() && !context.expected_is_admitted,
        field,
        &payload_context.expected,
    );
    let (inferred_actual, constraints) = plan.infer(
        arg,
        &payload_context.expected,
        constructor.variant.kind == crate::adt::descriptors::AdtVariantKind::ResultOk,
        context,
    );
    let Some(inferred_actual) = inferred_actual else {
        return constraints;
    };
    if !admitted_payload_accepts_inferred(
        payload_context.admitted_direct.as_ref(),
        &inferred_actual,
        context.adts,
    ) {
        *context.failures += 1;
        return constraints;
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
        return constraints;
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
        return constraints;
    }
    if field.is_some()
        && type_args
            .contribute_payload(constructor, index, &inferred_actual, expected, context.adts)
            .is_err()
    {
        *context.failures += 1;
    }
    constraints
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
        success_payload: bool,
        context: &mut PrivateSignatureInferContext<'_, '_>,
    ) -> (Option<Type>, crate::semantic_model::ResultRecovery) {
        let outcome = if self.direct_joining_parameter
            || payload_expected == &Type::Unknown
            || self.unresolved_concrete_carrier
        {
            context.infer_outcome(arg, item_type_unknown_as_none(payload_expected))
        } else {
            context.infer_nested_expected_outcome(arg, payload_expected)
        };
        let contribution_constraints = outcome.signature_constraint_recovery();
        // Only value-dependent negative evidence is transported. Ordinary
        // rejected computations still retain the constructor's independently
        // inferred declaration/member recovery, as before.
        let constraints = if success_payload && outcome.recovery_only.has_recovery() {
            // A refused explicit result can have exactly the written success
            // type. Preserve its provenance for later selection by `?`.
            outcome.recovery_only.clone()
        } else {
            outcome.selected_constraints.clone().unwrap_or_default()
        };
        if !outcome.may_contribute || outcome.recovery_only.has_recovery() {
            return (None, constraints);
        }
        // Substitution is a Type-only boundary just like a collection join.
        // Withhold refused leaves, not independently eligible record fields.
        let actual = independent_selected_payload_type(&outcome.ty, &contribution_constraints);
        if actual == Type::Unknown {
            return (None, constraints);
        }
        let actual = if self.widens_aggregate_member && !contribution_constraints.has_recovery() {
            inferred_private_aggregate_member_type(actual, payload_expected, context.adts)
        } else {
            actual
        };
        (Some(actual), constraints)
    }
}
