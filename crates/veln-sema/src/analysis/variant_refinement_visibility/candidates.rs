use super::*;

mod structured;
use structured::structured_exposure_candidates;

pub(super) fn root_exposure_candidates(
    annotation_span: &SourceSpan,
    annotation_text: Option<&str>,
    refinements: &[VariantRefinementType],
    paths: &[TypePathSegments],
) -> Vec<RefinementExposureCandidate> {
    let Some(annotation_text) = annotation_text else {
        return Vec::new();
    };
    record_visibility_root_classification(annotation_text.len());
    if annotation_text.trim_start().starts_with('{')
        && !annotation_text.contains('<')
        && !annotation_text.contains("fn")
    {
        return record_exposure_candidates(refinements);
    }
    if refinements.is_empty() {
        return recovered_root_exposure_candidates(
            annotation_span,
            annotation_text,
            refinements,
            paths,
        );
    }
    record_visibility_structural_parse();
    let (ty, used_structure_only_parse) = match parse_type_annotation(annotation_text) {
        Ok(ty) => (ty, false),
        Err(_) => {
            let Ok(ty) = parse_type_annotation_structure(annotation_text) else {
                let recovered = recovered_root_exposure_candidates(
                    annotation_span,
                    annotation_text,
                    refinements,
                    paths,
                );
                return if recovered.is_empty() && annotation_text.trim_start().starts_with('{') {
                    record_exposure_candidates(refinements)
                } else {
                    recovered
                };
            };
            (ty, true)
        }
    };
    let candidates = structured_exposure_candidates(
        annotation_span,
        &ty,
        refinements,
        paths,
        used_structure_only_parse,
    );
    if candidates.is_empty() {
        recovered_root_exposure_candidates(annotation_span, annotation_text, refinements, paths)
    } else {
        candidates
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub(super) enum StructuralExposureSegment {
    TypeArgument(usize),
    FunctionParameter(usize),
    FunctionResult,
    RecordField(String),
    UnionAlternative(usize),
}

pub(super) struct StructuralExposurePathNode {
    pub(super) parent: Option<usize>,
    pub(super) segment: StructuralExposureSegment,
}

fn record_exposure_candidates(
    refinements: &[VariantRefinementType],
) -> Vec<RefinementExposureCandidate> {
    let mut candidates = Vec::new();
    let mut candidate_tails = Vec::new();
    let mut path_nodes = Vec::new();
    let mut record_path = Vec::<usize>::new();
    let mut structural_path_nodes = Vec::new();
    for refinement in refinements {
        let Some(path) = &refinement.record_field_path else {
            continue;
        };
        if !extend_record_path(path, &mut record_path, &mut path_nodes) {
            continue;
        }
        append_record_refinement_candidates(
            refinement,
            record_path.last().copied(),
            &mut candidates,
            &mut candidate_tails,
            &mut structural_path_nodes,
        );
    }
    let arena = Arc::<[RecordFieldPathNode]>::from(path_nodes);
    let structural_arena = Arc::<[StructuralExposurePathNode]>::from(structural_path_nodes);
    for (candidate, tail) in candidates.iter_mut().zip(candidate_tails) {
        candidate.record_path = tail.map(|tail| RecordFieldPathRef {
            arena: Arc::clone(&arena),
            tail,
        });
        candidate.structural_path =
            candidate
                .structural_path_tail
                .map(|tail| StructuralExposurePathRef {
                    arena: Arc::clone(&structural_arena),
                    tail,
                });
    }
    candidates
}

fn extend_record_path(
    path: &RecordFieldPath,
    record_path: &mut Vec<usize>,
    path_nodes: &mut Vec<RecordFieldPathNode>,
) -> bool {
    if path.shared_prefix_len > record_path.len() {
        record_path.clear();
        return false;
    }
    record_path.truncate(path.shared_prefix_len);
    for field in &path.suffix {
        record_visibility_path_node_construction(1);
        path_nodes.push(RecordFieldPathNode {
            parent: record_path.last().copied(),
            field: field.clone(),
        });
        record_path.push(path_nodes.len() - 1);
    }
    true
}

fn append_record_refinement_candidates(
    refinement: &VariantRefinementType,
    record_path_tail: Option<usize>,
    candidates: &mut Vec<RefinementExposureCandidate>,
    candidate_tails: &mut Vec<Option<usize>>,
    structural_path_nodes: &mut Vec<StructuralExposurePathNode>,
) {
    let has_union = refinement.alternatives.len() > 1;
    record_visibility_candidate_construction(refinement.alternatives.len());
    for (alternative_index, alternative) in refinement.alternatives.iter().enumerate() {
        let mut candidate = refinement_candidate(alternative);
        candidate.structural_span = Some(refinement.span.clone());
        if has_union {
            candidate.structural_path_tail = Some(structural_path_nodes.len());
            structural_path_nodes.push(StructuralExposurePathNode {
                parent: None,
                segment: StructuralExposureSegment::UnionAlternative(alternative_index),
            });
            record_visibility_structural_path_node();
        }
        candidates.push(candidate);
        candidate_tails.push(record_path_tail);
    }
}

fn recovered_root_exposure_candidates(
    annotation_span: &SourceSpan,
    annotation_text: &str,
    refinements: &[VariantRefinementType],
    paths: &[TypePathSegments],
) -> Vec<RefinementExposureCandidate> {
    record_visibility_candidate_construction(
        refinements
            .iter()
            .map(|refinement| refinement.alternatives.len())
            .sum(),
    );
    let structured_candidates = refinements
        .iter()
        .flat_map(|refinement| refinement.alternatives.iter())
        .map(refinement_candidate)
        .collect::<Vec<_>>();
    let nested_path_occurrences = nested_type_argument_occurrences(refinements);
    let recovered_candidates = recovered_type_path_candidates(
        annotation_span,
        annotation_text,
        paths,
        &nested_path_occurrences,
        &structured_candidates,
    );
    let mut candidates = structured_candidates;
    candidates.extend(recovered_candidates);
    candidates.sort_by_key(|candidate| candidate.occurrence_span.start.offset);
    if direct_root_sequence(annotation_text, &candidates) {
        candidates
    } else {
        Vec::new()
    }
}

fn recovered_type_path_candidates(
    annotation_span: &SourceSpan,
    annotation_text: &str,
    paths: &[TypePathSegments],
    nested_path_occurrences: &HashSet<(veln_source::SourcePath, usize, usize)>,
    structured_candidates: &[RefinementExposureCandidate],
) -> Vec<RefinementExposureCandidate> {
    let mut candidate_occurrences = structured_candidates
        .iter()
        .map(|candidate| occurrence_key(&candidate.occurrence_span))
        .collect::<HashSet<_>>();
    let mut candidates = Vec::new();
    for path in paths {
        if path.segments.len() < 2
            || !span_within(&path.application_span, annotation_span)
            || !path.segments.last().is_some_and(|segment| {
                segment
                    .as_bytes()
                    .first()
                    .is_some_and(u8::is_ascii_uppercase)
            })
        {
            continue;
        }
        record_visibility_occurrence_lookup(1);
        if nested_path_occurrences.contains(&occurrence_key(&path.application_span)) {
            continue;
        }
        if !candidate_occurrences.insert(occurrence_key(&path.application_span)) {
            continue;
        }
        let variant_index = path.segments.len() - 1;
        let written_type =
            annotation_occurrence_text(annotation_span, annotation_text, &path.application_span)
                .unwrap_or_else(|| path.written.clone());
        record_visibility_candidate_construction(1);
        candidates.push(RefinementExposureCandidate {
            written_base: path.segments[..variant_index].join("::"),
            type_argument_count: path.type_argument_count,
            written_variant: path.segments[variant_index].clone(),
            written_type,
            type_arguments: None,
            base_span: path.segment_spans[variant_index - 1].clone(),
            variant_span: path.segment_spans[variant_index].clone(),
            occurrence_span: path.application_span.clone(),
            record_path: None,
            structural_span: None,
            structural_path: None,
            structural_path_tail: None,
            has_type_argument: false,
            has_function_position: false,
            has_record_field: false,
        });
    }
    candidates
}

fn nested_type_argument_occurrences(
    refinements: &[VariantRefinementType],
) -> HashSet<(veln_source::SourcePath, usize, usize)> {
    let mut occurrences = HashSet::new();
    for path in refinements
        .iter()
        .flat_map(|refinement| refinement.alternatives.iter())
        .flat_map(|alternative| alternative.type_arguments.iter())
        .flat_map(|argument| argument.ty_paths.iter())
    {
        record_visibility_occurrence_lookup(1);
        occurrences.insert(occurrence_key(&path.application_span));
    }
    occurrences
}

fn refinement_candidate(
    alternative: &veln_ast::VariantRefinementAlternative,
) -> RefinementExposureCandidate {
    let type_arguments = alternative
        .type_arguments
        .iter()
        .map(render_type_argument)
        .collect::<Vec<_>>();
    let written_type = render_refinement_alternative(alternative);
    RefinementExposureCandidate {
        written_base: alternative.base.segments.join("::"),
        type_argument_count: alternative.type_arguments.len(),
        written_variant: alternative.variant.clone(),
        written_type,
        type_arguments: Some(type_arguments),
        base_span: alternative
            .base
            .segment_spans
            .last()
            .expect("type path has a segment")
            .clone(),
        variant_span: alternative.variant_span.clone(),
        occurrence_span: alternative.span.clone(),
        record_path: None,
        structural_span: None,
        structural_path: None,
        structural_path_tail: None,
        has_type_argument: false,
        has_function_position: false,
        has_record_field: false,
    }
}

fn annotation_occurrence_text(
    annotation_span: &SourceSpan,
    annotation_text: &str,
    occurrence_span: &SourceSpan,
) -> Option<String> {
    if occurrence_span.file != annotation_span.file {
        return None;
    }
    let start = occurrence_span
        .start
        .offset
        .checked_sub(annotation_span.start.offset)?;
    let end = occurrence_span
        .end
        .offset
        .checked_sub(annotation_span.start.offset)?;
    annotation_text.get(start..end).map(str::to_string)
}

fn span_within(candidate: &SourceSpan, enclosing: &SourceSpan) -> bool {
    candidate.file == enclosing.file
        && candidate.start.offset >= enclosing.start.offset
        && candidate.end.offset <= enclosing.end.offset
}

fn occurrence_key(span: &SourceSpan) -> (veln_source::SourcePath, usize, usize) {
    (span.file.clone(), span.start.offset, span.end.offset)
}

fn direct_root_sequence(annotation_text: &str, candidates: &[RefinementExposureCandidate]) -> bool {
    if candidates.is_empty() {
        return false;
    }
    let expected = candidates
        .iter()
        .map(|candidate| compact_type_text(&candidate.written_type))
        .collect::<Vec<_>>()
        .join("|");
    compact_type_text(annotation_text) == expected
}

fn compact_type_text(text: &str) -> String {
    text.chars()
        .filter(|character| !character.is_whitespace())
        .collect()
}

pub(super) struct RefinementExposureCandidate {
    pub(super) written_base: String,
    pub(super) type_argument_count: usize,
    pub(super) written_variant: String,
    pub(super) written_type: String,
    pub(super) type_arguments: Option<Vec<String>>,
    pub(super) base_span: SourceSpan,
    pub(super) variant_span: SourceSpan,
    pub(super) occurrence_span: SourceSpan,
    pub(super) record_path: Option<RecordFieldPathRef>,
    pub(super) structural_span: Option<SourceSpan>,
    pub(super) structural_path: Option<StructuralExposurePathRef>,
    pub(super) structural_path_tail: Option<usize>,
    pub(super) has_type_argument: bool,
    pub(super) has_function_position: bool,
    pub(super) has_record_field: bool,
}

#[derive(Clone)]
pub(super) struct StructuralExposurePathRef {
    pub(super) arena: Arc<[StructuralExposurePathNode]>,
    pub(super) tail: usize,
}

pub(super) struct RecordFieldPathNode {
    pub(super) parent: Option<usize>,
    pub(super) field: String,
}

#[derive(Clone)]
pub(super) struct RecordFieldPathRef {
    pub(super) arena: Arc<[RecordFieldPathNode]>,
    pub(super) tail: usize,
}

impl RecordFieldPathRef {
    pub(super) fn node_identity(&self) -> usize {
        std::ptr::from_ref(&self.arena[self.tail]) as usize
    }
}
