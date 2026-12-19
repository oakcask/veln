use veln_ast::{ContractKind, Expr};
use veln_diagnostics::{Diagnostic, DiagnosticKind, JsonValue, Severity, source_span_to_json};
use veln_source::SourceSpan;

use crate::adt::descriptors::{AdtConstructor, AdtVariantKind};
use crate::contracts::contract_kind_text;
use crate::semantic_model::EffectUse;

pub(crate) struct ConstructorArityMismatch {
    pub reason: &'static str,
    pub diagnostic: Diagnostic,
}

pub(crate) fn constructor_arity_mismatch(
    expr: &Expr,
    constructor: AdtConstructor<'_>,
    actual_count: usize,
) -> Option<ConstructorArityMismatch> {
    let expected_count = constructor.variant.payload_fields.len();
    if actual_count == expected_count {
        return None;
    }
    let reason = match constructor.variant.kind {
        AdtVariantKind::OptionSome | AdtVariantKind::OptionNone => {
            "option_constructor_arity_mismatch"
        }
        AdtVariantKind::ResultOk | AdtVariantKind::ResultErr => "result_constructor_arity_mismatch",
        AdtVariantKind::ListNil | AdtVariantKind::ListCons | AdtVariantKind::Source => {
            "constructor_arity_mismatch"
        }
    };
    let diagnostic = Diagnostic::new(
        format!("core.{reason}"),
        Severity::Error,
        DiagnosticKind::Type,
        format!(
            "{} constructor expects {expected_count} argument, but got {actual_count}",
            constructor.descriptor.diagnostic_name
        ),
        Some(expr.span.clone()),
        JsonValue::object([
            ("phase", JsonValue::string("core_lowering")),
            ("node_id", JsonValue::string(expr.node_id.display("expr"))),
            ("reason", JsonValue::string(reason)),
            (
                "facts",
                JsonValue::object([
                    (
                        "expected_argument_count",
                        JsonValue::Number(expected_count as i64),
                    ),
                    (
                        "actual_argument_count",
                        JsonValue::Number(actual_count as i64),
                    ),
                ]),
            ),
        ]),
    );
    Some(ConstructorArityMismatch { reason, diagnostic })
}

pub(crate) fn span_json(span: &SourceSpan) -> JsonValue {
    source_span_to_json(span)
}

pub(crate) fn type_details(
    node_id: String,
    expected_type: impl Into<String>,
    actual_type: impl Into<String>,
    expected_type_source: &'static str,
    actual_type_source: &'static str,
    constraint: &'static str,
    origin_node_ids: impl IntoIterator<Item = String>,
) -> JsonValue {
    JsonValue::object([
        ("phase", JsonValue::string("type")),
        ("node_id", JsonValue::string(node_id)),
        ("expected_type", JsonValue::string(expected_type)),
        ("actual_type", JsonValue::string(actual_type)),
        (
            "expected_type_source",
            JsonValue::string(expected_type_source),
        ),
        ("actual_type_source", JsonValue::string(actual_type_source)),
        ("constraint", JsonValue::string(constraint)),
        (
            "origin_node_ids",
            JsonValue::array(origin_node_ids.into_iter().map(JsonValue::string)),
        ),
    ])
}

pub(crate) fn effect_details(node_id: String, boundary: &'static str) -> JsonValue {
    JsonValue::object([
        ("phase", JsonValue::string("effect")),
        ("node_id", JsonValue::string(node_id)),
        ("effect", JsonValue::string("unknown")),
        ("boundary", JsonValue::string(boundary)),
        ("declared_effects", JsonValue::array([])),
        ("inferred_effects", JsonValue::array([])),
        ("provenance", JsonValue::array([])),
        ("provenance_truncated", JsonValue::Bool(false)),
    ])
}

pub(crate) fn handler_details(
    node_id: String,
    boundary: &'static str,
    handler: impl Into<String>,
    handled_effect: impl Into<String>,
    operation: Option<&str>,
    reason: &'static str,
) -> JsonValue {
    JsonValue::object([
        ("phase", JsonValue::string("effect")),
        ("node_id", JsonValue::string(node_id)),
        ("boundary", JsonValue::string(boundary)),
        ("handler", JsonValue::string(handler)),
        ("handled_effect", JsonValue::string(handled_effect)),
        (
            "operation",
            operation.map_or(JsonValue::Null, JsonValue::string),
        ),
        ("reason", JsonValue::string(reason)),
    ])
}

pub(crate) fn module_details(
    node_id: String,
    field: &'static str,
    expected_owner: &'static str,
    observed_owner: &'static str,
) -> JsonValue {
    JsonValue::object([
        ("phase", JsonValue::string("module")),
        ("node_id", JsonValue::string(node_id)),
        ("field", JsonValue::string(field)),
        ("expected_owner", JsonValue::string(expected_owner)),
        ("observed_owner", JsonValue::string(observed_owner)),
    ])
}

