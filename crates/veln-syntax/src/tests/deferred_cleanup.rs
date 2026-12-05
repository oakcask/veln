use super::*;

const SOURCE: &str = r#"fn demo() -> Int
 let first = acquire()
 defer
  release(first)
 end
 let result = begin
  let second = acquire()
  defer
   release(second)
  end
  second
 end
 result
end
"#;

#[test]
fn lexes_defer_and_begin_as_keywords() {
    let source = SourceFile::new("cleanup.veln", "defer begin\n");
    let kinds = lex(&source)
        .tokens
        .into_iter()
        .filter(|token| {
            !matches!(
                token.kind,
                TokenKind::Whitespace | TokenKind::Newline | TokenKind::Eof
            )
        })
        .map(|token| token.kind)
        .collect::<Vec<_>>();

    assert_eq!(kinds, vec![TokenKind::Defer, TokenKind::Begin]);
}

#[test]
fn parses_cleanup_regions_and_preserves_block_spans() {
    let source = SourceFile::new("cleanup.veln", SOURCE);
    let output = parse(&source);
    assert!(output.diagnostics.is_empty(), "{:#?}", output.diagnostics);

    let function = first_function(&output);
    let BodyLine::Defer {
        body,
        keyword_span,
        block_span,
        span,
    } = &function.body[1]
    else {
        panic!("expected defer statement");
    };
    assert_eq!(body.len(), 1);
    assert_eq!(
        &SOURCE[keyword_span.start.offset..keyword_span.end.offset],
        "defer"
    );
    assert_eq!(
        &SOURCE[span.start.offset..span.end.offset],
        "defer\n  release(first)\n end\n"
    );
    assert_eq!(
        &SOURCE[block_span.start.offset..block_span.end.offset],
        "  release(first)\n "
    );

    let BodyLine::Let { expr, .. } = &function.body[2] else {
        panic!("expected result binding");
    };
    let ExprKind::Begin { body, block_span } = &expr.kind else {
        panic!("expected begin expression");
    };
    assert_eq!(body.len(), 3);
    assert_eq!(
        &SOURCE[expr.span.start.offset..expr.span.end.offset],
        "begin\n  let second = acquire()\n  defer\n   release(second)\n  end\n  second\n end"
    );
    assert_eq!(
        &SOURCE[block_span.start.offset..block_span.end.offset],
        "  let second = acquire()\n  defer\n   release(second)\n  end\n  second\n "
    );
}

#[test]
fn formats_cleanup_regions_stably() {
    let source = SourceFile::new("cleanup.veln", SOURCE);
    let first = format_tree(&parse(&source).tree);
    let expected = "fn demo() -> Int\n\tlet first = acquire()\n\tdefer\n\t\trelease(first)\n\tend\n\tlet result = begin\n\t\tlet second = acquire()\n\t\tdefer\n\t\t\trelease(second)\n\t\tend\n\t\tsecond\n\tend\n\tresult\nend\n";
    assert_eq!(first, expected);

    let second_source = SourceFile::new("cleanup.veln", first.clone());
    let second_output = parse(&second_source);
    assert!(
        second_output.diagnostics.is_empty(),
        "{:#?}",
        second_output.diagnostics
    );
    assert_eq!(format_tree(&second_output.tree), first);
}

#[test]
fn formats_body_lines_consistently_across_function_and_cleanup_bodies() {
    let body = concat!(
        "# binding\n",
        "let { value: local }: Box<Int> = acquire( 1 ) # binding tail\n",
        "defer # defer header\n",
        "  # deferred binding\n",
        "  let saved:Int=local # saved\n",
        "  release( saved ) # release\n",
        "  # before defer end\n",
        "end # defer end\n",
        "let result = begin # begin header\n",
        "  let nested:Int=local # nested\n",
        "  nested\n",
        "end # begin end\n",
        "consume( result ) # expression\n",
    );
    let expected_body = concat!(
        "# binding\n",
        "let { value: local }: Box<Int> = acquire(1)  # binding tail\n",
        "defer  # defer header\n",
        "\t# deferred binding\n",
        "\tlet saved: Int = local  # saved\n",
        "\trelease(saved)  # release\n",
        "\t# before defer end\n",
        "end  # defer end\n",
        "let result = begin  # begin header\n",
        "\tlet nested: Int = local  # nested\n",
        "\tnested\n",
        "end  # begin end\n",
        "consume(result)  # expression\n",
    );
    let contexts = [
        ("", "", "", "", 1),
        ("  begin\n", "  end\n", "\tbegin\n", "\tend\n", 2),
        ("  defer\n", "  end\n", "\tdefer\n", "\tend\n", 2),
        (
            "  handle\n",
            "  with\n    outer()\n  end\n",
            "\thandle\n",
            "\twith\n\t\touter()\n\tend\n",
            2,
        ),
    ];
    let migrations = [
        (
            "  handle handle begin\n",
            "  end with inner() with outer()\n",
            "\thandle\n",
            "\twith\n\t\touter(),\n\t\tinner()\n\tend\n",
            2,
        ),
        (
            "  handle handle\n",
            "  with\n    inner()\n  end with outer()\n",
            "\thandle\n",
            "\twith\n\t\touter(),\n\t\tinner()\n\tend\n",
            2,
        ),
    ];
    for with_comments in [false, true] {
        // Block-chain migration is deliberately limited to comment-free input.
        for (prefix, suffix, expected_prefix, expected_suffix, indent) in contexts
            .iter()
            .chain(migrations.iter().filter(|_| !with_comments))
        {
            let prepare = |text: &str, indentation: &str| {
                text.lines()
                    .filter_map(|line| {
                        let line = if with_comments {
                            line
                        } else {
                            line.split('#').next().unwrap().trim_end()
                        };
                        if line.is_empty() {
                            None
                        } else {
                            Some(format!("{indentation}{line}\n"))
                        }
                    })
                    .collect::<String>()
            };
            let input = format!("fn sample()\n{prefix}{}{suffix}end\n", prepare(body, "  "));
            let expected = format!(
                "fn sample()\n{expected_prefix}{}{expected_suffix}end\n",
                prepare(expected_body, &"\t".repeat(*indent)),
            );
            let parsed = parse(&SourceFile::new("body.veln", input));
            assert!(parsed.diagnostics.is_empty(), "{:#?}", parsed.diagnostics);
            let formatted = format_tree(&parsed.tree);
            assert_eq!(formatted, expected);
            let reparsed = parse(&SourceFile::new("formatted.veln", formatted.clone()));
            assert!(
                reparsed.diagnostics.is_empty(),
                "{:#?}",
                reparsed.diagnostics
            );
            assert_eq!(format_tree(&reparsed.tree), formatted);
        }
    }
}

