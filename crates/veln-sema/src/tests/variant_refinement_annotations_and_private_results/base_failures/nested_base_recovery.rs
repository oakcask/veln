use super::*;

#[test]
fn base_failures_preserve_independent_sibling_and_nested_annotation_errors() {
    let diagnostics = diagnostics_for(concat!(
        "type State\n",
        "  Ready\n",
        "end\n",
        "type Empty<A>\n",
        "end\n",
        "type Box<A>\n",
        "  Boxed(A)\n",
        "end\n",
        "fn sibling(value: State::Missing | Empty<Int>::Missing) -> ()\n",
        "  ()\n",
        "end\n",
        "fn nested(value: Empty<Box::Boxed>::Missing) -> ()\n",
        "  ()\n",
        "end\n",
    ));

    assert_eq!(
        diagnostics
            .iter()
            .filter(|diagnostic| diagnostic.id == "type.variant_refinement_base")
            .count(),
        2,
        "{diagnostics:#?}"
    );
    let annotation_messages = diagnostics
        .iter()
        .filter(|diagnostic| diagnostic.id == "type.invalid_annotation")
        .map(|diagnostic| diagnostic.message.as_str())
        .collect::<Vec<_>>();
    assert_eq!(annotation_messages.len(), 1, "{diagnostics:#?}");
    assert!(
        annotation_messages
            .iter()
            .any(|message| message.contains("`Box` expects 1 type argument(s), found 0")),
        "{diagnostics:#?}"
    );
}

#[test]
fn base_recovery_traverses_record_field_siblings() {
    let diagnostics = diagnostics_for(concat!(
        "type Empty\n",
        "end\n",
        "fn failed(value: {bad: Empty::Missing, sibling: Vec<Int, Int>}) -> ()\n",
        "  ()\n",
        "end\n",
        "fn control(value: {sibling: Vec<Int, Int>}) -> ()\n",
        "  ()\n",
        "end\n",
    ));

    assert_eq!(
        diagnostics
            .iter()
            .map(|diagnostic| diagnostic.id.as_str())
            .collect::<Vec<_>>(),
        [
            "type.variant_refinement_base",
            "type.invalid_annotation",
            "type.invalid_annotation",
        ],
        "{diagnostics:#?}"
    );
    for diagnostic in diagnostics
        .iter()
        .filter(|diagnostic| diagnostic.id == "type.invalid_annotation")
    {
        assert!(
            diagnostic
                .message
                .contains("`Vec` expects 1 type argument(s), found 2"),
            "{diagnostics:#?}"
        );
    }
    assert!(diagnostics[1].message.contains("`Vec<Int, Int>`"));
    let recovered_span = diagnostics[1].span.as_ref().expect("recovered arity span");
    assert_eq!(
        recovered_span.end.column - recovered_span.start.column,
        "Vec<Int, Int>".len()
    );
}

#[test]
fn nested_base_recovery_preserves_independent_errors_without_derivative_parents() {
    let diagnostics = diagnostics_for(concat!(
        "type GenericEmpty<A>\n",
        "end\n",
        "type Empty\n",
        "end\n",
        "type Box<A>\n",
        "  Boxed(A)\n",
        "end\n",
        "fn outer(value: GenericEmpty<Vec<Int, String>>::Missing) -> ()\n",
        "  ()\n",
        "end\n",
        "fn control(value: Box<Vec<Int, String>>::Boxed) -> ()\n",
        "  ()\n",
        "end\n",
        "fn invalid_child(value: Box<Empty::Missing>::Boxed) -> ()\n",
        "  ()\n",
        "end\n",
    ));

    let relevant = diagnostics
        .iter()
        .filter(|diagnostic| {
            matches!(
                diagnostic.id.as_str(),
                "type.variant_refinement_base" | "type.invalid_annotation"
            )
        })
        .collect::<Vec<_>>();
    assert_eq!(relevant.len(), 4, "{diagnostics:#?}");
    assert_eq!(
        relevant
            .iter()
            .map(|diagnostic| diagnostic.id.as_str())
            .collect::<Vec<_>>(),
        [
            "type.variant_refinement_base",
            "type.invalid_annotation",
            "type.invalid_annotation",
            "type.variant_refinement_base",
        ],
        "{diagnostics:#?}"
    );
    assert_eq!(
        relevant
            .iter()
            .map(|diagnostic| {
                let span = diagnostic.span.as_ref().unwrap();
                (span.start.line, span.start.column, span.end.column)
            })
            .collect::<Vec<_>>(),
        [(8, 17, 29), (8, 30, 46), (11, 12, 47), (14, 29, 34)],
        "{diagnostics:#?}"
    );
    assert!(
        relevant[1].message.contains(
            "invalid type annotation `Vec<Int, String>`: `Vec` expects 1 type argument(s), found 2"
        ),
        "{diagnostics:#?}"
    );
    assert!(
        relevant[2]
            .message
            .contains("`Vec` expects 1 type argument(s), found 2"),
        "{diagnostics:#?}"
    );
}

