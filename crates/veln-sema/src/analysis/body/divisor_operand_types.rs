use std::sync::Arc;

use super::*;
use crate::adt::descriptors::AdtConstructor;
use crate::semantic_model::{BindingIdentity, ResultRecovery};

mod evidence_paths;

use evidence_paths::{
    function_child, has_int_evidence_paths, nominal_argument, nominal_arguments, nominal_owner,
    visit_selectable_children,
};

// Use distinct holes for the parameters of the declaration, instead of its
// context-completed arguments. A written Int and a hole filled with Int do
// not provide the same evidence.
fn payload_template(constructor: AdtConstructor, index: usize) -> Type {
    adt::payload_type_with_resolved_args(constructor, index, Type::InferenceSlot)
        .expect("selected constructor payload")
}

/// Diagnostic-only type evidence. Missing paths qualify the reported type;
/// extra paths preserve an independently known Int even if the normal type
/// has a hole there. Neither changes the reported type or admits the value.
#[derive(Clone, Default)]
pub(super) struct OperandEvidence {
    missing: ResultRecovery,
    extra: IntBranchEvidence,
    diagnostic: Option<DiagnosticSelection>,
}

// Exact diagnostic-only shapes survive a field save/read. Unlike `extra`,
// they are not combined with evidence from other branches. Share the sparse
// field map so an alias or projection does not copy the enclosing record.
#[derive(Clone)]
enum DiagnosticSelection {
    Written(Arc<Type>),
    Fields(Arc<BTreeMap<String, Self>>),
}

impl OperandEvidence {
    pub(super) fn field(&self, name: &str) -> Self {
        Self {
            missing: self.missing.field(name),
            extra: self.extra.field(name),
            diagnostic: None,
        }
    }

    pub(super) fn written_type(&self) -> Option<&Type> {
        match &self.diagnostic {
            Some(DiagnosticSelection::Written(ty)) => Some(ty),
            _ => None,
        }
    }

    pub(super) fn record_field(&self, name: &str) -> Self {
        let mut selected = self.field(name);
        match &self.diagnostic {
            Some(DiagnosticSelection::Written(ty)) => {
                if let Some(ty) = ty.record_field(name) {
                    selected = selected.with_diagnostic_selection(ty);
                }
            }
            Some(DiagnosticSelection::Fields(fields)) => {
                selected.diagnostic = fields.get(name).cloned();
            }
            None => {}
        }
        selected
    }

    pub(super) fn diagnostic_pattern_payload(ty: &Type) -> Self {
        let mut evidence = Self::unwitnessed().with_diagnostic_selection(ty);
        evidence
            .extra
            .union(&IntBranchEvidence::diagnostic_callable_paths(ty));
        evidence
    }

    fn with_diagnostic_selection(mut self, ty: &Type) -> Self {
        if *ty == Type::int() {
            self.extra.established = true;
        } else if matches!(ty, Type::Record(_) | Type::Function { .. })
            || nominal_arguments(ty).is_some()
        {
            // Keep exact tags on nominal selections. Witnessing their type
            // arguments here would let an impossible tag lend them to a join.
            self.diagnostic = Some(DiagnosticSelection::Written(Arc::new(ty.clone())));
        }
        self
    }

    pub(super) fn unwitnessed() -> Self {
        Self {
            missing: ResultRecovery::whole(true),
            ..Self::default()
        }
    }

    pub(super) fn constructor_payload(
        &self,
        constructor: AdtConstructor,
        index: usize,
        owner: &Type,
        payload: &Type,
    ) -> Self {
        if self.is_empty() {
            return Self::default();
        }
        let (identity, args) = nominal_arguments(owner).expect("resolved constructor owner");
        if self.missing.is_whole() && !self.extra.field(&nominal_owner(identity)).established {
            // A later selection does not restore an owner supplied only by
            // recovery, such as a nested ADT read from an invalid pattern.
            return Self::unwitnessed();
        }
        if args.is_empty() {
            return Self::default();
        }
        // Read evidence only for the nominal parameters used by this slot.
        // Fixed parts come from the declaration, even if the input failed.
        let evidence =
            IntBranchEvidence::from_template(&payload_template(constructor, index), &|i| {
                let mut observed = IntBranchEvidence::default();
                if let Some(actual) = args.get(i) {
                    self.field(&nominal_argument(identity, i))
                        .observe(actual, &mut observed);
                }
                observed
            });
        evidence.for_reported_type(payload)
    }

