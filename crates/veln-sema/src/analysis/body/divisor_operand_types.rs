use std::sync::Arc;

use super::*;
use crate::semantic_model::{BindingIdentity, ResultRecovery};

// A Result type argument is not a constructor payload path. In particular,
// selecting the Err payload must not select evidence about the success type.
const RESULT_SUCCESS: &str = "<result success>";

/// Diagnostic-only type evidence. Missing paths qualify the reported type;
/// extra paths preserve an independently known Int even if the normal type
/// has a hole there. Neither changes the reported type or admits the value.
#[derive(Clone, Default)]
pub(super) struct OperandEvidence {
    missing: ResultRecovery,
    extra: IntBranchEvidence,
}

impl OperandEvidence {
    fn field(&self, name: &str) -> Self {
        Self {
            missing: self.missing.field(name),
            extra: self.extra.field(name),
        }
    }

    pub(super) fn is_empty(&self) -> bool {
        !self.missing.has_recovery() && self.extra.is_empty()
    }

    fn observe(&self, actual: &Type, observed: &mut IntBranchEvidence) {
        observed.observe(actual, &self.missing);
        observed.union(&self.extra);
    }
}

#[derive(Default)]
pub(super) struct IntTypeEvidence {
    expressions: HashMap<NodeId, OperandEvidence>,
    bindings: BTreeMap<BindingIdentity, OperandEvidence>,
}

impl IntTypeEvidence {
    pub(super) fn bind_pattern(
        &mut self,
        pattern: &Pattern,
        bindings: &mut [Binding],
        evidence: &OperandEvidence,
        failed_input: bool,
    ) {
        if failed_input {
            // A later numeric context is not independent evidence for an
            // open binding from a failed input (such as a generic payload).
            for binding in bindings
                .iter()
                .filter(|binding| binding.ty == Type::Unknown)
            {
                self.bindings.insert(
                    binding.identity.clone(),
                    OperandEvidence {
                        missing: ResultRecovery::whole(true),
                        ..OperandEvidence::default()
                    },
                );
            }
        }
        if !evidence.is_empty() {
            crate::semantic_model::apply_selected_paths_to_pattern(
                pattern,
                evidence,
                bindings,
                OperandEvidence::field,
                |binding, selected| {
                    if !selected.is_empty() {
                        self.bindings
                            .insert(binding.identity.clone(), selected.clone());
                    }
                },
            );
        }
    }

    pub(super) fn forward_binding(&mut self, node: NodeId, binding: &Binding) {
        let evidence = self
            .bindings
            .get(&binding.identity)
            .cloned()
            .unwrap_or_default();
        self.record(node, evidence);
    }

    pub(super) fn forget_binding(&mut self, binding: &Binding) {
        if !self.bindings.is_empty() {
            self.bindings.remove(&binding.identity);
        }
    }

    pub(super) fn expression(&self, node: NodeId) -> OperandEvidence {
        self.expressions.get(&node).cloned().unwrap_or_default()
    }

    fn record(&mut self, node: NodeId, evidence: OperandEvidence) {
        if evidence.is_empty() {
            // The same node may be rechecked with different lexical context.
            if !self.expressions.is_empty() {
                self.expressions.remove(&node);
            }
        } else {
            self.expressions.insert(node, evidence);
        }
    }

    pub(super) fn mark_missing_type(&mut self, node: NodeId) {
        self.expressions.entry(node).or_default().missing = ResultRecovery::whole(true);
    }

    pub(super) fn record_refused_call_result(
        &mut self,
        node: NodeId,
        reported: &Type,
        written: Option<&Type>,
    ) {
        let mut evidence = IntBranchEvidence::default();
        if let Some(ty) = written {
            evidence.observe(ty, &ResultRecovery::default());
        }
        self.record_observed_result(node, reported, &evidence);
    }

    pub(super) fn has_extra_result(&self, node: NodeId) -> bool {
        self.expressions
            .get(&node)
            .is_some_and(|evidence| !evidence.extra.is_empty())
    }

