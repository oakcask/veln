use super::*;

#[allow(clippy::too_many_arguments)]
fn collect_independent_path_errors(
    paths: &[TypePathSegments],
    current_module: Option<&str>,
    environment: &TypeEnvironment,
    errors: &mut Vec<(String, String, SourceSpan)>,
    visited_paths: &mut HashMap<PathOccurrence, bool>,
    unknown_variant_occurrences: &mut HashSet<PathOccurrence>,
    unavailable_variant_occurrences: &mut HashSet<PathOccurrence>,
    declaration_type_parameters: &TypeParameterIdentityContext<'_>,
) -> bool {
    let mut annotation_is_invalid = false;
    for path in paths {
        let span = joined_span(&path.segment_spans).resolved_or_generated();
        let occurrence = (span.file, span.start.offset, span.end.offset);
        if let Some(path_is_invalid) = visited_paths.get(&occurrence) {
            annotation_is_invalid |= path_is_invalid;
            continue;
        }
        if path.segments.len() == 1
            && path.type_argument_count == 0
            && declaration_type_parameters
                .ordinal(&path.segments[0])
                .is_some()
        {
            visited_paths.insert(occurrence, false);
            continue;
        }
        let path_is_invalid = if environment
            .recovered_variant_refinement_base_failure(&path.segments, current_module)
            .is_some()
        {
            true
        } else if environment
            .recovered_variant_refinement_unknown_descriptor(&path.segments, current_module)
            .is_some()
        {
            unknown_variant_occurrences.insert(occurrence.clone());
            true
        } else if environment
            .recovered_variant_refinement_has_ambiguous_final(&path.segments, current_module)
        {
            unavailable_variant_occurrences.insert(occurrence.clone());
            true
        } else if let Some(error) = environment.recovered_variant_refinement_annotation_error(
            std::slice::from_ref(path),
            current_module,
        ) {
            errors.push((
                path.segments.join("::"),
                error,
                joined_span(&path.segment_spans),
            ));
            true
        } else {
            false
        };
        visited_paths.insert(occurrence, path_is_invalid);
        annotation_is_invalid |= path_is_invalid;
    }
    annotation_is_invalid
}

#[allow(clippy::too_many_arguments)]
pub(super) fn collect_independent_refinement_errors(
    refinements: &[veln_ast::VariantRefinementType],
    paths: &[TypePathSegments],
    current_module: Option<&str>,
    environment: &TypeEnvironment,
    errors: &mut Vec<(String, String, SourceSpan)>,
    visited_paths: &mut HashMap<PathOccurrence, bool>,
    union_base_failures: &mut Vec<VariantUnionBaseFailure>,
    unknown_variant_occurrences: &mut HashSet<PathOccurrence>,
    unavailable_variant_occurrences: &mut HashSet<PathOccurrence>,
    unresolved_base_occurrences: &mut HashSet<PathOccurrence>,
    declaration_type_parameters: &TypeParameterIdentityContext<'_>,
    materialized_refinements: &mut HashMap<PathOccurrence, Option<RecoveredType>>,
) -> bool {
    let mut annotation_is_invalid = collect_independent_path_errors(
        paths,
        current_module,
        environment,
        errors,
        visited_paths,
        unknown_variant_occurrences,
        unavailable_variant_occurrences,
        declaration_type_parameters,
    );
    for refinement in refinements {
        let (refinement_is_invalid, recovered_refinement) = collect_refinement_union(
            refinement,
            current_module,
            environment,
            errors,
            visited_paths,
            union_base_failures,
            unknown_variant_occurrences,
            unavailable_variant_occurrences,
            unresolved_base_occurrences,
            declaration_type_parameters,
            materialized_refinements,
        );
        annotation_is_invalid |= refinement_is_invalid;
        materialized_refinements.insert(span_occurrence(&refinement.span), recovered_refinement);
    }
    annotation_is_invalid
}

