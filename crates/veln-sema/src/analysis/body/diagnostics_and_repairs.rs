use super::variant_mismatch_diagnostics::{
    VariantMismatchFacts, schema_encode_variant_mismatch, variant_mismatch_diagnostic,
    variant_mismatch_sets,
};
use super::*;

fn nested_failure_json(
    failure: &AssignabilityFailure,
    expected_declaration: Option<&SourceSpan>,
) -> JsonValue {
    JsonValue::object([
        (
            "path",
            JsonValue::array(failure.path.iter().map(path_segment_json)),
        ),
        (
            "comparison_direction",
            JsonValue::string(comparison_direction_id(failure.direction)),
        ),
        (
            "expected_declaration",
            expected_declaration.map_or(JsonValue::Null, span_json),
        ),
    ])
}

fn path_segment_json(segment: &AssignabilityPathSegment) -> JsonValue {
    match segment {
        AssignabilityPathSegment::NamedArgument(index) => JsonValue::object([
            ("kind", JsonValue::string("named_argument")),
            ("index", JsonValue::Number(*index as i64)),
        ]),
        AssignabilityPathSegment::RecordField(name) => JsonValue::object([
            ("kind", JsonValue::string("record_field")),
            ("name", JsonValue::string(name)),
        ]),
        AssignabilityPathSegment::FunctionInput(index) => JsonValue::object([
            ("kind", JsonValue::string("function_input")),
            ("index", JsonValue::Number(*index as i64)),
        ]),
        AssignabilityPathSegment::VariadicElement => {
            JsonValue::object([("kind", JsonValue::string("variadic_element"))])
        }
        AssignabilityPathSegment::FunctionResult => {
            JsonValue::object([("kind", JsonValue::string("function_result"))])
        }
        AssignabilityPathSegment::EffectSet => {
            JsonValue::object([("kind", JsonValue::string("effect_set"))])
        }
    }
}

fn comparison_direction_id(direction: ComparisonDirection) -> &'static str {
    match direction {
        ComparisonDirection::ExpectedAcceptsActual => "expected_accepts_actual",
        ComparisonDirection::ActualAcceptsExpected => "actual_accepts_expected",
        ComparisonDirection::ExactMatch => "exact_match",
    }
}

fn comparison_direction_text(direction: ComparisonDirection) -> &'static str {
    match direction {
        ComparisonDirection::ExpectedAcceptsActual => "expected type accepts actual type",
        ComparisonDirection::ActualAcceptsExpected => "actual type accepts expected type",
        ComparisonDirection::ExactMatch => "types must match exactly",
    }
}

fn nested_path_text(path: &[AssignabilityPathSegment]) -> String {
    path.iter()
        .map(|segment| match segment {
            AssignabilityPathSegment::NamedArgument(index) => format!("named argument {index}"),
            AssignabilityPathSegment::RecordField(name) => format!("record field `{name}`"),
            AssignabilityPathSegment::FunctionInput(index) => format!("function input {index}"),
            AssignabilityPathSegment::VariadicElement => "variadic element".to_string(),
            AssignabilityPathSegment::FunctionResult => "function result".to_string(),
            AssignabilityPathSegment::EffectSet => "effect set".to_string(),
        })
        .collect::<Vec<_>>()
        .join(" -> ")
}

impl<'a> FunctionChecker<'a> {
    pub(in crate::analysis) fn check_contextual_assignable_nested(
        &mut self,
        expr: &Expr,
        expected: &Type,
        actual: &Type,
        expected_source: &ExpectedType,
        constraint: &'static str,
    ) {
        if matches!(
            expected_source.source,
            ExpectedTypeSource::SchemaEncodeParameter
        ) {
            self.check_schema_encode_assignable(
                expr,
                expected,
                actual,
                expected_source,
                constraint,
            );
        } else {
            self.check_assignable_nested(expr, expected, actual, expected_source, constraint);
        }
    }

    pub(in crate::analysis) fn check_schema_encode_assignable(
        &mut self,
        expr: &Expr,
        expected: &Type,
        actual: &Type,
        expected_source: &ExpectedType,
        constraint: &'static str,
    ) {
        if is_assignable_with_registry(expected, actual, &self.environment.adts) {
            return;
        }
        if !expected.contains_unknown()
            && !actual.contains_unknown()
            && let Some(mismatch) =
                schema_encode_variant_mismatch(expected, actual, &self.environment.adts)
        {
            self.push_variant_mismatch_diagnostic(
                expr,
                mismatch.expected,
                mismatch.actual,
                expected_source,
                constraint,
                mismatch.facts,
            );
            return;
        }
        self.push_type_mismatch_diagnostic(expr, expected, actual, expected_source, constraint);
    }

