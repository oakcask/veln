use super::*;

// Owner and source occurrence identify the annotation, not its recovered type
// or any diagnostic emitted for it. Absence means this snapshot has no fact.
#[derive(Clone, Default)]
pub(crate) struct LocalAnnotationAcceptance {
    annotations: HashMap<AnnotationSite, bool>,
}

#[derive(Clone, PartialEq, Eq, Hash)]
struct AnnotationSite {
    package: Option<String>,
    module: Option<String>,
    file: SourcePath,
    offset: usize,
}

impl AnnotationSite {
    fn new(span: &SourceSpan, module: Option<&str>, package: Option<&str>) -> Self {
        Self {
            package: package.map(str::to_owned),
            module: module.map(str::to_owned),
            file: span.file.clone(),
            offset: span.start.offset,
        }
    }
}

impl LocalAnnotationAcceptance {
    pub(crate) fn insert(
        &mut self,
        span: &SourceSpan,
        module: Option<&str>,
        package: Option<&str>,
        accepted: bool,
    ) {
        self.annotations
            .insert(AnnotationSite::new(span, module, package), accepted);
    }

    pub(crate) fn get(
        &self,
        span: &SourceSpan,
        module: Option<&str>,
        package: Option<&str>,
    ) -> Option<bool> {
        self.annotations
            .get(&AnnotationSite::new(span, module, package))
            .copied()
    }
}

impl TypeEnvironment {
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
