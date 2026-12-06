use super::commented_block_migration::assert_block_migration_preserves_comment_subjects;
use super::*;

#[test]
fn formatter_migrates_terminal_begin_comments_with_their_subjects() {
    let source = include_str!(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../examples/specification/fmt/multiple-handler-expressions/migrated_terminal_begin.veln"
    ));
    let expected = include_str!(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../examples/specification/fmt/multiple-handler-expressions/case-text/migrated-terminal-begin.txt"
    ));
    assert_block_migration_preserves_comment_subjects(source, expected);
    // Newlines and tokens select the forms; indentation does not own a body.
    let unindented = source
        .lines()
        .map(str::trim_start)
        .collect::<Vec<_>>()
        .join("\n");
    assert_block_migration_preserves_comment_subjects(&unindented, expected);
}

#[test]
fn formatter_retains_terminal_begin_disappearing_comment_owners() {
    for expression in [
        "handle (handle begin # begin header\n1\nend with inner()) with outer()",
        "handle (handle begin\n1\n# before begin end\nend with inner()) with outer()",
        "handle (handle begin\n1\nend # begin end\nwith inner()) with outer()",
        "handle ( # opening grouping\nhandle begin\n1\nend with inner()) with outer()",
        "handle ((handle begin\n1\nend with inner()) # closing grouping\n) with outer()",
        "handle (handle begin\n(1) # body grouping\nend with inner()) with outer()",
        "handle (handle begin\n1\nend with # inner with\ninner()\nend) with outer()",
        "handle (handle begin\n1\nend with\ninner()\nend # inner end\n) with outer()",
        "handle (handle begin\n1\nend with inner()) with # outer with\nouter()\nend",
        "handle (handle begin\n1\nend with inner()) with\nouter()\n# outer end\nend",
        "[handle (handle begin\n1\nend with inner()) with outer(), # enclosing separator\n]",
        // The whole chain is ineligible; do not migrate its eligible suffix.
        "handle ( # outer grouping\nhandle (handle begin\n1 # body\nend with inner()) with middle()) with outer()",
        "handle (handle (handle begin\n1 # body\nend with inner()) with middle()) with\nouter()\n# outer boundary\nend",
    ] {
        let source = format!(
            "fn sample() -> Int\n  {expression}\nend\n\nfn   unrelated( )->Int\n  1+2\nend\n"
        );
        for text in [source.as_str(), source.trim_end_matches('\n')] {
            assert_block_migration_preserves_comment_subjects(text, text);
        }
    }
}

#[test]
fn formatter_retains_checked_terminal_begin_boundary() {
    let source = include_str!(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../examples/specification/fmt/multiple-handler-expressions/retained_terminal_begin_owners.veln"
    ));
    assert_block_migration_preserves_comment_subjects(source, source);
}

#[test]
fn formatter_keeps_terminal_begin_sibling_comments_outside_entries() {
    let chain = "handle (handle begin\n1 # body\nend with inner()) with outer()";
    let migrated = "handle\n\t\t1  # body\n\twith\n\t\touter(),\n\t\tinner()\n\tend";
    for (prefix, sibling, close) in [
        ("wrap(", "2", ")"),
        ("[", "2", "]"),
        ("{ first: ", "later: 2", "}"),
        ("{ \"first\": ", "\"later\": 2", "}"),
    ] {
        let source =
            format!("fn sample() -> Int\n{prefix}{chain}, {sibling} # sibling\n{close}\nend\n");
        let expected = format!(
            "fn sample() -> Int\n\t{prefix}{migrated}, {sibling}  # sibling\n\t{close}\nend\n"
        );
        assert_block_migration_preserves_comment_subjects(&source, &expected);
    }
}

#[test]
fn formatter_keeps_single_terminal_begin_handler_as_an_expression() {
    for (entries, formatted_entries) in [
        ("outer() # entry", "outer()  # entry"),
        (
            "\nouter(), # comma\ninner()\nend",
            "\n\t\touter(),  # comma\n\t\tinner()\n\tend",
        ),
    ] {
        let source =
            format!("fn sample() -> Int\n  handle begin\n  1 # body\n  end with {entries}\nend\n");
        let expected = format!(
            "fn sample() -> Int\n\thandle begin\n\t\t1  # body\n\tend with{space}{formatted_entries}\nend\n",
            space = if entries.starts_with('\n') { "" } else { " " }
        );
        assert_block_migration_preserves_comment_subjects(&source, &expected);
    }
}

