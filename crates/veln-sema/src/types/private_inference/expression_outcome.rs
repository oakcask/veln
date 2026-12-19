use super::*;

#[derive(Clone, Copy, Debug)]
pub(super) struct BodyTailPrerequisites {
    pub(super) waits_for_return: bool,
    // A candidate justified by a pending tail also needs the preceding
    // evaluation to recheck. This is not refusal of the selected tail value.
    pub(super) refused_prefix: bool,
}

#[derive(Clone, Debug)]
pub(super) struct PrivateExprInference {
    pub(super) ty: Type,
    // While a return is pending, its type checks may be complete enough for
    // another call's argument solver, without admitting its evaluation. A
    // fixed result from a call with an unknown argument is not such a check.
    pub(super) pending_types_checked: bool,
    pub(super) may_contribute: bool,
    // Independent of recovery shape and constraint contribution. Failed probes
    // may supply useful bounds without proving an invocation was selected.
    pub(super) accepted: bool,
    // Admission can fail even when a clean branch, field or tail still
    // supplies the expression's selected type.
    pub(super) divisor_refused: bool,
    // Refused evaluation before selecting a value, not refusal of the value
    // itself. A block prefix covers its whole tail; nested record fields and
    // payloads track their own prefixes so unrelated paths stay available.
    pub(super) selection_prefix_refusal: crate::semantic_model::ResultRecovery,
    // A rejected producer's result shape is diagnostic context, not an
    // omitted-signature contribution. This is separate from whole-expression
    // admission: aggregates can retain earlier accepted members after an error.
    pub(super) recovery_only: crate::semantic_model::ResultRecovery,
    // Selected-value constraint evidence is independent of whole-expression
    // admission. None requires ordinary admission; Some records which selected
    // fields cannot contribute (an empty map certifies a clean selected value).
    // Names, records, and projections supply it. Value-preserving blocks and
    // joins retain value evidence without admitting the enclosing computation.
    // On a pending aggregate, Recovery paths only identify fields that do
    // not yet supply independent evidence; they do not reject evaluation.
    pub(super) selected_constraints: Option<crate::semantic_model::ResultRecovery>,
    // A well-formed invocation waiting on the body-return fixed point.
    // Neither admission nor a diagnostic-only value shape.
    pub(super) awaiting_private_return: bool,
    // A scoped body's selected tail can wait independently of whether the
    // whole body can be evaluated. Keep its return prerequisites through
    // transparent tail scopes, including when body admission clears the wait.
    pub(super) body_tail_prerequisites: Option<BodyTailPrerequisites>,
    // A named unannotated initializer can defer its own constructor ambiguity
    // until later same-scope uses complete its monotype. Discarded values cannot.
    pub(super) needs_constructor_context: bool,
}

impl PrivateExprInference {
    pub(super) fn tail_prerequisites(&self) -> BodyTailPrerequisites {
        self.body_tail_prerequisites
            .unwrap_or(BodyTailPrerequisites {
                waits_for_return: self.awaiting_private_return,
                refused_prefix: false,
            })
    }

    pub(super) fn with_body_evaluations(
        mut self,
        body_may_contribute: bool,
        refused_prefix: bool,
        evaluations: RequiredInputs,
        context: &PrivateSignatureInferContext<'_, '_>,
    ) -> Self {
        // Capture the tail value's own evidence before combining body admission.
        // A rejected preceding statement neither certifies that computation nor
        // poisons an independent clean tail; negative tail provenance also survives.
        if self.selected_constraints.is_none() && self.accepted && self.may_contribute {
            self.selected_constraints = Some(self.recovery_only.clone());
        }
        self.may_contribute &= body_may_contribute;
        self.accepted &= context.accepted;
        self.divisor_refused |= refused_prefix;
        if refused_prefix {
            self.selection_prefix_refusal =
                crate::semantic_model::ResultRecovery::whole(ValueRefusal::ZeroDivisor);
        }
        let mut prerequisites = self.tail_prerequisites();
        prerequisites.refused_prefix |= refused_prefix;
        self.body_tail_prerequisites = Some(prerequisites);
        self.awaiting_private_return = evaluations.can_wait(context);
        self.pending_types_checked &= evaluations.type_checks_passed();
        self
    }

    // Recovery shapes can be useful without being complete, admitted evidence
    // for a call argument. Shared row queries require all three facts.
    pub(super) fn is_complete_argument(&self) -> bool {
        self.accepted && self.may_contribute && self.ty != Type::Unknown
    }

    // Both disposable root queries and nested inference must pass on a
    // refused child evaluation, even when the selected result is independent.
    pub(super) fn record_evaluation_refusal(&mut self, child_refused: bool) {
        self.divisor_refused |= child_refused
            || self.selection_prefix_refusal.has_recovery()
            || self.value_refusal() == ValueRefusal::ZeroDivisor;
        self.awaiting_private_return &= !self.divisor_refused;
    }