    pub(in crate::analysis) fn check_assignable(
        &mut self,
        expr: &Expr,
        expected: &Type,
        actual: &Type,
        expected_source: &ExpectedType,
        constraint: &'static str,
    ) {
        self.check_assignable_with_widening(
            expr,
            expected,
            actual,
            expected_source,
            constraint,
            true,
        );
    }

    pub(in crate::analysis) fn check_assignable_nested(
        &mut self,
        expr: &Expr,
        expected: &Type,
        actual: &Type,
        expected_source: &ExpectedType,
        constraint: &'static str,
    ) {
        self.check_assignable_with_widening(
            expr,
            expected,
            actual,
            expected_source,
            constraint,
            false,
        );
    }

    pub(in crate::analysis) fn push_inferred_type_mismatch(
        &mut self,
        expr: &Expr,
        expected: &Type,
        actual: &Type,
        expected_source: &ExpectedType,
        constraint: &'static str,
    ) {
        self.push_type_mismatch_diagnostic(expr, expected, actual, expected_source, constraint);
    }

    fn check_assignable_with_widening(
        &mut self,
        expr: &Expr,
        expected: &Type,
        actual: &Type,
        expected_source: &ExpectedType,
        constraint: &'static str,
        direct: bool,
    ) {
        if if direct {
            is_assignable_with_registry(expected, actual, &self.environment.adts)
        } else {
            is_assignable_nested_with_registry(expected, actual, &self.environment.adts)
        } {
            return;
        }
        if self.expression_value_is_wholly_rejected(expr, expected) {
            return;
        }
        if direct
            && !expected.contains_unknown()
            && !actual.contains_unknown()
            && let Some(mismatch) = variant_mismatch_sets(expected, actual, &self.environment.adts)
        {
            self.push_variant_mismatch_diagnostic(
                expr,
                expected,
                actual,
                expected_source,
                constraint,
                mismatch,
            );
            return;
        }
        self.push_type_mismatch_diagnostic(expr, expected, actual, expected_source, constraint);
    }

    fn push_variant_mismatch_diagnostic(
        &mut self,
        expr: &Expr,
        expected: &Type,
        actual: &Type,
        expected_source: &ExpectedType,
        constraint: &'static str,
        mismatch: VariantMismatchFacts<'_>,
    ) {
        let actual_text = self.variant_diagnostics.rendered_type(actual);
        let expected_facts = self
            .variant_diagnostics
            .expected_facts(expected, mismatch.expected_variants);
        let exclusion_facts = self.variant_diagnostics.exclusion_facts(
            actual,
            &mismatch.exclusion,
            &actual_text,
            &expected_facts,
        );
        let mut diagnostic = variant_mismatch_diagnostic(
            expr,
            constraint,
            &actual_text,
            &expected_facts,
            &exclusion_facts,
        );
        append_expected_type_origin(&mut diagnostic, expected_source);
        self.diagnostics.push(diagnostic);
    }

    pub(super) fn push_http2_worker_mismatch(
        &mut self,
        expr: &Expr,
        expected: &Type,
        actual: &Type,
        expected_source: &ExpectedType,
    ) {
        self.diagnostics.push(Diagnostic::new(
            "type.mismatch",
            Severity::Error,
            DiagnosticKind::Type,
            format!(
                "expected a runtime `Task<T>`, but found `{}`",
                actual.render()
            ),
            Some(expr.span.clone()),
            self.type_mismatch_details(
                expr,
                expected,
                actual,
                expected_source,
                "call_argument",
                None,
            ),
        ));
    }

    pub(super) fn push_type_mismatch_diagnostic(
        &mut self,
        expr: &Expr,
        expected: &Type,
        actual: &Type,
        expected_source: &ExpectedType,
        constraint: &'static str,
    ) {
        let nested_failure =
            assignability_failure_with_registry(expected, actual, &self.environment.adts)
                .filter(|failure| !failure.path.is_empty());
        let details = self.type_mismatch_details(
            expr,
            expected,
            actual,
            expected_source,
            constraint,
            nested_failure.as_ref(),
        );
        let mut diagnostic = Diagnostic::new(
            "type.mismatch",
            Severity::Error,
            DiagnosticKind::Type,
            format!(
                "expected `{}`, but found `{}`",
                expected.render(),
                actual.render()
            ),
            Some(expr.span.clone()),
            details,
        );
        if let Some(failure) = nested_failure {
            append_nested_type_mismatch_context(&mut diagnostic, &failure, expected_source);
        }
        if matches!(
            expected_source.source,
            ExpectedTypeSource::ImplicitUnitFallback
        ) {
            append_expected_type_origin(&mut diagnostic, expected_source);
        }
        append_rigid_type_parameter_context(&mut diagnostic, expected, actual, self.environment);
        self.diagnostics.push(diagnostic);
    }

