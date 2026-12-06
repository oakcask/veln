use super::*;

#[test]
fn effect_reference_indexing_visits_nested_expression_operands() {
    for (expression, expected) in [
        (
            "(perform First::get())(perform Second::get())",
            vec!["First", "Second"],
        ),
        ("factory<Int>(perform First::get())", vec!["First"]),
        (
            "perform First::get(perform Second::get())",
            vec!["First", "Second"],
        ),
        ("(perform First::get()).field", vec!["First"]),
        ("(perform First::get())?", vec!["First"]),
        ("-(perform First::get())", vec!["First"]),
        (
            "perform First::get() + perform Second::get()",
            vec!["First", "Second"],
        ),
        (
            "[perform First::get(), perform Second::get()]",
            vec!["First", "Second"],
        ),
        (
            "{one: perform First::get(), two: perform Second::get()}",
            vec!["First", "Second"],
        ),
        (
            "{(perform First::get()): perform Second::get()}",
            vec!["First", "Second"],
        ),
        (
            "match perform First::get()\nSome(value) => perform Second::get()\nNone => perform Third::get()\nend",
            vec!["First", "Second", "Third"],
        ),
        (
            "if perform First::get()\nperform Second::get()\nelse if perform Third::get()\nperform Fourth::get()\nelse\nperform Fifth::get()\nend",
            vec!["First", "Second", "Third", "Fourth", "Fifth"],
        ),
        (
            "decode Packet from perform First::get() at perform Second::get()",
            vec!["First", "Second"],
        ),
        (
            "validate Packet from perform First::get() at perform Second::get()",
            vec!["First", "Second"],
        ),
        ("encode Packet from perform First::get()", vec!["First"]),
        (
            "_value satisfy value => perform First::get(value) > 0",
            vec!["First"],
        ),
    ] {
        assert_indexed_effects(expression, &expected);
    }
}

#[test]
fn effect_reference_indexing_keeps_block_annotations_and_handler_arguments() {
    for expression in [
        concat!(
            "begin\n",
            "let callback: fn() -> Int effects [Annotation] = perform Initializer::get()\n",
            "defer\ndefer\n",
            "let cleanup: fn() -> Int effects [Deferred] = perform Cleanup::get()\n",
            "end\nend\n",
            "handle perform Body::get() with fallback(perform Argument::get())\n",
            "end",
        ),
        concat!(
            "handle\n",
            "let callback: fn() -> Int effects [Annotation] = perform Initializer::get()\n",
            "defer\ndefer\n",
            "let cleanup: fn() -> Int effects [Deferred] = perform Cleanup::get()\n",
            "end\nend\n",
            "begin\nperform Body::get()\nend\n",
            "with\nfallback(perform Argument::get())\nend",
        ),
    ] {
        assert_indexed_effects(
            expression,
            &[
                "Annotation",
                "Initializer",
                "Deferred",
                "Cleanup",
                "Body",
                "Argument",
            ],
        );
    }
}

fn assert_indexed_effects(expression: &str, expected: &[&str]) {
    let source = SourceFile::new("main.veln", format!("fn example()\n{expression}\nend\n"));
    let parsed = parse(&source);
    assert!(
        parsed.diagnostics.is_empty(),
        "{expression}\n{:#?}",
        parsed.diagnostics
    );
    let tokens = lex(&source).tokens;
    let ranges =
        valid_effect_reference_ranges(&tokens, &effect_list_membership(&tokens), &parsed.tree);
    let names = ranges
        .into_iter()
        .map(|(start, end)| &source.text()[start..end])
        .collect::<Vec<_>>();
    assert_eq!(names, expected, "{expression}");
}
