use super::*;
use crate::semantic_model::ResultRecovery;

pub(super) fn infer_private_list_type(
    items: &[Expr],
    expected: Option<&Type>,
    context: &mut PrivateSignatureInferContext<'_, '_>,
) -> PrivateExprInference {
    let failure_count = *context.failures;
    let mut member = AggregateComponent::new(expected.and_then(Type::vec_part), context);
    let mut has_independent_item = false;
    let mut recovery = ResultRecovery::default();
    for item in items {
        has_independent_item |= member.infer(item, &mut recovery, context);
    }
    let Some(item_type) = member.resolve(items.is_empty()) else {
        return PrivateExprInference {
            recovery_only: recovery,
            ..PrivateExprInference::rejected(Type::Unknown)
        };
    };
    PrivateExprInference {
        ty: Type::vec(item_type),
        may_contribute: *context.failures == failure_count,
        accepted: context.accepted,
        operator_type_evidence: None,
        divisor_refusals: Default::default(),
        recovery_only: recovery,
        selected_constraints: has_independent_item.then(Default::default),
        needs_constructor_context: false,
    }
}

pub(super) fn infer_private_dict_type(
    entries: &[DictEntry],
    expected: Option<&Type>,
    context: &mut PrivateSignatureInferContext<'_, '_>,
) -> PrivateExprInference {
    let failure_count = *context.failures;
    let (expected_key, expected_value) = expected
        .and_then(Type::dict_parts)
        .map_or((None, None), |(key, value)| (Some(key), Some(value)));
    let mut keys = AggregateComponent::new(expected_key, context);
    let mut values = AggregateComponent::new(expected_value, context);
    let mut has_independent_component = false;
    let mut recovery = ResultRecovery::default();
    for entry in entries {
        has_independent_component |= keys.infer(&entry.key, &mut recovery, context);
        has_independent_component |= values.infer(&entry.value, &mut recovery, context);
    }
    let (Some(key_type), Some(value_type)) = (
        keys.resolve(entries.is_empty()),
        values.resolve(entries.is_empty()),
    ) else {
        return PrivateExprInference {
            recovery_only: recovery,
            ..PrivateExprInference::rejected(Type::Unknown)
        };
    };
    PrivateExprInference {
        ty: Type::dict(key_type, value_type),
        may_contribute: *context.failures == failure_count,
        accepted: context.accepted,
        operator_type_evidence: None,
        divisor_refusals: Default::default(),
        recovery_only: recovery,
        selected_constraints: has_independent_component.then(Default::default),
        needs_constructor_context: false,
    }
}

struct AggregateComponent {
    ty: Type,
    has_context: bool,
    partial_context: Option<Type>,
    joined: Option<crate::aggregate_type_join::AggregateTypeJoin>,
}

impl AggregateComponent {
    fn new(expected: Option<&Type>, context: &PrivateSignatureInferContext<'_, '_>) -> Self {
        let mut ty = expected.cloned().unwrap_or(Type::Unknown);
        // Admitted context completes holes; it must not fix the type of
        // independently inferred members or suppress their aggregate join.
        let has_context = !context.expected_is_admitted && !ty.contains_unknown();
        let partial_context = take_partial_aggregate_context(&mut ty);
        Self {
            ty,
            has_context,
            partial_context,
            joined: None,
        }
    }

    fn infer(
        &mut self,
        expr: &Expr,
        recovery: &mut ResultRecovery,
        context: &mut PrivateSignatureInferContext<'_, '_>,
    ) -> bool {
        infer_private_aggregate_component(
            expr,
            self.has_context,
            &mut self.ty,
            &mut self.joined,
            self.partial_context.as_ref(),
            recovery,
            context,
        )
    }

    fn resolve(self, empty: bool) -> Option<Type> {
        let inferred = match self.joined {
            Some(joined) => joined.resolved_result_type()?,
            None => self.ty,
        };
        Some(self.partial_context.filter(|_| empty).unwrap_or(inferred))
    }
}

