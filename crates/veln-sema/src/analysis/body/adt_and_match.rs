use super::control_flow_results::ControlFlowResultJoin;
use super::*;
use crate::adt::descriptors::AdtPayloadField;
use crate::adt::registry::{AdtRegistry, VariantDeclarationOrder};
use std::collections::HashSet;
use std::sync::Arc;

#[cfg(test)]
fn record_refined_match_coverage_work(units: usize) {
    refined_match_coverage_work::record(units);
}

#[cfg(not(test))]
fn record_refined_match_coverage_work(_units: usize) {}

#[cfg(test)]
fn record_refined_match_slots_allocated(slots: usize) {
    refined_match_coverage_work::record_slots_allocated(slots);
}

#[cfg(not(test))]
fn record_refined_match_slots_allocated(_slots: usize) {}

#[cfg(test)]
fn record_refined_match_slots_released(slots: usize) {
    refined_match_coverage_work::record_slots_released(slots);
}

#[cfg(not(test))]
fn record_refined_match_slots_released(_slots: usize) {}

#[cfg(test)]
fn record_refined_match_label_clone() {
    refined_match_coverage_work::record_label_clone();
}

#[cfg(not(test))]
fn record_refined_match_label_clone() {}

#[cfg(test)]
fn record_refined_match_diagnostic_render() {
    refined_match_diagnostic_work::record_render();
}

#[cfg(not(test))]
fn record_refined_match_diagnostic_render() {}

#[cfg(test)]
fn record_refined_match_diagnostic_retained_bytes(bytes: usize) {
    refined_match_diagnostic_work::record_retained_bytes(bytes);
}

#[cfg(not(test))]
fn record_refined_match_diagnostic_retained_bytes(_bytes: usize) {}

#[cfg(test)]
fn record_refined_match_refinement_variants(variants: usize) {
    refined_match_diagnostic_work::record_refinement_variants(variants);
}

#[cfg(not(test))]
fn record_refined_match_refinement_variants(_variants: usize) {}

#[cfg(test)]
fn retain_refined_match_refinement_variants(variants: usize) {
    refined_match_diagnostic_work::retain_refinement_variants(variants);
}

#[cfg(not(test))]
fn retain_refined_match_refinement_variants(_variants: usize) {}

#[cfg(test)]
fn release_refined_match_refinement_variants(variants: usize) {
    refined_match_diagnostic_work::release_refinement_variants(variants);
}

#[cfg(not(test))]
fn release_refined_match_refinement_variants(_variants: usize) {}

#[cfg(test)]
fn retain_refined_match_domain_handle() {
    refined_match_diagnostic_work::retain_domain_handle();
}

#[cfg(not(test))]
fn retain_refined_match_domain_handle() {}

#[cfg(test)]
fn release_refined_match_domain_handle() {
    refined_match_diagnostic_work::release_domain_handle();
}

#[cfg(not(test))]
fn release_refined_match_domain_handle() {}

#[cfg(test)]
fn retain_refined_match_diagnostic_bytes(bytes: usize) {
    refined_match_diagnostic_work::retain_diagnostic_bytes(bytes);
}

#[cfg(not(test))]
fn retain_refined_match_diagnostic_bytes(_bytes: usize) {}

#[cfg(test)]
fn release_refined_match_diagnostic_bytes(bytes: usize) {
    refined_match_diagnostic_work::release_diagnostic_bytes(bytes);
}

#[cfg(not(test))]
fn release_refined_match_diagnostic_bytes(_bytes: usize) {}

#[cfg(test)]
pub(crate) fn reset_refined_match_coverage_work() {
    refined_match_coverage_work::reset();
}

#[cfg(test)]
pub(crate) fn take_refined_match_coverage_work() -> RefinedMatchCoverageWork {
    refined_match_coverage_work::take()
}

#[cfg(test)]
#[derive(Clone, Copy, Debug)]
pub(crate) struct RefinedMatchCoverageWork {
    pub(crate) units: usize,
    pub(crate) initialized_slots: usize,
    pub(crate) peak_retained_slots: usize,
    pub(crate) cloned_labels: usize,
}

#[cfg(test)]
pub(crate) fn reset_refined_match_diagnostic_work() {
    refined_match_diagnostic_work::reset();
}

#[cfg(test)]
pub(crate) fn take_refined_match_diagnostic_work() -> RefinedMatchDiagnosticWork {
    refined_match_diagnostic_work::take()
}

