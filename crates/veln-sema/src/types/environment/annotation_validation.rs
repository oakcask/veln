use super::*;

impl TypeEnvironment {
    pub(crate) fn annotation_effect_declarations(
        &self,
    ) -> super::super::call_query_facts::AnnotationEffectDeclarations {
        super::super::call_query_facts::AnnotationEffectDeclarations {
            effects: self.effects.clone(),
            companion_access_targets: self.companion_effect_access_targets.clone(),
        }
    }

    // Acceptance is independent of the canonical recovery type. In particular,
    // a rejected refinement can recover to an ordinary nominal type or Unknown,
    // and schema-only primitives can retain an otherwise usable parsed shape.
    // This query emits no diagnostics, including for owner-prevalidated sources.
    pub(crate) fn annotation_is_accepted(
        &self,
        ty: &Type,
        refinements: &[veln_ast::VariantRefinementType],
        paths: &[veln_ast::TypePathSegments],
        current_module: Option<&str>,
        current_package: Option<&str>,
        type_parameters: &TypeParameterIdentityContext<'_>,
    ) -> bool {
        !crate::analysis::annotation_has_schema_primitive(ty)
            && paths.iter().all(|path| {
                let name = path.segments.join("::");
                (path.segments.len() == 1
                    && path.type_argument_count == 0
                    && type_parameters.identity(&name).is_some())
                    || self.annotation_type_path_is_resolved_in_owner(
                        &name,
                        path.type_argument_count,
                        current_module,
                        current_package,
                    )
            })
            && !crate::analysis::annotation_has_unavailable_refinement_identity_with_context(
                refinements,
                paths,
                current_module,
                self,
                type_parameters,
            )
            && self
                .recovered_variant_refinement_annotation_error(paths, current_module)
                .is_none()
            && self
                .variant_refinement_annotation_error(ty, current_module)
                .is_none()
    }
}

// Compile the query-boundary evidence inside `types`, whose collectors are
// intentionally not exported as public compiler APIs.
#[cfg(test)]
#[path = "../../tests/generic_public_scheme_aliases/joint/annotation_queries.rs"]
mod annotation_queries;
