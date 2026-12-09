use super::*;

#[test]
fn parses_deeply_nested_variant_refinements_with_linear_structure() {
    const DEPTH: usize = 256;
    let annotation = nested_annotation(DEPTH, "Layer<", "Leaf::Value", ">::Wrapped");
    let source = SourceFile::new(
        "main.veln",
        format!("fn nested(value: {annotation}) -> ()\n  ()\nend\n"),
    );

    let output = parse(&source);
    assert!(output.diagnostics.is_empty(), "{:#?}", output.diagnostics);
    let function = first_function(&output);
    let mut refinements = function.params[0].ty_refinements.as_slice();
    let mut refinement_count = 0;
    let mut argument_count = 0;
    loop {
        assert_eq!(refinements.len(), 1);
        assert_eq!(refinements[0].alternatives.len(), 1);
        refinement_count += 1;
        let alternative = &refinements[0].alternatives[0];
        let Some(argument) = alternative.type_arguments.first() else {
            break;
        };
        assert_eq!(alternative.type_arguments.len(), 1);
        argument_count += 1;
        refinements = &argument.ty_refinements;
    }
    assert_eq!(refinement_count, DEPTH + 1);
    assert_eq!(argument_count, DEPTH);
}

#[test]
fn nested_refinement_argument_materialization_scales_linearly() {
    let copied = [64, 128, 256].map(refinement_argument_token_copies);
    eprintln!("variant refinement argument token copies at depths 64, 128, and 256: {copied:?}");

    assert!(
        copied[0] > 0,
        "the metric must observe argument materialization"
    );
    assert!(
        copied[1] <= copied[0] * 2 + 16 && copied[2] <= copied[1] * 2 + 16,
        "doubling nesting depth must not cause quadratic token copying: {copied:?}"
    );
}

#[test]
fn nested_refinement_boundary_diagnostics_scale_linearly() {
    let depths = [
        crate::MAX_VARIANT_REFINEMENT_NESTING,
        crate::MAX_VARIANT_REFINEMENT_NESTING + 1,
    ];
    let work = depths.map(refinement_boundary_coverage_work);
    eprintln!(
        "variant refinement boundary coverage work at depths {} and {}: {work:?}",
        depths[0], depths[1]
    );

    assert!(
        work[0] > 0,
        "the metric must observe boundary coverage work"
    );
    assert!(
        work[1] <= work[0] + 16,
        "one additional nesting level must add only adjacent-linear boundary coverage work: {work:?}"
    );
}

#[test]
fn malformed_repeated_function_type_scope_tracking_scales_linearly() {
    let work = [1_024, 2_048, 4_096].map(malformed_function_type_scope_work);
    eprintln!("malformed repeated function type scope work: {work:?}");

    assert!(work[0] > 0, "the metric must observe scope tracking work");
    assert!(
        work[1] <= work[0] * 2 + 16 && work[2] <= work[1] * 2 + 16,
        "doubling repeated function-type tokens must not cause quadratic scope tracking: {work:?}"
    );
}

fn malformed_function_type_scope_work(count: usize) -> usize {
    let annotation = "fn ".repeat(count);
    let source = SourceFile::new(
        "main.veln",
        format!("fn malformed(value: {annotation}Int) -> ()\n  ()\nend\n"),
    );

    crate::parser::reset_function_type_scope_work();
    let _ = parse(&source);
    crate::parser::function_type_scope_work()
}

fn refinement_boundary_coverage_work(depth: usize) -> usize {
    let annotation = nested_annotation(depth, "Layer<", "Leaf::Value", ">::Wrapped");
    let source = SourceFile::new(
        "main.veln",
        format!("fn nested(value: {annotation}) -> ()\n  ()\nend\n"),
    );

    crate::parser::reset_refinement_boundary_coverage_work();
    let output = parse(&source);
    if depth <= crate::MAX_VARIANT_REFINEMENT_NESTING {
        assert!(output.diagnostics.is_empty(), "{:#?}", output.diagnostics);
    } else {
        assert!(output.diagnostics.iter().any(|diagnostic| {
            diagnostic.id == "parse.variant_refinement_type"
                && diagnostic.message == "variant refinement types are nested too deeply"
        }));
    }
    crate::parser::refinement_boundary_coverage_work()
}

fn refinement_argument_token_copies(depth: usize) -> usize {
    let annotation = nested_annotation(
        depth,
        "Layer<List<",
        "Leaf::Value",
        ">, domain::Marker>::Wrapped",
    );
    let source = SourceFile::new(
        "main.veln",
        format!("fn nested(value: {annotation}) -> ()\n  ()\nend\n"),
    );

    crate::parser::reset_refinement_argument_token_copies();
    let output = parse(&source);
    assert!(output.diagnostics.is_empty(), "{:#?}", output.diagnostics);
    crate::parser::refinement_argument_token_copies()
}

#[test]
fn parses_large_variant_union_in_written_order() {
    const ALTERNATIVES: usize = 2_048;
    let annotation = (0..ALTERNATIVES)
        .map(|index| format!("State::Variant{index}"))
        .collect::<Vec<_>>()
        .join(" | ");
    let source = SourceFile::new(
        "main.veln",
        format!("fn many(value: {annotation}) -> ()\n  ()\nend\n"),
    );

    crate::parser::reset_refinement_grouping_candidate_lookups();
    let output = parse(&source);
    assert!(output.diagnostics.is_empty(), "{:#?}", output.diagnostics);
    let alternatives = &first_function(&output).params[0].ty_refinements[0].alternatives;
    assert_eq!(alternatives.len(), ALTERNATIVES);
    assert_eq!(alternatives[0].variant, "Variant0");
    assert_eq!(
        alternatives[ALTERNATIVES - 1].variant,
        format!("Variant{}", ALTERNATIVES - 1)
    );
    assert!(
        crate::parser::refinement_grouping_candidate_lookups() <= ALTERNATIVES,
        "union grouping must perform at most one candidate lookup per alternative"
    );
}
