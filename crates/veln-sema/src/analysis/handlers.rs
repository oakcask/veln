use super::companion_diagnostics::{PrivateTarget, private_companion_target_diagnostic};
use super::*;
use crate::types::signatures::{
    EffectOperationSignature, EffectSignature, HandlerSignature, UserEffectPathResolution,
    synthetic_handler_clause_function_name,
};
use std::collections::{BTreeMap, BTreeSet};
use veln_ast::{HandlerDecl, HandlerOperationClauseDecl};
use veln_source::SourceSpan;

mod declarations;

pub(crate) use declarations::{HandlerAnalysis, check_handler_declarations};

fn declared_effect_diagnostics(
    handler: &HandlerDecl,
    environment: &TypeEnvironment,
) -> Vec<Diagnostic> {
    let Some(declared_effects) = &handler.effects else {
        return Vec::new();
    };
    declared_effects
        .iter()
        .enumerate()
        .filter(|(_, effect)| {
            !effect.starts_with("...")
                && !KNOWN_EFFECT_LABELS.contains(&effect.as_str())
                && !matches!(
                    environment.resolve_user_effect_path_in_owner(
                        &effect.split("::").map(str::to_string).collect::<Vec<_>>(),
                        handler.module_name.as_deref(),
                        handler.package_name.as_deref(),
                    ),
                    UserEffectPathResolution::Found(_)
                        | UserEffectPathResolution::QuarantinedImportTarget
                )
        })
        .map(|(index, effect)| {
            let segments = effect.split("::").map(str::to_string).collect::<Vec<_>>();
            match environment.resolve_user_effect_path_in_owner(
                &segments,
                handler.module_name.as_deref(),
                handler.package_name.as_deref(),
            ) {
                UserEffectPathResolution::PrivateCompanionTargetMismatch {
                    effect: signature,
                    access,
                } => private_companion_target_diagnostic(
                    handler.node_id.display("handler"),
                    "handler_declaration_effects",
                    effect,
                    PrivateTarget::Effect(signature),
                    access,
                    handler
                        .effect_spans
                        .as_ref()
                        .and_then(|spans| spans.get(index))
                        .cloned()
                        .unwrap_or_else(|| handler.span.clone()),
                ),
                UserEffectPathResolution::Found(_)
                | UserEffectPathResolution::QuarantinedImportTarget
                | UserEffectPathResolution::Missing => {
                    unknown_declared_effect_diagnostic(handler, effect, index)
                }
            }
        })
        .collect()
}

fn unknown_declared_effect_diagnostic(
    handler: &HandlerDecl,
    effect: &str,
    effect_index: usize,
) -> Diagnostic {
    let mut diagnostic = unknown_declared_effect_record(handler, effect, effect_index);
    diagnostic.related.push(JsonValue::object([
        ("kind", JsonValue::string("repair_hint")),
        (
            "message",
            JsonValue::string("Use a known effect label or remove the declaration."),
        ),
        ("span", span_json(&handler.span)),
    ]));
    diagnostic
}

fn unknown_declared_effect_record(
    handler: &HandlerDecl,
    effect: &str,
    effect_index: usize,
) -> Diagnostic {
    let declared_effects = handler
        .effects
        .as_ref()
        .expect("unknown effect diagnostics require a declared effects clause");
    Diagnostic::new(
        "effect.unknown",
        Severity::Error,
        DiagnosticKind::Effect,
        format!("declared effect `{effect}` is not known"),
        handler
            .effect_spans
            .as_ref()
            .and_then(|spans| spans.get(effect_index))
            .cloned()
            .or_else(|| Some(handler.span.clone())),
        JsonValue::object([
            ("phase", JsonValue::string("effect")),
            (
                "node_id",
                JsonValue::string(handler.node_id.display("handler")),
            ),
            ("effect", JsonValue::string(effect.to_string())),
            ("boundary", JsonValue::string("handler_declaration_effects")),
            (
                "declared_effects",
                JsonValue::array(declared_effects.iter().cloned().map(JsonValue::string)),
            ),
            (
                "known_effects",
                JsonValue::array(KNOWN_EFFECT_LABELS.iter().copied().map(JsonValue::string)),
            ),
        ]),
    )
}

