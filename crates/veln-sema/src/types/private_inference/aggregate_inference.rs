use super::*;

pub(super) fn infer_private_list_type(
    items: &[Expr],
    expected: Option<&Type>,
    context: &mut PrivateSignatureInferContext<'_, '_>,
) -> PrivateExprInference {
    let failure_count = *context.failures;
    let mut item_type = expected
        .and_then(Type::vec_part)
        .cloned()
        .unwrap_or(Type::Unknown);
    // Admitted context completes holes; it must not fix the type of
    // independently inferred members or suppress their aggregate join.
    let has_context = !context.expected_is_admitted && !item_type.contains_unknown();
    let partial_context = take_partial_aggregate_context(&mut item_type);
    let mut joined_items = None;
    let mut has_independent_item = false;
    let mut members = AggregateInputs::new(context);
    for item in items {
        has_independent_item |= infer_private_aggregate_component(
            item,
            has_context,
            &mut item_type,
            &mut joined_items,
            partial_context.as_ref(),
            &mut members,
            context,
        );
    }
    let Some(item_type) =
        resolved_aggregate_component(item_type, joined_items, partial_context, items.is_empty())
    else {
        return members.finish(PrivateExprInference::rejected(Type::Unknown), context);
    };
    let outcome = PrivateExprInference {
        ty: Type::vec(item_type),
        may_contribute: *context.failures == failure_count,
        accepted: context.accepted,
        recovery_only: Default::default(),
        selected_constraints: has_independent_item.then(Default::default),
        divisor_refused: false,
        selection_prefix_refusal: Default::default(),
        awaiting_private_return: false,
        needs_constructor_context: false,
    };
    members.finish(outcome, context)
}

pub(super) fn infer_private_dict_type(
    entries: &[DictEntry],
    expected: Option<&Type>,
    context: &mut PrivateSignatureInferContext<'_, '_>,
) -> PrivateExprInference {
    let failure_count = *context.failures;
    let (mut key_type, mut value_type) = expected
        .and_then(Type::dict_parts)
        .map_or((Type::Unknown, Type::Unknown), |(key, value)| {
            (key.clone(), value.clone())
        });
    let mut joined_keys = None;
    let mut joined_values = None;
    let has_key_context = !context.expected_is_admitted && !key_type.contains_unknown();
    let has_value_context = !context.expected_is_admitted && !value_type.contains_unknown();
    let partial_key_context = take_partial_aggregate_context(&mut key_type);
    let partial_value_context = take_partial_aggregate_context(&mut value_type);
    let mut has_independent_component = false;
    let mut members = AggregateInputs::new(context);
    for entry in entries {
        has_independent_component |= infer_private_aggregate_component(
            &entry.key,
            has_key_context,
            &mut key_type,
            &mut joined_keys,
            partial_key_context.as_ref(),
            &mut members,
            context,
        );
        has_independent_component |= infer_private_aggregate_component(
            &entry.value,
            has_value_context,
            &mut value_type,
            &mut joined_values,
            partial_value_context.as_ref(),
            &mut members,
            context,
        );
    }
    let Some(key_type) = resolved_aggregate_component(
        key_type,
        joined_keys,
        partial_key_context,
        entries.is_empty(),
    ) else {
        return members.finish(PrivateExprInference::rejected(Type::Unknown), context);
    };
    let Some(value_type) = resolved_aggregate_component(
        value_type,
        joined_values,
        partial_value_context,
        entries.is_empty(),
    ) else {
        return members.finish(PrivateExprInference::rejected(Type::Unknown), context);
    };
    let outcome = PrivateExprInference {
        may_contribute: *context.failures == failure_count,
        accepted: context.accepted,
        selected_constraints: has_independent_component.then(Default::default),
        ..PrivateExprInference::successful(Type::dict(key_type, value_type))
    };
    members.finish(outcome, context)
}