#[cfg(test)]
#[derive(Clone, Copy, Debug)]
pub(crate) struct RefinedMatchDiagnosticWork {
    pub(crate) renders: usize,
    pub(crate) retained_bytes: usize,
    pub(crate) refinement_variants: usize,
    pub(crate) peak_cached_diagnostic_bytes: usize,
    pub(crate) peak_retained_refinement_variants: usize,
    pub(crate) peak_shared_domain_handles: usize,
}

struct RefinedMatchCoverage {
    domain: Arc<RefinedMatchDomainFacts>,
    covered: HashMap<usize, SourceSpan>,
    covered_order: Vec<usize>,
    remaining_count: usize,
    preceding_catch_all: Option<SourceSpan>,
    reports_refined_diagnostics: bool,
    diagnostic_source: RefinedMatchDiagnosticSource,
    diagnostic_facts: std::sync::OnceLock<RefinedMatchDiagnosticFacts>,
}

pub(super) struct RefinedMatchDomainFacts {
    declaration_order: Arc<VariantDeclarationOrder>,
    variants: Arc<[String]>,
    ranks: HashSet<usize>,
    owned_variant_slots: usize,
}

#[derive(Default)]
pub(super) struct RefinedMatchDomainCache {
    entries: HashMap<RefinedMatchDomainKey, Arc<RefinedMatchDomainFacts>>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
enum RefinedMatchDomainKey {
    BaseDeclarationOrder(usize),
    RefinementVariants(usize),
}

impl RefinedMatchDomainCache {
    fn get(&self, key: RefinedMatchDomainKey) -> Option<&Arc<RefinedMatchDomainFacts>> {
        self.entries.get(&key)
    }

    fn insert(&mut self, key: RefinedMatchDomainKey, domain: Arc<RefinedMatchDomainFacts>) {
        let previous_capacity = self.entries.capacity();
        self.entries.insert(key, domain);
        record_refined_match_slots_allocated(
            self.entries.capacity().saturating_sub(previous_capacity),
        );
    }
}

impl Drop for RefinedMatchDomainCache {
    fn drop(&mut self) {
        record_refined_match_slots_released(self.entries.capacity());
    }
}

struct RefinedMatchDiagnosticSource {
    scrutinee_type: Type,
    scrutinee_span: SourceSpan,
    adt_declaration_span: Option<SourceSpan>,
}

struct RefinedMatchDiagnosticFacts {
    scrutinee_type: JsonValue,
    refinement_source_message: DiagnosticText,
    scrutinee_span: SourceSpan,
    adt_declaration_message: DiagnosticText,
    adt_declaration_span: Option<SourceSpan>,
    cached_bytes: usize,
}

enum RefinedMatchCoverageSlot {
    Remaining,
    Covered,
}

struct RefinedMatchArmPlan {
    arm_type: Type,
    materialized_refinement_variants: usize,
    coverage: RefinedMatchArmCoverage,
}

struct MatchArmScope {
    saved_bindings: usize,
    saved_invalid_binding_recoveries: usize,
    saved_alias_refinement_frames: usize,
    saved_stable_place_refinement_frames: usize,
}

#[derive(Clone, Copy)]
enum StableMatchPlace {
    AliasGroup(usize),
    StablePlace(usize),
}

enum RefinedMatchArmCoverage {
    Constructor {
        variant: String,
        variant_rank: usize,
        variant_span: SourceSpan,
        classification: RefinedConstructorClassification,
    },
    CatchAll {
        classification: RefinedCatchAllClassification,
    },
}

enum RefinedConstructorClassification {
    Covering,
    Impossible,
    Redundant,
}

enum RefinedCatchAllClassification {
    Covering,
    Redundant,
}

impl RefinedMatchCoverage {
    fn new(
        scrutinee: &Expr,
        scrutinee_type: &Type,
        domain: Arc<RefinedMatchDomainFacts>,
        adts: &AdtRegistry,
    ) -> Option<Self> {
        retain_refined_match_domain_handle();
        let remaining_count = domain.variants.len();
        Some(Self {
            domain,
            covered: HashMap::new(),
            covered_order: Vec::new(),
            remaining_count,
            preceding_catch_all: None,
            reports_refined_diagnostics: matches!(scrutinee_type, Type::VariantRefinement { .. }),
            diagnostic_source: RefinedMatchDiagnosticSource {
                scrutinee_type: scrutinee_type.clone(),
                scrutinee_span: scrutinee.span.clone(),
                adt_declaration_span: adts.declaration_span_for_type(scrutinee_type).cloned(),
            },
            diagnostic_facts: std::sync::OnceLock::new(),
        })
    }