    pub(super) fn forward_selected_result(&mut self, node: NodeId, selected: Option<NodeId>) {
        self.record(
            node,
            selected.map(|id| self.expression(id)).unwrap_or_default(),
        );
    }

    pub(super) fn observe_result(
        &self,
        node: NodeId,
        actual: &Type,
        evidence: &mut IntBranchEvidence,
    ) {
        self.expression(node).observe(actual, evidence);
    }

    pub(super) fn record_observed_result(
        &mut self,
        node: NodeId,
        reported: &Type,
        observed: &IntBranchEvidence,
    ) {
        self.record(node, observed.for_reported_type(reported));
    }

    pub(super) fn record_fields(&mut self, node: NodeId, fields: Vec<(String, OperandEvidence)>) {
        let mut missing = Vec::new();
        let mut extra = BTreeMap::new();
        for (name, evidence) in fields {
            if !evidence.extra.is_empty() {
                extra.insert(name.clone(), evidence.extra);
            }
            if evidence.missing.has_recovery() {
                missing.push((name, evidence.missing));
            }
        }
        self.record(
            node,
            OperandEvidence {
                missing: ResultRecovery::record(missing),
                extra: IntBranchEvidence::new(false, extra),
            },
        );
    }

    // An expected record shape may be reported even when a field failed
    // assignment. Keep the evidence from checking its actual input.
    pub(super) fn retain_reported_shape(&mut self, node: NodeId, actual: &Type, reported: &Type) {
        if actual != reported && has_int_evidence_paths(reported) {
            let mut evidence = IntBranchEvidence::default();
            self.observe_result(node, actual, &mut evidence);
            self.record_observed_result(node, reported, &evidence);
        }
    }

    pub(super) fn record_result_success(
        &mut self,
        node: NodeId,
        success_type: &Type,
        evidence: &IntBranchEvidence,
    ) {
        self.record_fields(
            node,
            vec![(
                RESULT_SUCCESS.to_string(),
                evidence.for_reported_type(success_type),
            )],
        );
    }

    pub(super) fn project_result_success(
        &mut self,
        node: NodeId,
        inner: NodeId,
        actual: Option<&Type>,
        reported: &Type,
    ) {
        let selected = self.expression(inner).field(RESULT_SUCCESS);
        if actual == Some(reported) {
            self.record(node, selected);
        } else {
            let mut evidence = selected.extra;
            if let Some(actual) = actual {
                evidence.observe(actual, &selected.missing);
            }
            self.record_observed_result(node, reported, &evidence);
        }
    }

    pub(super) fn record_projection(
        &mut self,
        node: NodeId,
        base: NodeId,
        field: &str,
        valid_path: bool,
    ) {
        if !self.expressions.is_empty() {
            let selected = if valid_path {
                self.expression(base).field(field)
            } else {
                OperandEvidence::default()
            };
            self.record(node, selected);
        }
    }
}

impl FunctionChecker<'_> {
    pub(super) fn is_resolved_int(&self, expr: &Expr, ty: &Type) -> bool {
        let evidence = self
            .divisor_admission
            .operand_types
            .expressions
            .get(&expr.node_id);
        (*ty == Type::int() && evidence.is_none_or(|evidence| !evidence.missing.has_recovery()))
            || ((*ty == Type::Unknown || *ty == Type::int())
                && evidence.is_some_and(|evidence| evidence.extra.int))
    }

    pub(super) fn record_int_type_evidence(&mut self, node: NodeId, ty: &Type, established: bool) {
        self.divisor_admission.operand_types.record(
            node,
            OperandEvidence {
                missing: ResultRecovery::whole(!established && has_int_evidence_paths(ty)),
                ..OperandEvidence::default()
            },
        );
    }
}

fn has_int_evidence_paths(ty: &Type) -> bool {
    *ty == Type::int()
        || matches!(ty, Type::Unknown | Type::Record(_))
        || adt::propagation_result_parts(ty).is_some()
}