fn unknown_effect_diagnostic(handler: &HandlerDecl, environment: &TypeEnvironment) -> Diagnostic {
    let mut diagnostic = Diagnostic::new(
        "handler.effect_unknown",
        Severity::Error,
        DiagnosticKind::Effect,
        format!(
            "handled effect `{}` is not known",
            handler.effect.join("::")
        ),
        Some(handler.effect_span.clone()),
        handler_details(
            handler.node_id.display("handler"),
            "handler_declaration",
            handler.name.clone().unwrap_or_default(),
            handler.effect.join("::"),
            None,
            "unknown_handled_effect",
        ),
    );
    for candidate in environment.visible_user_effects(handler.module_name.as_deref()) {
        diagnostic.related.push(JsonValue::object([
            ("kind", JsonValue::string("effect_declaration")),
            (
                "message",
                JsonValue::string(format!(
                    "Candidate effect `{}` is declared here.",
                    candidate.qualified_name
                )),
            ),
            (
                "effect",
                JsonValue::string(candidate.qualified_name.clone()),
            ),
            (
                "operations",
                JsonValue::array(
                    candidate
                        .operations
                        .iter()
                        .map(|operation| JsonValue::string(operation.name.clone())),
                ),
            ),
            ("span", span_json(&candidate.span)),
        ]));
    }
    diagnostic
}

fn duplicate_clause_diagnostics(
    handler: &HandlerDecl,
    signature: &HandlerSignature,
    effect: &EffectSignature,
) -> Vec<Diagnostic> {
    let mut diagnostics = Vec::new();
    let mut seen = BTreeMap::<String, SourceSpan>::new();
    for clause in &handler.operation_clauses {
        let Some(operation_name) = &clause.operation else {
            continue;
        };
        if let Some(first_span) = seen.get(operation_name) {
            let mut diagnostic = Diagnostic::new(
                "handler.duplicate_operation_clause",
                Severity::Error,
                DiagnosticKind::Effect,
                format!(
                    "handler `{}` declares operation `{operation_name}` more than once",
                    signature.qualified_name
                ),
                Some(clause.operation_span.clone()),
                clause_details(
                    clause.node_id.display("clause"),
                    signature,
                    effect,
                    Some(operation_name),
                    "duplicate_operation_clause",
                ),
            );
            diagnostic.related.push(JsonValue::object([
                ("kind", JsonValue::string("handler_operation_clause")),
                (
                    "message",
                    JsonValue::string(format!(
                        "The first clause for operation `{operation_name}` is here."
                    )),
                ),
                ("span", span_json(first_span)),
            ]));
            diagnostics.push(diagnostic);
        } else {
            seen.insert(operation_name.clone(), clause.operation_span.clone());
        }
    }
    diagnostics
}

fn missing_clause_diagnostics(
    handler: &HandlerDecl,
    signature: &HandlerSignature,
    effect: &EffectSignature,
) -> Vec<Diagnostic> {
    effect
        .operations
        .iter()
        .filter(|operation| {
            !signature
                .operation_clauses
                .iter()
                .any(|clause| clause.operation == operation.name)
        })
        .map(|operation| {
            let mut diagnostic = Diagnostic::new(
                "handler.missing_operation_clause",
                Severity::Error,
                DiagnosticKind::Effect,
                format!(
                    "handler `{}` does not declare operation `{}`",
                    signature.qualified_name, operation.name
                ),
                Some(handler.span.clone()),
                clause_details(
                    handler.node_id.display("handler"),
                    signature,
                    effect,
                    Some(&operation.name),
                    "missing_operation_clause",
                ),
            );
            diagnostic.related.push(JsonValue::object([
                ("kind", JsonValue::string("effect_operation")),
                (
                    "message",
                    JsonValue::string(format!("Operation `{}` is declared here.", operation.name)),
                ),
                ("span", span_json(&operation.name_span)),
            ]));
            diagnostic
        })
        .collect()
}

fn check_clause(
    handler: &HandlerDecl,
    clause: &HandlerOperationClauseDecl,
    signature: &HandlerSignature,
    effect: &EffectSignature,
    environment: &TypeEnvironment,
) -> HandlerAnalysis {
    let Some(operation_name) = &clause.operation else {
        return HandlerAnalysis::default();
    };
    let Some(operation) = effect
        .operations
        .iter()
        .find(|operation| operation.name == *operation_name)
    else {
        return HandlerAnalysis {
            diagnostics: vec![unknown_operation_diagnostic(
                clause,
                operation_name,
                signature,
                effect,
            )],
            ..HandlerAnalysis::default()
        };
    };

    let mut analysis =
        clause_body_analysis(handler, clause, operation, signature, effect, environment);
    let mut binding_diagnostics = clause_binding_diagnostics(clause, operation, signature, effect);
    binding_diagnostics.append(&mut analysis.diagnostics);
    analysis.diagnostics = binding_diagnostics;
    analysis
}