#[allow(clippy::too_many_arguments)]
pub(super) fn collect_refinement_union(
    refinement: &veln_ast::VariantRefinementType,
    current_module: Option<&str>,
    environment: &TypeEnvironment,
    errors: &mut Vec<(String, String, SourceSpan)>,
    visited_paths: &mut HashMap<PathOccurrence, bool>,
    union_base_failures: &mut Vec<VariantUnionBaseFailure>,
    unknown_variant_occurrences: &mut HashSet<PathOccurrence>,
    unavailable_variant_occurrences: &mut HashSet<PathOccurrence>,
    unresolved_base_occurrences: &mut HashSet<PathOccurrence>,
    declaration_type_parameters: &TypeParameterIdentityContext<'_>,
    materialized_refinements: &mut HashMap<PathOccurrence, Option<RecoveredType>>,
) -> (bool, Option<RecoveredType>) {
    let mut expected_span: Option<SourceSpan> = None;
    let mut recovered_refinement: Option<RecoveredType> = None;
    let mut recovered_variants = HashSet::new();
    let mut refinement_is_invalid = false;
    let mut refinement_is_complete = true;
    for alternative in &refinement.alternatives {
        if !alternative_is_selected(alternative, current_module, environment) {
            continue;
        }
        let alternative_recovery = collect_refinement_alternative_type(
            alternative,
            current_module,
            environment,
            errors,
            visited_paths,
            union_base_failures,
            unknown_variant_occurrences,
            unavailable_variant_occurrences,
            unresolved_base_occurrences,
            declaration_type_parameters,
            materialized_refinements,
        );
        refinement_is_invalid |= alternative_recovery.invalid;
        refinement_is_complete &= alternative_recovery.complete;
        let Some(canonical) = alternative_recovery.recovered else {
            continue;
        };
        if variant_refinement_base_identity_and_arguments(&canonical.ty).is_none() {
            refinement_is_invalid = true;
            refinement_is_complete = false;
            continue;
        }
        let alternative_is_invalid = merge_recovered_union_alternative(
            refinement,
            alternative,
            canonical,
            &mut expected_span,
            &mut recovered_refinement,
            &mut recovered_variants,
            union_base_failures,
        );
        refinement_is_invalid |= alternative_is_invalid;
        refinement_is_complete &= !alternative_is_invalid;
    }
    let recovered_refinement = refinement_is_complete
        .then_some(recovered_refinement)
        .flatten()
        .map(|recovered| RecoveredType {
            ty: canonicalize_recovered_refinement(recovered.ty, environment),
            nodes: recovered.nodes,
        });
    (refinement_is_invalid, recovered_refinement)
}

fn merge_recovered_union_alternative(
    refinement: &veln_ast::VariantRefinementType,
    alternative: &veln_ast::VariantRefinementAlternative,
    canonical: RecoveredType,
    expected_span: &mut Option<SourceSpan>,
    recovered_refinement: &mut Option<RecoveredType>,
    recovered_variants: &mut HashSet<String>,
    union_base_failures: &mut Vec<VariantUnionBaseFailure>,
) -> bool {
    let Some(established_span) = expected_span else {
        *expected_span = Some(alternative_span(alternative));
        if let Type::VariantRefinement { variants, .. } = &canonical.ty {
            recovered_variants.extend(variants.iter().cloned());
        }
        *recovered_refinement = Some(canonical);
        return false;
    };
    crate::pipeline::record_variant_refinement_recovery_work(1);
    let expected = recovered_refinement
        .as_ref()
        .expect("an expected span has a recovered refinement");
    if !same_variant_refinement_base(&expected.ty, &canonical.ty) {
        let (expected_base_type, actual_base_type) =
            variant_refinement_base_renders(&expected.ty, &canonical.ty);
        union_base_failures.push(VariantUnionBaseFailure {
            expected_base_type,
            actual_base_type,
            expected_span: established_span.clone(),
            actual_span: alternative_span(alternative),
            union_scope: refinement.span.clone(),
        });
        return true;
    }
    let expected = recovered_refinement
        .take()
        .expect("an expected span has a recovered refinement");
    let nodes = expected.nodes;
    let ty = merge_refinement_alternative(expected.ty, canonical.ty, recovered_variants);
    *recovered_refinement = Some(RecoveredType { ty, nodes });
    false
}

