mod annotation_diagnostics;
mod annotation_traversal;
mod argument_recovery;
mod diagnostic_rendering;
mod recovered_types;
mod recovery_selection;
mod union_recovery;

use annotation_diagnostics::{
    collect_annotation_with_context, collect_declaration_annotation,
    collect_declaration_annotation_with_context, joined_span,
};
pub(crate) use annotation_traversal::check_variant_refinement_bases;
use argument_recovery::collect_refinement_argument_types;
#[cfg(test)]
pub(crate) use diagnostic_rendering::DiagnosticRecordRenderWork;
#[cfg(test)]
pub(crate) use diagnostic_rendering::reset_diagnostic_record_render_work;
#[cfg(test)]
pub(crate) use diagnostic_rendering::take_diagnostic_record_render_work;
use diagnostic_rendering::variant_refinement_base_renders;
use recovered_types::{
    alternative_span, canonicalize_recovered_refinement, merge_refinement_alternative,
    refinement_with_arguments, same_variant_refinement_base, span_occurrence, type_node_count,
    variant_refinement_base_identity_and_arguments,
};
pub(crate) use recovery_selection::annotation_has_invalid_refinement;
pub(crate) use recovery_selection::annotation_has_unavailable_refinement_identity_with_context;
use recovery_selection::{
    alternative_is_selected, annotation_has_base_failure, annotation_needs_recovery,
};
use union_recovery::{collect_independent_refinement_errors, collect_refinement_union};

use std::collections::{HashMap, HashSet};

use veln_ast::{
    BodyLine, BodyLineKind, Expr, ExprKind, FunctionKind, SurfaceModule, TypePathSegments,
};
use veln_diagnostics::{Diagnostic, DiagnosticKind, JsonValue, Severity};
use veln_source::SourceSpan;

use crate::diagnostics::{span_json, type_details};
use crate::semantic_model::Type;
use crate::type_syntax::parse_type_annotation_with_recovery_slots;
use crate::types::{TypeEnvironment, TypeParameterIdentityContext, VariantRefinementBaseFailure};

use crate::variant_refinement_rendering::{render_type_argument, written_refinement_base};

pub(crate) struct VariantRefinementBaseDiagnostic {
    pub(crate) diagnostic: Diagnostic,
    pub(crate) ordering_scope: SourceSpan,
    pub(crate) union_scope: Option<SourceSpan>,
}

struct VariantUnionBaseFailure {
    expected_base_type: String,
    actual_base_type: String,
    expected_span: SourceSpan,
    actual_span: SourceSpan,
    union_scope: SourceSpan,
}

struct RecoveredType {
    ty: Type,
    nodes: usize,
}

#[derive(Default)]
struct AnnotationRecovery {
    errors: Vec<(String, String, SourceSpan)>,
    union_base_failures: Vec<VariantUnionBaseFailure>,
    unknown_variant_occurrences: HashSet<PathOccurrence>,
    unavailable_variant_occurrences: HashSet<PathOccurrence>,
    unresolved_base_occurrences: HashSet<PathOccurrence>,
}

struct AlternativeRecovery {
    recovered: Option<RecoveredType>,
    invalid: bool,
    complete: bool,
}

#[derive(Clone, Copy)]
struct ParseDiagnosticLocation {
    context: &'static str,
    recovery_anchor: &'static str,
}

impl ParseDiagnosticLocation {
    const fn type_annotation(context: &'static str) -> Self {
        Self {
            context,
            recovery_anchor: "type annotation",
        }
    }

    const fn type_argument(context: &'static str) -> Self {
        Self {
            context,
            recovery_anchor: "type argument",
        }
    }
}

pub(crate) fn variant_refinement_is_fully_resolved(
    refinement: &veln_ast::VariantRefinementType,
    current_module: Option<&str>,
    environment: &TypeEnvironment,
) -> bool {
    let mut errors = Vec::new();
    let mut visited_paths = HashMap::new();
    let mut union_base_failures = Vec::new();
    let mut unknown_variant_occurrences = HashSet::new();
    let mut unavailable_variant_occurrences = HashSet::new();
    let mut unresolved_base_occurrences = HashSet::new();
    let declaration_type_parameters = TypeParameterIdentityContext::new(&[]);
    let mut materialized_refinements = HashMap::new();
    let (_, recovered) = collect_refinement_union(
        refinement,
        current_module,
        environment,
        &mut errors,
        &mut visited_paths,
        &mut union_base_failures,
        &mut unknown_variant_occurrences,
        &mut unavailable_variant_occurrences,
        &mut unresolved_base_occurrences,
        &declaration_type_parameters,
        &mut materialized_refinements,
    );
    recovered.is_some()
}

