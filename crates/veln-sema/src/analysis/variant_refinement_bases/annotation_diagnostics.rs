use super::*;

fn variant_union_base_diagnostic(
    expected_base_type: &str,
    actual_base_type: &str,
    expected_span: &SourceSpan,
    actual_span: SourceSpan,
    union_scope: SourceSpan,
) -> VariantRefinementBaseDiagnostic {
    let mut diagnostic = Diagnostic::new(
        "type.variant_union_base",
        Severity::Error,
        DiagnosticKind::Type,
        format!(
            "variant-refinement base `{actual_base_type}` does not match expected base `{expected_base_type}`"
        ),
        Some(actual_span.clone()),
        JsonValue::object([
            ("expected_base_type", JsonValue::string(expected_base_type)),
            ("actual_base_type", JsonValue::string(actual_base_type)),
        ]),
    );
    diagnostic.related.push(JsonValue::object([
        ("kind", JsonValue::string("expected_variant_union_base")),
        (
            "message",
            JsonValue::string(format!(
                "The earliest independently instantiated base identity established `{expected_base_type}` as the union base."
            )),
        ),
        ("span", span_json(expected_span)),
    ]));
    VariantRefinementBaseDiagnostic {
        diagnostic,
        ordering_scope: actual_span,
        union_scope: Some(union_scope),
    }
}

pub(super) fn collect_annotation_with_context(
    refinements: &[veln_ast::VariantRefinementType],
    paths: &[TypePathSegments],
    current_module: Option<&str>,
    environment: &TypeEnvironment,
    type_parameter_context: &TypeParameterIdentityContext<'_>,
    parse_location: ParseDiagnosticLocation,
    diagnostics: &mut Vec<VariantRefinementBaseDiagnostic>,
) {
    crate::pipeline::record_variant_refinement_annotation_work(refinements.len() + paths.len() + 1);
    let recovery = if annotation_needs_recovery(
        refinements,
        paths,
        current_module,
        environment,
        type_parameter_context,
    ) {
        analyze_annotation_with_context(
            refinements,
            paths,
            current_module,
            environment,
            type_parameter_context,
        )
    } else {
        AnnotationRecovery::default()
    };
    collect_annotation_diagnostics(
        refinements,
        paths,
        current_module,
        environment,
        &recovery,
        parse_location,
        diagnostics,
    );
}

fn collect_annotation_diagnostics(
    refinements: &[veln_ast::VariantRefinementType],
    paths: &[TypePathSegments],
    current_module: Option<&str>,
    environment: &TypeEnvironment,
    recovery: &AnnotationRecovery,
    parse_location: ParseDiagnosticLocation,
    diagnostics: &mut Vec<VariantRefinementBaseDiagnostic>,
) {
    diagnostics.extend(recovery.union_base_failures.iter().map(|failure| {
        variant_union_base_diagnostic(
            &failure.expected_base_type,
            &failure.actual_base_type,
            &failure.expected_span,
            failure.actual_span.clone(),
            failure.union_scope.clone(),
        )
    }));
    collect_refinements(
        refinements,
        current_module,
        environment,
        &recovery.unknown_variant_occurrences,
        &recovery.unresolved_base_occurrences,
        parse_location,
        diagnostics,
    );
    for path in paths {
        if let Some(failure) =
            environment.recovered_variant_refinement_base_failure(&path.segments, current_module)
        {
            let base_segments = &path.segments[..path.segments.len() - 1];
            let written_type = base_segments.join("::");
            let span = joined_span(&path.segment_spans[..base_segments.len()]);
            diagnostics.push(base_diagnostic(
                written_type,
                span,
                joined_span(&path.segment_spans),
                None,
                failure,
            ));
        } else if recovery
            .unknown_variant_occurrences
            .contains(&span_occurrence(&joined_span(&path.segment_spans)))
            && let Some(descriptor) = environment
                .recovered_variant_refinement_unknown_descriptor(&path.segments, current_module)
        {
            let variant_index = path.segments.len() - 1;
            diagnostics.push(unknown_variant_diagnostic_from_parts(
                descriptor.type_name.clone(),
                path.segments[variant_index].clone(),
                path.segment_spans[variant_index].clone(),
                joined_span(&path.segment_spans),
                None,
                &path.segments[..variant_index],
                descriptor,
                current_module,
                environment,
            ));
        }
    }
}

