use super::*;

#[test]
fn multiline_deferred_operands_keep_body_boundaries_in_every_position() {
    for (prefix, suffix) in [
        ("fn demo()\n", "end\n"),
        ("test demo()\n", "end\n"),
        ("fn demo()\n begin\n", " end\nend\n"),
        ("fn demo()\n handle\n", " with\n probe()\n end\nend\n"),
        ("fn demo()\n defer\n", " end\nend\n"),
        (
            "handler demo() for Probe\n value() => begin\n",
            " end\nend\n",
        ),
    ] {
        for operand in [
            "consume(\n 1 # argument\n)",
            "(\n consume(\n 1 # argument\n )\n)",
            "consume(\n begin\n  1\n end\n)",
            "(\n consume(begin\n  1\n end)\n)",
        ] {
            let source = format!(
                "{prefix}defer {operand} # operand\ndefer # block\nend\nnext()\n{suffix}fn following()\n ()\nend\n"
            );
            for text in [
                source.clone(),
                source
                    .lines()
                    .map(str::trim_start)
                    .collect::<Vec<_>>()
                    .join("\n")
                    + "\n",
            ] {
                let parsed = parse(&SourceFile::new("multiline.veln", text.clone()));
                assert!(
                    parsed.diagnostics.is_empty(),
                    "{text}: {:#?}",
                    parsed.diagnostics
                );
                let body = match &parsed.tree.items[0] {
                    SyntaxItem::Function(function) => match function.body.as_slice() {
                        [BodyLine::Expr { expr, .. }] => match &expr.kind {
                            ExprKind::Begin { body, .. } => body,
                            ExprKind::Handle {
                                body: crate::HandleBody::Block { body, .. },
                                ..
                            } => body,
                            _ => panic!("expected body region"),
                        },
                        [
                            BodyLine::Defer {
                                form: DeferForm::Block,
                                body,
                                ..
                            },
                        ] => body,
                        _ => &function.body,
                    },
                    SyntaxItem::Handler(handler) => match &handler.operation_clauses[0].body.kind {
                        ExprKind::Begin { body, .. } => body,
                        _ => panic!("expected operation block"),
                    },
                    _ => panic!("expected declaration"),
                };
                let [
                    BodyLine::Defer {
                        form: DeferForm::Expression,
                        body: deferred,
                        block_span,
                        ..
                    },
                    BodyLine::Defer {
                        form: DeferForm::Block,
                        body: empty,
                        ..
                    },
                    BodyLine::Expr { expr: next, .. },
                ] = body.as_slice()
                else {
                    panic!("operand must not consume later lines: {body:#?}");
                };
                assert!(empty.is_empty());
                assert_eq!(deferred.len(), 1);
                let BodyLine::Expr { expr, .. } = &deferred[0] else {
                    panic!("expected operand")
                };
                assert!(matches!(&expr.kind, ExprKind::Call { args, .. } if args.len() == 1));
                assert_eq!(
                    text[block_span.start.offset..block_span.end.offset]
                        .lines()
                        .map(str::trim_start)
                        .collect::<Vec<_>>()
                        .join("\n")
                        .trim(),
                    operand
                        .lines()
                        .map(str::trim_start)
                        .collect::<Vec<_>>()
                        .join("\n")
                        .trim()
                );
                assert!(
                    matches!(&next.kind, ExprKind::Call { callee, args } if args.is_empty() && matches!(&callee.kind, ExprKind::NamePath { segments, .. } if segments == &["next"]))
                );
                assert_eq!(
                    parsed
                        .tree
                        .lossless_tokens()
                        .filter(|t| t.kind != TokenKind::Eof)
                        .map(|t| t.text.as_str())
                        .collect::<String>(),
                    text
                );
                assert_eq!(parsed.tree.items.len(), 2);
                let formatted = format_tree(&parsed.tree);
                let reparsed = parse(&SourceFile::new("formatted.veln", formatted.clone()));
                assert!(
                    reparsed.diagnostics.is_empty(),
                    "{formatted}: {:#?}",
                    reparsed.diagnostics
                );
                assert_eq!(format_tree(&reparsed.tree), formatted);
                assert_eq!(
                    format_tree(&parse(&SourceFile::new("indented.veln", source.clone())).tree),
                    formatted
                );
            }
        }
    }
}

#[test]
fn multiline_defer_cli_fixture_has_canonical_output() {
    let source =
        include_str!("../../../../../examples/specification/fmt/paired-defer-multiline/main.veln");
    let expected = include_str!(
        "../../../../../examples/specification/fmt/paired-defer-multiline/case-text/formatted.txt"
    );
    let parsed = parse(&SourceFile::new("multiline.veln", source));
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

#[test]
fn malformed_nested_multiline_operands_recover_before_following_declarations() {
    for (prefix, suffix) in [
        ("fn broken()\n begin\n", " end\nend\n"),
        ("fn broken()\n handle\n", " with\n probe()\n end\nend\n"),
        (
            "handler broken() for Probe\n value() => begin\n",
            " end\nend\n",
        ),
    ] {
        for operand in ["consume(\n 1\n", "(\n consume(1)\n", "consume(\n 1 2\n)\n"] {
            let text = format!("{prefix}defer {operand}{suffix}fn following()\n ()\nend\n");
            let parsed = parse(&SourceFile::new("broken.veln", text.clone()));
            assert!(!parsed.diagnostics.is_empty(), "{text}");
            assert!(parsed.tree.items.iter().any(|item| matches!(item, SyntaxItem::Function(f) if f.name.as_deref() == Some("following"))), "{text}: {:#?}", parsed.diagnostics);
            assert_eq!(
                parsed
                    .tree
                    .lossless_tokens()
                    .filter(|t| t.kind != TokenKind::Eof)
                    .map(|t| t.text.as_str())
                    .collect::<String>(),
                text
            );
        }
    }
}