pub(crate) fn independent_annotation_errors(
    refinements: &[veln_ast::VariantRefinementType],
    paths: &[TypePathSegments],
    current_module: Option<&str>,
    environment: &TypeEnvironment,
) -> Vec<(String, String, SourceSpan)> {
    analyze_annotation(refinements, paths, current_module, environment, &[]).errors
}

fn analyze_annotation(
    refinements: &[veln_ast::VariantRefinementType],
    paths: &[TypePathSegments],
    current_module: Option<&str>,
    environment: &TypeEnvironment,
    type_parameters: &[String],
) -> AnnotationRecovery {
    let declaration_type_parameters = TypeParameterIdentityContext::new(type_parameters);
    analyze_annotation_with_context(
        refinements,
        paths,
        current_module,
        environment,
        &declaration_type_parameters,
    )
}

fn analyze_annotation_with_context(
    refinements: &[veln_ast::VariantRefinementType],
    paths: &[TypePathSegments],
    current_module: Option<&str>,
    environment: &TypeEnvironment,
    declaration_type_parameters: &TypeParameterIdentityContext<'_>,
) -> AnnotationRecovery {
    #[cfg(test)]
    {
        let (recovery, cloned_nodes) = crate::semantic_model::measure_type_clone_nodes(|| {
            analyze_annotation_unmeasured(
                refinements,
                paths,
                current_module,
                environment,
                declaration_type_parameters,
            )
        });
        crate::pipeline::record_variant_refinement_recovery_type_clones(cloned_nodes);
        recovery
    }
    #[cfg(not(test))]
    analyze_annotation_unmeasured(
        refinements,
        paths,
        current_module,
        environment,
        declaration_type_parameters,
    )
}

fn analyze_annotation_unmeasured(
    refinements: &[veln_ast::VariantRefinementType],
    paths: &[TypePathSegments],
    current_module: Option<&str>,
    environment: &TypeEnvironment,
    declaration_type_parameters: &TypeParameterIdentityContext<'_>,
) -> AnnotationRecovery {
    let mut recovery = AnnotationRecovery::default();
    let mut visited_paths = HashMap::new();
    let mut materialized_refinements = HashMap::new();
    collect_independent_refinement_errors(
        refinements,
        paths,
        current_module,
        environment,
        &mut recovery.errors,
        &mut visited_paths,
        &mut recovery.union_base_failures,
        &mut recovery.unknown_variant_occurrences,
        &mut recovery.unavailable_variant_occurrences,
        &mut recovery.unresolved_base_occurrences,
        declaration_type_parameters,
        &mut materialized_refinements,
    );
    collect_independent_structural_arity_errors(
        paths,
        current_module,
        environment,
        &mut recovery.errors,
        &mut visited_paths,
        declaration_type_parameters,
    );
    recovery
}

fn collect_independent_structural_arity_errors(
    paths: &[TypePathSegments],
    current_module: Option<&str>,
    environment: &TypeEnvironment,
    errors: &mut Vec<(String, String, SourceSpan)>,
    visited_paths: &mut HashMap<PathOccurrence, bool>,
    declaration_type_parameters: &TypeParameterIdentityContext<'_>,
) {
    // Argument recovery can already have reported this exact structural error.
    // Keep distinct source occurrences and different errors at the same span.
    let mut reported_errors = errors
        .iter()
        .map(|(_, error, span)| (span_occurrence(span), error.clone()))
        .collect::<HashSet<_>>();
    for path in paths {
        crate::pipeline::record_variant_refinement_recovery_work(1);
        let path_span = joined_span(&path.segment_spans).resolved_or_generated();
        let occurrence = (
            path_span.file.clone(),
            path_span.start.offset,
            path_span.end.offset,
        );
        if visited_paths.get(&occurrence).copied() == Some(true) {
            continue;
        }
        let name = path.segments.join("::");
        if let Some(error) = environment.type_path_arity_error_with_context(
            &name,
            path.type_argument_count,
            current_module,
            declaration_type_parameters,
        ) {
            if reported_errors.insert((span_occurrence(&path.application_span), error.clone())) {
                errors.push((path.written.clone(), error, path.application_span.clone()));
            }
        }
    }
}

type PathOccurrence = (veln_source::SourcePath, usize, usize);