fn clause_binding_diagnostics(
    clause: &HandlerOperationClauseDecl,
    operation: &EffectOperationSignature,
    signature: &HandlerSignature,
    effect: &EffectSignature,
) -> Vec<Diagnostic> {
    let mut diagnostics = Vec::new();
    if clause.params.len() != operation.params.len() {
        diagnostics.push(Diagnostic::new(
            "handler.operation_clause_arity",
            Severity::Error,
            DiagnosticKind::Type,
            format!(
                "operation `{}` expects {} parameter bindings, but clause declares {}",
                operation.name,
                operation.params.len(),
                clause.params.len()
            ),
            Some(clause_parameter_span(clause)),
            clause_details(
                clause.node_id.display("clause"),
                signature,
                effect,
                Some(&operation.name),
                "operation_clause_arity",
            ),
        ));
    }
    let mut seen = BTreeSet::new();
    for param in &clause.params {
        if !seen.insert(param.name.clone()) {
            diagnostics.push(Diagnostic::new(
                "handler.duplicate_operation_binding",
                Severity::Error,
                DiagnosticKind::Name,
                format!("operation clause repeats binding `{}`", param.name),
                Some(param.span.clone()),
                clause_details(
                    param.node_id.display("param"),
                    signature,
                    effect,
                    Some(&operation.name),
                    "duplicate_operation_binding",
                ),
            ));
        }
    }
    diagnostics
}

fn clause_parameter_span(clause: &HandlerOperationClauseDecl) -> SourceSpan {
    clause.params.first().map_or_else(
        || clause.operation_span.clone(),
        |first| {
            let last = clause.params.last().unwrap_or(first);
            SourceSpan {
                file: first.span.file.clone(),
                start: first.span.start,
                end: last.span.end,
                generated_origin: None,
            }
        },
    )
}

fn clause_body_analysis(
    handler: &HandlerDecl,
    clause: &HandlerOperationClauseDecl,
    operation: &EffectOperationSignature,
    signature: &HandlerSignature,
    effect: &EffectSignature,
    environment: &TypeEnvironment,
) -> HandlerAnalysis {
    checked_clause_body(
        handler,
        clause,
        operation,
        signature,
        environment,
        |_| {},
        |checker| {
            let mut diagnostics = std::mem::take(&mut checker.diagnostics);
            diagnostics.extend(clause_effect_diagnostics(
                handler, clause, operation, signature, effect, checker,
            ));
            let mut checked_call_types = crate::semantic_model::CheckedCallTypes::new();
            if !checker.checked_call_types.is_empty() {
                checked_call_types.insert(
                    (
                        handler.package_name.clone(),
                        handler.module_name.clone(),
                        synthetic_clause_function_name(handler, clause),
                    ),
                    std::mem::take(&mut checker.checked_call_types),
                );
            }
            HandlerAnalysis {
                diagnostics,
                checked_call_types,
            }
        },
    )
}

