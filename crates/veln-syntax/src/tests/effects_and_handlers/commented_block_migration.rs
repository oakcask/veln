use super::*;

#[test]
fn formatter_retains_block_chain_with_nested_call_argument_comment() {
    let source = include_str!(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../examples/specification/fmt/multiple-handler-expressions/retained_nested_context_comments.veln"
    ));
    for text in [source, source.trim_end_matches('\n')] {
        assert_block_migration_preserves_comment_subjects(text, text);
    }
}

#[test]
fn formatter_migrates_commented_existing_blocks_with_their_owners() {
    let source = include_str!(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../examples/specification/fmt/multiple-handler-expressions/migrated_commented_blocks.veln"
    ));
    let expected = include_str!(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../examples/specification/fmt/multiple-handler-expressions/case-text/migrated-commented-blocks.txt"
    ));
    assert_block_migration_preserves_comment_subjects(source, expected);
}

#[test]
fn formatter_retains_commented_block_chain_as_a_whole() {
    let source = include_str!(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../examples/specification/fmt/multiple-handler-expressions/retained_block_comment_owners.veln"
    ));
    assert_commented_format_round_trip(source, source);
}

#[test]
fn formatter_retains_block_chains_with_disappearing_boundary_owners() {
    let cases = [
        "handle ( # grouping\nhandle (handle\n1 # body\nwith\ninner()\nend) with middle()) with outer()",
        "handle (handle\n1\nwith # inner with\ninner()\nend) with outer()",
        "handle (handle\n1\nwith\ninner()\nend # terminal end\n) with outer()",
        "handle ((handle\n1\nwith\ninner()\nend) # closing grouping\n) with outer()",
        "handle (handle (handle\n1\nwith\ninner()\nend) with middle()) with # outer with\nouter()\nend",
        "handle (handle (handle\n1\nwith\ninner()\nend) with middle()) with\nouter()\n# outer end\nend",
        "[handle (handle\n1\nwith\ninner()\nend) with outer(), # enclosing separator\n]",
        "handle (handle # header\n1\nwith\ninner()\nend) with outer()",
        "handle (handle\n(1) # body grouping\nwith\ninner()\nend) with outer()",
    ];
    for expression in cases {
        let source = format!("fn sample() -> Int\n  {expression}\nend\n");
        assert_commented_format_round_trip(&source, &source);
    }
}

#[test]
fn formatter_migrates_block_chains_only_across_direct_boundaries() {
    let inner = "handle (handle\n1 # body\nwith\ninner()\nend) with middle()";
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
        assert_commented_format_round_trip(&source, &formatted);
    }
}