    // A computation can discard a refused input and still select a clean
    // type (for example, a catch-all match with no value test). Preserve the
    // evaluation dependency when no more precise path accounts for it.
    pub(super) fn selection_prefix_for_binding(&self) -> crate::semantic_model::ResultRecovery {
        if self.divisor_refused
            && !self.selection_prefix_refusal.has_recovery()
            && self.value_refusal() != ValueRefusal::ZeroDivisor
        {
            crate::semantic_model::ResultRecovery::whole(ValueRefusal::ZeroDivisor)
        } else {
            self.selection_prefix_refusal.clone()
        }
    }

    pub(super) fn argument_refusal(&self) -> ValueRefusal {
        if self.divisor_refused {
            ValueRefusal::ZeroDivisor
        } else {
            self.value_refusal()
        }
    }

    pub(super) fn selected_argument_recovery(
        &self,
        bindings: &PrivateBindings,
    ) -> crate::semantic_model::ResultRecovery {
        match &self.selected_constraints {
            Some(selected) => bindings
                .recovery_joins
                .borrow_mut()
                .union(&self.recovery_only, selected),
            None => self.recovery_only.clone(),
        }
    }

    pub(super) fn has_rejected_value(&self) -> bool {
        self.value_refusal() != ValueRefusal::None
    }

    pub(super) fn value_refusal(&self) -> ValueRefusal {
        let selected = self
            .selected_constraints
            .as_ref()
            .map_or(ValueRefusal::None, |fact| fact.refusal());
        let selected = if self.awaiting_private_return && selected == ValueRefusal::Recovery {
            ValueRefusal::None
        } else {
            selected
        };
        self.recovery_only.refusal() | selected
    }

    // A rejected prerequisite leaves a diagnostic shape, but no usable result
    // paths, even if the body or branches independently supplied clean fields.
    pub(super) fn with_required_input_refusal(self, refusal: impl Into<ValueRefusal>) -> Self {
        let refusal = refusal.into();
        if refusal != ValueRefusal::None {
            Self::rejected(self.ty).with_rejected_result(refusal)
        } else {
            self
        }
    }

    pub(super) fn with_rejected_result(mut self, refusal: impl Into<ValueRefusal>) -> Self {
        let refusal = refusal.into();
        if refusal != ValueRefusal::None {
            self.recovery_only = crate::semantic_model::ResultRecovery::whole(
                refusal | self.recovery_only.refusal(),
            );
        }
        self
    }

    pub(super) fn signature_constraint_recovery(&self) -> crate::semantic_model::ResultRecovery {
        self.selected_constraints.clone().unwrap_or_else(|| {
            crate::semantic_model::ResultRecovery::whole(
                !(self.accepted || self.awaiting_private_return)
                    || !self.may_contribute
                    || self.recovery_only.has_recovery(),
            )
        })
    }

    pub(super) fn type_checks_passed(&self) -> bool {
        self.accepted || (self.awaiting_private_return && self.pending_types_checked)
    }

    pub(super) fn has_argument_type(&self) -> bool {
        self.type_checks_passed() && self.may_contribute && !self.ty.contains_unknown()
    }

    pub(super) fn retain_selected_constraints(&mut self, expr: &Expr) {
        // Negative value provenance is not an admission certificate: losing it
        // would publish a rejected callable merely by wrapping it. Positive
        // selection evidence travels only through expressions that preserve
        // the selected value or construct independent aggregate/branch evidence.
        if !self
            .selected_constraints
            .as_ref()
            .is_some_and(|fact| fact.has_recovery())
            && !matches!(
                expr.kind,
                ExprKind::NamePath { .. }
                    | ExprKind::Record(_)
                    | ExprKind::List(_)
                    | ExprKind::Dict(_)
                    | ExprKind::FieldAccess { .. }
                    | ExprKind::Call { .. }
                    | ExprKind::Begin { .. }
                    | ExprKind::BranchBody { .. }
                    | ExprKind::If { .. }
                    | ExprKind::Match { .. }
            )
        {
            self.selected_constraints = None;
        }
    }

    pub(super) fn awaiting_private_return() -> Self {
        Self {
            awaiting_private_return: true,
            pending_types_checked: true,
            ..Self::rejected(Type::Unknown)
        }
    }

    pub(super) fn rejected(ty: Type) -> Self {
        Self {
            ty,
            pending_types_checked: true,
            may_contribute: false,
            accepted: false,
            divisor_refused: false,
            selection_prefix_refusal: Default::default(),
            recovery_only: Default::default(),
            selected_constraints: None,
            awaiting_private_return: false,
            body_tail_prerequisites: None,
            needs_constructor_context: false,
        }
    }

