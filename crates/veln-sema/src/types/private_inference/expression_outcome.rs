use super::*;

#[derive(Clone, Debug)]
pub(super) struct PrivateExprInference {
    pub(super) ty: Type,
    pub(super) may_contribute: bool,
    // Independent of recovery shape and constraint contribution. Failed probes
    // may supply useful bounds without proving an invocation was selected.
    pub(super) accepted: bool,
    // An operator can establish its result type without admitting its value.
    // A recovery result from an operator whose inputs failed its type rule
    // must not justify a new zero-divisor refusal.
    pub(super) operator_type_evidence: Option<bool>,
    pub(super) divisor_refusals: DivisorEvaluationRefusals,
    // A rejected producer's result shape is diagnostic context, not an
    // omitted-signature contribution. This is separate from whole-expression
    // admission: aggregates can retain earlier accepted members after an error.
    pub(super) recovery_only: crate::semantic_model::ResultRecovery,
    // Selected-value constraint evidence is independent of whole-expression
    // admission. None requires ordinary admission; Some records which selected
    // fields cannot contribute (an empty map certifies a clean selected value).
    // Names, records, and projections supply it. Value-preserving blocks and
    // joins retain value evidence without admitting the enclosing computation;
    // invoking a rejected lexical selection also keeps its result ineligible.
    pub(super) selected_constraints: Option<crate::semantic_model::ResultRecovery>,
    // A named unannotated initializer can defer its own constructor ambiguity
    // until later same-scope uses complete its monotype. Discarded values cannot.
    pub(super) needs_constructor_context: bool,
}

// Rejection of a statement is distinct from an unselected payload's value
// provenance. It prevents the application from using even a clean block tail.
#[derive(Clone, Copy, Debug, Default)]
pub(super) struct DivisorEvaluationRefusals {
    pub(super) present: bool,
    pub(super) statement: bool,
    pub(super) pending_operand: bool,
}

impl PrivateExprInference {
    // Recovery shapes can be useful without being complete, admitted evidence
    // for a call argument. Shared row queries require all three facts.
    pub(super) fn is_complete_argument(&self) -> bool {
        self.accepted && self.may_contribute && self.ty != Type::Unknown
    }

    pub(super) fn has_rejected_value(&self) -> bool {
        self.recovery_only.has_recovery()
            || self
                .selected_constraints
                .as_ref()
                .is_some_and(|fact| fact.has_recovery())
    }

    pub(super) fn value_has_divisor_refusal(&self) -> bool {
        self.recovery_only.has_divisor_refusal()
            || self
                .selected_constraints
                .as_ref()
                .is_some_and(|fact| fact.has_divisor_refusal())
    }

    // A consumer of the entire result requires all selected parts, as well as
    // statements evaluated before that result. Do not use a refusal from a
    // sibling that was discarded by projection to classify a clean value.
    pub(super) fn required_value_has_divisor_refusal(&self) -> bool {
        self.value_has_divisor_refusal() || (!self.accepted && self.divisor_refusals.statement)
    }

    pub(super) fn whole_value_has_divisor_refusal(&self) -> bool {
        let whole_divisor = |fact: &crate::semantic_model::ResultRecovery| {
            fact.is_whole() && fact.has_divisor_refusal()
        };
        whole_divisor(&self.recovery_only)
            || self
                .selected_constraints
                .as_ref()
                .is_some_and(whole_divisor)
    }

    pub(super) fn with_divisor_refusal(mut self, refused: bool) -> Self {
        if refused {
            self.recovery_only = crate::semantic_model::ResultRecovery::divisor();
        }
        self
    }

    // A rejected prerequisite leaves a diagnostic shape, but no usable result
    // paths, even if the body or branches independently supplied clean fields.
    pub(super) fn with_required_input_refusal(self, refused: bool) -> Self {
        if refused {
            Self::rejected(self.ty).with_rejected_result(true)
        } else {
            self
        }
    }

    pub(super) fn with_rejected_result(mut self, rejected: bool) -> Self {
        if rejected {
            self.recovery_only = crate::semantic_model::ResultRecovery::whole(true);
        }
        self
    }

    pub(super) fn signature_constraint_recovery(&self) -> crate::semantic_model::ResultRecovery {
        self.selected_constraints.clone().unwrap_or_else(|| {
            crate::semantic_model::ResultRecovery::whole(
                !self.accepted || !self.may_contribute || self.recovery_only.has_recovery(),
            )
        })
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

    pub(super) fn rejected(ty: Type) -> Self {
        Self {
            ty,
            may_contribute: false,
            accepted: false,
            operator_type_evidence: None,
            divisor_refusals: Default::default(),
            recovery_only: Default::default(),
            selected_constraints: None,
            needs_constructor_context: false,
        }
    }

    pub(super) fn successful(ty: Type) -> Self {
        Self {
            ty,
            may_contribute: true,
            accepted: true,
            operator_type_evidence: None,
            divisor_refusals: Default::default(),
            recovery_only: Default::default(),
            selected_constraints: None,
            needs_constructor_context: false,
        }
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

// Resolved owner and tag distinguish equal ordinals in different constructors.
// The separator cannot occur in source record field names.
fn private_payload_key(owner: &str, variant: &str, index: usize) -> String {
    format!("{owner}::{variant}#{index}")
}

pub(super) fn private_constructor_constraints(
    constructor: AdtConstructor<'_>,
    payloads: Vec<(usize, crate::semantic_model::ResultRecovery)>,
) -> crate::semantic_model::ResultRecovery {
    let owner = constructor.descriptor.identity();
    let variant = &constructor.variant.name;
    crate::semantic_model::ResultRecovery::record(
        payloads
            .into_iter()
            .map(|(index, fact)| (private_payload_key(&owner, variant, index), fact))
            .collect(),
    )
}

pub(super) fn private_payload_constraints(
    fact: &crate::semantic_model::ResultRecovery,
    owner: &str,
    variant: &str,
    index: usize,
) -> crate::semantic_model::ResultRecovery {
    if !fact.has_recovery() || fact.is_whole() {
        return fact.clone();
    }
    fact.field(&private_payload_key(owner, variant, index))
}