    pub(super) fn has_independent_selection(&self) -> bool {
        !self.extra.is_empty() || self.diagnostic.is_some()
    }

    pub(super) fn is_empty(&self) -> bool {
        !self.missing.has_recovery() && self.extra.is_empty() && self.diagnostic.is_none()
    }

    fn from_fields(fields: impl IntoIterator<Item = (String, Self)>) -> Self {
        let mut missing = Vec::new();
        let mut extra = BTreeMap::new();
        let mut diagnostic = BTreeMap::new();
        for (name, field) in fields {
            if !field.extra.is_empty() {
                extra.insert(name.clone(), field.extra);
            }
            if let Some(selection) = field.diagnostic {
                diagnostic.insert(name.clone(), selection);
            }
            if field.missing.has_recovery() {
                missing.push((name, field.missing));
            }
        }
        Self {
            missing: ResultRecovery::record(missing),
            extra: IntBranchEvidence::new(false, extra),
            diagnostic: (!diagnostic.is_empty())
                .then(|| DiagnosticSelection::Fields(Arc::new(diagnostic))),
        }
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
    pub(super) fn bind(&mut self, binding: &Binding, evidence: OperandEvidence) {
        if !evidence.is_empty() {
            self.bindings.insert(binding.identity.clone(), evidence);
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

    pub(super) fn project_callable_binding_result(
        &mut self,
        node: NodeId,
        binding: &Binding,
        arity: usize,
        variadic: bool,
    ) {
        let result = self.bindings.get(&binding.identity).map_or_else(
            OperandEvidence::default,
            |evidence| {
                evidence.field(&function_child(
                    arity,
                    variadic,
                    arity + usize::from(variadic),
                ))
            },
        );
        self.record(node, result);
    }

    pub(super) fn project_diagnostic_callable_result(
        &mut self,
        node: NodeId,
        binding: &Binding,
    ) -> bool {
        let Some(evidence) = self.bindings.get(&binding.identity) else {
            return false;
        };
        let selected = if let Some(Type::Function { return_type, .. }) = evidence.written_type() {
            OperandEvidence::diagnostic_pattern_payload(return_type)
        } else {
            let result = evidence.extra.field(DIAGNOSTIC_CALL_RESULT);
            if result.is_empty() {
                return false;
            }
            result.for_reported_type(&Type::Unknown)
        };
        self.record(node, selected);
        true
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
        written: Option<crate::call_resolution::generic::FixedRefusedResult<'_>>,
    ) {
        let mut evidence = IntBranchEvidence::default();
        if let Some(ty) = written.as_ref().and_then(|written| written.operand_type) {
            evidence.observe(ty, &ResultRecovery::default());
        }
        let mut projected = evidence.for_reported_type(reported);
        if *reported == Type::Unknown
            && let Some(ty) = written.and_then(|written| written.selection_type)
        {
            projected
                .extra
                .union(&IntBranchEvidence::diagnostic_callable_paths(ty));
            projected.diagnostic = Some(DiagnosticSelection::Written(Arc::new(ty.clone())));
        }
        self.record(node, projected);
    }

    pub(super) fn has_extra_result(&self, node: NodeId) -> bool {
        self.expressions
            .get(&node)
            .is_some_and(OperandEvidence::has_independent_selection)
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
        self.record(node, OperandEvidence::from_fields(fields));
    }

    // An expected record shape may be reported even when a field failed
    // assignment. Keep the evidence from checking its actual input.
    pub(super) fn retain_reported_shape(&mut self, node: NodeId, actual: &Type, reported: &Type) {
        if actual != reported && has_int_evidence_paths(reported) {
            let operand = self.expression(node);
            let mut evidence = IntBranchEvidence::default();
            operand.observe(actual, &mut evidence);
            let mut projected = evidence.for_reported_type(reported);
            projected.diagnostic = operand.diagnostic;
            self.record(node, projected);
        }
    }

    pub(super) fn record_constructed_type(
        &mut self,
        node: NodeId,
        reported: &Type,
        arguments: &[IntBranchEvidence],
    ) {
        let (identity, args) = nominal_arguments(reported).expect("constructed nominal type");
        let empty = IntBranchEvidence::default();
        // The constructor establishes the owner; only the projected payload
        // witnesses (not expected type arguments) establish its arguments.
        self.record(
            node,
            OperandEvidence::from_fields(args.iter().enumerate().map(|(index, ty)| {
                let evidence = arguments.get(index).unwrap_or(&empty).for_reported_type(ty);
                (nominal_argument(identity, index), evidence)
            })),
        );
    }

    pub(super) fn observe_constructor_payload(
        &self,
        node: NodeId,
        actual: &Type,
        constructor: AdtConstructor,
        index: usize,
        arguments: &mut [IntBranchEvidence],
    ) {
        if arguments.is_empty() || !has_int_evidence_paths(actual) {
            return;
        }
        let template = payload_template(constructor, index);
        if let Type::InferenceSlot(index) = template {
            self.observe_result(node, actual, &mut arguments[index]);
        } else {
            let mut evidence = IntBranchEvidence::default();
            self.observe_result(node, actual, &mut evidence);
            evidence.contribute_template(&template, arguments);
        }
    }

    pub(super) fn project_result_success(
        &mut self,
        node: NodeId,
        inner: NodeId,
        actual: Option<&Type>,
        reported: &Type,
    ) {
        let operand = self.expression(inner);
        let mut selected = operand.field(&nominal_argument(Type::COMPILER_RESULT_IDENTITY, 0));
        if let Some((success, _)) = operand
            .written_type()
            .and_then(adt::propagation_result_parts)
        {
            selected = selected.with_diagnostic_selection(success);
        }
        if actual == Some(reported) {
            self.record(node, selected);
        } else {
            let mut evidence = selected.extra;
            if let Some(actual) = actual {
                evidence.observe(actual, &selected.missing);
            }
            let mut projected = evidence.for_reported_type(reported);
            projected.diagnostic = selected.diagnostic;
            self.record(node, projected);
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
                self.expression(base).record_field(field)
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
                && evidence.is_some_and(|evidence| evidence.extra.established))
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

/// For each selectable path, some input must independently establish Int.
/// Absence of missing evidence in a branch is not enough: the branch may
/// have a different field type or may not contain the field at all.
#[derive(Clone, Default)]
pub(super) struct IntBranchEvidence {
    // At a result path this witnesses Int. A nominal owner key uses
    // the same bit to witness the declaration's identity.
    established: bool,
    fields: Option<Arc<WitnessFields>>,
}

// Only diagnostic-only callable results use this step. Ordinary function
// evidence is keyed by the admitted signature's arity and parameter positions.
const DIAGNOSTIC_CALL_RESULT: &str = "<diagnostic call result>";

impl IntBranchEvidence {
    fn diagnostic_callable_paths(ty: &Type) -> Self {
        let mut fields = BTreeMap::new();
        match ty {
            Type::Function { return_type, .. } => {
                let result = Self::observe_type(
                    return_type,
                    &ResultRecovery::default(),
                    &mut HashMap::new(),
                    true,
                );
                if !result.is_empty() {
                    fields.insert(DIAGNOSTIC_CALL_RESULT.into(), result);
                }
            }
            Type::Record(children) => {
                for (name, child) in children {
                    fields
                        .entry(name.clone())
                        .or_insert_with(|| Self::diagnostic_callable_paths(child));
                }
                fields.retain(|_, evidence| !evidence.is_empty());
            }
            _ => {}
        }
        Self::new(false, fields)
    }

    fn new(established: bool, fields: BTreeMap<String, Self>) -> Self {
        Self {
            established,
            fields: (!fields.is_empty()).then(|| Arc::new(fields)),
        }
    }

    fn is_empty(&self) -> bool {
        !self.established && self.fields.is_none()
    }

    fn field(&self, name: &str) -> Self {
        self.fields
            .as_ref()
            .and_then(|fields| fields.get(name))
            .cloned()
            .unwrap_or_default()
    }

    fn union(&mut self, other: &Self) {
        self.established |= other.established;
        let Some(right) = &other.fields else { return };
        match &self.fields {
            None => self.fields = Some(right.clone()),
            Some(left) if !Arc::ptr_eq(left, right) => {
                self.fields = Some(Self::union_fields(left, right, &mut HashMap::new()));
            }
            _ => {}
        }
    }

    fn union_fields(
        left: &Arc<WitnessFields>,
        right: &Arc<WitnessFields>,
        joined: &mut HashMap<WitnessPair, Arc<WitnessFields>>,
    ) -> Arc<WitnessFields> {
        if Arc::ptr_eq(left, right) {
            return left.clone();
        }
        let key = (Arc::as_ptr(left), Arc::as_ptr(right));
        if let Some(fields) = joined.get(&key) {
            return fields.clone();
        }
        let mut fields = left.as_ref().clone();
        for (name, rhs) in right.iter() {
            let Some(lhs) = fields.get_mut(name) else {
                fields.insert(name.clone(), rhs.clone());
                continue;
            };
            lhs.established |= rhs.established;
            match (&lhs.fields, &rhs.fields) {
                (Some(a), Some(b)) => lhs.fields = Some(Self::union_fields(a, b, joined)),
                (None, Some(b)) => lhs.fields = Some(b.clone()),
                _ => {}
            }
        }
        let fields = Arc::new(fields);
        joined.insert(key, fields.clone());
        fields
    }

    fn observe(&mut self, actual: &Type, missing: &ResultRecovery) {
        if *actual == Type::int() && !missing.is_whole() {
            self.established = true;
        } else {
            let observed = Self::observe_type(actual, missing, &mut HashMap::new(), false);
            self.union(&observed);
        }
    }

    fn observe_type<'a>(
        actual: &'a Type,
        missing: &ResultRecovery,
        clean: &mut HashMap<(&'a str, *const Type), Self>,
        diagnostic_callable: bool,
    ) -> Self {
        if missing.is_whole() {
            return Self::default();
        }
        if *actual == Type::int() {
            return Self::new(true, BTreeMap::new());
        }
        // Named type arguments share storage. Reuse a clean subtree even
        // when it occurs at more than one argument path in this value.
        let key = nominal_arguments(actual)
            .filter(|(_, args)| !args.is_empty() && !missing.has_recovery())
            .map(|(identity, args)| (identity, args.as_ptr()));
        if let Some(observed) = key.and_then(|key| clean.get(&key)) {
            return observed.clone();
        }
        let mut result = Self::new(
            false,
            Self::observe_fields(actual, missing, clean, diagnostic_callable),
        );
        if let Some((identity, _)) = nominal_arguments(actual) {
            result.observe_owner(identity);
        }
        if let Some(key) = key {
            clean.insert(key, result.clone());
        }
        result
    }

    fn observe_fields<'a>(
        actual: &'a Type,
        missing: &ResultRecovery,
        clean: &mut HashMap<(&'a str, *const Type), Self>,
        diagnostic_callable: bool,
    ) -> WitnessFields {
        let mut fields = BTreeMap::new();
        let mut seen = std::collections::HashSet::new();
        visit_selectable_children(actual, |name, ty| {
            if (!matches!(actual, Type::Record(_)) || seen.insert(name.to_string()))
                && has_int_evidence_paths(ty)
            {
                let field =
                    Self::observe_type(ty, &missing.field(name), clean, diagnostic_callable);
                if !field.is_empty() {
                    fields.insert(name.to_string(), field);
                }
            }
        });
        if diagnostic_callable
            && let Type::Function {
                params, variadic, ..
            } = actual
        {
            let arity = params.len();
            let variadic = variadic.is_some();
            let name = function_child(arity, variadic, arity + usize::from(variadic));
            if let Some(result) = fields.get(&name) {
                fields.insert(DIAGNOSTIC_CALL_RESULT.into(), result.clone());
            }
        }
        fields
    }

    fn observe_owner(&mut self, identity: &str) {
        let fields = self.fields.get_or_insert_with(Default::default);
        Arc::make_mut(fields)
            .entry(nominal_owner(identity))
            .or_default()
            .established = true;
    }

    /// Project each independently witnessed payload path onto the parameter
    /// it constrains. The template is finite, even for recursive ADTs.
    fn contribute_template(&self, template: &Type, arguments: &mut [Self]) {
        if self.is_empty() {
            return;
        }
        if let Type::InferenceSlot(index) = template {
            arguments[*index].union(self);
        } else {
            visit_selectable_children(template, |name, child| {
                self.field(name).contribute_template(child, arguments);
            });
        }
    }

    fn from_template(template: &Type, parameter: &impl Fn(usize) -> Self) -> Self {
        if let Type::InferenceSlot(index) = template {
            return parameter(*index);
        }
        let mut fields = BTreeMap::new();
        visit_selectable_children(template, |name, child| {
            let evidence = Self::from_template(child, parameter);
            if !evidence.is_empty() {
                fields.entry(name.to_string()).or_insert(evidence);
            }
        });
        let mut observed = Self::new(*template == Type::int(), fields);
        if !observed.established
            && let Some((identity, _)) = nominal_arguments(template)
        {
            observed.observe_owner(identity);
        }
        observed
    }

    fn for_reported_type(&self, reported: &Type) -> OperandEvidence {
        self.project_type(reported, &mut HashMap::new())
    }

    fn project_type<'a>(
        &self,
        reported: &'a Type,
        projected: &mut HashMap<ReportedProjection<'a>, OperandEvidence>,
    ) -> OperandEvidence {
        if *reported == Type::int() {
            return if self.established {
                OperandEvidence::default()
            } else {
                OperandEvidence::unwitnessed()
            };
        }
        if let Some((identity, args)) = nominal_arguments(reported) {
            if !self.field(&nominal_owner(identity)).established {
                return OperandEvidence::unwitnessed();
            }
            if args.is_empty() {
                return OperandEvidence::default();
            }
            let key = (
                identity,
                args.as_ptr(),
                self.fields.as_ref().map(Arc::as_ptr),
            );
            if let Some(evidence) = projected.get(&key) {
                return evidence.clone();
            }
            let evidence = self.project_fields(reported, projected);
            projected.insert(key, evidence.clone());
            evidence
        } else if matches!(reported, Type::Record(_) | Type::Function { .. }) {
            self.project_fields(reported, projected)
        } else if *reported == Type::Unknown {
            // A subsequent lexical read can fill this hole. Keep its origin
            // (notably the unwitnessed success of Err) across that completion.
            OperandEvidence {
                missing: ResultRecovery::whole(true),
                extra: self.clone(),
                diagnostic: None,
            }
        } else {
            OperandEvidence::default()
        }
    }

    fn project_fields<'a>(
        &self,
        reported: &'a Type,
        projected: &mut HashMap<ReportedProjection<'a>, OperandEvidence>,
    ) -> OperandEvidence {
        let mut evidence = Vec::new();
        let mut seen = std::collections::HashSet::new();
        visit_selectable_children(reported, |name, ty| {
            if !matches!(reported, Type::Record(_)) || seen.insert(name.to_string()) {
                let selected = self.field(name).project_type(ty, projected);
                if !selected.is_empty() {
                    evidence.push((name.to_string(), selected));
                }
            }
        });
        OperandEvidence::from_fields(evidence)
    }
}

// A projection cache is local to one reported type and immutable witness.
type WitnessFields = BTreeMap<String, IntBranchEvidence>;
type WitnessPair = (*const WitnessFields, *const WitnessFields);
type ReportedProjection<'a> = (&'a str, *const Type, Option<*const WitnessFields>);