#[test]
fn body_emission_keeps_multiline_sibling_and_closing_comments_in_their_region() {
    let body = concat!(
        "# before multiline binding\n",
        "let value = consume(begin # begin header\n",
        "  1 # inner value\n",
        "end, 2) # binding tail\n",
        "# before sibling\n",
        "consume( value ) # sibling tail\n",
        "# before region close\n",
    );
    let expected_body = concat!(
        "# before multiline binding\n",
        "let value = consume(begin  # begin header\n",
        "\t1  # inner value\n",
        "end, 2)  # binding tail\n",
        "# before sibling\n",
        "consume(value)  # sibling tail\n",
        "# before region close\n",
    );
    let contexts = [
        ("", "", "", "", 1),
        (
            "begin\n",
            "end # region end\n",
            "\tbegin\n",
            "\tend  # region end\n",
            2,
        ),
        (
            "defer\n",
            "end # region end\n",
            "\tdefer\n",
            "\tend  # region end\n",
            2,
        ),
        (
            "handle\n",
            "with\n outer() # entry tail\nend # region end\n",
            "\thandle\n",
            "\twith\n\t\touter()  # entry tail\n\tend  # region end\n",
            2,
        ),
    ];
    for (prefix, suffix, expected_prefix, expected_suffix, indent) in contexts {
        let input = format!("fn sample()\n{prefix}{body}{suffix}end # function end\n");
        let indented_body = expected_body
            .lines()
            .map(|line| format!("{}{line}\n", "\t".repeat(indent)))
            .collect::<String>();
        let expected = format!(
            "fn sample()\n{expected_prefix}{indented_body}{expected_suffix}end  # function end\n"
        );
        let parsed = parse(&SourceFile::new("body-comments.veln", input));
        assert!(parsed.diagnostics.is_empty(), "{:#?}", parsed.diagnostics);
        let formatted = format_tree(&parsed.tree);
        assert_eq!(formatted, expected);
        let reparsed = parse(&SourceFile::new("body-comments.veln", formatted.clone()));
        assert!(
            reparsed.diagnostics.is_empty(),
            "{:#?}",
            reparsed.diagnostics
        );
        assert_eq!(format_tree(&reparsed.tree), formatted);
    }
}

#[test]
fn cleanup_regions_keep_empty_nested_boundaries_and_comments() {
    let body = concat!(
        "defer # defer header\n",
        "begin # empty begin header\n",
        "# before empty begin end\n",
        "end # empty begin end\n",
        "# before defer end\n",
        "end # defer end\n",
        "begin # begin header\n",
        "defer # empty defer header\n",
        "# before empty defer end\n",
        "end # empty defer end\n",
        "# before begin end\n",
        "end # begin end\n",
        "consume( 1 ) # sibling\n",
    );
    let expected_body = concat!(
        "defer  # defer header\n",
        "\tbegin  # empty begin header\n",
        "\t\t# before empty begin end\n",
        "\tend  # empty begin end\n",
        "\t# before defer end\n",
        "end  # defer end\n",
        "begin  # begin header\n",
        "\tdefer  # empty defer header\n",
        "\t\t# before empty defer end\n",
        "\tend  # empty defer end\n",
        "\t# before begin end\n",
        "end  # begin end\n",
        "consume(1)  # sibling\n",
    );
    for with_comments in [true, false] {
        for migrate in [false, true] {
            if with_comments && migrate {
                continue;
            }
            let prepare = |text: &str, indent: usize| {
                text.lines()
                    .filter_map(|line| {
                        let line = if with_comments {
                            line
                        } else {
                            line.split('#').next().unwrap().trim_end()
                        };
                        (!line.is_empty()).then(|| format!("{}{line}\n", "\t".repeat(indent)))
                    })
                    .collect::<String>()
            };
            let (prefix, suffix, expected_prefix, expected_suffix, indent) = if migrate {
                (
                    "handle handle begin\n",
                    "end with inner() with outer()\n",
                    "\thandle\n",
                    "\twith\n\t\touter(),\n\t\tinner()\n\tend\n",
                    2,
                )
            } else {
                ("", "", "", "", 1)
            };
            let input = format!("fn sample()\n{prefix}{}{suffix}end\n", prepare(body, 0));
            let expected = format!(
                "fn sample()\n{expected_prefix}{}{expected_suffix}end\n",
                prepare(expected_body, indent),
            );
            let parsed = parse(&SourceFile::new("empty-cleanup.veln", input));
            assert!(parsed.diagnostics.is_empty(), "{:#?}", parsed.diagnostics);
            let formatted = format_tree(&parsed.tree);
            assert_eq!(formatted, expected);
            let reparsed = parse(&SourceFile::new("empty-cleanup.veln", formatted.clone()));
            assert!(
                reparsed.diagnostics.is_empty(),
                "{:#?}",
                reparsed.diagnostics
            );
            assert_eq!(format_tree(&reparsed.tree), formatted);
        }
    }
}

#[test]
fn embedded_begin_expressions_preserve_blocks_and_surrounding_expression_tokens() {
    let input = concat!(
        "fn embedded()\n",
        " let called = consume(begin\n",
        "  let value = 1\n",
        "  value\n",
        " end, 2)\n",
        " let listed = [0, begin\n",
        "  let value = 1\n",
        "  value\n",
        " end, 2]\n",
        " let recorded = { value: begin\n",
        "  let value = 1\n",
        "  value\n",
        " end, other: 2 }\n",
        " let operated = 0 + begin\n",
        "  let value = 1\n",
        "  value\n",
        " end * 2\n",
        " let suffixed = begin\n",
        "  let value = resource()\n",
        "  value\n",
        " end.field?\n",
        " ()\n",
        "end\n",
    );
    let source = SourceFile::new("embedded-cleanup.veln", input);
    let output = parse(&source);
    assert!(output.diagnostics.is_empty(), "{:#?}", output.diagnostics);

    let function = first_function(&output);
    let expressions = function
        .body
        .iter()
        .take(5)
        .map(|line| match line {
            BodyLine::Let { expr, .. } => expr,
            _ => panic!("expected let binding"),
        })
        .collect::<Vec<_>>();
    assert!(matches!(
        expressions[0].kind,
        ExprKind::Call { ref args, .. }
            if args.len() == 2 && matches!(args[0].kind, ExprKind::Begin { ref body, .. } if body.len() == 2)
    ));
    assert!(matches!(
        expressions[1].kind,
        ExprKind::List(ref items)
            if items.len() == 3 && matches!(items[1].kind, ExprKind::Begin { ref body, .. } if body.len() == 2)
    ));
    assert!(matches!(
        expressions[2].kind,
        ExprKind::Record(ref fields)
            if fields.len() == 2 && matches!(fields[0].expr.kind, ExprKind::Begin { ref body, .. } if body.len() == 2)
    ));
    assert!(matches!(
        expressions[3].kind,
        ExprKind::Binary { ref right, .. }
            if matches!(right.kind, ExprKind::Binary { ref left, .. }
                if matches!(left.kind, ExprKind::Begin { ref body, .. } if body.len() == 2))
    ));
    let ExprKind::Try {
        expr: inner,
        question_span,
    } = &expressions[4].kind
    else {
        panic!("expected try expression");
    };
    assert!(matches!(
        inner.kind,
        ExprKind::FieldAccess { ref base, .. }
            if matches!(base.kind, ExprKind::Begin { ref body, .. } if body.len() == 2)
    ));
    assert_eq!(
        &input[question_span.start.offset..question_span.end.offset],
        "?"
    );

    let first = format_tree(&output.tree);
    let second_source = SourceFile::new("embedded-cleanup.veln", first.clone());
    let second_output = parse(&second_source);
    assert!(
        second_output.diagnostics.is_empty(),
        "{:#?}",
        second_output.diagnostics
    );
    assert_eq!(format_tree(&second_output.tree), first);
}