#[allow(clippy::too_many_arguments)]
fn collect_refinement_alternative_type(
    alternative: &veln_ast::VariantRefinementAlternative,
    current_module: Option<&str>,
    environment: &TypeEnvironment,
    errors: &mut Vec<(String, String, SourceSpan)>,
    visited_paths: &mut HashMap<PathOccurrence, bool>,
    union_base_failures: &mut Vec<VariantUnionBaseFailure>,
    unknown_variant_occurrences: &mut HashSet<PathOccurrence>,
    unavailable_variant_occurrences: &mut HashSet<PathOccurrence>,
    unresolved_base_occurrences: &mut HashSet<PathOccurrence>,
    declaration_type_parameters: &TypeParameterIdentityContext<'_>,
    materialized_refinements: &mut HashMap<PathOccurrence, Option<RecoveredType>>,
) -> AlternativeRecovery {
    crate::pipeline::record_variant_refinement_recovery_work(1);
    let base = alternative.base.segments.join("::");
    let own_base_failure = environment
        .variant_refinement_base_failure(&base, alternative.type_arguments.len(), current_module)
        .is_some();
    let argument_types = collect_refinement_argument_types(
        &alternative.type_arguments,
        current_module,
        environment,
        errors,
        visited_paths,
        union_base_failures,
        unknown_variant_occurrences,
        unavailable_variant_occurrences,
        unresolved_base_occurrences,
        declaration_type_parameters,
        materialized_refinements,
    );
    if environment.variant_refinement_base_is_unresolved(
        &base,
        current_module,
        declaration_type_parameters,
    ) {
        unresolved_base_occurrences.insert(span_occurrence(&joined_span(
            &alternative.base.segment_spans,
        )));
        return invalid_alternative_recovery();
    }
    if let Some(error) = environment.type_path_arity_error_with_context(
        &base,
        alternative.type_arguments.len(),
        current_module,
        declaration_type_parameters,
    ) {
        let written = format!(
            "{}::{}",
            written_refinement_base(alternative),
            alternative.variant
        );
        crate::pipeline::record_variant_refinement_recovery_materialization(written.len());
        errors.push((written, error, alternative_span(alternative)));
        return invalid_alternative_recovery();
    }
    if own_base_failure || argument_types.is_none() {
        return invalid_alternative_recovery();
    }
    recover_refinement_alternative(
        alternative,
        current_module,
        environment,
        errors,
        unknown_variant_occurrences,
        unavailable_variant_occurrences,
        base,
        argument_types.expect("checked recovered argument types"),
    )
}

fn invalid_alternative_recovery() -> AlternativeRecovery {
    AlternativeRecovery {
        recovered: None,
        invalid: true,
        complete: false,
    }
}