    fn rank(&self, variant: &str) -> Option<usize> {
        record_refined_match_coverage_work(1);
        self.domain.declaration_order.rank(variant)
    }

    fn slot(&self, rank: usize) -> Option<&RefinedMatchCoverageSlot> {
        record_refined_match_coverage_work(1);
        if !self.domain.ranks.contains(&rank) {
            return None;
        }
        Some(
            if self.preceding_catch_all.is_some() || self.covered.contains_key(&rank) {
                &RefinedMatchCoverageSlot::Covered
            } else {
                &RefinedMatchCoverageSlot::Remaining
            },
        )
    }

    fn remaining_variants(&self) -> Vec<String> {
        self.domain
            .variants
            .iter()
            .filter(|variant| {
                record_refined_match_coverage_work(1);
                let rank = self
                    .domain
                    .declaration_order
                    .rank(variant)
                    .expect("domain variant rank");
                !self.covered.contains_key(&rank)
            })
            .cloned()
            .collect()
    }

    fn first_missing_case(&self) -> Option<String> {
        if self.preceding_catch_all.is_some() {
            return None;
        }
        self.domain.variants.iter().find_map(|variant| {
            record_refined_match_coverage_work(1);
            let rank = self
                .domain
                .declaration_order
                .rank(variant)
                .expect("domain variant rank");
            (!self.covered.contains_key(&rank)).then(|| {
                record_refined_match_label_clone();
                self.domain
                    .declaration_order
                    .coverage_case(rank)
                    .expect("refined match rank belongs to its ADT")
                    .to_string()
            })
        })
    }

    fn proving_arms(&self) -> Vec<(String, SourceSpan)> {
        self.covered_order
            .iter()
            .map(|rank| {
                record_refined_match_coverage_work(1);
                let span = self
                    .covered
                    .get(rank)
                    .expect("covered order contains only covered refined variants");
                record_refined_match_label_clone();
                (
                    self.domain
                        .declaration_order
                        .coverage_case(*rank)
                        .expect("refined match rank belongs to its ADT")
                        .to_string(),
                    span.clone(),
                )
            })
            .collect()
    }

    fn cover_rank(&mut self, rank: usize, span: SourceSpan) {
        let previous_map_capacity = self.covered.capacity();
        self.covered.insert(rank, span);
        record_refined_match_slots_allocated(
            self.covered
                .capacity()
                .saturating_sub(previous_map_capacity),
        );
        let previous_capacity = self.covered_order.capacity();
        self.covered_order.push(rank);
        record_refined_match_slots_allocated(
            self.covered_order
                .capacity()
                .saturating_sub(previous_capacity),
        );
    }

    fn diagnostic_facts(&self) -> &RefinedMatchDiagnosticFacts {
        self.diagnostic_facts
            .get_or_init(|| RefinedMatchDiagnosticFacts::new(&self.diagnostic_source))
    }
}

impl Drop for RefinedMatchCoverage {
    fn drop(&mut self) {
        record_refined_match_slots_released(
            self.covered.capacity() + self.covered_order.capacity(),
        );
        release_refined_match_domain_handle();
    }
}

impl Drop for RefinedMatchDomainFacts {
    fn drop(&mut self) {
        record_refined_match_slots_released(self.ranks.capacity() + self.owned_variant_slots);
        release_refined_match_domain_handle();
    }
}

impl Drop for RefinedMatchDiagnosticFacts {
    fn drop(&mut self) {
        release_refined_match_diagnostic_bytes(self.cached_bytes);
    }
}

impl RefinedMatchDiagnosticFacts {
    fn new(source: &RefinedMatchDiagnosticSource) -> Self {
        record_refined_match_diagnostic_render();
        let rendered_type = DiagnosticText::from(source.scrutinee_type.render());
        record_refined_match_diagnostic_retained_bytes(rendered_type.as_str().len());
        let base_name = refined_base_name(&source.scrutinee_type).to_string();
        let cached_bytes = rendered_type.as_str().len() + base_name.len();
        retain_refined_match_diagnostic_bytes(cached_bytes);
        let scrutinee_type = JsonValue::shared(JsonValue::text(rendered_type.clone()));
        Self {
            scrutinee_type,
            refinement_source_message: DiagnosticText::parts([
                DiagnosticText::from("The feasible match domain is `"),
                rendered_type,
                DiagnosticText::from("`."),
            ]),
            scrutinee_span: source.scrutinee_span.clone(),
            adt_declaration_message: DiagnosticText::from(format!(
                "The selected ADT is `{base_name}`."
            )),
            adt_declaration_span: source.adt_declaration_span.clone(),
            cached_bytes,
        }
    }
}

mod constructors;
mod lists;
mod match_checking;
mod refined_arms;
mod stable_places;

struct RefinedMatchDomain<'a> {
    result_facts: &'a crate::types::EffectExpressionResultFacts,
    operand_evidence: super::divisor_operand_types::OperandEvidence,
    failed_input: bool,
    ty: &'a Type,
    stable_place: Option<StableMatchPlace>,
}

