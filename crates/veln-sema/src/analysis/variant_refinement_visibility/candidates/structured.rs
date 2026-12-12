use super::*;

#[derive(Default)]
struct StructuralExposureTraversal {
    segments: Vec<StructuralExposureSegment>,
    active_nodes: Vec<usize>,
    nodes: Vec<StructuralExposurePathNode>,
    type_arguments: usize,
    function_positions: usize,
    record_fields: usize,
}

impl StructuralExposureTraversal {
    fn push(&mut self, segment: StructuralExposureSegment) {
        match &segment {
            StructuralExposureSegment::TypeArgument(_) => self.type_arguments += 1,
            StructuralExposureSegment::FunctionParameter(_)
            | StructuralExposureSegment::FunctionResult => self.function_positions += 1,
            StructuralExposureSegment::RecordField(_) => self.record_fields += 1,
            StructuralExposureSegment::UnionAlternative(_) => {}
        }
        let node = self.nodes.len();
        self.nodes.push(StructuralExposurePathNode {
            parent: self.active_nodes.last().copied(),
            segment: segment.clone(),
        });
        self.segments.push(segment);
        self.active_nodes.push(node);
        record_visibility_structural_path_node();
        record_visibility_path_depth(self.segments.len());
    }

    fn pop(&mut self) {
        match self.segments.pop() {
            Some(StructuralExposureSegment::TypeArgument(_)) => self.type_arguments -= 1,
            Some(
                StructuralExposureSegment::FunctionParameter(_)
                | StructuralExposureSegment::FunctionResult,
            ) => self.function_positions -= 1,
            Some(StructuralExposureSegment::RecordField(_)) => self.record_fields -= 1,
            Some(StructuralExposureSegment::UnionAlternative(_)) | None => {}
        }
        self.active_nodes.pop();
    }

    fn tail(&self) -> Option<usize> {
        self.active_nodes.last().copied()
    }
}

#[derive(Clone, Copy)]
struct ExposureTraversalContext<'a> {
    annotation_span: &'a SourceSpan,
    placeholders: bool,
    enclosing_structural_span: Option<&'a SourceSpan>,
}

pub(super) fn structured_exposure_candidates(
    annotation_span: &SourceSpan,
    ty: &Type,
    refinements: &[VariantRefinementType],
    paths: &[TypePathSegments],
    used_structure_only_parse: bool,
) -> Vec<RefinementExposureCandidate> {
    let mut candidates = Vec::new();
    let mut refinements = refinements.iter().peekable();
    let mut path = StructuralExposureTraversal::default();
    collect_type_exposures(
        ExposureTraversalContext {
            annotation_span,
            placeholders: false,
            enclosing_structural_span: None,
        },
        ty,
        &mut refinements,
        &mut path,
        &mut candidates,
    );
    let arena = Arc::<[StructuralExposurePathNode]>::from(path.nodes);
    for candidate in &mut candidates {
        candidate.structural_path =
            candidate
                .structural_path_tail
                .map(|tail| StructuralExposurePathRef {
                    arena: Arc::clone(&arena),
                    tail,
                });
    }
    candidates.sort_by_key(|candidate| candidate.occurrence_span.start.offset);
    assign_outer_structural_spans(
        annotation_span,
        paths,
        used_structure_only_parse,
        &mut candidates,
    );
    candidates
}

fn collect_type_exposures<'a>(
    context: ExposureTraversalContext<'_>,
    ty: &Type,
    refinements: &mut std::iter::Peekable<std::slice::Iter<'a, VariantRefinementType>>,
    path: &mut StructuralExposureTraversal,
    candidates: &mut Vec<RefinementExposureCandidate>,
) {
    match ty {
        Type::InferenceSlot(_) | Type::RecoverySlot(_) => {}
        Type::Named { name, args, .. } => {
            collect_named_type_exposures(context, name, args, refinements, path, candidates);
        }
        Type::Record(fields) => {
            for (name, field) in fields {
                collect_nested_type_exposures(
                    context,
                    field,
                    refinements,
                    path,
                    StructuralExposureSegment::RecordField(name.clone()),
                    candidates,
                );
            }
        }
        Type::Function {
            params,
            variadic,
            return_type,
            ..
        } => {
            collect_function_type_exposures(
                context,
                params,
                variadic.as_deref(),
                return_type,
                refinements,
                path,
                candidates,
            );
        }
        Type::VariantRefinement { .. } => {
            let Some(refinement) = refinements.next() else {
                return;
            };
            collect_refinement_exposures(context, refinement, path, candidates);
        }
        Type::Unknown => {}
    }
}