#[test]
fn keeps_cleanup_header_comments_on_the_header_line() {
    let input = concat!(
        "fn demo() -> Int\n",
        " defer # release the outer resource\n",
        "  ()\n",
        " end\n",
        " let value = begin # limit the inner resource lifetime\n",
        "  defer # release the inner resource\n",
        "   ()\n",
        "  end\n",
        "  1\n",
        " end\n",
        " value\n",
        "end\n",
    );
    let source = SourceFile::new("cleanup.veln", input);
    let output = parse(&source);
    assert!(output.diagnostics.is_empty(), "{:#?}", output.diagnostics);

    let first = format_tree(&output.tree);
    let expected = concat!(
        "fn demo() -> Int\n",
        "\tdefer  # release the outer resource\n",
        "\t\t()\n",
        "\tend\n",
        "\tlet value = begin  # limit the inner resource lifetime\n",
        "\t\tdefer  # release the inner resource\n",
        "\t\t\t()\n",
        "\t\tend\n",
        "\t\t1\n",
        "\tend\n",
        "\tvalue\n",
        "end\n",
    );
    assert_eq!(first, expected);

    let second_source = SourceFile::new("cleanup.veln", first.clone());
    assert_eq!(format_tree(&parse(&second_source).tree), first);
}

#[test]
fn moves_begin_continuation_comments_after_the_enclosing_binary_expression() {
    let input = concat!(
        "fn calculate() -> Int\n",
        " let simple = begin\n",
        "  1\n",
        " end + 2 # keep the complete sum\n",
        " let nested = begin\n",
        "  3\n",
        " end + begin # keep both regions\n",
        "  4\n",
        " end\n",
        " simple + nested\n",
        "end\n",
    );
    let source = SourceFile::new("cleanup.veln", input);
    let output = parse(&source);
    assert!(output.diagnostics.is_empty(), "{:#?}", output.diagnostics);

    let first = format_tree(&output.tree);
    let expected = concat!(
        "fn calculate() -> Int\n",
        "\tlet simple = begin\n",
        "\t\t1\n",
        "\tend + 2  # keep the complete sum\n",
        "\tlet nested = begin\n",
        "\t\t3\n",
        "\tend + begin\n",
        "\t\t4\n",
        "\tend  # keep both regions\n",
        "\tsimple + nested\n",
        "end\n",
    );
    assert_eq!(first, expected);

    let second_source = SourceFile::new("cleanup.veln", first.clone());
    let second_output = parse(&second_source);
    assert!(
        second_output.diagnostics.is_empty(),
        "{:#?}",
        second_output.diagnostics
    );
    assert_eq!(format_tree(&second_output.tree), first);
}

#[test]
fn moves_begin_continuation_comments_after_every_enclosing_expression() {
    let input = concat!(
        "fn continued()\n",
        " let postfix = begin\n",
        "  value\n",
        " end.field? # keep postfix\n",
        " let called = consume(begin\n",
        "  value\n",
        " end, 2) # keep call\n",
        " let listed = [begin\n",
        "  value\n",
        " end, 2] # keep list\n",
        " let recorded = { value: begin\n",
        "  value\n",
        " end, other: 2 } # keep record\n",
        " let decoded = decode Packet from begin\n",
        "  value\n",
        " end at 0 # keep decode\n",
        " ()\n",
        "end\n",
    );
    let source = SourceFile::new("continued-cleanup.veln", input);
    let output = parse(&source);
    assert!(output.diagnostics.is_empty(), "{:#?}", output.diagnostics);

    let first = format_tree(&output.tree);
    let expected = concat!(
        "fn continued()\n",
        "\tlet postfix = begin\n",
        "\t\tvalue\n",
        "\tend.field?  # keep postfix\n",
        "\tlet called = consume(begin\n",
        "\t\tvalue\n",
        "\tend, 2)  # keep call\n",
        "\tlet listed = [begin\n",
        "\t\tvalue\n",
        "\tend, 2]  # keep list\n",
        "\tlet recorded = { value: begin\n",
        "\t\tvalue\n",
        "\tend, other: 2 }  # keep record\n",
        "\tlet decoded = decode Packet from begin\n",
        "\t\tvalue\n",
        "\tend at 0  # keep decode\n",
        "\t()\n",
        "end\n",
    );
    assert_eq!(first, expected);

    let second_source = SourceFile::new("continued-cleanup.veln", first.clone());
    let second_output = parse(&second_source);
    assert!(
        second_output.diagnostics.is_empty(),
        "{:#?}",
        second_output.diagnostics
    );
    assert_eq!(format_tree(&second_output.tree), first);
}

#[test]
fn moves_begin_continuation_comments_through_generic_and_effect_expressions() {
    let input = concat!(
        "fn continued()\n",
        " let generic = consume<Int>(begin\n",
        "  value\n",
        " end) # keep generic call\n",
        " let effectful = handle perform Audit::record(begin\n",
        "  value\n",
        " end) with audit() # keep handled effect\n",
        " ()\n",
        "end\n",
    );
    let source = SourceFile::new("continued-cleanup.veln", input);
    let output = parse(&source);
    assert!(output.diagnostics.is_empty(), "{:#?}", output.diagnostics);

    let first = format_tree(&output.tree);
    let expected = concat!(
        "fn continued()\n",
        "\tlet generic = consume<Int>(begin\n",
        "\t\tvalue\n",
        "\tend)  # keep generic call\n",
        "\tlet effectful = handle perform Audit::record(begin\n",
        "\t\tvalue\n",
        "\tend) with\n",
        "\t\taudit()  # keep handled effect\n",
        "\tend\n",
        "\t()\n",
        "end\n",
    );
    assert_eq!(first, expected);

    let second_source = SourceFile::new("continued-cleanup.veln", first.clone());
    let second_output = parse(&second_source);
    assert!(
        second_output.diagnostics.is_empty(),
        "{:#?}",
        second_output.diagnostics
    );
    assert_eq!(format_tree(&second_output.tree), first);
}

#[test]
fn lossless_tree_exposes_cleanup_region_nodes() {
    let source = SourceFile::new("cleanup.veln", SOURCE);
    let output = parse(&source);
    let nodes = output.tree.descendant_nodes().collect::<Vec<_>>();

    assert_eq!(
        nodes
            .iter()
            .filter(|node| node.kind == SyntaxNodeKind::DeferStatement)
            .count(),
        2
    );
    assert_eq!(
        nodes
            .iter()
            .filter(|node| node.kind == SyntaxNodeKind::BeginExpr)
            .count(),
        1
    );
    assert_eq!(
        nodes
            .iter()
            .filter(|node| node.kind == SyntaxNodeKind::CleanupBody)
            .count(),
        3
    );
    let begin = nodes
        .iter()
        .find(|node| node.kind == SyntaxNodeKind::BeginExpr)
        .expect("begin expression node");
    assert_eq!(
        &SOURCE[begin.range.start..begin.range.end],
        "begin\n  let second = acquire()\n  defer\n   release(second)\n  end\n  second\n end"
    );
    assert_eq!(
        output
            .tree
            .lossless_tokens()
            .filter(|token| token.kind != TokenKind::Eof)
            .map(|token| token.text.as_str())
            .collect::<String>(),
        SOURCE
    );
}