// Partial expectations are checking/selection context, not evidence for the
// member join. Seed that join from actual members; keep the original shape for
// empty aggregates and for known fields (including function-value selection).
fn take_partial_aggregate_context(ty: &mut Type) -> Option<Type> {
    if *ty != Type::Unknown && ty.contains_unknown() {
        Some(std::mem::replace(ty, Type::Unknown))
    } else {
        None
    }
}

fn infer_private_aggregate_component(
    expr: &Expr,
    has_context: bool,
    component_type: &mut Type,
    joined_components: &mut Option<crate::aggregate_type_join::AggregateTypeJoin>,
    partial_context: Option<&Type>,
    recovery: &mut ResultRecovery,
    context: &mut PrivateSignatureInferContext<'_, '_>,
) -> bool {
    context.bindings.begin_inference_transaction();
    let inferred_context = private_aggregate_component_context(
        expr,
        component_type,
        joined_components.as_ref(),
        partial_context,
        context,
    );
    let admitted_context = !has_context
        && (context.expected_is_admitted || joined_components.is_some())
        && inferred_context != Type::Unknown;
    let actual = if admitted_context {
        context.infer_admitted_outcome(expr, &inferred_context)
    } else {
        context.infer_outcome(expr, item_type_unknown_as_none(&inferred_context))
    };
    let Some(actual) = independent_aggregate_member(actual, recovery).map(|(ty, recovered)| {
        if has_context && !recovered {
            inferred_private_aggregate_member_type(ty, component_type, context.adts)
        } else {
            ty
        }
    }) else {
        context.bindings.rollback_inference_transaction();
        return false;
    };
    initialize_private_aggregate_join(has_context, component_type, joined_components, context.adts);
    let joined = !has_context
        && joined_components
            .as_mut()
            .is_some_and(|joined| joined.try_join(context.adts, &actual));
    if private_aggregate_component_rejected(
        has_context,
        joined_components.is_some(),
        joined,
        &inferred_context,
        &actual,
        context.adts,
    ) {
        *context.failures += 1;
        context.bindings.rollback_inference_transaction();
        return false;
    }
    if !joined && *component_type == Type::Unknown {
        *component_type = actual;
        initialize_private_aggregate_join(
            has_context,
            component_type,
            joined_components,
            context.adts,
        );
    }
    context.bindings.commit_inference_transaction();
    // This certifies only the joined value's independent type evidence. The
    // enclosing computation can still be rejected, and cannot admit a call.
    true
}

fn independent_aggregate_member(
    actual: PrivateExprInference,
    recovery: &mut ResultRecovery,
) -> Option<(Type, bool)> {
    // Collections have no independently selectable member paths. Record
    // required-value failures before deciding which types the join can use.
    if actual.required_value_has_divisor_refusal() {
        *recovery = ResultRecovery::divisor();
    } else if actual.has_rejected_value() && !recovery.has_recovery() {
        *recovery = ResultRecovery::whole(true);
    }
    if !actual.may_contribute || actual.recovery_only.has_recovery() {
        return None;
    }
    // Keep clean record siblings, but remove refused fields before the
    // type-only join can publish them as independent bounds.
    let constraints = actual.signature_constraint_recovery();
    let ty = independent_selected_field_type(&actual.ty, &constraints);
    (ty != Type::Unknown).then(|| (ty, constraints.has_recovery()))
}

fn private_aggregate_component_context(
    expr: &Expr,
    component_type: &Type,
    joined_components: Option<&crate::aggregate_type_join::AggregateTypeJoin>,
    partial_context: Option<&Type>,
    context: &PrivateSignatureInferContext<'_, '_>,
) -> Type {
    if let Some(expected) = partial_context {
        return expected.clone();
    }
    match joined_components {
        Some(joined) => joined.expression_admitted_context(
            expr,
            context.adts,
            context.current_module,
            context.uses,
            &|name| context.projection_local_context(name),
        ),
        None if component_type.contains_unknown() => Type::Unknown,
        None => component_type.clone(),
    }
}

