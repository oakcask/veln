use super::*;

#[test]
fn formatter_migrates_short_handler_chains_with_subject_comments() {
    let cases = [
        (
            concat!(
                "fn commented_chain() -> Int\n",
                "  handle (handle value() # body\n",
                "    with inner() # inner entry\n",
                "  ) with outer() # outer entry\n",
                "end\n",
            ),
            concat!(
                "fn commented_chain() -> Int\n",
                "\thandle (value()  # body\n",
                "\t) with\n",
                "\t\touter(),  # outer entry\n",
                "\t\tinner()  # inner entry\n",
                "\tend\n",
                "end\n",
            ),
        ),
        (
            concat!(
                "fn grouped_body_entry_comments() -> Int\n",
                "  handle (handle (value()) with inner() # inner entry\n",
                "  ) with outer() # outer entry\n",
                "end\n",
            ),
            concat!(
                "fn grouped_body_entry_comments() -> Int\n",
                "\thandle value() with\n",
                "\t\touter(),  # outer entry\n",
                "\t\tinner()  # inner entry\n",
                "\tend\n",
                "end\n",
            ),
        ),
        (
            concat!(
                "fn grouped_body_comment() -> Int\n",
                "  handle (handle (value() # body\n",
                "  ) with inner() # inner entry\n",
                "  ) with outer() # outer entry\n",
                "end\n",
            ),
            concat!(
                "fn grouped_body_comment() -> Int\n",
                "\thandle (value()  # body\n",
                "\t) with\n",
                "\t\touter(),  # outer entry\n",
                "\t\tinner()  # inner entry\n",
                "\tend\n",
                "end\n",
            ),
        ),
        (
            concat!(
                "fn begin_entry_comment() -> Int\n",
                "  handle (handle value() with inner(begin\n",
                "    1\n",
                "  end) # inner entry\n",
                "  ) with outer() # outer entry\n",
                "end\n",
            ),
            concat!(
                "fn begin_entry_comment() -> Int\n",
                "\thandle value() with\n",
                "\t\touter(),  # outer entry\n",
                "\t\tinner(begin\n",
                "\t\t\t1\n",
                "\t\tend)  # inner entry\n",
                "\tend\n",
                "end\n",
            ),
        ),
    ];

    for (source_text, expected) in cases {
        assert_commented_format_round_trip(source_text, expected);
    }
}

#[test]
fn formatter_migrates_commented_short_chain_with_multiline_ordinary_body() {
    let cases = [
        (
            concat!(
                "fn sample() -> Int\n",
                "  handle handle wrap(begin\n",
                "    1\n",
                "  end) with inner() with outer() # outer\n",
                "end\n",
            ),
            concat!(
                "fn sample() -> Int\n",
                "\thandle wrap(begin\n",
                "\t\t1\n",
                "\tend) with\n",
                "\t\touter(),  # outer\n",
                "\t\tinner()\n",
                "\tend\n",
                "end\n",
            ),
        ),
        (
            concat!(
                "fn body_comment() -> Int\n",
                "  handle (handle wrap(begin\n",
                "    3\n",
                "  end) # body\n",
                "    with inner()) with outer()\n",
                "end\n",
            ),
            concat!(
                "fn body_comment() -> Int\n",
                "\thandle (wrap(begin\n",
                "\t\t\t3\n",
                "\t\tend)  # body\n",
                "\t) with\n",
                "\t\touter(),\n",
                "\t\tinner()\n",
                "\tend\n",
                "end\n",
            ),
        ),
    ];

    for (source, expected) in cases {
        assert_commented_format_round_trip(source, expected);
    }
}

#[test]
fn formatter_migrates_commented_short_chain_with_terminal_begin() {
    let source = concat!(
        "fn terminal_begin() -> Int\n",
        "  handle (handle begin\n",
        "    let result = value()\n",
        "    result # terminal body\n",
        "  end with inner()) with outer() # outer entry\n",
        "end\n",
    );

    let expected = concat!(
        "fn terminal_begin() -> Int\n",
        "\thandle\n",
        "\t\tlet result = value()\n",
        "\t\tresult  # terminal body\n",
        "\twith\n",
        "\t\touter(),  # outer entry\n",
        "\t\tinner()\n",
        "\tend\n",
        "end\n",
    );

    assert_commented_format_round_trip(source, expected);
}