#[test]
fn handler_operation_navigation_exposes_begin_region() {
    let source = SourceFile::new(
        "handler.veln",
        "effect Resource\n close() -> ()\nend\n\nhandler Cleanup() for Resource\n close() => begin\n  ()\n end\nend\n",
    );
    let output = parse(&source);
    assert!(output.diagnostics.is_empty(), "{:#?}", output.diagnostics);
    let kinds = output
        .tree
        .descendant_nodes()
        .map(|node| node.kind)
        .collect::<Vec<_>>();

    assert!(kinds.contains(&SyntaxNodeKind::HandlerOperationClause));
    assert!(kinds.contains(&SyntaxNodeKind::BeginExpr));
    assert!(kinds.contains(&SyntaxNodeKind::CleanupBody));
}

#[test]
fn reports_unterminated_cleanup_regions() {
    for (text, expected_diagnostic) in [
        (
            "fn demo()\n defer\n  release()\n",
            "parse.defer_missing_end",
        ),
        (
            "fn demo()\n let value = begin\n  acquire()\n",
            "parse.begin_missing_end",
        ),
    ] {
        let source = SourceFile::new("cleanup.veln", text);
        let output = parse(&source);
        assert!(
            output
                .diagnostics
                .iter()
                .any(|diagnostic| diagnostic.id == expected_diagnostic),
            "{:#?}",
            output.diagnostics
        );
    }
}

#[test]
fn missing_cleanup_end_preserves_following_top_level_declaration() {
    for (body, expected_diagnostic) in [
        (" defer\n  release()\n", "parse.defer_missing_end"),
        (
            " let value = begin\n  acquire()\n",
            "parse.begin_missing_end",
        ),
    ] {
        let source = SourceFile::new(
            "cleanup.veln",
            format!("fn incomplete() -> ()\n{body}end\n\nfn following() -> Int\n  1\nend\n"),
        );
        let output = parse(&source);
        let functions = output
            .tree
            .items
            .iter()
            .filter_map(|item| match item {
                SyntaxItem::Function(function) => Some(function.as_ref()),
                _ => None,
            })
            .collect::<Vec<_>>();
        let diagnostic_ids = output
            .diagnostics
            .iter()
            .map(|diagnostic| diagnostic.id)
            .collect::<Vec<_>>();

        assert_eq!(
            functions
                .iter()
                .filter_map(|function| function.name.as_deref())
                .collect::<Vec<_>>(),
            ["incomplete", "following"]
        );
        assert!(functions.iter().all(|function| function.end_present));
        assert_eq!(diagnostic_ids, [expected_diagnostic]);
        assert_eq!(
            output.tree.lossless_tokens().count(),
            lex(&source).tokens.len()
        );
    }
}

#[test]
fn missing_cleanup_end_preserves_following_module_value() {
    for (body, expected_diagnostic) in [
        (" defer\n  release()\n", "parse.defer_missing_end"),
        (
            " let value = begin\n  acquire()\n",
            "parse.begin_missing_end",
        ),
    ] {
        for (prefix, visibility) in [("", Visibility::Private), ("pub ", Visibility::Public)] {
            let source = SourceFile::new(
                "cleanup.veln",
                format!("fn incomplete() -> ()\n{body}end\n\n{prefix}let following: Int = 1\n"),
            );
            let expected_token_count = lex(&source).tokens.len();

            let output = parse(&source);

            assert_eq!(output.tree.items.len(), 2, "{:#?}", output.diagnostics);
            let SyntaxItem::Function(function) = &output.tree.items[0] else {
                panic!("expected enclosing function");
            };
            assert_eq!(function.name.as_deref(), Some("incomplete"));
            assert!(function.end_present, "{:#?}", output.diagnostics);
            let SyntaxItem::ModuleValue(following) = &output.tree.items[1] else {
                panic!("expected following module value");
            };
            assert_eq!(following.visibility, visibility);
            assert_eq!(following.name.as_deref(), Some("following"));
            assert_eq!(
                output
                    .diagnostics
                    .iter()
                    .map(|diagnostic| diagnostic.id)
                    .collect::<Vec<_>>(),
                [expected_diagnostic]
            );
            assert_eq!(output.tree.lossless_tokens().count(), expected_token_count);
        }
    }
}

#[test]
fn missing_cleanup_end_preserves_indented_private_module_value_before_following_item() {
    let source = SourceFile::new(
        "cleanup.veln",
        concat!(
            "fn incomplete() -> ()\n",
            "\tdefer\n",
            "\t\trelease()\n",
            "end\n",
            "\n",
            "\tlet following: Int = 1\n",
            "fn survivor() -> Int\n",
            "\t1\n",
            "end\n",
        ),
    );
    let expected_token_count = lex(&source).tokens.len();

    let output = parse(&source);

    assert_eq!(
        output
            .diagnostics
            .iter()
            .map(|diagnostic| diagnostic.id)
            .collect::<Vec<_>>(),
        ["parse.defer_missing_end"]
    );
    assert_eq!(output.tree.items.len(), 3, "{:#?}", output.diagnostics);
    assert!(matches!(
        &output.tree.items[0],
        SyntaxItem::Function(function)
            if function.name.as_deref() == Some("incomplete") && function.end_present
    ));
    assert!(matches!(
        &output.tree.items[1],
        SyntaxItem::ModuleValue(value)
            if value.visibility == Visibility::Private
                && value.name.as_deref() == Some("following")
    ));
    assert!(matches!(
        &output.tree.items[2],
        SyntaxItem::Function(function)
            if function.name.as_deref() == Some("survivor")
                && function.end_present
                && matches!(
                    function.body.as_slice(),
                    [BodyLine::Expr { expr, .. }]
                        if matches!(&expr.kind, ExprKind::IntLiteral(value) if value == "1")
                )
    ));
    assert_eq!(output.tree.lossless_tokens().count(), expected_token_count);
}

#[test]
fn missing_cleanup_end_preserves_module_value_with_expression_after_block_at_eof() {
    let source = SourceFile::new(
        "cleanup.veln",
        concat!(
            "fn incomplete() -> ()\n",
            "\tdefer\n",
            "\t\trelease()\n",
            "end\n",
            "\n",
            "let following: Int = begin\n",
            "\t1\n",
            "end + 1\n",
        ),
    );
    let expected_token_count = lex(&source).tokens.len();

    let output = parse(&source);

    assert_eq!(
        output
            .diagnostics
            .iter()
            .map(|diagnostic| diagnostic.id)
            .collect::<Vec<_>>(),
        ["parse.defer_missing_end"]
    );
    assert_eq!(output.tree.items.len(), 2, "{:#?}", output.diagnostics);
    assert!(matches!(
        &output.tree.items[0],
        SyntaxItem::Function(function)
            if function.name.as_deref() == Some("incomplete") && function.end_present
    ));
    assert!(matches!(
        &output.tree.items[1],
        SyntaxItem::ModuleValue(value)
            if value.visibility == Visibility::Private
                && value.name.as_deref() == Some("following")
    ));
    assert_eq!(output.tree.lossless_tokens().count(), expected_token_count);
}

