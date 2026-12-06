use super::*;

pub(crate) fn annotation_has_invalid_refinement(
    refinements: &[veln_ast::VariantRefinementType],
    paths: &[TypePathSegments],
    current_module: Option<&str>,
    environment: &TypeEnvironment,
    type_parameters: &[String],
) -> bool {
    let type_parameter_context = TypeParameterIdentityContext::new(type_parameters);
    annotation_has_lowercase_final(refinements, current_module, environment)
        || annotation_has_type_parameter_base_arity_failure(
            refinements,
            current_module,
            environment,
            &type_parameter_context,
        )
        || annotation_has_base_failure(
            refinements,
            paths,
            current_module,
            environment,
            &type_parameter_context,
        )
        || (annotation_needs_recovery(
            refinements,
            paths,
            current_module,
            environment,
            &type_parameter_context,
        ) && {
            let recovery = analyze_annotation(
                refinements,
                paths,
                current_module,
                environment,
                type_parameters,
            );
            !recovery.unknown_variant_occurrences.is_empty()
                || !recovery.union_base_failures.is_empty()
        })
}

pub(crate) fn annotation_has_unavailable_refinement_identity_with_context(
    refinements: &[veln_ast::VariantRefinementType],
    paths: &[TypePathSegments],
    current_module: Option<&str>,
    environment: &TypeEnvironment,
    type_parameter_context: &TypeParameterIdentityContext<'_>,
) -> bool {
    annotation_has_type_parameter_base_arity_failure(
        refinements,
        current_module,
        environment,
        type_parameter_context,
    ) || annotation_has_ambiguous_module_qualifier(refinements, current_module, environment)
        || annotation_has_unavailable_declared_base(refinements, current_module, environment)
        || annotation_has_base_failure(
            refinements,
            paths,
            current_module,
            environment,
            type_parameter_context,
        )
        || (annotation_needs_recovery(
            refinements,
            paths,
            current_module,
            environment,
            type_parameter_context,
        ) && {
            let recovery = analyze_annotation_with_context(
                refinements,
                paths,
                current_module,
                environment,
                type_parameter_context,
            );
            (annotation_has_lowercase_final(refinements, current_module, environment)
                && !recovery.errors.is_empty())
                || !recovery.unknown_variant_occurrences.is_empty()
                || !recovery.unavailable_variant_occurrences.is_empty()
                || !recovery.unresolved_base_occurrences.is_empty()
                || !recovery.union_base_failures.is_empty()
        })
}

fn annotation_has_unavailable_declared_base(
    refinements: &[veln_ast::VariantRefinementType],
    current_module: Option<&str>,
    environment: &TypeEnvironment,
) -> bool {
    refinements.iter().any(|refinement| {
        refinement.alternatives.iter().any(|alternative| {
            if !alternative_is_selected(alternative, current_module, environment) {
                return false;
            }
            let base = alternative.base.segments.join("::");
            environment
                .variant_refinement_base_has_unavailable_declared_identity(&base, current_module)
                || alternative.type_arguments.iter().any(|argument| {
                    annotation_has_unavailable_declared_base(
                        &argument.ty_refinements,
                        current_module,
                        environment,
                    )
                })
        })
    })
}

fn annotation_has_ambiguous_module_qualifier(
    refinements: &[veln_ast::VariantRefinementType],
    current_module: Option<&str>,
    environment: &TypeEnvironment,
) -> bool {
    refinements.iter().any(|refinement| {
        refinement.alternatives.iter().any(|alternative| {
            if !alternative_is_selected(alternative, current_module, environment) {
                return false;
            }
            let base = alternative.base.segments.join("::");
            environment
                .variant_refinement_base_has_ambiguous_module_qualifier(&base, current_module)
                || alternative.type_arguments.iter().any(|argument| {
                    annotation_has_ambiguous_module_qualifier(
                        &argument.ty_refinements,
                        current_module,
                        environment,
                    )
                })
        })
    })
}

fn annotation_has_type_parameter_base_arity_failure(
    refinements: &[veln_ast::VariantRefinementType],
    current_module: Option<&str>,
    environment: &TypeEnvironment,
    type_parameters: &TypeParameterIdentityContext<'_>,
) -> bool {
    refinements.iter().any(|refinement| {
        refinement.alternatives.iter().any(|alternative| {
            if !alternative_is_selected(alternative, current_module, environment) {
                return false;
            }
            let base = alternative.base.segments.join("::");
            (!base.contains("::")
                && type_parameters.ordinal(&base).is_some()
                && !alternative.type_arguments.is_empty())
                || alternative.type_arguments.iter().any(|argument| {
                    annotation_has_type_parameter_base_arity_failure(
                        &argument.ty_refinements,
                        current_module,
                        environment,
                        type_parameters,
                    )
                })
        })
    })
}

