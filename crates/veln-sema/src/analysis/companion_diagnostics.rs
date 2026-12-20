use veln_diagnostics::{Diagnostic, DiagnosticKind, JsonValue, Severity};
use veln_source::SourceSpan;

use crate::diagnostics::span_json;
use crate::types::{CompanionAccessTarget, EffectSignature, HandlerSignature};

const COMPANION_TARGET_MODULE: &str = "companion_target_module";

pub(super) enum PrivateTarget<'a> {
    Effect(&'a EffectSignature),
    Handler(&'a HandlerSignature),
}

pub(super) fn private_companion_target_diagnostic(
    node_id: String,
    boundary: &'static str,
    written_path: &str,
    target: PrivateTarget<'_>,
    access: &CompanionAccessTarget,
    span: SourceSpan,
) -> Diagnostic {
    let (kind, qualified_name, module_name) = match target {
        PrivateTarget::Effect(effect) => ("effect", &effect.qualified_name, &effect.module_name),
        PrivateTarget::Handler(handler) => {
            ("handler", &handler.qualified_name, &handler.module_name)
        }
    };
    let module_name = module_name.as_deref().unwrap_or_default();
    let target_module = &access.target_module;
    let mut diagnostic = Diagnostic::new(
        format!("{kind}.private_companion_target"),
        Severity::Error,
        DiagnosticKind::Effect,
        format!(
            "private {kind} `{written_path}` belongs to `{module_name}` instead of companion target `{target_module}`"
        ),
        Some(span),
        JsonValue::object([
            ("phase".to_owned(), JsonValue::string("effect")),
            ("node_id".to_owned(), JsonValue::string(node_id)),
            ("boundary".to_owned(), JsonValue::string(boundary)),
            (kind.to_owned(), JsonValue::string(written_path)),
            (
                format!("resolved_{kind}"),
                JsonValue::string(qualified_name),
            ),
            (
                "companion_path".to_owned(),
                JsonValue::string(&access.companion_path),
            ),
            (
                COMPANION_TARGET_MODULE.to_owned(),
                JsonValue::string(target_module),
            ),
            (format!("{kind}_module"), JsonValue::string(module_name)),
            (
                "reason".to_owned(),
                JsonValue::string("companion_target_mismatch"),
            ),
        ]),
    );
    diagnostic.related.push(JsonValue::object([
        ("kind", JsonValue::string("companion_target")),
        (
            "message",
            JsonValue::string(format!(
                "This test companion may access private {kind}s only from target module `{target_module}`."
            )),
        ),
        ("companion_path", JsonValue::string(&access.companion_path)),
        (COMPANION_TARGET_MODULE, JsonValue::string(target_module)),
    ]));
    if let PrivateTarget::Effect(effect) = target {
        diagnostic.related.push(JsonValue::object([
            ("kind", JsonValue::string("effect_declaration")),
            (
                "message",
                JsonValue::string(format!(
                    "Private effect `{qualified_name}` is declared here."
                )),
            ),
            ("effect", JsonValue::string(qualified_name)),
            ("span", span_json(&effect.span)),
        ]));
    }
    diagnostic
}