#[test]
fn missing_cleanup_end_preserves_malformed_public_module_value_and_later_item() {
    for (body, cleanup_diagnostic) in [
        (" defer\n  release()\n", "parse.defer_missing_end"),
        (
            " let value = begin\n  acquire()\n",
            "parse.begin_missing_end",
        ),
    ] {
        for declaration in [
            "pub let missing = 1",
            "pub let missing: Int =",
            "pub let _: Int = 1",
            "pub let generic<T>: Int = 1",
        ] {
            let source = SourceFile::new(
                "cleanup.veln",
                format!(
                    "fn incomplete() -> ()\n{body}end\n\n{declaration}\nfn following() -> Int\n 1\nend\n"
                ),
            );
            let expected_token_count = lex(&source).tokens.len();

            let output = parse(&source);
            let diagnostic_ids = output
                .diagnostics
                .iter()
                .map(|diagnostic| diagnostic.id)
                .collect::<Vec<_>>();

            assert!(
                diagnostic_ids.contains(&cleanup_diagnostic),
                "{declaration}: {:#?}",
                output.diagnostics
            );
            assert!(
                diagnostic_ids.contains(&"parse.module_value_declaration"),
                "{declaration}: {:#?}",
                output.diagnostics
            );
            assert_eq!(output.tree.items.len(), 3, "{declaration}");
            assert!(matches!(
                &output.tree.items[0],
                SyntaxItem::Function(function)
                    if function.name.as_deref() == Some("incomplete") && function.end_present
            ));
            assert!(matches!(
                &output.tree.items[1],
                SyntaxItem::ModuleValue(value) if value.visibility == Visibility::Public
            ));
            assert!(matches!(
                &output.tree.items[2],
                SyntaxItem::Function(function)
                    if function.name.as_deref() == Some("following") && function.end_present
            ));
            assert_eq!(output.tree.lossless_tokens().count(), expected_token_count);
        }
    }
}

#[test]
fn complete_cleanup_end_keeps_following_local_let_in_the_function() {
    for cleanup in [
        " defer\n  release()\n end\n",
        " let value = begin\n  acquire()\n end\n",
    ] {
        for annotation in ["", ": Int"] {
            let source = SourceFile::new(
                "cleanup.veln",
                format!(
                    "fn complete() -> Int\n{cleanup} let following{annotation} = 1\n following\nend\n"
                ),
            );
            let expected_token_count = lex(&source).tokens.len();

            let output = parse(&source);

            assert!(output.diagnostics.is_empty(), "{:#?}", output.diagnostics);
            assert_eq!(output.tree.items.len(), 1);
            let SyntaxItem::Function(function) = &output.tree.items[0] else {
                panic!("expected function");
            };
            assert!(function.end_present);
            assert!(function.body.iter().any(|line| {
                matches!(
                    line,
                    BodyLine::Let { pattern, annotation: actual_annotation, .. }
                        if matches!(&pattern.kind, PatternKind::Binding(name) if name == "following")
                            && actual_annotation.as_deref() == annotation.strip_prefix(": ")
                )
            }));
            assert_eq!(output.tree.lossless_tokens().count(), expected_token_count);
        }
    }
}

#[test]
fn complete_cleanup_keeps_boolean_literal_local_patterns_in_the_function() {
    for (pattern, initializer) in [("true", "false"), ("false", "true")] {
        let source = SourceFile::new(
            "cleanup.veln",
            format!(
                "fn complete() -> Bool\n defer\n  release()\n end\n let {pattern}: Bool = {initializer}\n {initializer}\nend\n"
            ),
        );
        let expected_token_count = lex(&source).tokens.len();

        let output = parse(&source);

        assert!(
            output.diagnostics.is_empty(),
            "{pattern}: {:#?}",
            output.diagnostics
        );
        assert_eq!(output.tree.items.len(), 1, "{pattern}");
        let SyntaxItem::Function(function) = &output.tree.items[0] else {
            panic!("expected function for {pattern}");
        };
        assert!(function.end_present, "{pattern}");
        assert!(matches!(
            &function.body[1],
            BodyLine::Let { pattern: actual, .. }
                if matches!(actual.kind, PatternKind::BoolLiteral(_))
        ));
        assert_eq!(output.tree.lossless_tokens().count(), expected_token_count);
    }
}

#[test]
fn complete_cleanup_keeps_typed_local_with_unterminated_block_initializer() {
    let source = SourceFile::new(
        "cleanup.veln",
        concat!(
            "fn demo() -> Int\n",
            "\tdefer\n",
            "\t\t()\n",
            "\tend\n",
            "\tlet local: Int = begin\n",
            "\t\t1\n",
            "end\n",
        ),
    );
    let expected_token_count = lex(&source).tokens.len();

    let output = parse(&source);

    assert_eq!(output.tree.items.len(), 1, "{:#?}", output.diagnostics);
    let SyntaxItem::Function(function) = &output.tree.items[0] else {
        panic!("expected one enclosing function");
    };
    assert!(function.end_present, "{:#?}", output.diagnostics);
    assert!(matches!(&function.body[0], BodyLine::Defer { .. }));
    assert!(matches!(
        &function.body[1],
        BodyLine::Let { pattern, annotation, expr, .. }
            if matches!(&pattern.kind, PatternKind::Binding(name) if name == "local")
                && annotation.as_deref() == Some("Int")
                && matches!(expr.kind, ExprKind::Begin { .. })
    ));
    assert_eq!(output.diagnostics.len(), 1, "{:#?}", output.diagnostics);
    assert_eq!(output.diagnostics[0].id, "parse.begin_missing_end");
    assert_eq!(output.diagnostics[0].parser_context, "let_statement");
    assert_eq!(output.tree.lossless_tokens().count(), expected_token_count);
}

#[test]
fn final_block_initializer_stays_local_at_ambiguous_eof() {
    let source = SourceFile::new(
        "cleanup.veln",
        concat!(
            "fn demo() -> Int\n",
            "\tdefer\n",
            "\t\trelease()\n",
            "\tend\n",
            "\tlet local: Int = begin\n",
            "\t\t1\n",
            "\tend\n",
        ),
    );
    let expected_token_count = lex(&source).tokens.len();

    let output = parse(&source);

    assert_eq!(output.diagnostics.len(), 1, "{:#?}", output.diagnostics);
    assert_eq!(output.diagnostics[0].id, "parse.begin_missing_end");
    assert_eq!(output.diagnostics[0].parser_context, "let_statement");
    assert_eq!(output.tree.items.len(), 1);
    let SyntaxItem::Function(function) = &output.tree.items[0] else {
        panic!("expected one enclosing function");
    };
    assert!(function.end_present);
    assert!(matches!(&function.body[0], BodyLine::Defer { .. }));
    assert!(matches!(
        &function.body[1],
        BodyLine::Let { pattern, annotation, expr, .. }
            if matches!(&pattern.kind, PatternKind::Binding(name) if name == "local")
                && annotation.as_deref() == Some("Int")
                && matches!(expr.kind, ExprKind::Begin { .. })
    ));
    assert_eq!(output.tree.lossless_tokens().count(), expected_token_count);
}