    fn type_mismatch_details(
        &self,
        expr: &Expr,
        expected: &Type,
        actual: &Type,
        expected_source: &ExpectedType,
        constraint: &'static str,
        nested_failure: Option<&AssignabilityFailure>,
    ) -> JsonValue {
        let mut details = type_details(
            expr.node_id.display("expr"),
            expected.render(),
            actual.render(),
            expected_source.source.as_type_source(),
            "inferred_expression",
            constraint,
            [
                self.function.node_id.display("fn"),
                expected_source.origin_node_id.display("expr"),
                expr.node_id.display("expr"),
            ],
        );
        if let Some(failure) = nested_failure
            && let JsonValue::Object(entries) = &mut details
        {
            entries.push((
                "nested_incompatibility".to_string(),
                nested_failure_json(failure, expected_source.declaration_span.as_ref()),
            ));
        }
        details
    }

    pub(super) fn push_invalid_type_annotation(
        &mut self,
        annotation: &str,
        error: &str,
        origin_node_id: NodeId,
        span: SourceSpan,
    ) {
        self.diagnostics.push(Diagnostic::new(
            "type.invalid_annotation",
            Severity::Error,
            DiagnosticKind::Type,
            format!("invalid type annotation `{annotation}`: {error}"),
            Some(span),
            type_details(
                origin_node_id.display("expr"),
                "valid_type",
                annotation,
                "source",
                "source",
                "assignable",
                [
                    self.function.node_id.display("fn"),
                    origin_node_id.display("expr"),
                ],
            ),
        ));
    }
}

fn append_expected_type_origin(diagnostic: &mut Diagnostic, expected_source: &ExpectedType) {
    if let Some(origin_span) = &expected_source.origin_span {
        diagnostic.related.push(JsonValue::object([
            ("kind", JsonValue::string("expected_type_origin")),
            ("message", JsonValue::string(expected_source.origin_message)),
            ("span", span_json(origin_span)),
        ]));
    }
}

fn append_nested_type_mismatch_context(
    diagnostic: &mut Diagnostic,
    failure: &AssignabilityFailure,
    expected_source: &ExpectedType,
) {
    let mut nested_related = JsonValue::object([
        ("kind", JsonValue::string("nested_type_incompatibility")),
        (
            "message",
            JsonValue::string(format!(
                "Nested type comparison failed at {} ({}).",
                nested_path_text(&failure.path),
                comparison_direction_text(failure.direction),
            )),
        ),
        (
            "path",
            JsonValue::array(failure.path.iter().map(path_segment_json)),
        ),
        (
            "comparison_direction",
            JsonValue::string(comparison_direction_id(failure.direction)),
        ),
    ]);
    if let Some(declaration_span) = &expected_source.declaration_span
        && let JsonValue::Object(entries) = &mut nested_related
    {
        entries.push(("span".to_string(), span_json(declaration_span)));
    }
    diagnostic.related.push(nested_related);
    if let Some(origin_span) = &expected_source.origin_span {
        diagnostic.related.push(JsonValue::object([
            ("kind", JsonValue::string("expected_type_origin")),
            ("message", JsonValue::string(expected_source.origin_message)),
            ("span", span_json(origin_span)),
        ]));
    }
}

pub(super) fn append_rigid_type_parameter_context(
    diagnostic: &mut Diagnostic,
    expected: &Type,
    actual: &Type,
    environment: &TypeEnvironment,
) {
    let expected_identity = rigid_type_parameter_identity(expected);
    let actual_identity = rigid_type_parameter_identity(actual);
    if expected_identity == actual_identity {
        return;
    }
    for (identity, kind, label) in [
        (
            expected_identity,
            "expected_rigid_type_parameter",
            "Expected",
        ),
        (actual_identity, "actual_rigid_type_parameter", "Actual"),
    ] {
        let Some((owner, parameter)) =
            identity.and_then(|identity| environment.function_type_parameter(identity))
        else {
            continue;
        };
        diagnostic.related.push(JsonValue::object([
            ("kind", JsonValue::string(kind)),
            (
                "message",
                JsonValue::string(format!(
                    "{label} type parameter `{}` is declared by function `{}` here.",
                    parameter.name, owner.name
                )),
            ),
            ("span", span_json(&parameter.span)),
        ]));
    }
}

fn rigid_type_parameter_identity(ty: &Type) -> Option<&str> {
    let Type::Named { identity, args, .. } = ty else {
        return None;
    };
    (args.is_empty() && crate::types::TypeParameterIdentityContext::is_identity(identity))
        .then_some(identity)
}