#[test]
fn formatter_retains_short_chain_and_preserves_multiline_handler_argument_comment() {
    let source = concat!(
        "fn sample() -> Int\n",
        "handle handle if true\n",
        "1\n",
        "else\n",
        "2\n",
        "end with inner() with outer(begin\n",
        "1\n",
        "end # argument\n",
        ")\n",
        "end\n",
    );

    let expected = concat!(
        "fn sample() -> Int\n",
        "\thandle handle if true\n",
        "\t\t1\n",
        "\telse\n",
        "\t\t2\n",
        "\tend with inner() with outer(begin\n",
        "\t\t1\n",
        "\tend)  # argument\n",
        "end\n",
    );

    assert_commented_format_round_trip(source, expected);
}

#[test]
fn formatter_retains_short_handler_chain_with_leading_body_comment() {
    let source = concat!(
        "fn start() -> Int\n",
        "  handle (handle (\n",
        "    # body before only token\n",
        "    1\n",
        "  ) with inner()) with outer()\n",
        "end\n",
    );

    assert_commented_format_round_trip(source, source);
}

#[test]
fn formatter_migrates_commented_mixed_handler_chain_as_a_whole() {
    let source = concat!(
        "fn start() -> Int\n",
        "  handle (handle (handle 1 with innermost()) with middle() # middle handler\n",
        "  ) with\n",
        "    outermost()\n",
        "  end\n",
        "end\n",
    );

    let expected = concat!(
        "fn start() -> Int\n",
        "\thandle 1 with\n",
        "\t\toutermost(),\n",
        "\t\tmiddle(),  # middle handler\n",
        "\t\tinnermost()\n",
        "\tend\n",
        "end\n",
    );

    assert_commented_format_round_trip(source, expected);
}

#[test]
fn formatter_migrates_commented_mixed_chains_in_both_directions() {
    let cases = [
        (
            concat!(
                "fn short_over_list() -> Int\n",
                "  handle (handle (value() # body\n",
                "  ) with\n",
                "    middle(), # middle entry\n",
                "    inner() # inner entry\n",
                "  end) with outer() # outer entry\n",
                "end\n",
            ),
            concat!(
                "fn short_over_list() -> Int\n",
                "\thandle (value()  # body\n",
                "\t) with\n",
                "\t\touter(),  # outer entry\n",
                "\t\tmiddle(),  # middle entry\n",
                "\t\tinner()  # inner entry\n",
                "\tend\n",
                "end\n",
            ),
        ),
        (
            concat!(
                "fn list_over_short() -> Int\n",
                "  handle (handle value() # body\n",
                "    with inner() # inner entry\n",
                "  ) with\n",
                "    outer(), # outer entry\n",
                "    middle(), # middle entry\n",
                "  end\n",
                "end\n",
            ),
            concat!(
                "fn list_over_short() -> Int\n",
                "\thandle (value()  # body\n",
                "\t) with\n",
                "\t\touter(),  # outer entry\n",
                "\t\tmiddle(),  # middle entry\n",
                "\t\tinner()  # inner entry\n",
                "\tend\n",
                "end\n",
            ),
        ),
        (
            concat!(
                "fn multiline_body() -> Int\n",
                "handle (handle wrap(begin\n",
                "3\n",
                "end) # body\n",
                "with\n",
                "inner()\n",
                "end) with outer() # outer entry\n",
                "end\n",
            ),
            concat!(
                "fn multiline_body() -> Int\n",
                "\thandle (wrap(begin\n",
                "\t\t\t3\n",
                "\t\tend)  # body\n",
                "\t) with\n",
                "\t\touter(),  # outer entry\n",
                "\t\tinner()\n",
                "\tend\n",
                "end\n",
            ),
        ),
        (
            concat!(
                "fn multiline_without_body_comment() -> Int\n",
                "  handle (handle wrap(begin\n",
                "    3\n",
                "  end) with inner() # inner entry\n",
                "  ) with\n",
                "    outer()\n",
                "  end\n",
                "end\n",
            ),
            concat!(
                "fn multiline_without_body_comment() -> Int\n",
                "\thandle wrap(begin\n",
                "\t\t3\n",
                "\tend) with\n",
                "\t\touter(),\n",
                "\t\tinner()  # inner entry\n",
                "\tend\n",
                "end\n",
            ),
        ),
    ];
    for (source, expected) in cases {
        assert_commented_format_round_trip(source, expected);
    }
}

