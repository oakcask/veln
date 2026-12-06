use super::*;

#[test]
fn conditional_layout_preserves_branches_and_explicit_cleanup_regions() {
    let expected = concat!(
        "fn example()\n",
        "\twrap(if first\n",
        "\t\tbegin\n",
        "\t\t\tdefer\n",
        "\t\t\t\tcleanup()\n",
        "\t\t\tend\n",
        "\t\t\t1\n",
        "\t\tend\n",
        "\telse if second\n",
        "\t\t2\n",
        "\telse if third\n",
        "\t\t3\n",
        "\telse\n",
        "\t\tbegin\n",
        "\t\t\t4\n",
        "\t\tend\n",
        "\tend)\n",
        "\tnext()  # sibling\n",
        "end\n",
    );
    for expression in [
        "if first\nbegin\ndefer\ncleanup()\nend\n1\nend\nelse if second\n2\nelse if third\n3\nelse\nbegin\n4\nend\nend",
        "match first\nfalse => match second\ntrue => 2\nfalse => match third\nfalse => begin\n4\nend\ntrue => 3\nend\nend\ntrue => begin\ndefer\ncleanup()\nend\n1\nend\nend",
    ] {
        let input = format!("fn example()\nwrap({expression})\nnext() # sibling\nend\n");
        assert_conditional_round_trip(&input, expected);
    }
}

#[test]
fn conditional_layout_keeps_condition_comments_separate_from_body_and_sibling() {
    let input = concat!(
        "fn example()\n",
        "if first # first condition\n",
        "begin # then header\n",
        "1 # then result\n",
        "end\n",
        "else if second # second condition\n",
        "2\n",
        "else\n",
        "begin\n",
        "3 # fallback result\n",
        "end\n",
        "end\n",
        "next() # sibling\n",
        "end\n",
    );
    let expected = concat!(
        "fn example()\n",
        "\tif first  # first condition\n",
        "\t\tbegin  # then header\n",
        "\t\t\t1  # then result\n",
        "\t\tend\n",
        "\telse if second  # second condition\n",
        "\t\t2\n",
        "\telse\n",
        "\t\tbegin\n",
        "\t\t\t3  # fallback result\n",
        "\t\tend\n",
        "\tend\n",
        "\tnext()  # sibling\n",
        "end\n",
    );
    assert_conditional_round_trip(input, expected);
}

#[test]
fn boolean_match_else_if_stops_before_literal_match_and_written_conditional() {
    for (fallback, expected_fallback) in [
        (
            "match value == 1\ntrue => 2\nfalse => 3\nend",
            "\t\tmatch value\n\t\t\t1 => 2\n\t\t\t_ => 3\n\t\tend",
        ),
        (
            "if second\n2\nelse\n3\nend",
            "\t\tif second\n\t\t\t2\n\t\telse\n\t\t\t3\n\t\tend",
        ),
    ] {
        let input = format!(
            "fn example()\nmatch first\ntrue => 1\nfalse => {fallback}\nend\nnext() # sibling\nend\n"
        );
        let expected = format!(
            "fn example()\n\tif first\n\t\t1\n\telse\n{expected_fallback}\n\tend\n\tnext()  # sibling\nend\n"
        );
        assert_conditional_round_trip(&input, &expected);
    }
}

fn assert_conditional_round_trip(input: &str, expected: &str) {
    let parsed = parse(&SourceFile::new("conditional.veln", input));
    assert!(
        parsed.diagnostics.is_empty(),
        "{input}\n{:#?}",
        parsed.diagnostics
    );
    let formatted = format_tree(&parsed.tree);
    assert_eq!(formatted, expected, "{input}");
    let reparsed = parse(&SourceFile::new("conditional.veln", formatted.clone()));
    assert!(
        reparsed.diagnostics.is_empty(),
        "{formatted}\n{:#?}",
        reparsed.diagnostics
    );
    assert_eq!(format_tree(&reparsed.tree), formatted);
}

#[test]
fn optional_else_layout_preserves_comments_scopes_and_explicit_fallback() {
    let input = "fn act(flag: Bool) -> ()\nif flag # condition\nbegin # scope\n# registration\ndefer cleanup()\nif flag\n() # nested value\nend # nested end\nend # scope end\n# next branch\nelse if flag # second condition\n() # second value\n# before end\nend # conditional end\nif flag\n()\nelse # written fallback\n() # unit\nend\nend\n";
    let expected = "fn act(flag: Bool) -> ()\n\tif flag  # condition\n\t\tbegin  # scope\n\t\t\t# registration\n\t\t\tdefer cleanup()\n\t\t\tif flag\n\t\t\t\t()  # nested value\n\t\t\tend  # nested end\n\t\tend  # scope end\n\t# next branch\n\telse if flag  # second condition\n\t\t()  # second value\n\t# before end\n\tend  # conditional end\n\tif flag\n\t\t()\n\telse  # written fallback\n\t\t()  # unit\n\tend\nend\n";
    assert_conditional_round_trip(input, expected);
}

#[test]
fn conditional_argument_retains_unsupported_match_comment_owners() {
    for fallback in ["", "\telse\n\t\t()\n"] {
        for newline in ["", "\n"] {
            let input = format!(
                "fn wrap(value: ()) -> ()\n value\nend\nfn act() -> ()\n\twrap(if true\n\t\tmatch 0 # match header\n\t\t\t_ => () # arm result\n\t\tend # match end\n{fallback}\tend) # conditional end\nend{newline}"
            );
            assert_conditional_round_trip(&input, &input);
        }
    }
}

#[test]
fn conditional_argument_with_uncommented_match_still_formats() {
    let input =
        "fn act() -> ()\nwrap(if true # condition\nmatch 0\n_ => ()\nend\nend) # call end\nend\n";
    let expected = "fn act() -> ()\n\twrap(if true  # condition\n\t\tmatch 0\n\t\t\t_ => ()\n\t\tend\n\tend)  # call end\nend\n";
    assert_conditional_round_trip(input, expected);
}