#[test]
fn missing_cleanup_end_in_final_declaration_preserves_the_declaration_end() {
    for (declaration, expected_diagnostic) in [
        (
            "fn incomplete() -> ()\n defer\n  release()\nend\n",
            "parse.defer_missing_end",
        ),
        (
            "fn incomplete() -> ()\n begin\n  ()\nend\n",
            "parse.begin_missing_end",
        ),
        (
            "test incomplete() -> ()\n defer\n  release()\nend\n",
            "parse.defer_missing_end",
        ),
        (
            "test incomplete() -> ()\n begin\n  ()\nend\n",
            "parse.begin_missing_end",
        ),
    ] {
        let source = SourceFile::new("cleanup.veln", declaration);
        let expected_token_count = lex(&source).tokens.len();

        let output = parse(&source);
        let function = output
            .tree
            .items
            .iter()
            .find_map(|item| match item {
                SyntaxItem::Function(function) => Some(function.as_ref()),
                _ => None,
            })
            .expect("function or test declaration");

        assert!(function.end_present, "{:#?}", output.diagnostics);
        assert_eq!(
            output
                .diagnostics
                .iter()
                .map(|diagnostic| diagnostic.id)
                .collect::<Vec<_>>(),
            [expected_diagnostic]
        );
        assert_eq!(output.tree.lossless_tokens().count(), expected_token_count);
    }
}

#[test]
fn nested_missing_cleanup_ends_preserve_following_top_level_declaration() {
    for (body, expected_diagnostics) in [
        (
            " let value = begin\n  defer\n   release()\n",
            ["parse.defer_missing_end", "parse.begin_missing_end"],
        ),
        (
            " defer\n  let value = begin\n   release()\n",
            ["parse.begin_missing_end", "parse.defer_missing_end"],
        ),
    ] {
        let source = SourceFile::new(
            "cleanup.veln",
            format!("fn incomplete() -> ()\n{body}end\n\nfn following() -> Int\n  1\nend\n"),
        );
        let expected_token_count = lex(&source).tokens.len();

        let output = parse(&source);

        let functions = output
            .tree
            .items
            .iter()
            .filter_map(|item| match item {
                SyntaxItem::Function(function) => Some(function.as_ref()),
                _ => None,
            })
            .collect::<Vec<_>>();
        assert_eq!(
            functions
                .iter()
                .filter_map(|function| function.name.as_deref())
                .collect::<Vec<_>>(),
            ["incomplete", "following"],
            "{:#?}",
            output.diagnostics
        );
        assert!(functions.iter().all(|function| function.end_present));
        assert_eq!(
            output
                .diagnostics
                .iter()
                .map(|diagnostic| diagnostic.id)
                .collect::<Vec<_>>(),
            expected_diagnostics
        );
        assert_eq!(output.tree.lossless_tokens().count(), expected_token_count);
    }
}

#[test]
fn missing_begin_end_below_if_preserves_branch_and_declaration_boundaries() {
    let source = SourceFile::new(
        "cleanup.veln",
        concat!(
            "fn incomplete() -> ()\n",
            " if true\n",
            "  begin\n",
            "   ()\n",
            " else\n",
            "  ()\n",
            " end\n",
            "end\n\n",
            "fn following() -> Int\n",
            " 1\n",
            "end\n",
        ),
    );
    let expected_token_count = lex(&source).tokens.len();

    let output = parse(&source);

    let functions = output
        .tree
        .items
        .iter()
        .filter_map(|item| match item {
            SyntaxItem::Function(function) => Some(function.as_ref()),
            _ => None,
        })
        .collect::<Vec<_>>();
    assert_eq!(
        functions
            .iter()
            .filter_map(|function| function.name.as_deref())
            .collect::<Vec<_>>(),
        ["incomplete", "following"],
        "{:#?}",
        output.diagnostics
    );
    assert!(functions.iter().all(|function| function.end_present));
    let BodyLine::Expr { expr, .. } = &functions[0].body[0] else {
        panic!("expected expression line");
    };
    let ExprKind::If {
        then_branch,
        else_branch,
        ..
    } = &expr.kind
    else {
        panic!("expected recovered if expression");
    };
    assert!(matches!(then_branch.kind, ExprKind::Begin { .. }));
    assert!(matches!(else_branch.kind, ExprKind::Unit));
    assert_eq!(
        output
            .diagnostics
            .iter()
            .map(|diagnostic| diagnostic.id)
            .collect::<Vec<_>>(),
        ["parse.begin_missing_end"]
    );
    assert_eq!(output.tree.lossless_tokens().count(), expected_token_count);
}

#[test]
fn missing_begin_end_below_match_preserves_arm_and_declaration_boundaries() {
    let source = SourceFile::new(
        "cleanup.veln",
        concat!(
            "fn incomplete() -> ()\n",
            " match 0\n",
            "  0 => begin\n",
            "   ()\n",
            "  1 => ()\n",
            " end\n",
            "end\n\n",
            "fn following() -> Int\n",
            " 1\n",
            "end\n",
        ),
    );
    let expected_token_count = lex(&source).tokens.len();

    let output = parse(&source);

    let functions = output
        .tree
        .items
        .iter()
        .filter_map(|item| match item {
            SyntaxItem::Function(function) => Some(function.as_ref()),
            _ => None,
        })
        .collect::<Vec<_>>();
    assert_eq!(
        functions
            .iter()
            .filter_map(|function| function.name.as_deref())
            .collect::<Vec<_>>(),
        ["incomplete", "following"],
        "{:#?}",
        output.diagnostics
    );
    assert!(functions.iter().all(|function| function.end_present));
    let BodyLine::Expr { expr, .. } = &functions[0].body[0] else {
        panic!("expected expression line");
    };
    let ExprKind::Match { arms, .. } = &expr.kind else {
        panic!("expected recovered match expression");
    };
    assert_eq!(arms.len(), 2);
    assert!(matches!(arms[0].expr.kind, ExprKind::Begin { .. }));
    assert!(matches!(arms[1].expr.kind, ExprKind::Unit));
    assert_eq!(
        output
            .diagnostics
            .iter()
            .map(|diagnostic| diagnostic.id)
            .collect::<Vec<_>>(),
        ["parse.begin_missing_end"]
    );
    assert_eq!(output.tree.lossless_tokens().count(), expected_token_count);
}

#[test]
fn complete_nested_control_blocks_are_not_recovery_boundaries() {
    let source = SourceFile::new(
        "cleanup.veln",
        concat!(
            "fn complete() -> ()\n",
            " match 0\n",
            "  0 => begin\n",
            "   ()\n",
            "  end\n",
            "  _ => begin\n",
            "   if true\n",
            "    ()\n",
            "   else\n",
            "    ()\n",
            "   end\n",
            "  end\n",
            " end\n",
            "end\n",
        ),
    );

    let output = parse(&source);

    assert!(output.diagnostics.is_empty(), "{:#?}", output.diagnostics);
    assert_eq!(
        output.tree.lossless_tokens().count(),
        lex(&source).tokens.len()
    );
}