#[test]
fn formatter_retains_commented_mixed_chain_with_disappearing_token_owners() {
    let cases = [
        // The directly nested short suffix must not migrate on its own.
        concat!(
            "fn with_comment() -> Int\n",
            "  handle (handle (handle value() with inner()) with middle()) with # with owner\n",
            "    outer()\n",
            "  end\n",
            "end\n",
        ),
        concat!(
            "fn end_comment() -> Int\n",
            "  handle (handle (handle value() with inner()) with\n",
            "    middle()\n",
            "  end # inner closing\n",
            "  ) with outer()\n",
            "end\n",
        ),
        concat!(
            "fn opening_comment() -> Int\n",
            "  handle ( # opening delimiter\n",
            "    handle value() with\n",
            "      inner()\n",
            "    end) with outer()\n",
            "end\n",
        ),
        concat!(
            "fn closing_comment() -> Int\n",
            "  handle (handle (value()) # closing delimiter\n",
            "    with inner()) with\n",
            "    outer()\n",
            "  end\n",
            "end\n",
        ),
        concat!(
            "fn leading_body_comment() -> Int\n",
            "  handle (handle (\n",
            "    # before body\n",
            "    value()\n",
            "  ) with inner()) with\n",
            "    outer()\n",
            "  end\n",
            "end\n",
        ),
        concat!(
            "fn leading_entry_comment() -> Int\n",
            "  handle (handle value() with\n",
            "    # before entry\n",
            "    inner()\n",
            "  end) with outer()\n",
            "end\n",
        ),
        concat!(
            "fn commented_context_boundary() -> Int\n",
            "  handle (handle value() with\n",
            "    inner()\n",
            "  end) with outer(begin\n",
            "    value()\n",
            "  end # retain context\n",
            "  )\n",
            "end\n",
        ),
    ];
    for source in cases {
        assert_commented_format_round_trip(source, source);
    }
}

#[test]
fn formatter_keeps_neighbor_comments_outside_migrated_mixed_chain() {
    let source = concat!(
        "fn neighbors() -> Int\n",
        "  wrap(handle (handle value() with inner() # entry\n",
        "  ) with\n",
        "    outer()\n",
        "  end, other() # sibling argument\n",
        "  ) # enclosing call\n",
        "  next() # next statement\n",
        "end\n",
    );
    let expected = concat!(
        "fn neighbors() -> Int\n",
        "\twrap(handle value() with\n",
        "\t\touter(),\n",
        "\t\tinner()  # entry\n",
        "\tend, other()  # sibling argument\n",
        "\t)  # enclosing call\n",
        "\tnext()  # next statement\n",
        "end\n",
    );
    assert_commented_format_round_trip(source, expected);
}

#[test]
fn formatter_migrates_commented_mixed_chain_inside_independent_handler_body() {
    // A handled block is not a directly nested chain. Its statement and defer
    // expressions remain independent candidates even though the outer form
    // and the inner entries carry comments.
    let source = concat!(
        "fn independent() -> Int\n",
        "  handle\n",
        "    defer\n",
        "      handle (handle release() with\n",
        "        inner() # cleanup entry\n",
        "      end) with middle()\n",
        "    end\n",
        "    let result = handle (handle value() with\n",
        "      inner() # result entry\n",
        "    end) with middle()\n",
        "    result\n",
        "  with\n",
        "    outer() # outer block entry\n",
        "  end\n",
        "end\n",
    );
    let expected = concat!(
        "fn independent() -> Int\n",
        "\thandle\n",
        "\t\tdefer\n",
        "\t\t\thandle release() with\n",
        "\t\t\t\tmiddle(),\n",
        "\t\t\t\tinner()  # cleanup entry\n",
        "\t\t\tend\n",
        "\t\tend\n",
        "\t\tlet result = handle value() with\n",
        "\t\t\tmiddle(),\n",
        "\t\t\tinner()  # result entry\n",
        "\t\tend\n",
        "\t\tresult\n",
        "\twith\n",
        "\t\touter()  # outer block entry\n",
        "\tend\n",
        "end\n",
    );
    assert_commented_format_round_trip(source, expected);
}