fn collect_named_type_exposures<'a>(
    context: ExposureTraversalContext<'_>,
    name: &str,
    args: &[Type],
    refinements: &mut std::iter::Peekable<std::slice::Iter<'a, VariantRefinementType>>,
    path: &mut StructuralExposureTraversal,
    candidates: &mut Vec<RefinementExposureCandidate>,
) {
    let is_refinement = refinements.peek().is_some_and(|refinement| {
        context.placeholders && name == "Placeholder::Variant"
            || args.is_empty() && plain_refinement_name(refinement).as_deref() == Some(name)
    });
    if is_refinement {
        let refinement = refinements.next().expect("peeked refinement");
        collect_refinement_exposures(context, refinement, path, candidates);
        return;
    }
    for (index, argument) in args.iter().enumerate() {
        collect_nested_type_exposures(
            context,
            argument,
            refinements,
            path,
            StructuralExposureSegment::TypeArgument(index),
            candidates,
        );
    }
}

fn collect_function_type_exposures<'a>(
    context: ExposureTraversalContext<'_>,
    params: &[Type],
    variadic: Option<&Type>,
    return_type: &Type,
    refinements: &mut std::iter::Peekable<std::slice::Iter<'a, VariantRefinementType>>,
    path: &mut StructuralExposureTraversal,
    candidates: &mut Vec<RefinementExposureCandidate>,
) {
    for (index, parameter) in params.iter().enumerate() {
        collect_nested_type_exposures(
            context,
            parameter,
            refinements,
            path,
            StructuralExposureSegment::FunctionParameter(index),
            candidates,
        );
    }
    if let Some(variadic) = variadic {
        collect_nested_type_exposures(
            context,
            variadic,
            refinements,
            path,
            StructuralExposureSegment::FunctionParameter(params.len()),
            candidates,
        );
    }
    collect_nested_type_exposures(
        context,
        return_type,
        refinements,
        path,
        StructuralExposureSegment::FunctionResult,
        candidates,
    );
}

fn collect_nested_type_exposures<'a>(
    context: ExposureTraversalContext<'_>,
    ty: &Type,
    refinements: &mut std::iter::Peekable<std::slice::Iter<'a, VariantRefinementType>>,
    path: &mut StructuralExposureTraversal,
    segment: StructuralExposureSegment,
    candidates: &mut Vec<RefinementExposureCandidate>,
) {
    record_visibility_work(1);
    path.push(segment);
    collect_type_exposures(context, ty, refinements, path, candidates);
    path.pop();
}

fn plain_refinement_name(refinement: &VariantRefinementType) -> Option<String> {
    let alternative = refinement.alternatives.first()?;
    if refinement.alternatives.len() != 1 || !alternative.type_arguments.is_empty() {
        return None;
    }
    let mut name = alternative.base.segments.join("::");
    name.push_str("::");
    name.push_str(&alternative.variant);
    Some(name)
}

fn collect_refinement_exposures(
    context: ExposureTraversalContext<'_>,
    refinement: &VariantRefinementType,
    path: &mut StructuralExposureTraversal,
    candidates: &mut Vec<RefinementExposureCandidate>,
) {
    record_visibility_candidate_construction(refinement.alternatives.len());
    let mut alternative_paths = std::collections::HashMap::<String, usize>::new();
    for (alternative_index, alternative) in refinement.alternatives.iter().enumerate() {
        let mut candidate = refinement_candidate(alternative);
        let alternative_segment = refinement_alternative_segment(
            refinement,
            alternative_index,
            &candidate.written_type,
            &mut alternative_paths,
        );
        let has_alternative_segment = alternative_segment.is_some();
        if let Some(segment) = alternative_segment {
            record_visibility_work(1);
            path.push(segment);
        }
        candidate.structural_path_tail = path.tail();
        candidate.has_type_argument = path.type_arguments > 0;
        candidate.has_function_position = path.function_positions > 0;
        candidate.has_record_field = path.record_fields > 0;
        candidate.structural_span =
            refinement_structural_span(context, refinement, path.record_fields > 0);
        candidates.push(candidate);
        for (argument_index, argument) in alternative.type_arguments.iter().enumerate() {
            collect_type_argument_exposures(
                context,
                refinement,
                argument,
                argument_index,
                path,
                candidates,
            );
        }
        if has_alternative_segment {
            path.pop();
        }
    }
}