    pub(super) fn successful(ty: Type) -> Self {
        Self {
            ty,
            pending_types_checked: true,
            may_contribute: true,
            accepted: true,
            divisor_refused: false,
            selection_prefix_refusal: Default::default(),
            recovery_only: Default::default(),
            selected_constraints: None,
            awaiting_private_return: false,
            body_tail_prerequisites: None,
            needs_constructor_context: false,
        }
    }
}

// Operators and guards consume evaluations, not just their selected values.
// A compatible pending input can be rechecked at the return fixed point;
// neither a refused input nor an unrelated admission failure can wait.
pub(super) struct RequiredInputs {
    refusal: ValueRefusal,
    pending: bool,
    complete_or_pending: bool,
    type_checks_passed: bool,
    failures_before: usize,
}

impl RequiredInputs {
    pub(super) fn new(context: &PrivateSignatureInferContext<'_, '_>) -> Self {
        Self {
            refusal: ValueRefusal::None,
            pending: false,
            complete_or_pending: true,
            type_checks_passed: true,
            failures_before: *context.failures,
        }
    }

    pub(super) fn observe(&mut self, input: &PrivateExprInference) {
        self.refusal |= input.argument_refusal();
        self.observe_evaluation(input);
    }

    pub(super) fn observe_evaluation(&mut self, input: &PrivateExprInference) {
        self.pending |= input.awaiting_private_return;
        self.complete_or_pending &= input.accepted || input.awaiting_private_return;
        self.type_checks_passed &= input.type_checks_passed();
    }

    pub(super) fn type_checks_passed(&self) -> bool {
        self.type_checks_passed
    }

    pub(super) fn is_pending(&self) -> bool {
        self.pending
    }

    pub(super) fn can_wait(&self, context: &PrivateSignatureInferContext<'_, '_>) -> bool {
        self.pending
            && self.complete_or_pending
            && self.refusal == ValueRefusal::None
            && *context.failures == self.failures_before
    }

    // A compatible, pending branch or aggregate is not itself a rejected
    // value. Retain a usable candidate, including context used in its type
    // checks, without admitting the pending evaluation.
    pub(super) fn defer_result(
        self,
        mut result: PrivateExprInference,
        usable_result: bool,
        context: &PrivateSignatureInferContext<'_, '_>,
    ) -> PrivateExprInference {
        if self.pending && *context.failures != self.failures_before {
            // A known mismatch is not a compatible wait. Its result shape
            // must not let an enclosing fixed call seed the rejected cycle.
            return result.with_rejected_result(ValueRefusal::Recovery);
        }
        if self.can_wait(context) {
            result.accepted = false;
            result.awaiting_private_return = true;
            result.pending_types_checked &= self.type_checks_passed;
            if !usable_result {
                result.may_contribute = false;
                // Sparse paths can still certify an independent projection.
                result.selected_constraints = result
                    .selected_constraints
                    .filter(|fact| fact.has_recovery() && !fact.is_whole());
            }
        }
        result
    }

    pub(super) fn finish(
        self,
        result: PrivateExprInference,
        refusal: ValueRefusal,
        context: &PrivateSignatureInferContext<'_, '_>,
    ) -> PrivateExprInference {
        let refusal = self.refusal | refusal;
        let mut result = result.with_required_input_refusal(refusal);
        if self.pending && refusal == ValueRefusal::None {
            result.pending_types_checked &= self.type_checks_passed;
            result.awaiting_private_return =
                (result.accepted || result.awaiting_private_return) && self.can_wait(context);
            result.accepted = false;
            result.may_contribute &= result.awaiting_private_return;
        }
        result
    }
}

// An ADT annotation determines the carrier shape, not whether a payload is
// independent evidence for an omitted signature.
pub(super) fn annotated_payload_carrier(
    ty: &Type,
    current_module: Option<&str>,
    adts: &AdtRegistry,
) -> bool {
    adt::propagation_result_parts(ty).is_some()
        || adt::option_part(ty).is_some()
        || adt::list_part(ty).is_some()
        || adts
            .descriptor_for_type_prefer_module(ty, current_module)
            .is_some_and(|descriptor| {
                descriptor.variants.iter().any(|variant| {
                    variant.kind == crate::adt::descriptors::AdtVariantKind::Source
                        && !variant.payload_fields.is_empty()
                })
            })
}

// Constructor selectors use decimal ordinals in the same sparse path tree as
// record selectors. Source record identifiers cannot be decimal ordinals, so
// nested record/payload paths remain distinct without changing shared facts.
pub(super) fn private_constructor_constraints(
    payloads: Vec<(usize, crate::semantic_model::ResultRecovery)>,
) -> crate::semantic_model::ResultRecovery {
    crate::semantic_model::ResultRecovery::record(
        payloads
            .into_iter()
            .map(|(index, fact)| (index.to_string(), fact))
            .collect(),
    )
}

pub(super) fn private_payload_constraints(
    fact: &crate::semantic_model::ResultRecovery,
    index: usize,
) -> crate::semantic_model::ResultRecovery {
    fact.field(&index.to_string())
}