#[test]
fn formatter_migrates_terminal_begin_only_across_direct_boundaries() {
    let inner = "handle (handle begin\n1 # body\nend with inner()) with middle()";
    for (prefix, suffix) in [
        ("wrap(", ")"),
        ("begin\n", "\nend"),
        ("if true\n", "\nelse\n0\nend"),
        ("match 1\n_ => ", "\nend"),
        ("begin\ndefer\n", "\nend\n0\nend"),
        ("(", ")?"),
    ] {
        let source = format!(
            "fn sample() -> Int\nhandle\n{prefix}{inner}{suffix}\nwith\nouter()\nend\nend\n"
        );
        let parsed = parse(&SourceFile::new("main.veln", source.clone()));
        assert!(parsed.diagnostics.is_empty(), "{:#?}", parsed.diagnostics);
        let formatted = format_tree(&parsed.tree);
        assert!(formatted.contains("middle(),\n"), "{formatted}");
        assert!(!formatted.contains("outer(),\n"), "{formatted}");
        assert_block_migration_preserves_comment_subjects(&source, &formatted);
    }
}

#[test]
fn formatter_validates_terminal_begin_context_layout_before_writing() {
    for context in [
        "wrap(2 # argument\n)",
        "[2 # item\n]",
        "{ value: 2 # field\n}",
    ] {
        let source = format!(
            "fn sample() -> Int\n  handle (handle begin\n1 # body\nend with inner()) with outer({context})\nend\n\nfn   unrelated( )->Int\n  1+2\nend\n"
        );
        assert_block_migration_preserves_comment_subjects(&source, &source);
    }
}

#[test]
fn formatter_migrates_terminal_begin_with_only_entry_and_context_comments() {
    let source = concat!(
        "fn sample() -> Int\n",
        "wrap(handle (handle begin\n",
        "1\n",
        "end with\n",
        "inner(), # inner comma\n",
        "end) with outer(begin # context header\n",
        "# context leading\n",
        "2 # context value\n",
        "end), 3 # sibling\n",
        ")\nend\n",
    );
    let expected = concat!(
        "fn sample() -> Int\n",
        "\twrap(handle\n",
        "\t\t1\n",
        "\twith\n",
        "\t\touter(begin  # context header\n",
        "\t\t\t# context leading\n",
        "\t\t\t2  # context value\n",
        "\t\tend),\n",
        "\t\tinner()  # inner comma\n",
        "\tend, 3  # sibling\n",
        "\t)\nend\n",
    );
    assert_block_migration_preserves_comment_subjects(source, expected);
}

#[test]
fn formatter_retains_terminal_begin_conditional_comment_owners() {
    for conditional in [
        "if true\n# then value\n1\nelse\n2\nend",
        "if true\n1\n# else boundary\nelse\n2\nend",
        "if true\n1\nelse\n# else value\n2\nend",
        "if false\n1\n# else if boundary\nelse if true\n# else if value\n2\nelse\n3\nend",
    ] {
        for chain in [
            format!("handle (handle begin\n{conditional}\nend with inner()) with outer()"),
            format!(
                "handle (handle begin\n{conditional}\nend with\ninner()\nend) with\nouter()\nend"
            ),
            format!("handle (handle begin\n{conditional}\nend with\ninner()\nend) with outer()"),
            // An otherwise eligible direct suffix must not migrate separately.
            format!(
                "handle (handle (handle begin\n{conditional}\nend with inner()) with middle()) with outer()"
            ),
        ] {
            let source = format!(
                "fn sample() -> Int\n  {chain}\nend\n\nfn   unrelated( )->Int\n  1+2\nend\n"
            );
            let unindented = source
                .lines()
                .map(str::trim_start)
                .collect::<Vec<_>>()
                .join("\n");
            for text in [source.as_str(), source.trim_end_matches('\n'), &unindented] {
                assert_block_migration_preserves_comment_subjects(text, text);
            }
        }
    }
}

#[test]
fn formatter_migrates_commented_body_with_uncommented_conditional() {
    let source = concat!(
        "fn sample() -> Int\n",
        "handle (handle begin\n",
        "let value = if true\n1\nelse\n2\nend\n",
        "# body result\nvalue\n",
        "end with inner()) with outer()\nend\n",
    );
    let expected = concat!(
        "fn sample() -> Int\n",
        "\thandle\n",
        "\t\tlet value = if true\n\t\t\t1\n\t\telse\n\t\t\t2\n\t\tend\n",
        "\t\t# body result\n\t\tvalue\n",
        "\twith\n\t\touter(),\n\t\tinner()\n\tend\nend\n",
    );
    assert_block_migration_preserves_comment_subjects(source, expected);
}

#[test]
fn formatter_retains_checked_conditional_body_comment_owners() {
    let source = include_str!(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../examples/specification/fmt/multiple-handler-expressions/retained_conditional_body_comments.veln"
    ));
    assert_block_migration_preserves_comment_subjects(source, source);
}
