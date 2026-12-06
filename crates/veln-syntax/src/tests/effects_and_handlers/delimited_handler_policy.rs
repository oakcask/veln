use super::commented_block_migration::assert_block_migration_preserves_comment_subjects;

#[test]
fn delimited_handler_migration_keeps_terminal_specific_eligibility() {
    let conditional = "if ready()\n1 # result\nelse\n2\nend";
    let boolean_match = "match ready()\ntrue => 1 # result\nfalse => 2\nend";
    let expected = "fn sample() -> Int\n\thandle\n\t\tif ready()\n\t\t\t1  # result\n\t\telse\n\t\t\t2\n\t\tend\n\twith\n\t\touter()\n\tend\nend\n";
    for terminal in [conditional, boolean_match] {
        for expression in [
            format!("handle ({terminal}) with outer()"),
            format!("handle ({terminal}) with\nouter()\nend"),
            format!("handle (handle ({terminal}) with\ninner()\nend) with\nouter()\nend"),
        ] {
            let source = format!("fn sample() -> Int\n{expression}\nend\n");
            if terminal == conditional {
                let expected = if expression.contains("inner()") {
                    expected.replace("outer()\n", "outer(),\n\t\tinner()\n")
                } else {
                    expected.to_string()
                };
                assert_block_migration_preserves_comment_subjects(&source, &expected);
            } else {
                // A sole match, or a chain of terminated lists only, does not
                // gain eligibility from sharing layout with conditionals.
                assert_block_migration_preserves_comment_subjects(&source, &source);
            }
        }
    }
}

#[test]
fn delimited_handler_chains_share_entry_order_but_keep_body_delimiters() {
    for (terminal, formatted_terminal) in [
        (
            "if ready()\n1 # result\nelse\n2\nend",
            "if ready()\n\t\t\t1  # result\n\t\telse\n\t\t\t2\n\t\tend",
        ),
        (
            "match ready()\ntrue => 1 # result\nfalse => 2\nend",
            "match ready()\n\t\t\ttrue => 1  # result\n\t\t\tfalse => 2\n\t\tend",
        ),
    ] {
        let source = format!(
            "fn sample() -> Int\nhandle (handle ({terminal}) with inner() # inner\n) with\n# outer leading\nouter(), # outer comma\nmiddle()\nend\nend\n"
        );
        let expected = format!(
            "fn sample() -> Int\n\thandle\n\t\t{formatted_terminal}\n\twith\n\t\t# outer leading\n\t\touter(),  # outer comma\n\t\tmiddle(),\n\t\tinner()  # inner\n\tend\nend\n"
        );
        assert_block_migration_preserves_comment_subjects(&source, &expected);
    }
}

#[test]
fn delimited_handler_comments_distinguish_retained_and_disappearing_boundaries() {
    for (terminal, formatted_terminal) in [
        (
            "if true\n1 # result\nelse\n2\nend",
            "if true\n\t\t\t1  # result\n\t\telse\n\t\t\t2\n\t\tend",
        ),
        (
            "match true\ntrue => 1 # result\nfalse => 2\nend",
            "match true\n\t\t\ttrue => 1  # result\n\t\t\tfalse => 2\n\t\tend",
        ),
    ] {
        let block = format!(
            "handle\n{terminal}\n# before with\nwith\nouter()\n# before end\nend # handler end"
        );
        let source = format!("fn sample() -> Int\n{block}\nend\n");
        let expected = format!(
            "fn sample() -> Int\n\thandle\n\t\t{formatted_terminal}\n\t\t# before with\n\twith\n\t\touter()\n\t\t# before end\n\tend  # handler end\nend\n"
        );
        assert_block_migration_preserves_comment_subjects(&source, &expected);

        let disappearing = format!(
            "handle (handle ({terminal}) with\ninner()\n# before removed end\nend) with outer()"
        );
        let source = format!(
            "fn sample() -> Int\n{disappearing}\nend\n\nfn   unrelated( )->Int\n1+2\nend\n"
        );
        for text in [source.as_str(), source.trim_end_matches('\n')] {
            assert_block_migration_preserves_comment_subjects(text, text);
        }
    }
}

#[test]
fn delimited_handler_block_leading_permission_does_not_authorize_internal_trailing_owners() {
    for terminal in [
        "if true\n1\nelse\n2\nend",
        "match true\ntrue => 1\nfalse => 2\nend",
    ] {
        for block in [
            format!(
                "handle\n{terminal}\n# allowed leading with\nwith # unsupported trailing with\nouter()\nend"
            ),
            format!("handle\n{terminal}\nwith\nouter( # unsupported delimiter\n)\nend"),
            format!(
                "handle\n{}\nwith\nouter()\nend",
                terminal.replacen('1', "(1) # grouping", 1)
            ),
        ] {
            let source =
                format!("fn sample() -> Int\n{block}\nend\n\nfn   unrelated( )->Int\n1+2\nend\n");
            for text in [source.as_str(), source.trim_end_matches('\n')] {
                assert_block_migration_preserves_comment_subjects(text, text);
            }
        }
    }
}