#[test]
fn satisfy_arrow_is_not_a_match_arm_recovery_boundary() {
    let source = SourceFile::new(
        "cleanup.veln",
        "_value satisfy candidate => candidate == 1\n",
    );
    let tokens = lex(&source)
        .tokens
        .into_iter()
        .filter(|token| !token.kind.is_trivia())
        .collect::<Vec<_>>();

    assert!(!crate::parser::line_starts_match_arm(&tokens, 0));
}

#[test]
fn malformed_multiline_match_recovery_lookahead_grows_linearly() {
    fn lookahead_work(line_count: usize) -> (usize, usize) {
        let mut text = String::from("fn malformed(value: Int) -> Int\n  match value\n");
        for _ in 0..line_count {
            text.push_str("    (\n");
        }
        text.push_str("  end\nend\n");
        let source = SourceFile::new("cleanup.veln", text);
        let token_count = lex(&source).tokens.len();

        crate::parser::reset_match_arm_lookahead_token_visits();
        let output = parse(&source);
        assert_eq!(output.tree.lossless_tokens().count(), token_count);
        (
            crate::parser::match_arm_lookahead_token_visits(),
            token_count,
        )
    }

    let (shallow_work, shallow_tokens) = lookahead_work(32);
    let (deep_work, deep_tokens) = lookahead_work(64);
    assert!(
        shallow_work > 0 && deep_work > shallow_work,
        "generated malformed matches must exercise recovery lookahead: \
         shallow={shallow_work}/{shallow_tokens}, deep={deep_work}/{deep_tokens}"
    );
    assert!(
        deep_work <= shallow_work * 2,
        "match-arm recovery lookahead must remain linear: \
         shallow={shallow_work}/{shallow_tokens}, deep={deep_work}/{deep_tokens}"
    );
    assert!(
        shallow_work <= shallow_tokens * 2 && deep_work <= deep_tokens * 2,
        "match-arm recovery lookahead must remain proportional to input tokens: \
         shallow={shallow_work}/{shallow_tokens}, deep={deep_work}/{deep_tokens}"
    );
}

#[test]
fn repeated_cleanup_and_typed_local_boundary_classification_is_linear() {
    fn boundary_work(pair_count: usize) -> usize {
        let mut text = String::from("fn repeated() -> Int\n");
        for index in 0..pair_count {
            text.push_str(" defer\n  release()\n end\n");
            text.push_str(&format!(" let value{index}: Int = {index}\n"));
        }
        text.push_str(" 0\nend\n");
        let source = SourceFile::new("cleanup.veln", text);
        let expected_token_count = lex(&source).tokens.len();

        crate::parser::reset_cleanup_boundary_classifier_work();
        let output = parse(&source);
        assert!(output.diagnostics.is_empty(), "{:#?}", output.diagnostics);
        assert_eq!(output.tree.items.len(), 1);
        assert_eq!(output.tree.lossless_tokens().count(), expected_token_count);
        crate::parser::cleanup_boundary_classifier_work()
    }

    let pair_counts = [64, 128];
    let work = pair_counts.map(boundary_work);

    assert!(
        work[0] > 0 && work[1] > work[0],
        "generated cleanup/local pairs must exercise boundary classification: \
         pairs={pair_counts:?}, work={work:?}"
    );
    assert!(
        work[1] <= work[0] * 2 + pair_counts[1],
        "doubling adjacent cleanup/local pairs must add only linear boundary work: \
         pairs={pair_counts:?}, work={work:?}"
    );
}

#[test]
fn expression_position_defer_preserves_following_declaration_boundary() {
    for invalid_call in ["  consume(defer)\n", "  consume(\n    defer\n  )\n"] {
        let source = SourceFile::new(
            "cleanup.veln",
            format!("fn invalid() -> ()\n{invalid_call}end\nfn following() -> Int\n  1\nend\n"),
        );
        let expected_token_count = lex(&source).tokens.len();

        let output = parse(&source);

        assert_eq!(output.tree.lossless_tokens().count(), expected_token_count);
        let function_names = output
            .tree
            .items
            .iter()
            .filter_map(|item| match item {
                SyntaxItem::Function(function) => function.name.as_deref(),
                _ => None,
            })
            .collect::<Vec<_>>();
        assert_eq!(
            function_names,
            ["invalid", "following"],
            "{:#?}",
            output.diagnostics
        );
        assert_eq!(output.diagnostics.len(), 1, "{:#?}", output.diagnostics);
        assert_eq!(output.diagnostics[0].id, "parse.expected_expression");
        assert_eq!(
            output.diagnostics[0].message,
            "`defer` is only valid as a direct cleanup-body line"
        );
        assert_eq!(output.diagnostics[0].unexpected.text, "defer");
    }
}

#[test]
fn rejects_excessive_cleanup_nesting_without_aborting() {
    let depth = 800;
    let mut text = String::from("fn deeply_nested() -> ()\n ");
    for _ in 0..depth {
        text.push_str("begin\n ");
    }
    text.push_str("()\n");
    for _ in 0..depth {
        text.push_str(" end\n");
    }
    text.push_str("end\n");

    let source = SourceFile::new("deep-cleanup.veln", text);
    let output = parse(&source);

    assert!(
        output
            .diagnostics
            .iter()
            .any(|diagnostic| diagnostic.id == "parse.cleanup_nesting_limit")
    );
    assert_eq!(
        output.tree.lossless_tokens().count(),
        lex(&source).tokens.len()
    );
}

#[test]
fn rejects_two_thousand_directly_nested_defer_statements_without_aborting() {
    let depth = 2_000;
    let mut text = String::from("fn deeply_deferred() -> ()\n");
    for _ in 0..depth {
        text.push_str(" defer\n");
    }
    text.push_str(" ()\n");
    for _ in 0..depth {
        text.push_str(" end\n");
    }
    text.push_str("end\n");

    let source = SourceFile::new("deep-defer.veln", text);
    let output = parse(&source);

    assert!(
        output
            .diagnostics
            .iter()
            .any(|diagnostic| diagnostic.id == "parse.cleanup_nesting_limit")
    );
    assert_eq!(
        output.tree.lossless_tokens().count(),
        lex(&source).tokens.len()
    );
}

#[test]
fn shares_cleanup_nesting_limit_across_defer_and_begin_parsers() {
    for (total_forms, expect_limit) in [(128, false), (129, true)] {
        let mut text = String::from("fn mixed_cleanup() -> ()\n defer\n");
        for _ in 1..total_forms {
            text.push_str(" begin\n");
        }
        text.push_str(" ()\n");
        for _ in 1..total_forms {
            text.push_str(" end\n");
        }
        text.push_str(" end\nend\n");

        let source = SourceFile::new("mixed-cleanup.veln", text);
        let expected_token_count = lex(&source).tokens.len();
        let output = parse(&source);
        let has_limit = output
            .diagnostics
            .iter()
            .any(|diagnostic| diagnostic.id == "parse.cleanup_nesting_limit");

        assert_eq!(has_limit, expect_limit, "{:#?}", output.diagnostics);
        if !expect_limit {
            assert!(output.diagnostics.is_empty(), "{:#?}", output.diagnostics);
        }
        assert_eq!(output.tree.lossless_tokens().count(), expected_token_count);
    }
}