#[test]
fn formatter_keeps_block_chain_sibling_comments_outside_moved_entries() {
    let chain = "handle (handle\n1 # body\nwith\ninner()\nend) with outer()";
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
fn formatter_keeps_block_chain_context_comments_and_siblings_separate() {
    let source = concat!(
        "fn sample() -> Int\n",
        "wrap(handle (handle\n",
        "1 # body\n",
        "with\n",
        "inner(), # inner comma\n",
        "# before inner end\n",
        "end) with outer(begin # context header\n",
        "# context leading\n",
        "2 # context value\n",
        "end), 3 # sibling\n",
        ")\nend\n",
    );
    let expected = concat!(
        "fn sample() -> Int\n",
        "\twrap(handle\n",
        "\t\t1  # body\n",
        "\twith\n",
        "\t\touter(begin  # context header\n",
        "\t\t\t# context leading\n",
        "\t\t\t2  # context value\n",
        "\t\tend),\n",
        "\t\tinner()  # inner comma\n",
        "\t\t# before inner end\n",
        "\tend, 3  # sibling\n",
        "\t)\nend\n",
    );
    assert_block_migration_preserves_comment_subjects(source, expected);
}

#[test]
fn formatter_keeps_list_and_mixed_block_chain_siblings_outside_entries() {
    let block = "handle\n1 # body\nwith\ninner(), # inner comma\n# before inner end\nend";
    for (chain, entries) in [
        (
            format!("handle ({block}) with\nouter(), # outer comma\nmiddle()\nend"),
            "outer(),  # outer comma\n\t\tmiddle(),\n",
        ),
        (
            format!(
                "handle (handle ({block}) with\nmiddle(), # middle comma\nbridge()\nend) with outer()"
            ),
            "outer(),\n\t\tmiddle(),  # middle comma\n\t\tbridge(),\n",
        ),
    ] {
        let source = format!("fn sample() -> Int\nwrap({chain}, later() # sibling\n)\nend\n");
        let expected = format!(
            "fn sample() -> Int\n\twrap(handle\n\t\t1  # body\n\twith\n\t\t{entries}\t\tinner()  # inner comma\n\t\t# before inner end\n\tend, later()  # sibling\n\t)\nend\n"
        );
        assert_block_migration_preserves_comment_subjects(&source, &expected);
    }
}

// Compare token owners for body/boundary comments and AST entry identities for
// moved entries. A removed final comma is normalized only to its own entry.
fn comment_subjects(tree: &SyntaxTree) -> std::collections::BTreeMap<String, String> {
    fn collect_entries(expr: &Expr, entries: &mut Vec<HandlerEntry>) {
        if let ExprKind::Handle { entries: own, .. } = &expr.kind {
            entries.extend(own.iter().cloned());
        }
        expr.for_each_child(&mut |child| collect_entries(child, entries));
    }
    let mut entries = Vec::new();
    for item in &tree.items {
        match item {
            SyntaxItem::Function(function) => {
                for line in &function.body {
                    if let BodyLine::Expr { expr, .. } = line {
                        collect_entries(expr, &mut entries);
                    }
                }
            }
            SyntaxItem::Handler(handler) => {
                for clause in &handler.operation_clauses {
                    collect_entries(&clause.body, &mut entries);
                }
            }
            _ => {}
        }
    }
    let tokens = tree.lossless_tokens().collect::<Vec<_>>();
    let mut owners = std::collections::BTreeMap::new();
    for (index, token) in tokens.iter().enumerate() {
        if token.kind != TokenKind::Comment {
            continue;
        }
        let (owner, leading, preceding_comma) = comment_token_owner(&tokens, index);
        let entry = entries.iter().find(|entry| {
            (leading && entry.span.start.offset == owner.range.start)
                || (!leading && entry.span.end.offset == owner.range.end)
                || preceding_comma == Some(entry.span.end.offset)
        });
        let subject = if let Some(entry) = entry {
            format!("entry {} leading={leading}", entry.handler.join("::"))
        } else if let Some(entry) = entries.iter().find(|entry| {
            entry.span.start.offset <= owner.range.start && owner.range.end <= entry.span.end.offset
        }) {
            format!(
                "entry {} internal token {:?} {} leading={leading}",
                entry.handler.join("::"),
                owner.kind,
                owner.text,
            )
        } else {
            format!("token {:?} {} leading={leading}", owner.kind, owner.text)
        };
        assert!(
            owners
                .insert(token.text.trim_start().to_string(), subject)
                .is_none()
        );
    }
    owners
}

fn comment_token_owner<'a>(
    tokens: &[&'a crate::Token],
    index: usize,
) -> (&'a crate::Token, bool, Option<usize>) {
    let previous = tokens[..index]
        .iter()
        .rev()
        .find(|token| token.kind != TokenKind::Whitespace)
        .unwrap();
    let leading = previous.kind == TokenKind::Newline;
    let owner = if leading {
        tokens[index + 1..]
            .iter()
            .find(|token| {
                !matches!(
                    token.kind,
                    TokenKind::Whitespace | TokenKind::Newline | TokenKind::Comment
                )
            })
            .unwrap()
    } else {
        previous
    };
    let preceding_comma = if owner.kind == TokenKind::Comma {
        tokens[..index]
            .iter()
            .rev()
            .skip_while(|token| token.range.start >= owner.range.start)
            .find(|token| !matches!(token.kind, TokenKind::Whitespace | TokenKind::Newline))
            .map(|token| token.range.end)
    } else {
        None
    };
    (owner, leading, preceding_comma)
}

#[test]
fn formatter_keeps_multiline_block_chain_context_comments_with_their_entry() {
    let source = concat!(
        "fn sample() -> Int\n",
        "handle (handle\n",
        "1 # body\n",
        "with\n",
        "inner()\n",
        "end) with outer(begin\n",
        "2\n",
        "end) # outer context entry\n",
        "end\n",
    );
    let expected = concat!(
        "fn sample() -> Int\n",
        "\thandle\n",
        "\t\t1  # body\n",
        "\twith\n",
        "\t\touter(begin\n",
        "\t\t\t2\n",
        "\t\tend),  # outer context entry\n",
        "\t\tinner()\n",
        "\tend\n",
        "end\n",
    );
    assert_commented_format_round_trip(source, expected);
}

#[test]
fn formatter_keeps_terminal_comments_before_same_source_line_outer_entry_moves() {
    let source = concat!(
        "fn sample() -> Int\n",
        "handle (handle\n",
        "1 # body\n",
        "with\n",
        "inner()\n",
        "# closing first\n",
        "# closing second\n",
        "end) with outer()\n",
        "# later expression\n",
        "2\n",
        "end\n",
    );
    let expected = concat!(
        "fn sample() -> Int\n",
        "\thandle\n",
        "\t\t1  # body\n",
        "\twith\n",
        "\t\touter(),\n",
        "\t\tinner()\n",
        "\t\t# closing first\n",
        "\t\t# closing second\n",
        "\tend\n",
        "\t# later expression\n",
        "\t2\n",
        "end\n",
    );
    assert_block_migration_preserves_comment_subjects(source, expected);
}

pub(super) fn assert_block_migration_preserves_comment_subjects(source: &str, expected: &str) {
    let before = parse(&SourceFile::new("before.veln", source));
    assert!(
        before.diagnostics.is_empty(),
        "{source}\n{:#?}",
        before.diagnostics
    );
    let formatted = format_tree(&before.tree);
    let after = parse(&SourceFile::new("after.veln", formatted.clone()));
    assert!(after.diagnostics.is_empty(), "{:#?}", after.diagnostics);
    assert_eq!(
        comment_subjects(&before.tree),
        comment_subjects(&after.tree),
        "{formatted}",
    );
    assert_commented_format_round_trip(source, expected);
}

#[test]
fn block_comment_oracle_distinguishes_entry_internal_owners() {
    let subjects = |expression: &str| {
        let source = format!("fn sample() -> Int\n{expression}\nend\n");
        let parsed = parse(&SourceFile::new("main.veln", source));
        assert!(parsed.diagnostics.is_empty(), "{:#?}", parsed.diagnostics);
        comment_subjects(&parsed.tree)
    };
    let misplaced = subjects("handle\n101\nwith # owner\nouter(),\ninner()\nend");
    for (inner, outer) in [
        ("inner()", "outer( # owner\n)"),
        ("inner # owner\n()", "outer()"),
        ("inner(\n# owner\n)", "outer()"),
        ("inner()", "outer(\n# owner\n)"),
    ] {
        let original = subjects(&format!(
            "handle (handle begin\n101\nend with {inner}) with {outer}"
        ));
        assert_ne!(original, misplaced);
    }
    // Both comments lead a closing parenthesis. The handler identity, not
    // just the token spelling and leading/trailing flag, must distinguish them.
    assert_ne!(
        subjects("handle\n101\nwith\nouter(),\ninner(\n# owner\n)\nend"),
        subjects("handle\n101\nwith\nouter(\n# owner\n),\ninner()\nend"),
    );
}

#[test]
fn formatter_retains_conditional_comments_in_shared_block_regions() {
    for conditional in [
        "if true\n# then value\n1\nelse\n2\nend",
        "if true\n1\n# else boundary\nelse\n2\nend",
        "if true\n1\nelse\n# else value\n2\nend",
    ] {
        for expression in [
            format!("handle (handle\n{conditional}\nwith\ninner()\nend) with outer()"),
            format!(
                "handle (handle begin\n1\nend with inner()) with outer(begin\n{conditional}\nend)"
            ),
            format!(
                "handle (handle\n1\nwith\ninner()\nend) with outer(wrap(begin\n{conditional}\nend))"
            ),
            // Body-line and expression traversal must reach nested conditionals.
            format!(
                "handle (handle begin\ndefer\nwrap({conditional})\nend\n1\nend with inner()) with outer()"
            ),
            format!(
                "handle (handle begin\nlet value = {conditional}\nvalue\nend with inner()) with outer()"
            ),
        ] {
            let source = format!(
                "fn sample() -> Int\n  {expression}\nend\n\nfn   unrelated( )->Int\n  1+2\nend\n"
            );
            for text in [source.as_str(), source.trim_end_matches('\n')] {
                assert_block_migration_preserves_comment_subjects(text, text);
            }
        }
    }
}
