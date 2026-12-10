use super::*;

#[derive(Clone, Debug)]
pub(super) struct PrivateExprInference {
    pub(super) ty: Type,
    pub(super) may_contribute: bool,
    // Independent of recovery shape and constraint contribution. Failed probes
    // may supply useful bounds without proving an invocation was selected.
    pub(super) accepted: bool,
    // A rejected producer's result shape is diagnostic context, not an
    // omitted-signature contribution. This is separate from whole-expression
    // admission: aggregates can retain earlier accepted members after an error.
    pub(super) recovery_only: crate::semantic_model::ResultRecovery,
    // Selected-value constraint evidence is independent of whole-expression
    // admission. None requires ordinary admission; Some records which selected
    // fields cannot contribute (an empty map certifies a clean selected value).
    // Names, records, and projections supply it; invoking a rejected lexical
    // selection also keeps its result ineligible.
    pub(super) selected_constraints: Option<crate::semantic_model::ResultRecovery>,
    // A named unannotated initializer can defer its own constructor ambiguity
    // until later same-scope uses complete its monotype. Discarded values cannot.
    pub(super) needs_constructor_context: bool,
}

impl PrivateExprInference {
    // Recovery shapes can be useful without being complete, admitted evidence
    // for a call argument. Shared row queries require all three facts.
    pub(super) fn is_complete_argument(&self) -> bool {
        self.accepted && self.may_contribute && self.ty != Type::Unknown
    }

    pub(super) fn signature_constraint_recovery(&self) -> crate::semantic_model::ResultRecovery {
        self.selected_constraints.clone().unwrap_or_else(|| {
            crate::semantic_model::ResultRecovery::whole(
                !self.accepted || !self.may_contribute || self.recovery_only.has_recovery(),
            )
        })
    }

    pub(super) fn retain_selected_constraints(&mut self, expr: &Expr) {
        // A block/handler can return its tail's shape without admitting the
        // enclosing computation. Do not inherit selection evidence through it.
        if !matches!(
            expr.kind,
            ExprKind::NamePath { .. }
                | ExprKind::Record(_)
                | ExprKind::FieldAccess { .. }
                | ExprKind::Call { .. }
        ) {
            self.selected_constraints = None;
        }
    }

    pub(super) fn rejected(ty: Type) -> Self {
        Self {
            ty,
            may_contribute: false,
            accepted: false,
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
            recovery_only: Default::default(),
            selected_constraints: None,
            needs_constructor_context: false,
        }
    }
}
