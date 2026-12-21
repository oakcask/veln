use super::*;
use crate::typing_oracle::observations::Body;

impl FunctionChecker<'_> {
    pub(in crate::analysis) fn start_observation(&mut self, observations: Body) {
        self.observations = Some(Box::new(observations));
    }

    pub(in crate::analysis) fn finish_observation(&mut self) -> Body {
        let mut body = self.observations.take().expect("started observation");
        body.finish(&self.checked_call_types);
        for effect in &self.inferred_effects {
            body.effects
                .entry(effect.node_id)
                .or_default()
                .push(effect.effect.clone());
        }
        // Schema lookup distinguishes a selected declaration without a helper
        // from a missing target even when both share a diagnostic reason.
        // Retain it only for a final diagnostic at the same operation.
        let mut schema_failures = std::mem::take(&mut body.schema_selection_failures);
        // Keep the final refusal at its subject rather than inferring one
        // from an enclosing error or from a numeric value restriction.
        for diagnostic in &self.diagnostics {
            if !schema_failures.is_empty()
                && matches!(
                    diagnostic.id.as_str(),
                    "schema.decode_expression"
                        | "schema.encode_expression"
                        | "schema.validate_expression"
                )
                && diagnostic.severity == Severity::Error
                && let Some(id) = observed_diagnostic_node(diagnostic, "expr-")
                && let Some(reason) = schema_failures.remove(&id)
            {
                body.schema_selection_failures.insert(id, reason);
            }
            if let Some((id, namespace, reason)) = observed_blocked_selection(diagnostic) {
                body.blocked_selections
                    .entry(id)
                    .or_default()
                    .insert((namespace, reason));
            }
            if let Some((id, reason)) = observed_operation_selection_failure(diagnostic) {
                body.operation_selection_failures.insert(id, reason);
            }
            observe_operator_rejection(&mut body, diagnostic);
        }
        body.failed = self
            .diagnostics
            .iter()
            .any(|d| d.severity == Severity::Error);
        *body
    }
}

fn observed_blocked_selection(
    diagnostic: &Diagnostic,
) -> Option<(u32, &'static str, &'static str)> {
    let reason = match diagnostic.id.as_str() {
        "name.unresolved" => "unresolved",
        "name.ambiguous" => "ambiguous",
        _ => return None,
    };
    let details = &diagnostic.details;
    if diagnostic.severity != Severity::Error
        || !json_string_field_is(details, "phase", "name")
        || !json_string_field_is(details, "resolution_status", reason)
    {
        return None;
    }
    let namespace = ["value", "call_target"]
        .into_iter()
        .find(|namespace| json_string_field_is(details, "namespace", namespace))?;
    Some((
        observed_diagnostic_node(diagnostic, "name-")?,
        namespace,
        reason,
    ))
}

fn observed_operation_selection_failure(diagnostic: &Diagnostic) -> Option<(u32, &'static str)> {
    let reason = match diagnostic.id.as_str() {
        "effect.unknown" => "unknown_effect",
        "effect.unknown_operation" => "unknown_operation",
        "effect.private_companion_target" => "private_companion_target",
        _ => return None,
    };
    if diagnostic.severity != Severity::Error
        || !json_string_field_is(&diagnostic.details, "phase", "effect")
        || !json_string_field_is(&diagnostic.details, "boundary", "perform_expression")
    {
        return None;
    }
    Some((observed_diagnostic_node(diagnostic, "expr-")?, reason))
}

fn observe_operator_rejection(body: &mut Body, diagnostic: &Diagnostic) {
    let reason = match diagnostic.id.as_str() {
        "type.division_by_zero" => Some("type.division_by_zero"),
        "type.remainder_by_zero" => Some("type.remainder_by_zero"),
        "type.invalid_shift_count" => Some("type.invalid_shift_count"),
        _ => None,
    };
    if let Some(reason) = reason
        && diagnostic.severity == Severity::Error
        && let Some(span) = &diagnostic.span
    {
        body.refused_integer_operands.push((reason, span.clone()));
    }
    let (constraint, subjects) = match diagnostic.id.as_str() {
        "type.mismatch" | "type.equality_function_operand" => {
            ("operator_operand", &mut body.refused_operator_operands)
        }
        "type.pipeline_target" => ("pipeline_target", &mut body.refused_pipeline_targets),
        _ => return,
    };
    if json_string_field_is(&diagnostic.details, "constraint", constraint)
        && let Some(id) = observed_diagnostic_node(diagnostic, "expr-")
    {
        subjects.insert(id);
    }
}

fn observed_diagnostic_node(diagnostic: &Diagnostic, prefix: &str) -> Option<u32> {
    diagnostic
        .details
        .as_object()?
        .iter()
        .find(|(field, _)| field == "node_id")?
        .1
        .as_text()?
        .strip_prefix(prefix)?
        .parse()
        .ok()
}
