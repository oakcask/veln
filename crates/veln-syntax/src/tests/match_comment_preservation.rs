use super::*;

#[test]
fn commented_match_retains_the_file_through_expression_containers() {
    let commented_match = "match flag # keep match ownership\ntrue => 1\nfalse => 2\nend";
    let containers = [
        format!("({commented_match})(argument)"),
        format!("call(first, {commented_match})"),
        format!("[first, {commented_match}]"),
        format!("{{ first: 0, second: {commented_match} }}"),
        format!("{{ ({commented_match}): 0, 1: 2 }}"),
        format!("{{ 0: 1, 2: {commented_match} }}"),
        format!("match input\nSome(value) => 0\nNone => {commented_match}\nend"),
        format!("if ready\n0\nelse if {commented_match}\n1\nelse\n2\nend"),
        format!("if ready\n0\nelse if waiting\n1\nelse\n{commented_match}\nend"),
        format!("handle value with outer(first, {commented_match})"),
        format!("handle\nlet value = {commented_match}\nvalue\nwith\nouter()\nend"),
        format!("begin\nfirst\ndefer\ndefer\n{commented_match}\nend\nend\nlast\nend"),
    ];
    for expression in containers {
        // Noncanonical siblings make whole-file retention observable even if
        // another path would leave the nested match itself unchanged.
        let input = format!("fn example()\nlet before=0\n{expression}\nlet after=1\nend\n");
        assert_match_comment_round_trip(&input, &input);
    }
}

#[test]
fn match_preservation_distinguishes_unrelated_comments_and_nonrewritable_matches() {
    let cases = [
        (
            "fn unrelated()\nlet before=0 # unrelated\ncall(match flag\ntrue => 1\nfalse => 2\nend)\nend\n",
            "fn unrelated()\n\tlet before = 0  # unrelated\n\tcall(if flag\n\t\t1\n\telse\n\t\t2\n\tend)\nend\n",
        ),
        (
            "fn ordinary()\nlet before=0\nmatch input # not a boolean rewrite\nSome(value) => value\nNone => 0\nend\nend\n",
            "fn ordinary()\n\tlet before = 0\n\tmatch input  # not a boolean rewrite\n\t\tSome(value) => value\n\t\tNone => 0\n\tend\nend\n",
        ),
        (
            "fn module_body()\ndefer\nlet value = match flag # keep deferred match\ntrue => 1\nfalse => 2\nend\nend\nend\n",
            "fn module_body()\ndefer\nlet value = match flag # keep deferred match\ntrue => 1\nfalse => 2\nend\nend\nend\n",
        ),
        (
            "let value: Int = call(match flag # keep initializer match\ntrue => 1\nfalse => 2\nend)\n",
            "let value: Int = call(match flag # keep initializer match\ntrue => 1\nfalse => 2\nend)\n",
        ),
    ];
    for (input, expected) in cases {
        assert_match_comment_round_trip(input, expected);
    }
}

#[test]
fn commented_boolean_match_retention_does_not_require_literal_classification() {
    for condition in [
        "value == 1 or value == 2",
        "value == 1 or other == 2",
        "value == 1 or value == 1",
        "value == other",
    ] {
        // Include literal rewrites, rejected literal rewrites, and a plain
        // boolean rewrite. Retention depends on their shared boolean arms,
        // not the classification of the condition or its nested fallback.
        let input = format!(
            "fn example()\nlet before=0\nmatch {condition}\nfalse => match other == 3\ntrue => 3\nfalse => 4\nend\ntrue => 1 # retained arm\nend\nlet after=1\nend"
        );
        assert_match_comment_round_trip(&input, &input);
    }
}

#[test]
fn commented_match_preservation_does_not_render_handler_candidates() {
    let handler = "handle (handle value() with\ninner()\nend) with outer()";
    let mut candidate_visits = Vec::new();
    for condition in [
        format!("wrap({handler})"),
        format!("wrap({handler}, {handler})"),
    ] {
        let input = format!(
            "fn example()\nlet before=0\nmatch {condition} == 1\nfalse => 2\ntrue => 1 # retained arm\nend\nlet after=1\nend"
        );
        let parsed = parse(&SourceFile::new("preserved.veln", input.clone()));
        assert!(parsed.diagnostics.is_empty(), "{:#?}", parsed.diagnostics);

        crate::format::reset_mixed_handle_chain_candidates();
        assert_eq!(format_tree(&parsed.tree), input);
        candidate_visits.push(crate::format::mixed_handle_chain_candidates());
        assert_match_comment_round_trip(&input, &input);
    }
    assert_eq!(
        candidate_visits,
        [0, 0],
        "whole-file retention must not speculatively format the match condition",
    );
}

fn assert_match_comment_round_trip(input: &str, expected: &str) {
    let parsed = parse(&SourceFile::new("comments.veln", input));
    assert!(
        parsed.diagnostics.is_empty(),
        "{input}\n{:#?}",
        parsed.diagnostics
    );
    let formatted = format_tree(&parsed.tree);
    assert_eq!(formatted, expected, "{input}");
    let reparsed = parse(&SourceFile::new("comments.veln", formatted.clone()));
    assert!(
        reparsed.diagnostics.is_empty(),
        "{:#?}",
        reparsed.diagnostics
    );
    assert_eq!(format_tree(&reparsed.tree), formatted);
}