fn refinement_alternative_segment(
    refinement: &VariantRefinementType,
    alternative_index: usize,
    written_type: &str,
    alternative_paths: &mut std::collections::HashMap<String, usize>,
) -> Option<StructuralExposureSegment> {
    if refinement.alternatives.len() > 1 {
        let path_index = *alternative_paths
            .entry(written_type.to_string())
            .or_insert(alternative_index);
        Some(StructuralExposureSegment::UnionAlternative(path_index))
    } else {
        None
    }
}

fn refinement_structural_span(
    context: ExposureTraversalContext<'_>,
    refinement: &VariantRefinementType,
    has_record_field: bool,
) -> Option<SourceSpan> {
    context
        .enclosing_structural_span
        .cloned()
        .or_else(|| has_record_field.then(|| refinement.span.clone()))
}

fn collect_type_argument_exposures(
    context: ExposureTraversalContext<'_>,
    refinement: &VariantRefinementType,
    argument: &veln_ast::VariantRefinementTypeArgument,
    argument_index: usize,
    path: &mut StructuralExposureTraversal,
    candidates: &mut Vec<RefinementExposureCandidate>,
) {
    record_visibility_work(1);
    path.push(StructuralExposureSegment::TypeArgument(argument_index));
    let child_context = ExposureTraversalContext {
        annotation_span: context.annotation_span,
        placeholders: true,
        enclosing_structural_span: context.enclosing_structural_span.or(Some(&refinement.span)),
    };
    let skeleton = type_argument_skeleton(argument);
    if let Ok(ty) = parse_type_annotation_structure(&skeleton) {
        let mut child_refinements = argument.ty_refinements.iter().peekable();
        collect_type_exposures(child_context, &ty, &mut child_refinements, path, candidates);
        path.pop();
        return;
    }
    for child in &argument.ty_refinements {
        collect_refinement_exposures(child_context, child, path, candidates);
    }
    path.pop();
}

fn type_argument_skeleton(argument: &veln_ast::VariantRefinementTypeArgument) -> String {
    let mut text = String::new();
    for (index, fragment) in argument.ty_fragments.iter().enumerate() {
        record_visibility_work(fragment.len());
        text.push_str(fragment);
        if index < argument.ty_refinements.len() {
            text.push_str("Placeholder::Variant");
        }
    }
    text
}

fn assign_outer_structural_spans(
    annotation_span: &SourceSpan,
    paths: &[TypePathSegments],
    used_structure_only_parse: bool,
    candidates: &mut [RefinementExposureCandidate],
) {
    let mut containers = paths
        .iter()
        .filter(|path| path.type_argument_count > 0)
        .map(|path| &path.application_span)
        .collect::<Vec<_>>();
    containers.sort_by_key(|span| (span.start.offset, usize::MAX - span.end.offset));
    let mut next = 0;
    let mut oldest = 0;
    for candidate in candidates {
        if candidate.has_function_position {
            candidate.structural_span = Some(annotation_span.clone());
            continue;
        }
        if used_structure_only_parse
            && candidate
                .structural_path
                .as_ref()
                .is_some_and(structural_path_starts_with_type_argument)
        {
            candidate.structural_span = Some(annotation_span.clone());
            continue;
        }
        if !candidate.has_type_argument {
            if candidate.structural_span.is_none() && candidate.has_record_field {
                candidate.structural_span = Some(candidate.occurrence_span.clone());
            }
            continue;
        }
        record_outer_span_selection_work(1);
        while let Some(span) = containers.get(next) {
            record_outer_span_selection_work(1);
            if span.start.offset >= candidate.occurrence_span.start.offset {
                break;
            }
            next += 1;
        }
        while oldest < next {
            record_outer_span_selection_work(1);
            if containers[oldest].end.offset >= candidate.occurrence_span.end.offset {
                break;
            }
            oldest += 1;
        }
        // Type application spans are laminar. The earliest activated span that
        // still contains this occurrence is therefore its outermost container.
        record_outer_span_selection_work(1);
        if oldest < next {
            candidate.structural_span = Some(containers[oldest].clone());
        }
    }
}

fn structural_path_starts_with_type_argument(path: &StructuralExposurePathRef) -> bool {
    let mut node = path.tail;
    while let Some(parent) = path.arena[node].parent {
        node = parent;
    }
    matches!(
        path.arena[node].segment,
        StructuralExposureSegment::TypeArgument(_)
    )
}