/// For each selectable path, some input must independently establish Int.
/// Absence of missing evidence in a branch is not enough: the branch may
/// have a different field type or may not contain the field at all.
#[derive(Clone, Default)]
pub(super) struct IntBranchEvidence {
    int: bool,
    fields: Option<Arc<BTreeMap<String, Self>>>,
}

impl IntBranchEvidence {
    fn new(int: bool, fields: BTreeMap<String, Self>) -> Self {
        Self {
            int,
            fields: (!fields.is_empty()).then(|| Arc::new(fields)),
        }
    }

    fn is_empty(&self) -> bool {
        !self.int && self.fields.is_none()
    }

    fn field(&self, name: &str) -> Self {
        self.fields
            .as_ref()
            .and_then(|fields| fields.get(name))
            .cloned()
            .unwrap_or_default()
    }

    fn union(&mut self, other: &Self) {
        self.int |= other.int;
        let Some(right) = &other.fields else { return };
        let Some(left) = &mut self.fields else {
            self.fields = Some(right.clone());
            return;
        };
        if !Arc::ptr_eq(left, right) {
            let left = Arc::make_mut(left);
            for (name, child) in right.iter() {
                left.entry(name.clone())
                    .and_modify(|current| current.union(child))
                    .or_insert_with(|| child.clone());
            }
        }
    }

    fn observe(&mut self, actual: &Type, missing: &ResultRecovery) {
        if missing.is_whole() {
            return;
        }
        if *actual == Type::int() {
            self.int = true;
        } else if let Type::Record(fields) = actual {
            let mut seen = std::collections::HashSet::new();
            for (name, ty) in fields {
                if seen.insert(name) {
                    self.observe_field(name, ty, missing);
                }
            }
        } else if let Some((success, _)) = adt::propagation_result_parts(actual) {
            self.observe_field(RESULT_SUCCESS, success, missing);
        }
    }

    fn observe_field(&mut self, name: &str, ty: &Type, missing: &ResultRecovery) {
        if has_int_evidence_paths(ty) {
            let mut field = self.field(name);
            field.observe(ty, &missing.field(name));
            if !field.is_empty() {
                let fields = self.fields.get_or_insert_with(Default::default);
                Arc::make_mut(fields).insert(name.to_string(), field);
            }
        }
    }

    fn for_reported_type(&self, reported: &Type) -> OperandEvidence {
        if let Type::Record(fields) = reported {
            self.for_reported_fields(fields.iter().map(|(name, ty)| (name.as_str(), ty)))
        } else if let Some((success, _)) = adt::propagation_result_parts(reported) {
            self.for_reported_fields([(RESULT_SUCCESS, success)])
        } else if *reported == Type::Unknown {
            // A subsequent lexical read can fill this hole. Keep its origin
            // (notably the unwitnessed success of Err) across that completion.
            OperandEvidence {
                missing: ResultRecovery::whole(true),
                extra: self.clone(),
            }
        } else {
            OperandEvidence {
                missing: ResultRecovery::whole(*reported == Type::int() && !self.int),
                ..OperandEvidence::default()
            }
        }
    }

    fn for_reported_fields<'a>(
        &self,
        fields: impl IntoIterator<Item = (&'a str, &'a Type)>,
    ) -> OperandEvidence {
        let mut missing = Vec::new();
        let mut extra = BTreeMap::new();
        let mut seen = std::collections::HashSet::new();
        for (name, ty) in fields {
            if !seen.insert(name) {
                continue;
            }
            let selected = self.field(name).for_reported_type(ty);
            if selected.missing.has_recovery() {
                missing.push((name.to_string(), selected.missing));
            }
            if !selected.extra.is_empty() {
                extra.insert(name.to_string(), selected.extra);
            }
        }
        OperandEvidence {
            missing: ResultRecovery::record(missing),
            extra: Self::new(false, extra),
        }
    }
}
