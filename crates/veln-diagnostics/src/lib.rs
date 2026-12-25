//! Stable diagnostic envelopes and detail payloads.

mod envelope;
mod json;
mod severity;
mod text;
mod toolchain;

pub use envelope::{Diagnostic, DiagnosticEnvelope, SCHEMA_VERSION, ToolInfo, diagnostic_to_json};
pub use json::{
    JsonValue, json_number_lexeme_end, parse_json_value, source_span_to_json, write_json_string,
};
pub use severity::{CheckStatus, DiagnosticKind, Severity};
pub use text::DiagnosticText;
pub use toolchain::{
    ToolchainSymbolNameClass, ToolchainSymbolNameFailureReason,
    toolchain_invalid_symbol_case_diagnostic,
};