#[test]
fn nested_base_recovery_reports_each_structural_arity_occurrence_once() {
    for argument in ["Vec<Int, String>", "Vec<Int, String> "] {
        // Packed and separated parent closers describe the same failed base.
        // Equal arity failures in distinct parameters must not collapse.
        let source = format!(
            "type GenericEmpty<A>\nend\n\
             fn failed(first: GenericEmpty<{argument}>::Missing, second: GenericEmpty<{argument}>::Missing) -> ()\n ()\nend\n"
        );
        let diagnostics = diagnostics_for(&source);
        assert_eq!(diagnostics.len(), 4, "{diagnostics:#?}");
        assert_eq!(
            diagnostics
                .iter()
                .filter(|d| d.id == "type.variant_refinement_base")
                .count(),
            2,
            "{diagnostics:#?}"
        );
        let arity = diagnostics
            .iter()
            .filter(|d| d.id == "type.invalid_annotation")
            .collect::<Vec<_>>();
        assert_eq!(arity.len(), 2, "{diagnostics:#?}");
        for diagnostic in &arity {
            assert_eq!(
                diagnostic.message,
                "invalid type annotation `Vec<Int, String>`: `Vec` expects 1 type argument(s), found 2"
            );
            let span = diagnostic.span.as_ref().unwrap();
            assert_eq!(
                &source[span.start.offset..span.end.offset],
                "Vec<Int, String>"
            );
        }
        assert_ne!(arity[0].span, arity[1].span);
    }
}

#[test]
fn nested_recovery_visits_each_source_path_occurrence_once() {
    let diagnostics = diagnostics_for(concat!(
        "type Empty<A>\n",
        "end\n",
        "type State\n",
        "  Ready\n",
        "end\n",
        "fn f(value: Empty<state::Missing>::Missing) -> ()\n",
        "  ()\n",
        "end\n",
    ));

    let relevant = diagnostics
        .iter()
        .filter(|diagnostic| {
            matches!(
                diagnostic.id.as_str(),
                "name.invalid_case"
                    | "type.variant_refinement_base"
                    | "type.variant_refinement_unknown"
            )
        })
        .collect::<Vec<_>>();
    assert_eq!(
        relevant
            .iter()
            .map(|diagnostic| diagnostic.id.as_str())
            .collect::<Vec<_>>(),
        [
            "name.invalid_case",
            "type.variant_refinement_base",
            "type.variant_refinement_unknown",
        ],
        "{diagnostics:#?}"
    );
    let invalid = relevant[2];
    assert!(invalid.message.contains("Missing"), "{invalid:#?}");
    assert_diagnostic_span(invalid, 6, 26, 6, 33);
}

#[test]
fn equal_nested_recovery_failures_at_distinct_spans_are_each_reported_once() {
    let diagnostics = diagnostics_for(concat!(
        "type Empty<A>\n",
        "end\n",
        "type State\n",
        "  Ready\n",
        "end\n",
        "fn f(first: Empty<state::Missing>::Missing, second: Empty<state::Missing>::Missing) -> ()\n",
        "  ()\n",
        "end\n",
    ));

    let invalid = diagnostics
        .iter()
        .filter(|diagnostic| diagnostic.id == "type.variant_refinement_unknown")
        .collect::<Vec<_>>();
    assert_eq!(invalid.len(), 2, "{diagnostics:#?}");
    assert_diagnostic_span(invalid[0], 6, 26, 6, 33);
    assert_diagnostic_span(invalid[1], 6, 66, 6, 73);
}
