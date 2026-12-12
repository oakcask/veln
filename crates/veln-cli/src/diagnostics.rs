use std::fs;
use std::io::{self, Write};

use veln_diagnostics::{Diagnostic, DiagnosticEnvelope, JsonValue, Severity, ToolInfo};
use veln_syntax::ParseDiagnostic;

pub(crate) fn has_error(diagnostics: &[Diagnostic]) -> bool {
    diagnostics
        .iter()
        .any(|diagnostic| diagnostic.severity == Severity::Error)
}

pub(crate) fn print_parse_diagnostic_human(diagnostic: &ParseDiagnostic) {
    if let Some(span) = &diagnostic.span {
        eprintln!(
            "{}:{}:{}: error[{}]: {}",
            span.file.as_str(),
            span.start.line,
            span.start.column,
            diagnostic.id,
            diagnostic.message
        );
    } else {
        eprintln!("error[{}]: {}", diagnostic.id, diagnostic.message);
    }
    for (message, span) in &diagnostic.related {
        eprintln!(
            "{}:{}:{}: note: {}",
            span.file.as_str(),
            span.start.line,
            span.start.column,
            message
        );
    }
}

pub(crate) fn print_human(envelope: &DiagnosticEnvelope) {
    if envelope.diagnostics.is_empty() {
        println!("ok");
        return;
    }

    for diagnostic in &envelope.diagnostics {
        for line in diagnostic_human_lines(diagnostic) {
            println!("{line}");
        }
    }
}

pub(crate) fn print_human_stderr(envelope: &DiagnosticEnvelope) -> Result<(), String> {
    let mut stderr = io::stderr();
    for diagnostic in &envelope.diagnostics {
        for line in diagnostic_human_lines(diagnostic) {
            writeln!(stderr, "{line}").map_err(|error| error.to_string())?;
        }
    }
    Ok(())
}

pub(crate) fn write_harness_source_diagnostic_artifact(
    diagnostics: &[Diagnostic],
) -> Result<(), String> {
    let Some(path) = std::env::var_os("VELN_HARNESS_SOURCE_DIAGNOSTICS") else {
        return Ok(());
    };
    let envelope = DiagnosticEnvelope::new(tool_info(), diagnostics.to_vec());
    fs::write(path, envelope.to_json()).map_err(|error| error.to_string())
}

pub(crate) fn harness_source_diagnostic_artifact_requested() -> bool {
    std::env::var_os("VELN_HARNESS_SOURCE_DIAGNOSTICS").is_some()
}

pub(crate) fn tool_info() -> ToolInfo {
    ToolInfo::new("veln", env!("CARGO_PKG_VERSION"))
}

fn diagnostic_human_lines(diagnostic: &Diagnostic) -> Vec<String> {
    let mut lines = Vec::new();
    if let Some(span) = &diagnostic.span {
        lines.push(format!(
            "{}:{}:{}: {}[{}]: {}",
            span.file.as_str(),
            span.start.line,
            span.start.column,
            diagnostic.severity.as_str(),
            diagnostic.id,
            diagnostic.message
        ));
    } else {
        lines.push(format!(
            "{}[{}]: {}",
            diagnostic.severity.as_str(),
            diagnostic.id,
            diagnostic.message
        ));
    }

    lines.extend(diagnostic.related.iter().filter_map(related_human_line));
    lines
}

fn related_human_line(related: &JsonValue) -> Option<String> {
    let JsonValue::Object(entries) = related else {
        return None;
    };
    let message = object_string(entries, "message")?;
    let span = object_value(entries, "span").and_then(span_json_human_prefix);
    Some(match span {
        Some(span) => format!("  note: {span}: {message}"),
        None => format!("  note: {message}"),
    })
}