fn initialize_private_aggregate_join(
    has_context: bool,
    component_type: &Type,
    joined_components: &mut Option<crate::aggregate_type_join::AggregateTypeJoin>,
    adts: &AdtRegistry,
) {
    if !has_context && joined_components.is_none() && component_type != &Type::Unknown {
        *joined_components =
            crate::aggregate_type_join::AggregateTypeJoin::new(adts, component_type);
    }
}

fn private_aggregate_component_rejected(
    has_context: bool,
    has_join: bool,
    joined: bool,
    inferred_context: &Type,
    actual: &Type,
    adts: &AdtRegistry,
) -> bool {
    if !has_context && has_join {
        return !joined;
    }
    inferred_context != &Type::Unknown
        && !crate::type_relations::is_assignable_nested_with_registry(
            inferred_context,
            actual,
            adts,
        )
}

pub(super) fn infer_private_record_type(
    fields: &[RecordField],
    expected: Option<&Type>,
    context: &mut PrivateSignatureInferContext<'_, '_>,
) -> PrivateExprInference {
    if fields.is_empty()
        && let Some(expected) = expected
        && expected.dict_parts().is_some()
    {
        return PrivateExprInference::successful(expected.clone());
    }
    let unique = record_fields_are_unique(fields);
    context.accepted &= unique;
    let mut rejected_constraints = Vec::new();
    let mut recovered_fields = Vec::new();
    let ty = Type::Record(
        fields
            .iter()
            .map(|field| {
                let field_expected =
                    expected.and_then(|expected| expected.record_field(&field.name));
                let outcome = infer_private_record_field(field, field_expected, context);
                let constraints = outcome.signature_constraint_recovery();
                if constraints.has_recovery() {
                    rejected_constraints.push((field.name.clone(), constraints));
                }
                if outcome.recovery_only.has_recovery() {
                    recovered_fields.push((field.name.clone(), outcome.recovery_only));
                }
                (field.name.clone(), outcome.ty)
            })
            .collect(),
    );
    record_inference_outcome(ty, unique, recovered_fields, rejected_constraints)
}

fn record_inference_outcome(
    ty: Type,
    unique: bool,
    recovered_fields: Vec<(String, crate::semantic_model::ResultRecovery)>,
    rejected_constraints: Vec<(String, crate::semantic_model::ResultRecovery)>,
) -> PrivateExprInference {
    let mut outcome = PrivateExprInference::successful(ty);
    outcome.recovery_only = crate::semantic_model::ResultRecovery::record(recovered_fields);
    outcome.selected_constraints = Some(if unique {
        crate::semantic_model::ResultRecovery::record(rejected_constraints)
    } else {
        crate::semantic_model::ResultRecovery::whole(true)
    });
    outcome
}

fn infer_private_record_field(
    field: &RecordField,
    expected: Option<&Type>,
    context: &mut PrivateSignatureInferContext<'_, '_>,
) -> PrivateExprInference {
    let mut outcome = context.infer_outcome(&field.expr, expected);
    if let Some(expected) = expected {
        outcome.ty = inferred_private_aggregate_member_type(outcome.ty, expected, context.adts);
    }
    outcome
}

pub(super) fn inferred_private_aggregate_member_type(
    ty: Type,
    expected: &Type,
    adts: &AdtRegistry,
) -> Type {
    if expected != &Type::Unknown
        && !expected.contains_unknown()
        && crate::type_relations::is_assignable_with_registry(expected, &ty, adts)
    {
        expected.clone()
    } else {
        ty
    }
}

// Structural validity is independent of field types and diagnostic recovery.
// Both private inference and the direct read-only effect query use this fact.
pub(crate) fn record_fields_are_unique(fields: &[RecordField]) -> bool {
    let mut names = BTreeSet::new();
    fields.iter().all(|field| names.insert(field.name.as_str()))
}
