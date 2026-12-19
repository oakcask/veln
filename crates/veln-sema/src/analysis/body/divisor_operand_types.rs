use std::sync::{Arc, OnceLock};

use super::*;
use crate::adt::{descriptors::AdtConstructor, registry::AdtRegistry};
use crate::semantic_model::{BindingIdentity, ResultRecovery};

mod branch_witnesses;
mod evidence_fields;
mod evidence_paths;
mod selection_agreement;

pub(super) use branch_witnesses::IntBranchEvidence;

use evidence_paths::{
    function_child, has_int_evidence_paths, nominal_argument, nominal_arguments, nominal_owner,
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

// Written results survive lexical saves and diagnostic projections. They
// never enter `extra`, which tracks evidence from the ordinary type.
#[derive(Clone)]
pub(super) enum DiagnosticSelection {
    Written(Arc<Type>),
    Fields(Arc<DiagnosticFields>),
    Payloads(Arc<DiagnosticPayloads>),
    // A partial ordinary Result can still need its written success type.
    // This projection is for `?`, not evidence of an actual `Ok` tag.
    ResultSuccess(Arc<Self>),
    // Keep a disagreement through nested joins, without witnessing a type.
    Conflict,
}

pub(super) struct DiagnosticFields {
    entries: evidence_fields::EvidenceFields<DiagnosticSelection>,
    independently_typed: OnceLock<bool>,
}

// Exact selections belong to a value's payload, not to the inferred type
// parameter. Two payloads using the same parameter can have different tags.
pub(super) struct DiagnosticPayloads {
    owner: String,
    tag: String,
    selections: BTreeMap<usize, DiagnosticPayload>,
    independently_typed: OnceLock<bool>,
}

#[derive(Clone)]
struct DiagnosticPayload {
    parameter: usize,
    selection: DiagnosticSelection,
}

impl DiagnosticSelection {
    pub(super) fn written_type(&self) -> Option<&Type> {
        match self {
            Self::Written(ty) => Some(ty),
            _ => None,
        }
    }

    pub(super) fn field(&self, name: &str) -> Option<&Self> {
        match self {
            Self::Fields(fields) => fields.entries.get(name),
            Self::Conflict => Some(self),
            _ => None,
        }
    }

    pub(super) fn payload(
        &self,
        owner: &Type,
        constructor: AdtConstructor,
        index: usize,
    ) -> Option<&Self> {
        match self {
            Self::Payloads(payloads)
                if nominal_arguments(owner).is_some_and(|(owner, _)| owner == payloads.owner)
                    && constructor.variant.name == payloads.tag =>
            {
                payloads
                    .selections
                    .get(&index)
                    .map(|payload| &payload.selection)
            }
            Self::Conflict => Some(self),
            _ => None,
        }
    }

    fn compiler_ok_payload(&self, actual: &Type) -> Option<&Self> {
        // `actual` is a compiler Result or a hole left by the ordinary join.
        // In either case only the compiler Ok can supply this payload.
        match self {
            Self::Conflict => return Some(self),
            Self::ResultSuccess(success) => return Some(success),
            _ => {}
        }
        let Self::Payloads(payloads) = self else {
            return None;
        };
        if payloads.owner != Type::COMPILER_RESULT_IDENTITY
            || payloads.tag != "Ok"
            || !tag_is_possible(actual, "Ok")
        {
            return None;
        }
        payloads
            .selections
            .get(&0)
            .map(|payload| &payload.selection)
    }
}

fn tag_is_possible(ty: &Type, tag: &str) -> bool {
    !matches!(ty, Type::VariantRefinement { variants, .. }
        if !variants.iter().any(|variant| variant == tag))
}

impl DiagnosticPayloads {
    fn with_selections(
        &self,
        mut select: impl FnMut(usize, &DiagnosticPayload) -> Option<DiagnosticSelection>,
    ) -> Option<DiagnosticSelection> {
        let selections: BTreeMap<_, _> = self
            .selections
            .iter()
            .filter_map(|(&index, payload)| {
                let selection = select(index, payload)?;
                let parameter = payload.parameter;
                Some((
                    index,
                    DiagnosticPayload {
                        parameter,
                        selection,
                    },
                ))
            })
            .collect();
        (!selections.is_empty()).then(|| {
            DiagnosticSelection::Payloads(Arc::new(Self {
                owner: self.owner.clone(),
                tag: self.tag.clone(),
                selections,
                independently_typed: OnceLock::new(),
            }))
        })
    }
}

pub(super) struct ConstructorOperandEvidence {
    arguments: Vec<IntBranchEvidence>,
    selections: BTreeMap<usize, DiagnosticPayload>,
}

impl ConstructorOperandEvidence {
    pub(super) fn new(parameters: usize) -> Self {
        Self {
            arguments: vec![IntBranchEvidence::default(); parameters],
            selections: BTreeMap::new(),
        }
    }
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
        self.diagnostic_selection()
            .and_then(DiagnosticSelection::written_type)
    }

    pub(super) fn diagnostic_selection(&self) -> Option<&DiagnosticSelection> {
        self.diagnostic.as_ref()
    }

    pub(super) fn record_field(&self, name: &str) -> Self {
        let mut selected = self.field(name);
        match &self.diagnostic {
            Some(DiagnosticSelection::Written(ty)) => {
                if let Some(ty) = ty.record_field(name) {
                    selected = selected.with_diagnostic_selection(ty);
                }
            }
            Some(selection) => {
                selected.diagnostic = selection.field(name).cloned();
            }
            None => {}
        }
        selected
    }

    pub(super) fn diagnostic_pattern_payload(ty: &Type) -> Self {
        Self::unwitnessed().with_diagnostic_selection(ty)
    }

    fn with_diagnostic_selection(mut self, ty: &Type) -> Self {
        self.diagnostic = Some(DiagnosticSelection::from_written(ty));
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
        // The whole pattern was checked against this written shape. Keep its
        // payload separate from the ordinary type, which can be a match hint.
        if let Some(written) = self.written_type()
            && let Some(selected) = adt::payload_type(written, constructor, index)
        {
            return Self::diagnostic_pattern_payload(&selected);
        }
        let (identity, args) = nominal_arguments(owner).expect("resolved constructor owner");
        if self.missing.is_whole() && !self.extra.field(&nominal_owner(identity)).established {
            // A later selection does not restore an owner supplied only by
            // recovery, such as a nested ADT read from an invalid pattern.
            return Self::unwitnessed();
        }
        let mut evidence = if args.is_empty() {
            Self::default()
        } else {
            // Read evidence only for the nominal parameters used by this slot.
            // Fixed parts come from the declaration, even if the input failed.
            IntBranchEvidence::from_template(&payload_template(constructor, index), &|i| {
                let mut observed = IntBranchEvidence::default();
                if let Some(actual) = args.get(i) {
                    self.field(&nominal_argument(identity, i))
                        .observe(actual, &mut observed);
                }
                observed
            })
            .for_reported_type(payload)
        };
        evidence.diagnostic = self
            .diagnostic_selection()
            .and_then(|selection| selection.payload(owner, constructor, index))
            .cloned();
        evidence
    }

    pub(super) fn has_selection(&self) -> bool {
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
            diagnostic: DiagnosticSelection::fields(diagnostic),
        }
    }

    fn observe(&self, actual: &Type, observed: &mut IntBranchEvidence) {
        observed.observe(actual, &self.missing);
        observed.union(&self.extra);
    }
}