#[test]
fn formatter_migrates_single_short_handlers_with_subject_comments() {
    let cases = [
        (
            "  (handle value() # body\n    with outer())\n",
            "\thandle (value()  # body\n\t) with\n\t\touter()\n\tend\n",
        ),
        (
            "  handle (value()) with outer() # entry\n",
            "\thandle value() with\n\t\touter()  # entry\n\tend\n",
        ),
        (
            "  handle ((value() # body\n  )) with outer() # entry\n",
            "\thandle (value()  # body\n\t) with\n\t\touter()  # entry\n\tend\n",
        ),
        (
            "  handle wrap(begin\n    3\n  end) with outer() # entry\n",
            "\thandle wrap(begin\n\t\t3\n\tend) with\n\t\touter()  # entry\n\tend\n",
        ),
        (
            "  handle (wrap(begin\n    3\n  end) # body\n  ) with outer() # entry\n",
            "\thandle (wrap(begin\n\t\t\t3\n\t\tend)  # body\n\t) with\n\t\touter()  # entry\n\tend\n",
        ),
        (
            "  handle value() with outer(begin\n    1\n  end) # entry\n",
            "\thandle value() with\n\t\touter(begin\n\t\t\t1\n\t\tend)  # entry\n\tend\n",
        ),
    ];
    for (input, output) in cases {
        let source = format!("fn single() -> Int\n{input}end\n");
        let expected = format!("fn single() -> Int\n{output}end\n");
        assert_commented_format_round_trip(&source, &expected);

        for text in [&source, &expected] {
            let parsed = parse(&SourceFile::new("single.veln", text));
            let SyntaxItem::Function(function) = &parsed.tree.items[0] else {
                panic!("expected function");
            };
            let BodyLine::Expr { expr, .. } = &function.body[0] else {
                panic!("expected handled expression");
            };
            let ExprKind::Handle {
                body: HandleBody::Expression(body),
                entries,
                terminated,
            } = &expr.kind
            else {
                panic!("must retain an expression body, not introduce a block");
            };
            assert_eq!(*terminated, text == &expected);
            assert_eq!(entries.len(), 1);
            if input.contains("# body") {
                let ExprKind::Call { callee, .. } = &body.kind else {
                    panic!("expected ordinary call body");
                };
                let ExprKind::NamePath { segments, .. } = &callee.kind else {
                    panic!("expected named body call");
                };
                assert_comment_follows_call(&parsed.tree, "# body", &segments[0]);
            }
            if input.contains("# entry") {
                assert_comment_follows_call(&parsed.tree, "# entry", "outer");
            }
        }
    }
}

// Check the delimiter's syntactic owner, not just the preceding `)` spelling:
// the comment must follow this call, not a grouping or the enclosing handle.
fn assert_comment_follows_call(tree: &SyntaxTree, comment: &str, call: &str) {
    let tokens = tree
        .lossless_tokens()
        .filter(|token| !matches!(token.kind, TokenKind::Whitespace | TokenKind::Newline))
        .collect::<Vec<_>>();
    let index = tokens
        .iter()
        .position(|token| token.kind == TokenKind::Comment && token.text.trim_start() == comment)
        .expect("expected comment");
    assert_eq!(tokens[index - 1].kind, TokenKind::RParen);
    let mut depth = 0;
    for i in (0..index).rev() {
        match tokens[i].kind {
            TokenKind::RParen => depth += 1,
            TokenKind::LParen => {
                depth -= 1;
                if depth == 0 {
                    assert_eq!(tokens[i - 1].text, call, "{comment} must belong to {call}");
                    return;
                }
            }
            _ => {}
        }
    }
    panic!("missing call delimiter for {comment}");
}