fn refined_base_name(ty: &Type) -> &str {
    match ty {
        Type::VariantRefinement { name, .. } => name,
        _ => "unknown",
    }
}

fn render_match_pattern(pattern: &Pattern) -> String {
    match &pattern.kind {
        PatternKind::Wildcard => "_".to_string(),
        PatternKind::Binding(name) => name.clone(),
        PatternKind::StringLiteral(value) => format!("{value:?}"),
        PatternKind::IntLiteral(value) => value.clone(),
        PatternKind::FloatLiteral { spelling, .. } => spelling.clone(),
        PatternKind::BoolLiteral(value) => value.to_string(),
        PatternKind::Unit => "()".to_string(),
        PatternKind::Record(fields) => {
            let fields = fields
                .iter()
                .map(|field| format!("{}: {}", field.name, render_match_pattern(&field.pattern)))
                .collect::<Vec<_>>()
                .join(", ");
            format!("{{{fields}}}")
        }
        PatternKind::Constructor { name, args, .. } => {
            let name = name.join("::");
            if args.is_empty() {
                name
            } else {
                let args = args
                    .iter()
                    .map(render_match_pattern)
                    .collect::<Vec<_>>()
                    .join(", ");
                format!("{name}({args})")
            }
        }
    }
}

#[cfg(test)]
mod refined_match_coverage_work {
    use std::cell::Cell;

    use super::RefinedMatchCoverageWork;

    thread_local! {
        static WORK: Cell<usize> = const { Cell::new(0) };
        static INITIALIZED_SLOTS: Cell<usize> = const { Cell::new(0) };
        static RETAINED_SLOTS: Cell<usize> = const { Cell::new(0) };
        static PEAK_RETAINED_SLOTS: Cell<usize> = const { Cell::new(0) };
        static CLONED_LABELS: Cell<usize> = const { Cell::new(0) };
    }

    pub(super) fn record(units: usize) {
        WORK.set(WORK.get() + units);
    }

    pub(super) fn record_slots_allocated(slots: usize) {
        INITIALIZED_SLOTS.set(INITIALIZED_SLOTS.get() + slots);
        let retained = RETAINED_SLOTS.get() + slots;
        RETAINED_SLOTS.set(retained);
        PEAK_RETAINED_SLOTS.set(PEAK_RETAINED_SLOTS.get().max(retained));
    }

    pub(super) fn record_slots_released(slots: usize) {
        RETAINED_SLOTS.set(RETAINED_SLOTS.get() - slots);
    }

    pub(super) fn record_label_clone() {
        CLONED_LABELS.set(CLONED_LABELS.get() + 1);
    }

    pub(super) fn reset() {
        WORK.set(0);
        INITIALIZED_SLOTS.set(0);
        RETAINED_SLOTS.set(0);
        PEAK_RETAINED_SLOTS.set(0);
        CLONED_LABELS.set(0);
    }

    pub(super) fn take() -> RefinedMatchCoverageWork {
        assert_eq!(RETAINED_SLOTS.get(), 0, "refined match slots leaked");
        RefinedMatchCoverageWork {
            units: WORK.replace(0),
            initialized_slots: INITIALIZED_SLOTS.replace(0),
            peak_retained_slots: PEAK_RETAINED_SLOTS.replace(0),
            cloned_labels: CLONED_LABELS.replace(0),
        }
    }
}

#[cfg(test)]
mod refined_match_diagnostic_work {
    use std::cell::Cell;

    use super::RefinedMatchDiagnosticWork;

