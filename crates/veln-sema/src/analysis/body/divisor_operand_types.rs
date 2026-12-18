use super::*;
use crate::semantic_model::{BindingIdentity, ResultRecovery, ValueRefusal};

// This sparse tree marks type dependencies, not value admission. A refused
// value can still have an independently established Int type.
#[derive(Default)]
pub(super) struct IntTypeEvidence {
    expressions: HashMap<NodeId, ResultRecovery>,
    bindings: BTreeMap<BindingIdentity, ResultRecovery>,
}

impl IntTypeEvidence {
    pub(super) fn bind_pattern(
        &mut self,
        pattern: &Pattern,
        bindings: &mut [Binding],
        recovery: &ResultRecovery,
        failed_input: bool,
    ) {
        if failed_input {
            // An unresolved pattern input can leave a new binding open, such
            // as an undetermined generic payload. Later numeric context is not
            // independent evidence for that binding.
            for binding in bindings
                .iter()
                .filter(|binding| binding.ty == Type::Unknown)
            {
                self.bindings
                    .insert(binding.identity.clone(), ResultRecovery::whole(true));
            }
        }
        if recovery.has_recovery() {
            crate::semantic_model::apply_result_paths_to_pattern(
                pattern,
                recovery,
                bindings,
                |binding, fact| {
                    if fact.has_recovery() {
                        self.bindings.insert(binding.identity.clone(), fact.clone());
                    }
                },
            );
        }
    }

    pub(super) fn binding_recovery(&self, binding: &Binding) -> ResultRecovery {
        self.bindings
            .get(&binding.identity)
            .cloned()
            .unwrap_or_default()
    }

    pub(super) fn forget_binding(&mut self, binding: &Binding) {
        if !self.bindings.is_empty() {
            self.bindings.remove(&binding.identity);
        }
    }

    pub(super) fn expression_recovery(&self, node: NodeId) -> ResultRecovery {
        self.expressions.get(&node).cloned().unwrap_or_default()
    }

    pub(super) fn record_expression_recovery(&mut self, node: NodeId, recovery: ResultRecovery) {
        if recovery.has_recovery() {
            self.expressions.insert(node, recovery);
        } else if !self.expressions.is_empty() {
            // The same node may be rechecked with different lexical context.
            self.expressions.remove(&node);
        }
    }

    pub(super) fn record_fields(&mut self, node: NodeId, fields: &[RecordField]) {
        if !self.expressions.is_empty() {
            let recovery = ResultRecovery::record(
                fields
                    .iter()
                    .filter_map(|field| {
                        let recovery = self.expression_recovery(field.expr.node_id);
                        recovery
                            .has_recovery()
                            .then(|| (field.name.clone(), recovery))
                    })
                    .collect(),
            );
            self.record_expression_recovery(node, recovery);
        }
    }

    // An expected record shape may be returned after checking its fields,
    // even when a field failed assignment. Do not turn that reported shape
    // into independent operand evidence for a later projection.
    pub(super) fn retain_reported_shape(&mut self, node: NodeId, actual: &Type, reported: &Type) {
        if actual != reported && (*reported == Type::int() || matches!(reported, Type::Record(_))) {
            let mut evidence = IntBranchEvidence::default();
            evidence.observe(actual, &self.expression_recovery(node));
            self.record_expression_recovery(node, evidence.unestablished(reported));
        }
    }

    pub(super) fn record_projection(&mut self, node: NodeId, base: NodeId, field: &str) {
        if !self.expressions.is_empty() {
            let recovery = self.expression_recovery(base).field(field);
            self.record_expression_recovery(node, recovery);
        }
    }
}

impl FunctionChecker<'_> {
    pub(super) fn is_resolved_int(&self, expr: &Expr, ty: &Type) -> bool {
        *ty == Type::int()
            && !self
                .divisor_admission
                .operand_types
                .expressions
                .contains_key(&expr.node_id)
    }

    pub(super) fn record_int_type_evidence(&mut self, node: NodeId, ty: &Type, established: bool) {
        let recovery = if !established && (*ty == Type::int() || matches!(ty, Type::Record(_))) {
            ResultRecovery::whole(ValueRefusal::Recovery)
        } else {
            ResultRecovery::default()
        };
        self.divisor_admission
            .operand_types
            .record_expression_recovery(node, recovery);
    }
}

/// For each selectable path in a join, some branch must establish `Int` at
/// that path. Absence of recovery in a branch is not enough: that branch may
/// have a different field type, or may not contain the field at all.
#[derive(Default)]
pub(super) struct IntBranchEvidence {
    int: bool,
    fields: BTreeMap<String, Self>,
}

impl IntBranchEvidence {
    pub(super) fn observe(&mut self, actual: &Type, recovery: &ResultRecovery) {
        if recovery.is_whole() {
            return;
        }
        match actual {
            Type::Record(fields) => {
                for (name, ty) in fields {
                    if *ty == Type::int() || matches!(ty, Type::Record(_)) {
                        if let Some(field) = self.fields.get_mut(name) {
                            field.observe(ty, &recovery.field(name));
                        } else {
                            let mut field = Self::default();
                            field.observe(ty, &recovery.field(name));
                            if field.int || !field.fields.is_empty() {
                                self.fields.insert(name.clone(), field);
                            }
                        }
                    }
                }
            }
            ty if *ty == Type::int() => self.int = true,
            _ => {}
        }
    }

    pub(super) fn unestablished(&self, reported: &Type) -> ResultRecovery {
        if let Type::Record(fields) = reported {
            ResultRecovery::record(
                fields
                    .iter()
                    .filter_map(|(name, ty)| {
                        let field = self.fields.get(name).unwrap_or(&EMPTY_BRANCH_EVIDENCE);
                        let missing = field.unestablished(ty);
                        missing.has_recovery().then(|| (name.clone(), missing))
                    })
                    .collect(),
            )
        } else {
            ResultRecovery::whole(*reported == Type::int() && !self.int)
        }
    }
}

static EMPTY_BRANCH_EVIDENCE: IntBranchEvidence = IntBranchEvidence {
    int: false,
    fields: BTreeMap::new(),
};
