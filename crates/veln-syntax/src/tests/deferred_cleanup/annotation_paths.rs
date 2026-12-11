use super::*;

#[test]
fn block_annotations_retain_complete_type_path_metadata() {
    let cases: &[(&str, &[(&str, usize)])] = &[
        ("api::Item<Int>", &[("api::Item<Int>", 1), ("Int", 0)]),
        (
            "api::Map<domain::Key, List<domain::Value>>",
            &[
                ("api::Map<domain::Key, List<domain::Value>>", 2),
                ("domain::Key", 0),
                ("List<domain::Value>", 1),
                ("domain::Value", 0),
            ],
        ),
        (
            "api::Item<Vec<api::Item<Int>>>",
            &[
                ("api::Item<Vec<api::Item<Int>>>", 1),
                ("Vec<api::Item<Int>>", 1),
                ("api::Item<Int>", 1),
                ("Int", 0),
            ],
        ),
        (
            "api::Pair<fn(api::Input, Int) -> api::Output effects [signals::Ask, stdio], { left : api::Item<Int>, right : String }>",
            &[
                (
                    "api::Pair<fn(api::Input, Int) -> api::Output effects [signals::Ask, stdio], { left : api::Item<Int>, right : String }>",
                    2,
                ),
                ("api::Input", 0),
                ("Int", 0),
                ("api::Output", 0),
                ("api::Item<Int>", 1),
                ("Int", 0),
                ("String", 0),
            ],
        ),
    ];

    for &(annotation, expected) in cases {
        for spaced_angles in [false, true] {
            // Exercise both packed lexer tokens (`>>` / `>>>`) and separate
            // closing angles, without changing the normalized written type.
            let annotation = angle_layout(annotation, spaced_angles);
            for block in ["begin", "defer"] {
                let input = format!(
                    "fn wrapper() -> ()\n let direct: {annotation} = value\n {block}\n  let nested: {annotation} = value\n  ()\n end\nend\n"
                );
                let source = SourceFile::new("annotation_paths.veln", &input);
                let output = parse(&source);
                assert!(output.diagnostics.is_empty(), "{:#?}", output.diagnostics);
                let function = first_function(&output);
                let nested_body = match &function.body[1] {
                    BodyLine::Expr { expr, .. } => {
                        let ExprKind::Begin { body, .. } = &expr.kind else {
                            panic!("expected begin expression");
                        };
                        body
                    }
                    BodyLine::Defer { body, .. } => body,
                    BodyLine::Let { .. } => panic!("expected cleanup region"),
                };
                for (line, annotation_start) in [
                    (&function.body[0], input.find(&annotation).unwrap()),
                    (&nested_body[0], input.rfind(&annotation).unwrap()),
                ] {
                    let BodyLine::Let {
                        annotation_structure,
                        ..
                    } = line
                    else {
                        panic!("expected annotated binding");
                    };
                    assert_paths(
                        &input,
                        &annotation,
                        annotation_start,
                        &annotation_structure.paths,
                        expected,
                        spaced_angles,
                    );
                    assert!(annotation_structure.variant_refinements.is_empty());
                    let expected_effects = if annotation.contains("effects") {
                        vec!["signals::Ask", "stdio"]
                    } else {
                        Vec::new()
                    };
                    assert_eq!(
                        annotation_structure
                            .effect_labels
                            .iter()
                            .map(|(label, span)| {
                                assert_eq!(&input[span.start.offset..span.end.offset], label);
                                label.as_str()
                            })
                            .collect::<Vec<_>>(),
                        expected_effects
                    );
                }
            }
        }
    }
}

fn angle_layout(text: &str, spaced: bool) -> String {
    if spaced {
        // Keep the function arrow intact while separating closing angles.
        text.replace('>', " >").replace("- >", "->")
    } else {
        text.to_string()
    }
}

fn assert_paths(
    input: &str,
    annotation: &str,
    annotation_start: usize,
    paths: &[TypePathSegments],
    expected: &[(&str, usize)],
    spaced_angles: bool,
) {
    assert_eq!(paths.len(), expected.len(), "{paths:#?}");
    let mut search_start = 0;
    for (path, &(written, arity)) in paths.iter().zip(expected) {
        let application = angle_layout(written, spaced_angles);
        let start = search_start + annotation[search_start..].find(&application).unwrap();
        search_start = start + 1;
        assert_eq!(path.written, written);
        assert_eq!(path.type_argument_count, arity, "{written}");
        assert_eq!(path.application_span.start.offset, annotation_start + start);
        assert_eq!(
            path.application_span.end.offset,
            annotation_start + start + application.len()
        );
        assert_eq!(
            &input[path.application_span.start.offset..path.application_span.end.offset],
            application
        );
        let segments = written
            .split('<')
            .next()
            .unwrap()
            .split("::")
            .collect::<Vec<_>>();
        assert_eq!(path.segments, segments);
        assert_eq!(path.segment_spans.len(), segments.len());
        let mut segment_start = annotation_start + start;
        for (span, segment) in path.segment_spans.iter().zip(segments) {
            assert_eq!(span.start.offset, segment_start);
            assert_eq!(span.end.offset, segment_start + segment.len());
            assert_eq!(&input[span.start.offset..span.end.offset], segment);
            segment_start += segment.len() + "::".len();
        }
    }
}