#[allow(clippy::too_many_arguments)]
fn recover_refinement_alternative(
    alternative: &veln_ast::VariantRefinementAlternative,
    current_module: Option<&str>,
    environment: &TypeEnvironment,
    errors: &mut Vec<(String, String, SourceSpan)>,
    unknown_variant_occurrences: &mut HashSet<PathOccurrence>,
    unavailable_variant_occurrences: &mut HashSet<PathOccurrence>,
    base: String,
    argument_types: Vec<RecoveredType>,
) -> AlternativeRecovery {
    let argument_nodes: usize = argument_types.iter().map(|argument| argument.nodes).sum();
    let argument_types = argument_types
        .into_iter()
        .map(|argument| argument.ty)
        .collect::<Vec<_>>();
    let argument_types = match recover_unknown_variant_alternative(
        alternative,
        current_module,
        environment,
        &base,
        argument_nodes,
        argument_types,
        unknown_variant_occurrences,
    ) {
        Ok(recovered) => {
            return AlternativeRecovery {
                recovered: Some(recovered),
                invalid: true,
                complete: false,
            };
        }
        Err(argument_types) => argument_types,
    };
    let argument_types = match recover_ambiguous_variant_base(
        alternative,
        current_module,
        environment,
        &base,
        argument_nodes,
        argument_types,
        unavailable_variant_occurrences,
    ) {
        Ok(recovered) => return recovered,
        Err(argument_types) => argument_types,
    };
    let shell = Type::variant_refinement(
        base,
        vec![Type::Unknown; argument_types.len()],
        vec![alternative.variant.clone()],
    );
    if record_refinement_annotation_error(alternative, current_module, environment, errors, &shell)
    {
        return invalid_alternative_recovery();
    }
    crate::pipeline::record_variant_refinement_recovery_materialization(argument_types.len() + 1);
    let recovered = refinement_with_arguments(
        environment.canonicalize_type_annotation(shell, current_module),
        argument_types,
    )
    .map(|ty| RecoveredType {
        ty,
        nodes: argument_nodes + 1,
    });
    crate::pipeline::record_variant_refinement_recovery_type_materialization(1);
    let complete = recovered.is_some();
    AlternativeRecovery {
        invalid: !complete
            || alternative
                .variant
                .as_bytes()
                .first()
                .is_some_and(u8::is_ascii_lowercase),
        recovered,
        complete,
    }
}

fn record_refinement_annotation_error(
    alternative: &veln_ast::VariantRefinementAlternative,
    current_module: Option<&str>,
    environment: &TypeEnvironment,
    errors: &mut Vec<(String, String, SourceSpan)>,
    shell: &Type,
) -> bool {
    let Some(error) = environment.variant_refinement_annotation_error(shell, current_module) else {
        return false;
    };
    let written = format!(
        "{}::{}",
        written_refinement_base(alternative),
        alternative.variant
    );
    crate::pipeline::record_variant_refinement_recovery_materialization(written.len());
    errors.push((written, error, alternative_span(alternative)));
    true
}

fn recover_ambiguous_variant_base(
    alternative: &veln_ast::VariantRefinementAlternative,
    current_module: Option<&str>,
    environment: &TypeEnvironment,
    base: &str,
    argument_nodes: usize,
    argument_types: Vec<Type>,
    unavailable_variant_occurrences: &mut HashSet<PathOccurrence>,
) -> Result<AlternativeRecovery, Vec<Type>> {
    let Some(descriptor) = environment.variant_refinement_ambiguous_recovery_descriptor(
        base,
        argument_types.len(),
        &alternative.variant,
        current_module,
    ) else {
        return Err(argument_types);
    };
    unavailable_variant_occurrences.insert(span_occurrence(&alternative.span));
    Ok(AlternativeRecovery {
        recovered: Some(RecoveredType {
            ty: Type::resolved_named(
                environment
                    .adts
                    .canonical_type_name_for_descriptor(descriptor),
                descriptor.identity(),
                argument_types,
            ),
            nodes: argument_nodes + 1,
        }),
        invalid: true,
        complete: false,
    })
}

#[allow(clippy::too_many_arguments)]
fn recover_unknown_variant_alternative(
    alternative: &veln_ast::VariantRefinementAlternative,
    current_module: Option<&str>,
    environment: &TypeEnvironment,
    base: &str,
    argument_nodes: usize,
    argument_types: Vec<Type>,
    unknown_variant_occurrences: &mut HashSet<PathOccurrence>,
) -> Result<RecoveredType, Vec<Type>> {
    let Some(descriptor) = environment.variant_refinement_unknown_descriptor(
        base,
        argument_types.len(),
        &alternative.variant,
        current_module,
    ) else {
        return Err(argument_types);
    };
    unknown_variant_occurrences.insert(span_occurrence(&alternative.span));
    Ok(RecoveredType {
        ty: Type::resolved_named(
            environment
                .adts
                .canonical_type_name_for_descriptor(descriptor),
            descriptor.identity(),
            argument_types,
        ),
        nodes: argument_nodes + 1,
    })
}
