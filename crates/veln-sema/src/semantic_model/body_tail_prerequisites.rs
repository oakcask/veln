use veln_ast::Pattern;

use super::{Binding, RecoveryJoins, ResultRecovery, Type, apply_result_paths_to_pattern};

/// Prerequisites of a private return candidate, independent of admission.
/// Reuse the sparse result-path tree to track presence, not recovery types.
#[derive(Clone, Debug, Default)]
pub(crate) struct BodyTailPrerequisites {
    pending: ResultRecovery,
    refused: ResultRecovery,
}

impl BodyTailPrerequisites {
    pub(crate) fn pending(wait: bool) -> Self {
        Self {
            pending: ResultRecovery::whole(wait),
            ..Self::default()
        }
    }

    pub(crate) fn waits_for_return(&self) -> bool {
        self.pending.has_recovery()
    }

    pub(crate) fn refused_prefix(&self) -> bool {
        self.refused.has_recovery()
    }

    pub(crate) fn mark_refused_prefix(&mut self) {
        self.refused = ResultRecovery::whole(true);
    }

    pub(crate) fn merge(&mut self, other: &Self, joins: &mut RecoveryJoins) {
        joins.union_assign(&mut self.pending, &other.pending);
        joins.union_assign(&mut self.refused, &other.refused);
    }

    pub(crate) fn field(&self, name: &str) -> Self {
        Self {
            pending: self.pending.field(name),
            refused: self.refused.field(name),
        }
    }

    pub(crate) fn record(fields: Vec<(String, Self)>) -> Self {
        let mut pending = Vec::new();
        let mut refused = Vec::new();
        for (name, field) in fields {
            match (field.waits_for_return(), field.refused_prefix()) {
                (true, true) => {
                    pending.push((name.clone(), field.pending));
                    refused.push((name, field.refused));
                }
                (true, false) => pending.push((name, field.pending)),
                (false, true) => refused.push((name, field.refused)),
                (false, false) => {}
            }
        }
        Self {
            pending: ResultRecovery::record(pending),
            refused: ResultRecovery::record(refused),
        }
    }

    pub(crate) fn bind(&self, pattern: &Pattern, ty: &Type, bindings: &mut [Binding]) {
        if self.waits_for_return() {
            apply_result_paths_to_pattern(
                pattern,
                Some(ty),
                &self.pending,
                bindings,
                |binding, fact| {
                    binding.private_tail_prerequisites.pending = fact.clone();
                },
            );
        }
        if self.refused_prefix() {
            apply_result_paths_to_pattern(
                pattern,
                Some(ty),
                &self.refused,
                bindings,
                |binding, fact| {
                    binding.private_tail_prerequisites.refused = fact.clone();
                },
            );
        }
    }
}