fn span_json_human_prefix(value: &JsonValue) -> Option<String> {
    let JsonValue::Object(entries) = value else {
        return None;
    };
    let file = object_string(entries, "file")?;
    let start = object_value(entries, "start")?;
    let JsonValue::Object(start_entries) = start else {
        return None;
    };
    let line = object_number(start_entries, "line")?;
    let column = object_number(start_entries, "column")?;
    Some(format!("{file}:{line}:{column}"))
}

fn object_value<'a>(entries: &'a [(String, JsonValue)], key: &str) -> Option<&'a JsonValue> {
    entries
        .iter()
        .find_map(|(entry_key, value)| (entry_key == key).then_some(value))
}

fn object_string(entries: &[(String, JsonValue)], key: &str) -> Option<String> {
    object_value(entries, key)?.as_text().map(str::to_string)
}

fn object_number(entries: &[(String, JsonValue)], key: &str) -> Option<i64> {
    match object_value(entries, key)? {
        JsonValue::Number(value) => Some(*value),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use veln_analysis::parse_diagnostic_to_envelope;
    use veln_diagnostics::{DiagnosticKind, Severity};
    use veln_source::{LineCol, SourcePath, SourceSpan};
    use veln_syntax::{ParseDiagnostic, Recovery, RecoveryStrategy, UnexpectedToken};

    use super::*;

    #[test]
    fn parse_diagnostic_envelope_preserves_recovery_details() {
        let diagnostic = ParseDiagnostic {
            related: Vec::new(),
            id: "parse.expected_item",
            message: "expected a function or test declaration".to_string(),
            span: Some(span("main.veln", 2, 3)),
            parser_context: "module",
            unexpected: UnexpectedToken {
                kind: "At".to_string(),
                text: "@".to_string(),
            },
            expected: vec!["fn", "test"],
            recovery: Recovery {
                strategy: RecoveryStrategy::SynchronizeToAnchor,
                anchor: Some("fn".to_string()),
                dropped_token_count: 2,
            },
            repair_candidates: Vec::new(),
        };

        let converted = parse_diagnostic_to_envelope(&diagnostic);

        assert_eq!(converted.id, "parse.expected_item");
        assert_eq!(converted.severity, Severity::Error);
        assert_eq!(converted.kind, DiagnosticKind::Parse);
        assert_eq!(converted.message, "expected a function or test declaration");
        assert_eq!(converted.span, Some(span("main.veln", 2, 3)));
        assert_eq!(
            converted.details.to_json(),
            concat!(
                "{\"phase\":\"parse\",\"node_id\":null,\"parser_context\":\"module\",",
                "\"unexpected\":{\"kind\":\"At\",\"text\":\"@\"},",
                "\"expected\":[\"fn\",\"test\"],",
                "\"recovery\":{\"strategy\":\"synchronize_to_anchor\",",
                "\"anchor\":\"fn\",\"dropped_token_count\":2}}"
            )
        );
        assert!(converted.related.is_empty());
    }

    #[test]
    fn parse_diagnostic_envelope_uses_contract_kind_for_contract_predicates() {
        let diagnostic = ParseDiagnostic {
            related: Vec::new(),
            id: "parse.contract_predicate",
            message: "unsupported contract predicate syntax".to_string(),
            span: None,
            parser_context: "contract_predicate",
            unexpected: UnexpectedToken {
                kind: "LBracket".to_string(),
                text: "[".to_string(),
            },
            expected: vec!["contract predicate"],
            recovery: Recovery {
                strategy: RecoveryStrategy::None,
                anchor: None,
                dropped_token_count: 0,
            },
            repair_candidates: Vec::new(),
        };

        let converted = parse_diagnostic_to_envelope(&diagnostic);

        assert_eq!(converted.kind, DiagnosticKind::Contract);
        assert_eq!(converted.severity, Severity::Error);
        assert_eq!(converted.span, None);
        assert!(
            converted
                .details
                .to_json()
                .contains("\"parser_context\":\"contract_predicate\"")
        );
        assert!(converted.details.to_json().contains(concat!(
            "\"recovery\":{\"strategy\":\"none\",",
            "\"anchor\":null,\"dropped_token_count\":0}"
        )));
    }

    #[test]
    fn human_incomplete_call_fact_keeps_repair_in_a_related_note() {
        let mut diagnostic = Diagnostic::new(
            "type.call_inference_incomplete",
            Severity::Error,
            DiagnosticKind::Type,
            "call instance contains an unresolved type",
            Some(span("main.veln", 2, 3)),
            JsonValue::object([("phase", JsonValue::string("type_check"))]),
        );
        diagnostic.related.push(JsonValue::object([
            ("kind", JsonValue::string("repair")),
            (
                "message",
                JsonValue::string("Supply complete argument or result type context."),
            ),
        ]));
        assert_eq!(
            diagnostic_human_lines(&diagnostic),
            [
                "main.veln:2:3: error[type.call_inference_incomplete]: call instance contains an unresolved type",
                "  note: Supply complete argument or result type context.",
            ]
        );
    }

    #[test]
    fn human_core_completion_failure_keeps_explanation_in_a_related_note() {
        let mut diagnostic = Diagnostic::new(
            "core.type_incomplete",
            Severity::Error,
            DiagnosticKind::Type,
            "type is unresolved at the checked-core boundary",
            Some(span("main.veln", 2, 3)),
            JsonValue::object(Vec::<(String, JsonValue)>::new()),
        );
        diagnostic.related.push(JsonValue::object([
            ("kind", JsonValue::string("completion_boundary")),
            (
                "message",
                JsonValue::string("Type checking must complete this type before IR lowering."),
            ),
        ]));
        assert_eq!(
            diagnostic_human_lines(&diagnostic),
            [
                "main.veln:2:3: error[core.type_incomplete]: type is unresolved at the checked-core boundary",
                "  note: Type checking must complete this type before IR lowering.",
            ]
        );
    }

    #[test]
    fn human_diagnostic_output_keeps_cause_in_related_note() {
        let mut diagnostic = Diagnostic::new(
            "effect.missing_public",
            Severity::Error,
            DiagnosticKind::Effect,
            "public function uses undeclared effect `stdio`",
            Some(span("main.veln", 1, 1)),
            JsonValue::object(Vec::<(String, JsonValue)>::new()),
        );
        diagnostic.related.push(JsonValue::object([
            ("kind", JsonValue::string("effect_provenance")),
            (
                "message",
                JsonValue::string("Call to `stdio::println` requires this effect."),
            ),
            ("span", span_json("main.veln", 2, 3)),
        ]));

        assert_eq!(
            diagnostic_human_lines(&diagnostic),
            vec![
                "main.veln:1:1: error[effect.missing_public]: public function uses undeclared effect `stdio`",
                "  note: main.veln:2:3: Call to `stdio::println` requires this effect.",
            ]
        );
    }

    #[test]
    fn human_diagnostic_output_handles_missing_spans_and_malformed_related_notes() {
        let mut diagnostic = Diagnostic::new(
            "project.discovery",
            Severity::Error,
            DiagnosticKind::Doc,
            "no input files were discovered",
            None,
            JsonValue::object(Vec::<(String, JsonValue)>::new()),
        );
        diagnostic.related = malformed_related_notes();

        assert_eq!(
            diagnostic_human_lines(&diagnostic),
            vec![
                "error[project.discovery]: no input files were discovered",
                "  note: Add a source file or pass an explicit target.",
                "  note: Malformed span is ignored.",
                "  note: Malformed start is ignored.",
                "  note: Malformed line is ignored.",
            ]
        );
    }

    #[test]
    fn human_diagnostic_output_preserves_invalid_standard_symbol_case_boundary() {
        let diagnostic = invalid_standard_symbol_case_diagnostic();

        assert_eq!(
            diagnostic_human_lines(&diagnostic),
            vec![
                "error[toolchain.invalid_symbol_case]: compiler-provided function `BadAdapter` from `compiler_adapter` must start with an ASCII lowercase letter",
            ]
        );
        assert!(!diagnostic.id.contains("name.invalid_case"));
    }

    #[test]
    fn json_diagnostic_output_preserves_invalid_standard_symbol_case_details() {
        let envelope = veln_diagnostics::DiagnosticEnvelope::new(
            tool_info(),
            vec![invalid_standard_symbol_case_diagnostic()],
        );

        assert_eq!(
            envelope.to_json(),
            concat!(
                "{\"schema_version\":1,\"tool\":{\"name\":\"veln\",\"version\":\"",
                env!("CARGO_PKG_VERSION"),
                "\"},\"status\":\"error\",",
                "\"diagnostics\":[{\"id\":\"toolchain.invalid_symbol_case\",",
                "\"severity\":\"error\",\"kind\":\"toolchain\",",
                "\"message\":\"compiler-provided function `BadAdapter` from `compiler_adapter` ",
                "must start with an ASCII lowercase letter\",",
                "\"span\":null,",
                "\"details\":{\"provider\":\"compiler_adapter\",\"name\":\"BadAdapter\",",
                "\"name_class\":\"function\",\"required_initial\":\"ascii_lowercase\"},",
                "\"related\":[]}],",
                "\"summary\":{\"diagnostic_count\":1,\"by_severity\":{\"error\":1},",
                "\"by_kind\":{\"toolchain\":1}}}"
            )
        );
    }

    fn malformed_related_notes() -> Vec<JsonValue> {
        vec![
            JsonValue::String("not an object".to_string()),
            JsonValue::object([(
                "message",
                JsonValue::string("Add a source file or pass an explicit target."),
            )]),
            JsonValue::object([
                ("message", JsonValue::string("Malformed span is ignored.")),
                ("span", JsonValue::String("not a span".to_string())),
            ]),
            JsonValue::object([
                ("message", JsonValue::string("Malformed start is ignored.")),
                (
                    "span",
                    JsonValue::object([
                        ("file", JsonValue::string("main.veln")),
                        ("start", JsonValue::String("not a point".to_string())),
                    ]),
                ),
            ]),
            JsonValue::object([
                ("message", JsonValue::string("Malformed line is ignored.")),
                (
                    "span",
                    JsonValue::object([
                        ("file", JsonValue::string("main.veln")),
                        (
                            "start",
                            JsonValue::object([
                                ("line", JsonValue::string("one")),
                                ("column", JsonValue::Number(1)),
                            ]),
                        ),
                    ]),
                ),
            ]),
        ]
    }

    fn span(file: &str, line: usize, column: usize) -> SourceSpan {
        SourceSpan {
            file: SourcePath::new(file),
            start: LineCol {
                line,
                column,
                offset: 0,
            },
            end: LineCol {
                line,
                column,
                offset: 0,
            },
            generated_origin: None,
        }
    }

    fn span_json(file: &str, line: i64, column: i64) -> JsonValue {
        JsonValue::object([
            ("file", JsonValue::string(file)),
            (
                "start",
                JsonValue::object([
                    ("line", JsonValue::Number(line)),
                    ("column", JsonValue::Number(column)),
                    ("offset", JsonValue::Number(0)),
                ]),
            ),
            (
                "end",
                JsonValue::object([
                    ("line", JsonValue::Number(line)),
                    ("column", JsonValue::Number(column)),
                    ("offset", JsonValue::Number(0)),
                ]),
            ),
        ])
    }

    fn invalid_standard_symbol_case_diagnostic() -> Diagnostic {
        veln_diagnostics::toolchain_invalid_symbol_case_diagnostic(
            "compiler_adapter",
            "BadAdapter",
            veln_diagnostics::ToolchainSymbolNameClass::Function,
            veln_diagnostics::ToolchainSymbolNameFailureReason::InvalidCase,
        )
    }
}