#[allow(clippy::too_many_arguments)]
pub(super) fn collect_declaration_annotation(
    refinements: &[veln_ast::VariantRefinementType],
    paths: &[TypePathSegments],
    current_module: Option<&str>,
    environment: &TypeEnvironment,
    type_parameters: &[String],
    node_id: String,
    origin_node_ids: impl IntoIterator<Item = String> + Clone,
    parse_location: ParseDiagnosticLocation,
    diagnostics: &mut Vec<VariantRefinementBaseDiagnostic>,
) {
    let type_parameter_context = TypeParameterIdentityContext::new(type_parameters);
    collect_declaration_annotation_with_context(
        refinements,
        paths,
        current_module,
        environment,
        &type_parameter_context,
        node_id,
        origin_node_ids,
        parse_location,
        diagnostics,
    );
}

#[allow(clippy::too_many_arguments)]
pub(super) fn collect_declaration_annotation_with_context(
    refinements: &[veln_ast::VariantRefinementType],
    paths: &[TypePathSegments],
    current_module: Option<&str>,
    environment: &TypeEnvironment,
    type_parameter_context: &TypeParameterIdentityContext<'_>,
    node_id: String,
    origin_node_ids: impl IntoIterator<Item = String> + Clone,
    parse_location: ParseDiagnosticLocation,
    diagnostics: &mut Vec<VariantRefinementBaseDiagnostic>,
) {
    crate::pipeline::record_variant_refinement_annotation_work(refinements.len() + paths.len() + 1);
    let has_base_failure = annotation_has_base_failure(
        refinements,
        paths,
        current_module,
        environment,
        type_parameter_context,
    );
    let recovery = if has_base_failure
        || annotation_needs_recovery(
            refinements,
            paths,
            current_module,
            environment,
            type_parameter_context,
        ) {
        analyze_annotation_with_context(
            refinements,
            paths,
            current_module,
            environment,
            type_parameter_context,
        )
    } else {
        AnnotationRecovery::default()
    };
    collect_annotation_diagnostics(
        refinements,
        paths,
        current_module,
        environment,
        &recovery,
        parse_location,
        diagnostics,
    );
    if !has_base_failure
        && recovery.errors.is_empty()
        && recovery.union_base_failures.is_empty()
        && recovery.unknown_variant_occurrences.is_empty()
    {
        return;
    }
    for (annotation, error, span) in recovery.errors {
        let diagnostic = Diagnostic::new(
            "type.invalid_annotation",
            Severity::Error,
            DiagnosticKind::Type,
            format!("invalid type annotation `{annotation}`: {error}"),
            Some(span.clone()),
            type_details(
                node_id.clone(),
                "valid_type",
                annotation,
                "source",
                "source",
                "assignable",
                origin_node_ids.clone(),
            ),
        );
        diagnostics.push(VariantRefinementBaseDiagnostic {
            diagnostic,
            ordering_scope: span,
            union_scope: None,
        });
    }
}