#[test]
fn shares_cleanup_nesting_limit_with_handled_blocks() {
    for (total_forms, expect_limit) in [(128, false), (129, true)] {
        let mut text = String::from("fn handled_cleanup() -> ()\n");
        for _ in 0..total_forms {
            text.push_str(" handle\n");
        }
        text.push_str(" ()\n");
        for _ in 0..total_forms {
            text.push_str(" with\n  handler()\n end\n");
        }
        text.push_str("end\n");

        let source = SourceFile::new("handled-cleanup.veln", text);
        let expected_token_count = lex(&source).tokens.len();
        let output = parse(&source);
        let has_limit = output
            .diagnostics
            .iter()
            .any(|diagnostic| diagnostic.id == "parse.cleanup_nesting_limit");

        assert_eq!(has_limit, expect_limit, "{:#?}", output.diagnostics);
        if !expect_limit {
            assert!(output.diagnostics.is_empty(), "{:#?}", output.diagnostics);
        }
        assert_eq!(output.tree.lossless_tokens().count(), expected_token_count);
    }
}

#[test]
fn shares_cleanup_nesting_limit_across_begin_defer_and_handled_blocks() {
    for (total_forms, expect_limit) in [(128, false), (129, true)] {
        let mut text = String::from("fn mixed_handled_cleanup() -> ()\n");
        let mut forms = Vec::with_capacity(total_forms);
        for index in 0..total_forms {
            let form = match index % 3 {
                0 => "begin",
                1 => "defer",
                _ => "handle",
            };
            forms.push(form);
            text.push(' ');
            text.push_str(form);
            text.push('\n');
        }
        text.push_str(" ()\n");
        for form in forms.into_iter().rev() {
            if form == "handle" {
                text.push_str(" with\n  handler()\n");
            }
            text.push_str(" end\n");
        }
        text.push_str("end\n");

        let source = SourceFile::new("mixed-handled-cleanup.veln", text);
        let expected_token_count = lex(&source).tokens.len();
        let output = parse(&source);
        let has_limit = output
            .diagnostics
            .iter()
            .any(|diagnostic| diagnostic.id == "parse.cleanup_nesting_limit");

        assert_eq!(has_limit, expect_limit, "{:#?}", output.diagnostics);
        if !expect_limit {
            assert!(output.diagnostics.is_empty(), "{:#?}", output.diagnostics);
        }
        assert_eq!(output.tree.lossless_tokens().count(), expected_token_count);
    }
}

#[test]
fn rejects_deep_and_mixed_handled_cleanup_without_aborting() {
    for mixed in [false, true] {
        let total_forms = 800;
        let mut text = String::from("fn handled_cleanup() -> ()\n");
        let mut forms = Vec::with_capacity(total_forms);
        for index in 0..total_forms {
            let form = if mixed && index % 3 == 0 {
                "begin"
            } else if mixed && index % 3 == 1 {
                "defer"
            } else {
                "handle"
            };
            forms.push(form);
            text.push(' ');
            text.push_str(form);
            text.push('\n');
        }
        text.push_str(" ()\n");
        for form in forms.into_iter().rev() {
            if form == "handle" {
                text.push_str(" with\n  handler()\n");
            }
            text.push_str(" end\n");
        }
        text.push_str("end\n");

        let source = SourceFile::new("deep-handled-cleanup.veln", text);
        let expected_token_count = lex(&source).tokens.len();
        let output = parse(&source);
        assert!(
            output
                .diagnostics
                .iter()
                .any(|diagnostic| diagnostic.id == "parse.cleanup_nesting_limit"),
            "{:#?}",
            output.diagnostics
        );
        assert_eq!(output.tree.lossless_tokens().count(), expected_token_count);
    }
}

#[test]
fn rejects_excessive_alternating_cleanup_nesting_without_aborting() {
    let total_forms = 129;
    let mut text = String::from("fn alternating_cleanup() -> ()\n defer\n");
    for index in 1..total_forms {
        if index % 2 == 0 {
            text.push_str(" defer\n");
        } else {
            text.push_str(" begin\n");
        }
    }
    text.push_str(" ()\n");
    for _ in 1..total_forms {
        text.push_str(" end\n");
    }
    text.push_str(" end\nend\n");

    let source = SourceFile::new("alternating-cleanup.veln", text);
    let expected_token_count = lex(&source).tokens.len();
    let output = parse(&source);

    assert!(
        output
            .diagnostics
            .iter()
            .any(|diagnostic| diagnostic.id == "parse.cleanup_nesting_limit"),
        "{:#?}",
        output.diagnostics
    );
    assert_eq!(output.tree.lossless_tokens().count(), expected_token_count);
}

#[test]
fn overdeep_cleanup_recovery_preserves_the_following_declaration() {
    for form in ["begin", "defer"] {
        let total_forms = 129;
        let mut text = String::from("fn recovered() -> ()\n");
        for _ in 0..total_forms {
            text.push(' ');
            text.push_str(form);
            text.push('\n');
        }
        text.push_str(" ()\n");
        for _ in 0..total_forms {
            text.push_str(" end\n");
        }
        text.push_str("end\nfn following() -> Int\n  1\nend\n");

        let source = SourceFile::new("overdeep-recovery.veln", text);
        let expected_token_count = lex(&source).tokens.len();
        let output = parse(&source);
        let function_names = output
            .tree
            .items
            .iter()
            .filter_map(|item| match item {
                SyntaxItem::Function(function) => function.name.as_deref(),
                _ => None,
            })
            .collect::<Vec<_>>();

        assert!(
            output
                .diagnostics
                .iter()
                .any(|diagnostic| diagnostic.id == "parse.cleanup_nesting_limit"),
            "{form}: {:#?}",
            output.diagnostics
        );
        assert_eq!(function_names, ["recovered", "following"], "{form}");
        assert_eq!(
            output.tree.lossless_tokens().count(),
            expected_token_count,
            "{form}"
        );
    }
}

#[test]
fn lossless_tree_handles_large_flat_binary_expression_without_input_depth_recursion() {
    let term_count = 10_000;
    let mut text = String::from("fn flat() -> Int\n  0");
    for _ in 1..term_count {
        text.push_str(" + 0");
    }
    text.push_str("\nend\n");

    let source = SourceFile::new("flat.veln", text);
    let expected_token_count = lex(&source).tokens.len();
    let output = parse(&source);

    assert!(output.diagnostics.is_empty(), "{:#?}", output.diagnostics);
    assert_eq!(output.tree.lossless_tokens().count(), expected_token_count);

    // The parsed binary AST is deliberately left-deep. Avoid making its
    // recursive drop behavior part of this lossless-tree construction test.
    std::mem::forget(output);
}
