use super::*;

#[test]
fn child_search_stops_at_each_source_order_boundary_without_recursing() {
    let cases = [
        (
            "call(first(nested), second)",
            vec!["call", "first(nested)", "second"],
        ),
        ("[first(nested), second]", vec!["first(nested)", "second"]),
        ("{ one: first, two: second }", vec!["first", "second"]),
        ("{1: first, 2: second}", vec!["1", "first", "2", "second"]),
        ("left + right", vec!["left", "right"]),
        ("value.field", vec!["value"]),
        (
            "match input\nSome(value) => first\nNone => second\nend",
            vec!["input", "first", "second"],
        ),
        (
            "if first\nsecond\nelse if third\nfourth\nelse\nfifth\nend",
            vec!["first", "second", "third", "fourth", "fifth"],
        ),
        (
            "handle body(nested) with outer(first, second)",
            vec!["body(nested)", "first", "second"],
        ),
        (
            "handle\nlet value = first\ndefer\ndefer\nsecond\nend\nend\nthird\nwith\nouter(fourth),\ninner(fifth)\nend",
            vec!["first", "second", "third", "fourth", "fifth"],
        ),
        (
            "begin\nlet value = first\ndefer\ndefer\nsecond\nend\nend\nthird\nend",
            vec!["first", "second", "third"],
        ),
        ("value", vec![]),
    ];
    for (expression, expected) in cases {
        assert_child_search_prefixes(expression, &expected);
    }
}

fn assert_child_search_prefixes(expression: &str, expected: &[&str]) {
    let input = format!("fn example()\n{expression}\nend\n");
    let parsed = parse(&SourceFile::new("children.veln", input.clone()));
    assert!(
        parsed.diagnostics.is_empty(),
        "{expression}\n{:#?}",
        parsed.diagnostics
    );
    let BodyLine::Expr { expr, .. } = &first_function(&parsed).body[0] else {
        panic!("expected expression body");
    };
    let mut all_children = Vec::new();
    expr.for_each_child(&mut |child| {
        all_children.push(&input[child.span.start.offset..child.span.end.offset]);
    });
    assert_eq!(all_children, expected, "{expression}");
    // Include one unsuccessful search, which must inspect every child.
    for stop in 0..=expected.len() {
        let mut seen = Vec::new();
        let found = expr.any_child(&mut |child| {
            let index = seen.len();
            seen.push(&input[child.span.start.offset..child.span.end.offset]);
            index == stop
        });
        assert_eq!(found, stop < expected.len(), "{expression}, stop={stop}");
        assert_eq!(
            seen,
            expected[..(stop + 1).min(expected.len())],
            "{expression}, stop={stop}"
        );
    }
}
