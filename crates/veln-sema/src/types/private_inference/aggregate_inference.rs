use super::*;

pub(super) fn infer_private_list_type(
    items: &[Expr],
    expected: Option<&Type>,
    context: &mut PrivateSignatureInferContext<'_, '_>,
) -> PrivateExprInference {
    let failure_count = *context.failures;
    let mut items_ty = AggregateComponent::new(expected.and_then(Type::vec_part), context);
    let mut members = AggregateInputs::new(context);
    for item in items {
        items_ty.observe(item, &mut members, context);
    }
    let Some((item_type, item_evidence)) = items_ty.finish(items.is_empty()) else {
        return members.finish(PrivateExprInference::rejected(Type::Unknown), context);
    };
    let outcome = PrivateExprInference {
        contextual_type: !item_evidence.is_independent(),
        may_contribute: *context.failures == failure_count,
        accepted: context.accepted,
        selected_constraints: item_evidence.has_bound().then(Default::default),
        ..PrivateExprInference::successful(Type::vec(item_type))
    };
    members.finish(outcome, context)
}

pub(super) fn infer_private_dict_type(
    entries: &[DictEntry],
    expected: Option<&Type>,
    context: &mut PrivateSignatureInferContext<'_, '_>,
) -> PrivateExprInference {
    let failure_count = *context.failures;
    let (key_expected, value_expected) = expected
        .and_then(Type::dict_parts)
        .map_or((None, None), |(key, value)| (Some(key), Some(value)));
    let mut keys = AggregateComponent::new(key_expected, context);
    let mut values = AggregateComponent::new(value_expected, context);
    let mut members = AggregateInputs::new(context);
    for entry in entries {
        keys.observe(&entry.key, &mut members, context);
        values.observe(&entry.value, &mut members, context);
    }
    let (Some((key_type, key_evidence)), Some((value_type, value_evidence))) = (
        keys.finish(entries.is_empty()),
        values.finish(entries.is_empty()),
    ) else {
        return members.finish(PrivateExprInference::rejected(Type::Unknown), context);
    };
    let outcome = PrivateExprInference {
        may_contribute: *context.failures == failure_count,
        accepted: context.accepted,
        contextual_type: !(key_evidence.is_independent() && value_evidence.is_independent()),
        selected_constraints: (key_evidence.has_bound() || value_evidence.has_bound())
            .then(Default::default),
        ..PrivateExprInference::successful(Type::dict(key_type, value_type))
    };
    members.finish(outcome, context)
}

struct AggregateComponent {
    ty: Type,
    has_context: bool,
    partial_context: Option<Type>,
    join: Option<crate::aggregate_type_join::AggregateTypeJoin>,
    evidence: ComponentEvidence,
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
            join: None,
            evidence: ComponentEvidence::None,
        }
    }

    fn observe(
        &mut self,
        expr: &Expr,
        members: &mut AggregateInputs,
        context: &mut PrivateSignatureInferContext<'_, '_>,
    ) {
        self.evidence = self.evidence.max(infer_private_aggregate_component(
            expr,
            self.has_context,
            &mut self.ty,
            &mut self.join,
            self.partial_context.as_ref(),
            members,
            context,
        ));
    }

    fn finish(self, empty: bool) -> Option<(Type, ComponentEvidence)> {
        let ty = match self.join {
            Some(join) => join.resolved_result_type()?,
            None if empty => self.partial_context.unwrap_or(self.ty),
            None => self.ty,
        };
        Some((ty, self.evidence))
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
        context: &mut PrivateSignatureInferContext<'_, '_>,
    ) -> Option<Type> {
        // A collection requires each member's evaluation, independently of
        // any selected type that can still support the component join.
        self.evaluations.observe_evaluation(&actual);
        self.refused_member |= if actual.divisor_refused {
            ValueRefusal::ZeroDivisor
        } else {
            actual.recovery_only.refusal()
        };
        // Even a shape that cannot seed the join can disprove a wait under
        // a fixed expectation. Do not erase that mismatch by skipping it.
        if actual.awaiting_private_return
            && expected.is_some_and(|expected| {
                !crate::type_relations::is_assignable_nested_with_registry(
                    expected,
                    &actual.ty,
                    context.adts,
                )
            })
        {
            *context.failures += 1;
            return None;
        }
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
                inferred_private_aggregate_member_type(actual, expected, context.adts)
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
            let independent_result =
                self.evaluations.is_pending() && outcome.has_independent_type();
            self.evaluations
                .defer_result(outcome, independent_result, context)
        }
    }
}

#[derive(Clone, Copy, Default, PartialEq, Eq, PartialOrd, Ord)]
enum ComponentEvidence {
    #[default]
    None,
    Contextual,
    Independent,
}

impl ComponentEvidence {
    fn has_bound(self) -> bool {
        self != Self::None
    }

    fn is_independent(self) -> bool {
        self == Self::Independent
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
) -> ComponentEvidence {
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
    let independent = actual.has_independent_type_evidence();
    let pending = actual.awaiting_private_return;
    let Some(actual) =
        members.observe_component_type(actual, has_context.then_some(&*component_type), context)
    else {
        context.bindings.rollback_inference_transaction();
        return ComponentEvidence::None;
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
        return ComponentEvidence::None;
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
    if pending {
        context.bindings.rollback_inference_transaction();
    } else {
        context.bindings.commit_inference_transaction();
    }
    if independent {
        ComponentEvidence::Independent
    } else {
        ComponentEvidence::Contextual
    }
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
        return PrivateExprInference {
            contextual_type: true,
            ..PrivateExprInference::successful(expected.clone())
        };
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
        let independent_result = evaluations.is_pending() && outcome.has_independent_type();
        evaluations.defer_result(outcome, independent_result, context)
    } else {
        outcome
    }
}

#[derive(Default)]
struct RecordFieldFacts {
    contextual_type: bool,
    recovered: Vec<(String, crate::semantic_model::ResultRecovery)>,
    rejected_constraints: Vec<(String, crate::semantic_model::ResultRecovery)>,
    refused_prefixes: Vec<(String, crate::semantic_model::ResultRecovery)>,
}

impl RecordFieldFacts {
    fn record(&mut self, field: &str, outcome: PrivateExprInference) -> Type {
        self.contextual_type |= outcome.contextual_type;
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
        outcome.contextual_type = self.contextual_type;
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