fn collect_refinements(
    refinements: &[veln_ast::VariantRefinementType],
    current_module: Option<&str>,
    environment: &TypeEnvironment,
    unknown_variant_occurrences: &HashSet<PathOccurrence>,
    unresolved_base_occurrences: &HashSet<PathOccurrence>,
    parse_location: ParseDiagnosticLocation,
    diagnostics: &mut Vec<VariantRefinementBaseDiagnostic>,
) {
    for refinement in refinements {
        crate::pipeline::record_variant_refinement_annotation_work(1);
        for alternative in &refinement.alternatives {
            if !alternative_is_selected(alternative, current_module, environment) {
                continue;
            }
            crate::pipeline::record_variant_refinement_annotation_work(1);
            collect_refinement_alternative_diagnostics(
                alternative,
                refinement,
                current_module,
                environment,
                unknown_variant_occurrences,
                unresolved_base_occurrences,
                parse_location,
                diagnostics,
            );
            for argument in &alternative.type_arguments {
                collect_refinements(
                    &argument.ty_refinements,
                    current_module,
                    environment,
                    unknown_variant_occurrences,
                    unresolved_base_occurrences,
                    parse_location,
                    diagnostics,
                );
            }
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn collect_refinement_alternative_diagnostics(
    alternative: &veln_ast::VariantRefinementAlternative,
    refinement: &veln_ast::VariantRefinementType,
    current_module: Option<&str>,
    environment: &TypeEnvironment,
    unknown_variant_occurrences: &HashSet<PathOccurrence>,
    unresolved_base_occurrences: &HashSet<PathOccurrence>,
    parse_location: ParseDiagnosticLocation,
    diagnostics: &mut Vec<VariantRefinementBaseDiagnostic>,
) {
    if combined_lowercase_refinement_candidate(alternative) {
        diagnostics.push(lowercase_final_parse_diagnostic(
            alternative,
            parse_location,
        ));
    }
    let base = alternative.base.segments.join("::");
    if unresolved_base_occurrences.contains(&span_occurrence(&joined_span(
        &alternative.base.segment_spans,
    ))) {
        diagnostics.push(unresolved_refinement_base_diagnostic(
            alternative,
            refinement,
        ));
    } else if let Some(failure) = environment.variant_refinement_base_failure(
        &base,
        alternative.type_arguments.len(),
        current_module,
    ) {
        diagnostics.push(base_diagnostic(
            written_refinement_base(alternative),
            joined_span(&alternative.base.segment_spans),
            alternative.span.clone(),
            Some(refinement.span.clone()),
            failure,
        ));
    } else if unknown_variant_occurrences.contains(&span_occurrence(&alternative.span))
        && let Some(descriptor) = environment.variant_refinement_unknown_descriptor(
            &base,
            alternative.type_arguments.len(),
            &alternative.variant,
            current_module,
        )
    {
        diagnostics.push(unknown_variant_diagnostic(
            alternative,
            refinement,
            descriptor,
            current_module,
            environment,
        ));
    }
}

fn unresolved_refinement_base_diagnostic(
    alternative: &veln_ast::VariantRefinementAlternative,
    refinement: &veln_ast::VariantRefinementType,
) -> VariantRefinementBaseDiagnostic {
    let symbol = alternative.base.segments.join("::");
    let diagnostic = Diagnostic::new(
        "name.unresolved",
        Severity::Error,
        DiagnosticKind::Name,
        format!("unresolved type `{symbol}`"),
        Some(joined_span(&alternative.base.segment_spans)),
        JsonValue::object([
            ("phase", JsonValue::string("name")),
            ("node_id", JsonValue::Null),
            ("symbol", JsonValue::string(symbol)),
            ("namespace", JsonValue::string("type")),
            ("resolution_status", JsonValue::string("unresolved")),
            ("candidates", JsonValue::array([])),
        ]),
    );
    VariantRefinementBaseDiagnostic {
        diagnostic,
        ordering_scope: alternative.span.clone(),
        union_scope: Some(refinement.span.clone()),
    }
}

fn combined_lowercase_refinement_candidate(
    alternative: &veln_ast::VariantRefinementAlternative,
) -> bool {
    alternative.type_arguments.is_empty()
        && alternative
            .base
            .segments
            .last()
            .and_then(|segment| segment.as_bytes().first())
            .is_some_and(u8::is_ascii_lowercase)
        && alternative
            .variant
            .as_bytes()
            .first()
            .is_some_and(u8::is_ascii_lowercase)
}

fn unknown_variant_diagnostic(
    alternative: &veln_ast::VariantRefinementAlternative,
    refinement: &veln_ast::VariantRefinementType,
    descriptor: &crate::adt::descriptors::AdtDescriptor,
    current_module: Option<&str>,
    environment: &TypeEnvironment,
) -> VariantRefinementBaseDiagnostic {
    unknown_variant_diagnostic_from_parts(
        resolved_refinement_base(alternative, descriptor),
        alternative.variant.clone(),
        alternative.variant_span.clone(),
        alternative.span.clone(),
        Some(refinement.span.clone()),
        &alternative.base.segments,
        descriptor,
        current_module,
        environment,
    )
}

fn lowercase_final_parse_diagnostic(
    alternative: &veln_ast::VariantRefinementAlternative,
    parse_location: ParseDiagnosticLocation,
) -> VariantRefinementBaseDiagnostic {
    let diagnostic = Diagnostic::new(
        "parse.variant_refinement_type",
        Severity::Error,
        DiagnosticKind::Parse,
        "variant refinement final segment must start with an ASCII uppercase letter",
        Some(alternative.variant_span.clone()),
        JsonValue::object([
            ("phase", JsonValue::string("parse")),
            ("node_id", JsonValue::Null),
            ("parser_context", JsonValue::string(parse_location.context)),
            (
                "unexpected",
                JsonValue::object([
                    ("kind", JsonValue::string("identifier")),
                    ("text", JsonValue::string(alternative.variant.clone())),
                ]),
            ),
            (
                "expected",
                JsonValue::array([JsonValue::string("NamedAdtType::Variant")]),
            ),
            (
                "recovery",
                JsonValue::object([
                    ("strategy", JsonValue::string("insert_token")),
                    ("anchor", JsonValue::string(parse_location.recovery_anchor)),
                    ("dropped_token_count", JsonValue::Number(0)),
                ]),
            ),
        ]),
    );
    VariantRefinementBaseDiagnostic {
        diagnostic,
        ordering_scope: alternative.span.clone(),
        union_scope: None,
    }
}

fn resolved_refinement_base(
    alternative: &veln_ast::VariantRefinementAlternative,
    descriptor: &crate::adt::descriptors::AdtDescriptor,
) -> String {
    if alternative.type_arguments.is_empty() {
        return descriptor.type_name.clone();
    }
    let arguments = alternative
        .type_arguments
        .iter()
        .map(render_type_argument)
        .collect::<Vec<_>>()
        .join(", ");
    format!("{}<{arguments}>", descriptor.type_name)
}

#[allow(clippy::too_many_arguments)]
fn unknown_variant_diagnostic_from_parts(
    base_type: String,
    variant: String,
    variant_span: SourceSpan,
    ordering_scope: SourceSpan,
    union_scope: Option<SourceSpan>,
    written_base_segments: &[String],
    descriptor: &crate::adt::descriptors::AdtDescriptor,
    current_module: Option<&str>,
    environment: &TypeEnvironment,
) -> VariantRefinementBaseDiagnostic {
    let mut diagnostic = Diagnostic::new(
        "type.variant_refinement_unknown",
        Severity::Error,
        DiagnosticKind::Type,
        format!("variant `{variant}` is not a variant of `{base_type}`"),
        Some(variant_span),
        JsonValue::object([
            ("base_type", JsonValue::string(base_type)),
            ("variant", JsonValue::string(variant)),
        ]),
    );
    let resolved_identity = descriptor.identity();
    let mut base_related = vec![
        ("kind", JsonValue::string("base_type_declaration")),
        (
            "message",
            JsonValue::string(format!(
                "Type `{}` is the resolved ADT for this refinement.",
                descriptor.type_name
            )),
        ),
        (
            "resolved_identity",
            JsonValue::string(resolved_identity.clone()),
        ),
    ];
    if let Some(span) = environment.adts.declaration_span(descriptor) {
        base_related.push(("span", span_json(span)));
    }
    diagnostic.related.push(JsonValue::object(base_related));
    for visible in descriptor.variants.iter().filter(|candidate| {
        environment.variant_refinement_variant_visible(
            descriptor,
            candidate,
            written_base_segments,
            current_module,
        )
    }) {
        let mut related = vec![
            ("kind", JsonValue::string("visible_variant_declaration")),
            (
                "message",
                JsonValue::string(format!(
                    "Visible variant `{}` is declared here.",
                    visible.name
                )),
            ),
            ("variant", JsonValue::string(&visible.name)),
            ("resolved_identity", JsonValue::string(&resolved_identity)),
        ];
        if let Some(span) = environment
            .adts
            .variant_declaration_span(descriptor, visible)
        {
            related.push(("span", span_json(span)));
        }
        diagnostic.related.push(JsonValue::object(related));
    }
    VariantRefinementBaseDiagnostic {
        diagnostic,
        ordering_scope,
        union_scope,
    }
}

fn base_diagnostic(
    written_type: String,
    span: SourceSpan,
    ordering_scope: SourceSpan,
    union_scope: Option<SourceSpan>,
    failure: VariantRefinementBaseFailure,
) -> VariantRefinementBaseDiagnostic {
    let message = match failure.reason {
        "not_adt" => format!("variant-refinement base `{written_type}` is not a finite ADT"),
        "opaque" => {
            format!("variant-refinement base `{written_type}` is opaque at this annotation")
        }
        _ => unreachable!("closed provider-independent base reason"),
    };
    let mut diagnostic = Diagnostic::new(
        "type.variant_refinement_base",
        Severity::Error,
        DiagnosticKind::Type,
        message,
        Some(span),
        JsonValue::object([
            ("written_type", JsonValue::string(written_type)),
            ("reason", JsonValue::string(failure.reason)),
        ]),
    );
    let mut related = vec![
        ("kind", JsonValue::string(failure.related_kind)),
        ("message", JsonValue::string(failure.related_message)),
        (
            "resolved_identity",
            JsonValue::string(failure.resolved_identity),
        ),
    ];
    if let Some(provider) = failure.provider {
        related.push(("provider", JsonValue::string(provider)));
    }
    if let Some(declaration_span) = failure.declaration_span {
        related.push(("span", span_json(&declaration_span)));
    }
    diagnostic.related.push(JsonValue::object(related));
    VariantRefinementBaseDiagnostic {
        diagnostic,
        ordering_scope,
        union_scope,
    }
}

pub(super) fn joined_span(spans: &[SourceSpan]) -> SourceSpan {
    let mut span = spans.first().expect("type path has a segment").clone();
    span.end = spans.last().expect("type path has a segment").end;
    span
}
