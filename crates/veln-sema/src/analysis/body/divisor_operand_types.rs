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
    pub(super) fn record_binding_recovery(&mut self, binding: &Binding, recovery: ResultRecovery) {
        if recovery.has_recovery() {
            self.bindings.insert(binding.identity.clone(), recovery);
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
            && !matches!(expr.kind, ExprKind::Hole { .. })
            && !self
                .divisor_admission
                .operand_types
                .expressions
                .contains_key(&expr.node_id)
    }

    pub(super) fn record_int_type_evidence(&mut self, node: NodeId, ty: &Type, established: bool) {
        let recovery = if *ty == Type::int() && !established {
            ResultRecovery::whole(ValueRefusal::Recovery)
        } else {
            ResultRecovery::default()
        };
        self.divisor_admission
            .operand_types
            .record_expression_recovery(node, recovery);
    }
}