#[derive(Default)]
pub(super) struct BranchOperandEvidence {
    integers: IntBranchEvidence,
    diagnostic: Option<DiagnosticSelection>,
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
                let mut result = evidence.field(&function_child(
                    arity,
                    variadic,
                    arity + usize::from(variadic),
                ));
                result.diagnostic = evidence
                    .diagnostic_selection()
                    .and_then(DiagnosticSelection::call_result);
                result
            },
        );
        self.record(node, result);
    }

    pub(super) fn project_diagnostic_callable_result(
        &mut self,
        node: NodeId,
        binding: &Binding,
        adts: &AdtRegistry,
    ) -> bool {
        let Some(selection) = self
            .bindings
            .get(&binding.identity)
            .and_then(OperandEvidence::diagnostic_selection)
            .and_then(DiagnosticSelection::call_result)
        else {
            return false;
        };
        let can_witness_divisor = selection.written_type().is_some_and(|ty| {
            crate::call_resolution::generic::can_supply_divisor_operand(ty, adts)
        });
        self.record(
            node,
            OperandEvidence {
                diagnostic: Some(selection),
                ..OperandEvidence::unwitnessed()
            },
        );
        can_witness_divisor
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

    pub(super) fn record_refused_call_result(&mut self, node: NodeId, written: Option<&Type>) {
        self.record(
            node,
            OperandEvidence {
                diagnostic: written.map(DiagnosticSelection::from_written),
                ..OperandEvidence::unwitnessed()
            },
        );
    }

    pub(super) fn has_extra_result(&self, node: NodeId, adts: &AdtRegistry) -> bool {
        self.expressions.get(&node).is_some_and(|evidence| {
            !evidence.extra.is_empty()
                || evidence
                    .diagnostic_selection()
                    .is_some_and(|selection| selection.independently_typed(adts))
        })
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

    pub(super) fn observe_branch_result(
        &self,
        node: NodeId,
        actual: &Type,
        evidence: &mut BranchOperandEvidence,
    ) {
        if let Some(operand) = self.expressions.get(&node) {
            operand.observe(actual, &mut evidence.integers);
            if let Some(selection) = operand.diagnostic_selection() {
                evidence.diagnostic = Some(match &evidence.diagnostic {
                    Some(previous) => previous.agree(selection),
                    None => selection.clone(),
                });
            }
        } else {
            evidence
                .integers
                .observe(actual, &ResultRecovery::default());
        }
    }

    pub(super) fn record_observed_result(
        &mut self,
        node: NodeId,
        reported: &Type,
        observed: BranchOperandEvidence,
    ) {
        let mut projected = observed.integers.for_reported_type(reported);
        if let Some(selection) = observed.diagnostic {
            projected.diagnostic =
                selection.for_branch_paths(&projected.missing, &observed.integers);
        }
        self.record(node, projected);
    }

    pub(super) fn record_fields(&mut self, node: NodeId, fields: Vec<(String, OperandEvidence)>) {
        self.record(node, OperandEvidence::from_fields(fields));
    }

    // An expected record shape may be reported even when a field failed
    // assignment. Keep the evidence from checking its actual input.
    pub(super) fn retain_contextual_record_shape(
        &mut self,
        node: NodeId,
        actual: &Type,
        reported: &Type,
    ) {
        if actual != reported && has_int_evidence_paths(reported) {
            let operand = self.expression(node);
            let mut evidence = IntBranchEvidence::default();
            operand.observe(actual, &mut evidence);
            let mut projected = evidence.for_contextual_record_type(reported);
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

    pub(super) fn record_adt_constructed_type(
        &mut self,
        node: NodeId,
        reported: &Type,
        constructor: AdtConstructor,
        evidence: ConstructorOperandEvidence,
    ) {
        self.record_constructed_type(node, reported, &evidence.arguments);
        if !evidence.selections.is_empty() {
            let (owner, _) = nominal_arguments(reported).expect("constructed nominal type");
            self.expressions.entry(node).or_default().diagnostic = Some(
                DiagnosticSelection::Payloads(Arc::new(DiagnosticPayloads {
                    owner: owner.to_owned(),
                    tag: constructor.variant.name.clone(),
                    selections: evidence.selections,
                    independently_typed: OnceLock::new(),
                })),
            );
        }
    }

    pub(super) fn observe_constructor_payload(
        &self,
        node: NodeId,
        actual: &Type,
        constructor: AdtConstructor,
        index: usize,
        constructor_evidence: &mut ConstructorOperandEvidence,
    ) {
        let arguments = &mut constructor_evidence.arguments;
        if arguments.is_empty() || !has_int_evidence_paths(actual) {
            return;
        }
        let template = payload_template(constructor, index);
        let operand = self.expression(node);
        if let Type::InferenceSlot(parameter) = template {
            operand.observe(actual, &mut arguments[parameter]);
            // The argument supplies the entire type of this payload. Keep its
            // exact diagnostic shape here, not in the merged type argument.
            if let Some(selection) = operand.diagnostic {
                constructor_evidence.selections.insert(
                    index,
                    DiagnosticPayload {
                        parameter,
                        selection,
                    },
                );
            }
        } else {
            let mut evidence = IntBranchEvidence::default();
            operand.observe(actual, &mut evidence);
            evidence.contribute_template(&template, arguments);
        }
    }

    pub(super) fn project_result_success(
        &mut self,
        node: NodeId,
        inner: NodeId,
        actual: &Type,
        reported: &Type,
    ) {
        let operand = self.expression(inner);
        let actual_success = adt::propagation_result_parts(actual).map(|(value, _)| value);
        let mut selected = operand.field(&nominal_argument(Type::COMPILER_RESULT_IDENTITY, 0));
        if actual_success.is_some() || *actual == Type::Unknown {
            selected.diagnostic = operand
                .diagnostic_selection()
                .and_then(|selection| selection.compiler_ok_payload(actual))
                .cloned();
        }
        if let Some((success, _)) = operand
            .written_type()
            .and_then(adt::propagation_result_parts)
        {
            selected = selected.with_diagnostic_selection(success);
        }
        if actual_success == Some(reported) {
            self.record(node, selected);
        } else {
            let mut evidence = selected.extra;
            if let Some(success) = actual_success {
                evidence.observe(success, &selected.missing);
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
        if evidence.is_some_and(|evidence| {
            evidence.extra.has_int_conflict()
                || matches!(
                    evidence.diagnostic_selection(),
                    Some(DiagnosticSelection::Conflict)
                )
        }) {
            return false;
        }
        (*ty == Type::int() && evidence.is_none_or(|evidence| !evidence.missing.has_recovery()))
            || ((*ty == Type::Unknown || *ty == Type::int())
                && evidence.is_some_and(|evidence| {
                    evidence.extra.established || evidence.written_type() == Some(&Type::int())
                }))
    }

    pub(super) fn is_resolved_bool(&self, expr: &Expr, ty: &Type) -> bool {
        *ty == Type::bool()
            && self
                .divisor_admission
                .operand_types
                .expressions
                .get(&expr.node_id)
                .is_none_or(|evidence| {
                    !evidence.missing.has_recovery() && !evidence.extra.has_int_conflict()
                })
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