#[allow(clippy::too_many_arguments)]
pub(crate) fn effect_missing_public_details(
    node_id: String,
    boundary_symbol: &str,
    boundary_span: &SourceSpan,
    effect: &str,
    boundary: &'static str,
    declared_effects: &[String],
    inferred_effects: &[String],
    provenance: &[EffectUse],
    provenance_truncated: bool,
    omitted_path_count: usize,
) -> JsonValue {
    JsonValue::object([
        ("phase", JsonValue::string("effect")),
        ("node_id", JsonValue::string(node_id.clone())),
        ("effect", JsonValue::string(effect)),
        ("boundary", JsonValue::string(boundary)),
        ("declared_effects", string_array(declared_effects)),
        ("inferred_effects", string_array(inferred_effects)),
        ("provenance", effect_provenance_summary(provenance)),
        (
            "provenance_truncated",
            JsonValue::Bool(provenance_truncated),
        ),
        (
            "provenance_paths",
            effect_provenance_paths(
                &node_id,
                boundary_symbol,
                boundary_span,
                effect,
                boundary,
                provenance,
                provenance_truncated,
                omitted_path_count,
            ),
        ),
    ])
}

fn string_array(values: &[String]) -> JsonValue {
    JsonValue::array(values.iter().cloned().map(JsonValue::string))
}

fn effect_provenance_summary(provenance: &[EffectUse]) -> JsonValue {
    JsonValue::array(provenance.iter().map(|effect_use| {
        JsonValue::object([
            (
                "node_id",
                JsonValue::string(effect_use.node_id.display("call")),
            ),
            ("kind", JsonValue::string(effect_use.kind)),
            ("symbol", JsonValue::string(effect_use.symbol.clone())),
        ])
    }))
}

#[allow(clippy::too_many_arguments)]
fn effect_provenance_paths(
    node_id: &str,
    boundary_symbol: &str,
    boundary_span: &SourceSpan,
    effect: &str,
    boundary: &'static str,
    provenance: &[EffectUse],
    provenance_truncated: bool,
    omitted_path_count: usize,
) -> JsonValue {
    JsonValue::array(provenance.iter().enumerate().map(|(index, effect_use)| {
        JsonValue::object([
            ("effect", JsonValue::string(effect)),
            (
                "entries",
                JsonValue::array([
                    effect_boundary_provenance_entry(
                        node_id,
                        boundary_symbol,
                        boundary_span,
                        boundary,
                    ),
                    effect_use_provenance_entry(effect_use),
                ]),
            ),
            ("truncated", JsonValue::Bool(provenance_truncated)),
            ("hidden_frame_count", JsonValue::Number(0)),
            (
                "omitted_path_count",
                JsonValue::Number(if index == 0 {
                    omitted_path_count as i64
                } else {
                    0
                }),
            ),
        ])
    }))
}

fn effect_boundary_provenance_entry(
    node_id: &str,
    boundary_symbol: &str,
    boundary_span: &SourceSpan,
    boundary: &'static str,
) -> JsonValue {
    JsonValue::object([
        (
            "kind",
            JsonValue::string(match boundary {
                "test_declaration" => "test_boundary",
                _ => "public_boundary",
            }),
        ),
        ("node_id", JsonValue::string(node_id.to_string())),
        ("symbol", JsonValue::string(boundary_symbol)),
        ("span", span_json(boundary_span)),
    ])
}

fn effect_use_provenance_entry(effect_use: &EffectUse) -> JsonValue {
    JsonValue::object([
        ("kind", JsonValue::string(effect_use.kind)),
        (
            "node_id",
            JsonValue::string(effect_use.node_id.display("call")),
        ),
        ("symbol", JsonValue::string(effect_use.symbol.clone())),
        ("span", span_json(&effect_use.span)),
    ])
}

#[allow(clippy::too_many_arguments)]
pub(crate) fn contract_details(
    node_id: String,
    kind: ContractKind,
    predicate_text: &str,
    validation_status: &'static str,
    obligation_status: &'static str,
    reason: &'static str,
    runtime_required: bool,
    referenced_bindings: Vec<JsonValue>,
) -> JsonValue {
    JsonValue::object([
        ("phase", JsonValue::string("contract")),
        ("node_id", JsonValue::string(node_id)),
        ("clause", JsonValue::string(contract_kind_text(kind))),
        ("predicate_text", JsonValue::string(predicate_text)),
        ("validation_status", JsonValue::string(validation_status)),
        ("obligation_status", JsonValue::string(obligation_status)),
        ("reason", JsonValue::string(reason)),
        (
            "blame",
            JsonValue::string(match kind {
                ContractKind::Require => "caller",
                ContractKind::Ensure => "implementation",
                ContractKind::Invariant => "caller_or_implementation",
            }),
        ),
        ("runtime_required", JsonValue::Bool(runtime_required)),
        ("referenced_bindings", JsonValue::array(referenced_bindings)),
    ])
}