    thread_local! {
        static RENDERS: Cell<usize> = const { Cell::new(0) };
        static RETAINED_BYTES: Cell<usize> = const { Cell::new(0) };
        static REFINEMENT_VARIANTS: Cell<usize> = const { Cell::new(0) };
        static CACHED_DIAGNOSTIC_BYTES: Cell<usize> = const { Cell::new(0) };
        static PEAK_CACHED_DIAGNOSTIC_BYTES: Cell<usize> = const { Cell::new(0) };
        static RETAINED_REFINEMENT_VARIANTS: Cell<usize> = const { Cell::new(0) };
        static PEAK_RETAINED_REFINEMENT_VARIANTS: Cell<usize> = const { Cell::new(0) };
        static SHARED_DOMAIN_HANDLES: Cell<usize> = const { Cell::new(0) };
        static PEAK_SHARED_DOMAIN_HANDLES: Cell<usize> = const { Cell::new(0) };
    }

    pub(super) fn record_render() {
        RENDERS.set(RENDERS.get() + 1);
    }

    pub(super) fn record_retained_bytes(bytes: usize) {
        RETAINED_BYTES.set(RETAINED_BYTES.get() + bytes);
    }

    pub(super) fn record_refinement_variants(variants: usize) {
        REFINEMENT_VARIANTS.set(REFINEMENT_VARIANTS.get() + variants);
    }

    pub(super) fn retain_refinement_variants(variants: usize) {
        let retained = RETAINED_REFINEMENT_VARIANTS.get() + variants;
        RETAINED_REFINEMENT_VARIANTS.set(retained);
        PEAK_RETAINED_REFINEMENT_VARIANTS
            .set(PEAK_RETAINED_REFINEMENT_VARIANTS.get().max(retained));
    }

    pub(super) fn release_refinement_variants(variants: usize) {
        RETAINED_REFINEMENT_VARIANTS.set(RETAINED_REFINEMENT_VARIANTS.get() - variants);
    }

    pub(super) fn retain_domain_handle() {
        let retained = SHARED_DOMAIN_HANDLES.get() + 1;
        SHARED_DOMAIN_HANDLES.set(retained);
        PEAK_SHARED_DOMAIN_HANDLES.set(PEAK_SHARED_DOMAIN_HANDLES.get().max(retained));
    }

    pub(super) fn release_domain_handle() {
        SHARED_DOMAIN_HANDLES.set(SHARED_DOMAIN_HANDLES.get() - 1);
    }

    pub(super) fn retain_diagnostic_bytes(bytes: usize) {
        let retained = CACHED_DIAGNOSTIC_BYTES.get() + bytes;
        CACHED_DIAGNOSTIC_BYTES.set(retained);
        PEAK_CACHED_DIAGNOSTIC_BYTES.set(PEAK_CACHED_DIAGNOSTIC_BYTES.get().max(retained));
    }

    pub(super) fn release_diagnostic_bytes(bytes: usize) {
        CACHED_DIAGNOSTIC_BYTES.set(CACHED_DIAGNOSTIC_BYTES.get() - bytes);
    }

    pub(super) fn reset() {
        RENDERS.set(0);
        RETAINED_BYTES.set(0);
        REFINEMENT_VARIANTS.set(0);
        CACHED_DIAGNOSTIC_BYTES.set(0);
        PEAK_CACHED_DIAGNOSTIC_BYTES.set(0);
        RETAINED_REFINEMENT_VARIANTS.set(0);
        PEAK_RETAINED_REFINEMENT_VARIANTS.set(0);
        SHARED_DOMAIN_HANDLES.set(0);
        PEAK_SHARED_DOMAIN_HANDLES.set(0);
    }

    pub(super) fn take() -> RefinedMatchDiagnosticWork {
        assert_eq!(
            CACHED_DIAGNOSTIC_BYTES.get(),
            0,
            "refined match diagnostic cache leaked"
        );
        assert_eq!(
            RETAINED_REFINEMENT_VARIANTS.get(),
            0,
            "refined match refinement storage leaked"
        );
        assert_eq!(
            SHARED_DOMAIN_HANDLES.get(),
            0,
            "refined match domain handle leaked"
        );
        RefinedMatchDiagnosticWork {
            renders: RENDERS.replace(0),
            retained_bytes: RETAINED_BYTES.replace(0),
            refinement_variants: REFINEMENT_VARIANTS.replace(0),
            peak_cached_diagnostic_bytes: PEAK_CACHED_DIAGNOSTIC_BYTES.replace(0),
            peak_retained_refinement_variants: PEAK_RETAINED_REFINEMENT_VARIANTS.replace(0),
            peak_shared_domain_handles: PEAK_SHARED_DOMAIN_HANDLES.replace(0),
        }
    }
}