fn resolved_aggregate_component(
    ty: Type,
    joined: Option<crate::aggregate_type_join::AggregateTypeJoin>,
    partial_context: Option<Type>,
    empty: bool,
) -> Option<Type> {
    match joined {
        Some(joined) => joined.resolved_result_type(),
        None if empty => Some(partial_context.unwrap_or(ty)),
        None => Some(ty),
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

// Collection construction needs every member evaluation, but its type join
// can still retain independent bounds after a member is refused.
struct AggregateInputs {
    evaluations: RequiredInputs,
    refused_member: ValueRefusal,
}

impl AggregateInputs {
    fn new(context: &PrivateSignatureInferContext<'_, '_>) -> Self {
        Self {
            evaluations: RequiredInputs::new(context),
            refused_member: ValueRefusal::None,
        }
    }

    fn observe_component_type(
        &mut self,
        actual: PrivateExprInference,
        expected: Option<&Type>,
        adts: &AdtRegistry,
    ) -> Option<Type> {
        // A collection requires each member's evaluation, independently of
        // any selected type that can still support the component join.
        self.evaluations.observe_evaluation(&actual);
        self.refused_member |= if actual.divisor_refused {
            ValueRefusal::ZeroDivisor
        } else {
            actual.recovery_only.refusal()
        };
        if !actual.may_contribute || actual.recovery_only.has_recovery() {
            return None;
        }
        // Preserve clean record siblings, but remove refused shapes before
        // they can become bounds in the Type-only join.
        let constraints = actual.signature_constraint_recovery();
        let actual = independent_selected_field_type(&actual.ty, &constraints);
        if actual == Type::Unknown {
            return None;
        }
        Some(match expected {
            Some(expected) if !constraints.has_recovery() => {
                inferred_private_aggregate_member_type(actual, expected, adts)
            }
            _ => actual,
        })
    }

    fn finish(
        self,
        outcome: PrivateExprInference,
        context: &PrivateSignatureInferContext<'_, '_>,
    ) -> PrivateExprInference {
        if self.refused_member != ValueRefusal::None {
            outcome.with_required_input_refusal(self.refused_member)
        } else {
            self.evaluations.defer_result(outcome, false, context)
        }
    }
}

fn infer_private_aggregate_component(
    expr: &Expr,
    has_context: bool,
    component_type: &mut Type,
    joined_components: &mut Option<crate::aggregate_type_join::AggregateTypeJoin>,
    partial_context: Option<&Type>,
    members: &mut AggregateInputs,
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
    let Some(actual) = members.observe_component_type(
        actual,
        has_context.then_some(&*component_type),
        context.adts,
    ) else {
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
    let mut facts = RecordFieldFacts::default();
    let mut evaluations = RequiredInputs::new(context);
    let ty = Type::Record(
        fields
            .iter()
            .map(|field| {
                let field_expected =
                    expected.and_then(|expected| expected.record_field(&field.name));
                let outcome = infer_private_record_field(field, field_expected, context);
                evaluations.observe_evaluation(&outcome);
                (field.name.clone(), facts.record(&field.name, outcome))
            })
            .collect(),
    );
    let outcome = facts.finish(ty, unique);
    if unique {
        evaluations.defer_result(outcome, false, context)
    } else {
        outcome
    }
}

#[derive(Default)]
struct RecordFieldFacts {
    recovered: Vec<(String, crate::semantic_model::ResultRecovery)>,
    rejected_constraints: Vec<(String, crate::semantic_model::ResultRecovery)>,
    refused_prefixes: Vec<(String, crate::semantic_model::ResultRecovery)>,
}

impl RecordFieldFacts {
    fn record(&mut self, field: &str, outcome: PrivateExprInference) -> Type {
        let constraints = outcome.signature_constraint_recovery();
        if constraints.has_recovery() {
            self.rejected_constraints
                .push((field.to_owned(), constraints));
        }
        let prefix = outcome.selection_prefix_for_binding();
        if outcome.recovery_only.has_recovery() {
            self.recovered
                .push((field.to_owned(), outcome.recovery_only));
        }
        if prefix.has_recovery() {
            self.refused_prefixes.push((field.to_owned(), prefix));
        }
        outcome.ty
    }

    fn finish(self, ty: Type, unique: bool) -> PrivateExprInference {
        use crate::semantic_model::ResultRecovery;
        let mut outcome = PrivateExprInference::successful(ty);
        outcome.recovery_only = ResultRecovery::record(self.recovered);
        outcome.selected_constraints = Some(if unique {
            ResultRecovery::record(self.rejected_constraints)
        } else {
            ResultRecovery::whole(true)
        });
        outcome.selection_prefix_refusal = ResultRecovery::record(self.refused_prefixes);
        outcome
    }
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
