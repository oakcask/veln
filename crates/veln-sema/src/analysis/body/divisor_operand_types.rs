use super::*;
use crate::semantic_model::{BindingIdentity, ResultRecovery, ValueRefusal};

// A Result type argument is not a constructor payload path. In particular,
// selecting the Err payload must not select evidence about the success type.
const RESULT_SUCCESS: &str = "<result success>";

// This sparse tree marks type dependencies, not value admission. A refused
// value can still have an independently established Int type.
#[derive(Default)]
pub(super) struct IntTypeEvidence {
    expressions: HashMap<NodeId, ResultRecovery>,
    bindings: BTreeMap<BindingIdentity, ResultRecovery>,
    // Divisor-only witnesses from failed ordinary generic calls. Each depth
    // counts the Result success projections from the written type to Int.
    fixed_int_results: HashMap<NodeId, usize>,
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

    pub(super) fn record_fixed_int_result(&mut self, node: NodeId, depth: Option<usize>) {
        if let Some(depth) = depth {
            self.fixed_int_results.insert(node, depth);
        } else if !self.fixed_int_results.is_empty() {
            self.fixed_int_results.remove(&node);
        }
    }

    pub(super) fn has_fixed_int_result(&self, node: NodeId) -> bool {
        self.fixed_int_results.contains_key(&node)
    }

    pub(super) fn forward_selected_result(&mut self, node: NodeId, selected: Option<NodeId>) {
        let recovery = selected
            .map(|id| self.expression_recovery(id))
            .unwrap_or_default();
        self.record_expression_recovery(node, recovery);
        self.record_fixed_int_result(
            node,
            selected.and_then(|id| self.fixed_int_results.get(&id).copied()),
        );
    }

    pub(super) fn observe_result(
        &self,
        node: NodeId,
        actual: &Type,
        evidence: &mut IntBranchEvidence,
    ) {
        evidence.observe(actual, &self.expression_recovery(node));
        if let Some(&success_projections) = self.fixed_int_results.get(&node) {
            // Add the independent written type as a witness, not as a
            // contribution to the ordinary branch or payload type join.
            let mut selected = evidence;
            for _ in 0..success_projections {
                selected = selected
                    .fields
                    .entry(RESULT_SUCCESS.to_owned())
                    .or_default();
            }
            selected.int = true;
        }
    }

    // An expected record shape may be returned after checking its fields,
    // even when a field failed assignment. Do not turn that reported shape
    // into independent operand evidence for a later projection.
    pub(super) fn retain_reported_shape(&mut self, node: NodeId, actual: &Type, reported: &Type) {
        if actual != reported && has_int_evidence_paths(reported) {
            let mut evidence = IntBranchEvidence::default();
            evidence.observe(actual, &self.expression_recovery(node));
            self.record_expression_recovery(node, evidence.unestablished(reported));
        }
    }

    pub(super) fn record_result_success(
        &mut self,
        node: NodeId,
        success_type: &Type,
        evidence: &IntBranchEvidence,
    ) {
        self.record_expression_recovery(
            node,
            result_success_recovery(evidence.unestablished(success_type)),
        );
    }

    pub(super) fn project_result_success(
        &mut self,
        node: NodeId,
        inner: NodeId,
        actual: Option<&Type>,
        reported: &Type,
    ) {
        let fixed_success = self
            .fixed_int_results
            .get(&inner)
            .and_then(|depth| depth.checked_sub(1));
        self.record_fixed_int_result(node, fixed_success);
        let recovery = self.expression_recovery(inner).field(RESULT_SUCCESS);
        let missing = if actual == Some(reported) {
            recovery
        } else {
            let mut evidence = IntBranchEvidence::default();
            if let Some(actual) = actual {
                evidence.observe(actual, &recovery);
            }
            evidence.unestablished(reported)
        };
        self.record_expression_recovery(node, missing);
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
        let evidence = &self.divisor_admission.operand_types;
        (*ty == Type::int() && !evidence.expressions.contains_key(&expr.node_id))
            || ((*ty == Type::Unknown || *ty == Type::int())
                && evidence.fixed_int_results.get(&expr.node_id) == Some(&0))
    }

    pub(super) fn record_int_type_evidence(&mut self, node: NodeId, ty: &Type, established: bool) {
        let recovery = if !established && has_int_evidence_paths(ty) {
            ResultRecovery::whole(ValueRefusal::Recovery)
        } else {
            ResultRecovery::default()
        };
        self.divisor_admission
            .operand_types
            .record_expression_recovery(node, recovery);
    }
}

fn has_int_evidence_paths(ty: &Type) -> bool {
    *ty == Type::int()
        || matches!(ty, Type::Record(_))
        || adt::propagation_result_parts(ty).is_some()
}

fn result_success_recovery(success: ResultRecovery) -> ResultRecovery {
    if success.has_recovery() {
        ResultRecovery::record(vec![(RESULT_SUCCESS.to_string(), success)])
    } else {
        ResultRecovery::default()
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
                let mut seen = std::collections::HashSet::new();
                for (name, ty) in fields {
                    if seen.insert(name) {
                        self.observe_path(name, ty, recovery);
                    }
                }
            }
            ty if *ty == Type::int() => self.int = true,
            ty => {
                if let Some((success, _)) = adt::propagation_result_parts(ty) {
                    self.observe_path(RESULT_SUCCESS, success, recovery);
                }
            }
        }
    }

    fn observe_path(&mut self, name: &str, ty: &Type, recovery: &ResultRecovery) {
        if !has_int_evidence_paths(ty) {
            return;
        }
        let path = recovery.field(name);
        if let Some(field) = self.fields.get_mut(name) {
            field.observe(ty, &path);
        } else {
            let mut field = Self::default();
            field.observe(ty, &path);
            if field.int || !field.fields.is_empty() {
                self.fields.insert(name.to_string(), field);
            }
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
        } else if let Some((success, _)) = adt::propagation_result_parts(reported) {
            let evidence = self
                .fields
                .get(RESULT_SUCCESS)
                .unwrap_or(&EMPTY_BRANCH_EVIDENCE);
            result_success_recovery(evidence.unestablished(success))
        } else {
            ResultRecovery::whole(*reported == Type::int() && !self.int)
        }
    }
}

static EMPTY_BRANCH_EVIDENCE: IntBranchEvidence = IntBranchEvidence {
    int: false,
    fields: BTreeMap::new(),
};