fn annotation_has_lowercase_final(
    refinements: &[veln_ast::VariantRefinementType],
    current_module: Option<&str>,
    environment: &TypeEnvironment,
) -> bool {
    refinements.iter().any(|refinement| {
        refinement.alternatives.iter().any(|alternative| {
            alternative_is_selected(alternative, current_module, environment)
                && (alternative
                    .variant
                    .as_bytes()
                    .first()
                    .is_some_and(u8::is_ascii_lowercase)
                    || alternative.type_arguments.iter().any(|argument| {
                        annotation_has_lowercase_final(
                            &argument.ty_refinements,
                            current_module,
                            environment,
                        )
                    }))
        })
    })
}

pub(super) fn alternative_is_selected(
    alternative: &veln_ast::VariantRefinementAlternative,
    current_module: Option<&str>,
    environment: &TypeEnvironment,
) -> bool {
    environment.variant_refinement_syntax_candidate_is_selected(
        &alternative.base.segments,
        alternative.type_arguments.len(),
        &alternative.variant,
        current_module,
    )
}

pub(super) fn annotation_needs_recovery(
    refinements: &[veln_ast::VariantRefinementType],
    paths: &[TypePathSegments],
    current_module: Option<&str>,
    environment: &TypeEnvironment,
    type_parameters: &TypeParameterIdentityContext<'_>,
) -> bool {
    if paths
        .iter()
        .any(|path| recovered_path_needs_analysis(path, current_module, environment))
    {
        return true;
    }
    let mut pending = refinements.iter().collect::<Vec<_>>();
    while let Some(refinement) = pending.pop() {
        if refinement_has_selected_union(refinement, current_module, environment) {
            return true;
        }
        for alternative in &refinement.alternatives {
            if !alternative_is_selected(alternative, current_module, environment) {
                continue;
            }
            if refinement_alternative_needs_analysis(
                alternative,
                current_module,
                environment,
                type_parameters,
            ) {
                return true;
            }
            pending.extend(
                alternative
                    .type_arguments
                    .iter()
                    .flat_map(|argument| argument.ty_refinements.iter()),
            );
        }
    }
    false
}

fn recovered_path_needs_analysis(
    path: &TypePathSegments,
    current_module: Option<&str>,
    environment: &TypeEnvironment,
) -> bool {
    environment
        .recovered_variant_refinement_base_failure(&path.segments, current_module)
        .is_some()
        || environment
            .recovered_variant_refinement_unknown_descriptor(&path.segments, current_module)
            .is_some()
}

fn refinement_has_selected_union(
    refinement: &veln_ast::VariantRefinementType,
    current_module: Option<&str>,
    environment: &TypeEnvironment,
) -> bool {
    refinement.alternatives.len() > 1
        && refinement
            .alternatives
            .iter()
            .filter(|alternative| alternative_is_selected(alternative, current_module, environment))
            .count()
            > 1
}

fn refinement_alternative_needs_analysis(
    alternative: &veln_ast::VariantRefinementAlternative,
    current_module: Option<&str>,
    environment: &TypeEnvironment,
    type_parameters: &TypeParameterIdentityContext<'_>,
) -> bool {
    if alternative
        .variant
        .as_bytes()
        .first()
        .is_some_and(u8::is_ascii_lowercase)
    {
        return true;
    }
    let base = alternative.base.segments.join("::");
    environment
        .variant_refinement_base_failure(&base, alternative.type_arguments.len(), current_module)
        .is_some()
        || environment
            .type_path_arity_error_with_context(
                &base,
                alternative.type_arguments.len(),
                current_module,
                type_parameters,
            )
            .is_some()
        || environment.variant_refinement_base_is_unresolved(&base, current_module, type_parameters)
        || environment.variant_refinement_base_has_ambiguous_module_qualifier(&base, current_module)
        || environment
            .variant_refinement_unknown_descriptor(
                &base,
                alternative.type_arguments.len(),
                &alternative.variant,
                current_module,
            )
            .is_some()
}

pub(super) fn annotation_has_base_failure(
    refinements: &[veln_ast::VariantRefinementType],
    paths: &[TypePathSegments],
    current_module: Option<&str>,
    environment: &TypeEnvironment,
    type_parameters: &TypeParameterIdentityContext<'_>,
) -> bool {
    paths.iter().any(|path| {
        environment
            .recovered_variant_refinement_base_failure(&path.segments, current_module)
            .is_some()
    }) || refinements.iter().any(|refinement| {
        refinement.alternatives.iter().any(|alternative| {
            if !alternative_is_selected(alternative, current_module, environment) {
                return false;
            }
            let base = alternative.base.segments.join("::");
            environment
                .variant_refinement_base_failure(
                    &base,
                    alternative.type_arguments.len(),
                    current_module,
                )
                .is_some()
                || environment.variant_refinement_base_is_unresolved(
                    &base,
                    current_module,
                    type_parameters,
                )
                || alternative.type_arguments.iter().any(|argument| {
                    annotation_has_base_failure(
                        &argument.ty_refinements,
                        &argument.ty_paths,
                        current_module,
                        environment,
                        type_parameters,
                    )
                })
        })
    })
}