// Both the production check and the typing oracle use these exact operation
// argument bindings and the declared-result obligation.
fn checked_clause_body<T>(
    handler: &HandlerDecl,
    clause: &HandlerOperationClauseDecl,
    operation: &EffectOperationSignature,
    signature: &HandlerSignature,
    environment: &TypeEnvironment,
    start: impl FnOnce(&mut FunctionChecker<'_>),
    finish: impl FnOnce(&mut FunctionChecker<'_>) -> T,
) -> T {
    let synthetic = synthetic_clause_function(handler, clause, operation);
    let mut variant_diagnostics = VariantDiagnosticInterner::default();
    let mut checker = FunctionChecker::for_synthetic_declaration(
        &synthetic,
        environment,
        &mut variant_diagnostics,
    );
    start(&mut checker);
    admit_clause_bindings(&mut checker, handler, clause, operation, signature);
    check_clause_result(&mut checker, clause, operation);
    finish(&mut checker)
}

#[cfg(feature = "typing-oracle")]
pub(crate) fn observe_clause(
    handler: &HandlerDecl,
    clause: &HandlerOperationClauseDecl,
    environment: &TypeEnvironment,
    observations: crate::typing_oracle::observations::Body,
) -> Option<crate::typing_oracle::observations::Clause> {
    use crate::typing_oracle::observations::{Clause, ObservedType};
    let signature = declarations::declaration_signature(handler, environment)?;
    if signature.declaration_span != handler.span {
        return None;
    }
    let UserEffectPathResolution::Found(effect) = environment.resolve_user_effect_path_in_owner(
        &handler.effect,
        handler.module_name.as_deref(),
        handler.package_name.as_deref(),
    ) else {
        return None;
    };
    let name = clause.operation.as_ref()?;
    let operation = effect.operations.iter().find(|op| &op.name == name)?;
    let result = ObservedType::ground(&operation.return_type)?;
    // An invalid clause's parameter list cannot furnish a typed body scope.
    if !clause_binding_diagnostics(clause, operation, signature, effect).is_empty() {
        return None;
    }
    let body = checked_clause_body(
        handler,
        clause,
        operation,
        signature,
        environment,
        |checker| checker.start_observation(observations),
        |checker| {
            let mut body = checker.finish_observation();
            body.failed |=
                clause_effect_diagnostics(handler, clause, operation, signature, effect, checker)
                    .iter()
                    .any(|d| d.severity == Severity::Error);
            body
        },
    );
    Some(Clause {
        effect: signature.effect.clone(),
        operation: name.clone(),
        result,
        body,
    })
}

fn admit_clause_bindings(
    checker: &mut FunctionChecker<'_>,
    handler: &HandlerDecl,
    clause: &HandlerOperationClauseDecl,
    operation: &EffectOperationSignature,
    signature: &HandlerSignature,
) {
    for (index, param) in handler.params.iter().enumerate() {
        checker.admit_value_binding_without_duplicate_diagnostic(
            &param.name,
            signature
                .params
                .get(index)
                .cloned()
                .unwrap_or(Type::Unknown),
            param.node_id,
        );
    }
    for (index, param) in clause.params.iter().enumerate() {
        checker.admit_value_binding_without_duplicate_diagnostic(
            &param.name,
            operation
                .params
                .get(index)
                .cloned()
                .unwrap_or(Type::Unknown),
            param.node_id,
        );
    }
}

fn check_clause_result(
    checker: &mut FunctionChecker<'_>,
    clause: &HandlerOperationClauseDecl,
    operation: &EffectOperationSignature,
) {
    let expected = ExpectedType {
        ty: operation.return_type.clone(),
        source: ExpectedTypeSource::DeclaredReturn,
        origin_node_id: operation.node_id,
        origin_span: Some(operation.name_span.clone()),
        declaration_span: Some(operation.name_span.clone()),
        origin_message: "Operation result type is declared here.",
    };
    checker.prepare_divisor_evidence(&clause.body);
    let actual = checker.infer_expr(&clause.body, Some(&expected));
    checker.check_assignable(
        &clause.body,
        &operation.return_type,
        &actual,
        &expected,
        "handler_operation_result",
    );
}

fn clause_effect_diagnostics(
    handler: &HandlerDecl,
    clause: &HandlerOperationClauseDecl,
    operation: &EffectOperationSignature,
    signature: &HandlerSignature,
    effect: &EffectSignature,
    checker: &FunctionChecker<'_>,
) -> Vec<Diagnostic> {
    let mut diagnostics = Vec::new();
    if checker
        .inferred_effects
        .iter()
        .any(|effect_use| effect_use.effect == signature.effect)
    {
        diagnostics.push(recursive_clause_diagnostic(clause, signature, effect));
    }
    if handler.visibility == Visibility::Public {
        diagnostics.extend(missing_public_effect_diagnostics(
            clause, operation, signature, effect, checker,
        ));
    }
    diagnostics
}

fn missing_public_effect_diagnostics(
    clause: &HandlerOperationClauseDecl,
    operation: &EffectOperationSignature,
    signature: &HandlerSignature,
    effect: &EffectSignature,
    checker: &FunctionChecker<'_>,
) -> Vec<Diagnostic> {
    checker
        .inferred_effects
        .iter()
        .filter(|effect_use| {
            effect_use.effect != signature.effect
                && !signature
                    .effects
                    .iter()
                    .any(|declared| declared == &effect_use.effect)
        })
        .map(|effect_use| {
            Diagnostic::new(
                "handler.missing_public_effect",
                Severity::Error,
                DiagnosticKind::Effect,
                format!(
                    "public handler `{}` uses undeclared effect `{}`",
                    signature.qualified_name, effect_use.effect
                ),
                Some(clause.body.span.clone()),
                clause_details(
                    clause.node_id.display("clause"),
                    signature,
                    effect,
                    Some(&operation.name),
                    "missing_public_effect",
                ),
            )
        })
        .collect()
}

fn synthetic_clause_function(
    handler: &HandlerDecl,
    clause: &HandlerOperationClauseDecl,
    operation: &EffectOperationSignature,
) -> Function {
    Function {
        node_id: clause.node_id,
        module_name: handler.module_name.clone(),
        package_name: handler.package_name.clone(),
        kind: FunctionKind::Function,
        visibility: Visibility::Private,
        name: Some(synthetic_clause_function_name(handler, clause)),
        type_binders: Vec::new(),
        effect_binder: None,
        params: Vec::new(),
        return_binding: None,
        return_type: Some(operation.return_type.render()),
        return_type_span: Some(operation.name_span.clone()),
        return_type_paths: Vec::new(),
        return_type_refinements: Vec::new(),
        effects: None,
        effect_spans: None,
        callsite: None,
        contracts: Vec::new(),
        body: Vec::new().into(),
        span: clause.span.clone(),
    }
}

pub(crate) fn synthetic_clause_function_name(
    handler: &HandlerDecl,
    clause: &HandlerOperationClauseDecl,
) -> String {
    synthetic_handler_clause_function_name(
        handler.name.as_deref().unwrap_or("missing"),
        clause.operation.as_deref().unwrap_or("missing"),
    )
}

fn unknown_operation_diagnostic(
    clause: &HandlerOperationClauseDecl,
    operation_name: &str,
    signature: &HandlerSignature,
    effect: &EffectSignature,
) -> Diagnostic {
    let mut diagnostic = Diagnostic::new(
        "handler.unknown_operation",
        Severity::Error,
        DiagnosticKind::Effect,
        format!(
            "handled effect `{}` has no operation clause `{operation_name}`",
            effect.qualified_name
        ),
        Some(clause.operation_span.clone()),
        clause_details(
            clause.node_id.display("clause"),
            signature,
            effect,
            Some(operation_name),
            "unknown_operation",
        ),
    );
    diagnostic.related.push(JsonValue::object([
        ("kind", JsonValue::string("effect_declaration")),
        (
            "message",
            JsonValue::string(format!(
                "Effect `{}` is declared here.",
                effect.qualified_name
            )),
        ),
        ("span", span_json(&effect.span)),
    ]));
    diagnostic
}

fn recursive_clause_diagnostic(
    clause: &HandlerOperationClauseDecl,
    signature: &HandlerSignature,
    effect: &EffectSignature,
) -> Diagnostic {
    let mut diagnostic = Diagnostic::new(
        "handler.recursive_operation_clause",
        Severity::Error,
        DiagnosticKind::Effect,
        format!(
            "operation clause `{}` performs handled effect `{}`",
            clause.operation.as_deref().unwrap_or("<missing>"),
            signature.effect
        ),
        Some(clause.body.span.clone()),
        clause_details(
            clause.node_id.display("clause"),
            signature,
            effect,
            clause.operation.as_deref(),
            "recursive_operation_clause",
        ),
    );
    diagnostic.related.push(JsonValue::object([
        ("kind", JsonValue::string("handler_declaration")),
        (
            "message",
            JsonValue::string(format!(
                "Handler `{}` handles `{}`.",
                signature.qualified_name, effect.qualified_name
            )),
        ),
        (
            "handler",
            JsonValue::string(signature.qualified_name.clone()),
        ),
        (
            "handled_effect",
            JsonValue::string(effect.qualified_name.clone()),
        ),
        ("span", span_json(&effect.span)),
    ]));
    diagnostic
}

fn clause_details(
    node_id: String,
    signature: &HandlerSignature,
    effect: &EffectSignature,
    operation: Option<&str>,
    reason: &'static str,
) -> JsonValue {
    handler_details(
        node_id,
        "handler_operation_clause",
        signature.qualified_name.clone(),
        effect.qualified_name.clone(),
        operation,
        reason,
    )
}