#[test]
fn formatter_retains_single_short_handlers_with_ambiguous_comment_owners() {
    let bodies = [
        "  handle ( # opening delimiter\n    value()) with outer()\n",
        "  (handle (value()) # closing delimiter\n    with outer())\n",
        "  (handle 1 + (2) # nonleading delimiter\n    with outer())\n",
        "  handle (\n    # before body\n    value()\n  ) with outer()\n",
        "  handle value() with outer(begin\n    1\n  end # context delimiter\n  )\n",
        // The ineligible outer form must suppress migration of its single suffix.
        "  handle (handle value() with inner() # entry\n  ) with # outer header\n    outer()\n  end\n",
    ];
    for body in bodies {
        let source = format!("fn retained() -> Int\n{body}end\n");
        assert_commented_format_round_trip(&source, &source);
    }

    for (prefix, suffix) in [
        ("wrap(", ")"),
        ("[", "]"),
        ("{ value: ", "}.value"),
        ("{ \"value\": ", "}"),
    ] {
        for handler in [
            "handle value() with outer()",
            "(handle value() # body\n    with outer())",
        ] {
            let source = format!(
                "fn separator() -> Int\n  {prefix}{handler}, # enclosing separator\n  {suffix}\nend\n"
            );
            assert_commented_format_round_trip(&source, &source);
        }
    }
}

#[test]
fn formatter_keeps_single_handler_neighbor_comments_with_their_subjects() {
    for (prefix, suffix) in [
        ("wrap(", ")"),
        ("[", "]"),
        ("{ first: ", "}"),
        ("{ \"first\": ", "}"),
    ] {
        let sibling = if prefix.starts_with("{ first") {
            "later: later()"
        } else if prefix.starts_with("{ ") {
            "\"later\": later()"
        } else {
            "later()"
        };
        let source = format!(
            "fn neighbors() -> Int\n  {prefix}handle value() with outer() # entry\n  , {sibling} # sibling\n  {suffix} # enclosing\n  next() # next\nend\n"
        );
        let expected = format!(
            "fn neighbors() -> Int\n\t{prefix}handle value() with\n\t\touter()  # entry\n\tend, {sibling}  # sibling\n\t{suffix}  # enclosing\n\tnext()  # next\nend\n"
        );
        assert_commented_format_round_trip(&source, &expected);
        let parsed = parse(&SourceFile::new("neighbors.veln", &expected));
        for (comment, call) in [
            ("# entry", "outer"),
            ("# sibling", "later"),
            ("# next", "next"),
        ] {
            assert_comment_follows_call(&parsed.tree, comment, call);
        }
    }
    let source = "fn no_comment() -> Int\n  handle (value()) with outer()\nend\n";
    let expected = "fn no_comment() -> Int\n\thandle value() with outer()\nend\n";
    assert_commented_format_round_trip(source, expected);
}

#[test]
fn formatter_does_not_use_sibling_comments_to_migrate_a_single_short_handler() {
    let source = concat!(
        "fn neighbors() -> Int\n",
        "  wrap(handle ordinary(begin\n",
        "    3\n",
        "  end) with outer(), later() # sibling\n",
        "  ) # enclosing\n",
        "  next() # next\n",
        "end\n",
    );
    let expected = concat!(
        "fn neighbors() -> Int\n",
        "\twrap(handle ordinary(begin\n",
        "\t\t3\n",
        "\tend) with outer(), later()  # sibling\n",
        "\t)  # enclosing\n",
        "\tnext()  # next\n",
        "end\n",
    );
    assert_commented_format_round_trip(source, expected);
    let parsed = parse(&SourceFile::new("neighbors.veln", expected));
    assert_comment_follows_call(&parsed.tree, "# sibling", "later");
    assert_comment_follows_call(&parsed.tree, "# next", "next");
}
