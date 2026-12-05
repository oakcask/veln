use super::*;

#[test]
fn parses_and_formats_terminated_multiple_handler_forms() {
    let source = SourceFile::new(
        "main.veln",
        concat!(
            "fn expression_body() -> Int\n",
            "  handle value() with\n",
            "    outer(first()),\n",
            "    inner(second()),\n",
            "  end\n",
            "end\n\n",
            "fn block_body() -> Int\n",
            "  handle\n",
            "    let value = first()\n",
            "    value\n",
            "  with\n",
            "    outer(),\n",
            "    inner()\n",
            "  end\n",
            "end\n",
        ),
    );

    let output = parse(&source);
    assert!(output.diagnostics.is_empty(), "{:#?}", output.diagnostics);
    let SyntaxItem::Function(expression) = &output.tree.items[0] else {
        panic!("expected expression-body function");
    };
    let BodyLine::Expr { expr, .. } = &expression.body[0] else {
        panic!("expected expression-body handle");
    };
    let ExprKind::Handle {
        body: HandleBody::Expression(body),
        entries,
        terminated: true,
    } = &expr.kind
    else {
        panic!("expected terminated expression handle");
    };
    assert!(matches!(body.kind, ExprKind::Call { .. }));
    assert_eq!(entries.len(), 2);
    assert_eq!(entries[0].handler, vec!["outer"]);
    assert_eq!(entries[1].handler, vec!["inner"]);
    assert_eq!(entries[0].args.len(), 1);
    assert!(entries[0].span.start.offset < entries[0].args[0].span.start.offset);
    assert!(entries[0].args[0].span.end.offset < entries[0].span.end.offset);

    let SyntaxItem::Function(block) = &output.tree.items[1] else {
        panic!("expected block-body function");
    };
    let BodyLine::Expr { expr, .. } = &block.body[0] else {
        panic!("expected block-body handle");
    };
    assert!(matches!(
        &expr.kind,
        ExprKind::Handle {
            body: HandleBody::Block { body, .. },
            entries,
            terminated: true,
        } if body.len() == 2 && entries.len() == 2
    ));

    let formatted = format_tree(&output.tree);
    assert_eq!(
        formatted,
        concat!(
            "fn expression_body() -> Int\n",
            "\thandle value() with\n",
            "\t\touter(first()),\n",
            "\t\tinner(second())\n",
            "\tend\n",
            "end\n\n",
            "fn block_body() -> Int\n",
            "\thandle\n",
            "\t\tlet value = first()\n",
            "\t\tvalue\n",
            "\twith\n",
            "\t\touter(),\n",
            "\t\tinner()\n",
            "\tend\n",
            "end\n",
        )
    );
    let reparsed = parse(&SourceFile::new("formatted.veln", formatted.clone()));
    assert!(
        reparsed.diagnostics.is_empty(),
        "{:#?}",
        reparsed.diagnostics
    );
    assert_eq!(format_tree(&reparsed.tree), formatted);
}

#[test]
fn terminated_handlers_accept_multiline_bodies_arguments_and_contextual_names() {
    let source = SourceFile::new(
        "main.veln",
        concat!(
            "fn expression_body() -> Int\n",
            "  handle identity(\n",
            "    1\n",
            "  ) with\n",
            "    outer(\n",
            "      first()\n",
            "    )\n",
            "  end\n",
            "end\n\n",
            "fn block_body(handler: Int) -> Int\n",
            "  handle\n",
            "    handler\n",
            "  with\n",
            "    outer()\n",
            "  end\n",
            "end\n",
        ),
    );

    let output = parse(&source);
    assert!(output.diagnostics.is_empty(), "{:#?}", output.diagnostics);
    assert_eq!(output.tree.items.len(), 2);

    let formatted = format_tree(&output.tree);
    let reparsed = parse(&SourceFile::new("formatted.veln", formatted.clone()));
    assert!(
        reparsed.diagnostics.is_empty(),
        "{:#?}",
        reparsed.diagnostics
    );
    assert_eq!(format_tree(&reparsed.tree), formatted);
}

#[test]
fn handled_block_body_accepts_contextual_handler_and_handle_expressions() {
    let source = SourceFile::new(
        "main.veln",
        concat!(
            "fn contextual(handler: Int, record: Record) -> Int\n",
            "  handle\n",
            "    handler + record.handle\n",
            "  with\n",
            "    identity()\n",
            "  end\n",
            "end\n",
        ),
    );

    let output = parse(&source);

    assert!(output.diagnostics.is_empty(), "{:#?}", output.diagnostics);
    let SyntaxItem::Function(function) = &output.tree.items[0] else {
        panic!("expected function");
    };
    assert!(matches!(
        &function.body[0],
        BodyLine::Expr {
            expr: Expr {
                kind: ExprKind::Handle {
                    body: HandleBody::Block { body, .. },
                    ..
                },
                ..
            },
            ..
        } if body.len() == 1
    ));
}

#[test]
fn formats_terminated_handler_entries_with_comments_canonically() {
    let source = SourceFile::new(
        "main.veln",
        concat!(
            "fn commented() -> Int\n",
            "  handle value() with\n",
            "    # outer first\n",
            "    outer( ), # retained entry comment\n",
            "\n",
            "    # inner shadows outer\n",
            "    inner( ),\n",
            "  end\n",
            "end\n",
        ),
    );

    let output = parse(&source);
    assert!(output.diagnostics.is_empty(), "{:#?}", output.diagnostics);
    let formatted = format_tree(&output.tree);
    assert_eq!(
        formatted,
        concat!(
            "fn commented() -> Int\n",
            "\thandle value() with\n",
            "\t\t# outer first\n",
            "\t\touter(),  # retained entry comment\n",
            "\t\t# inner shadows outer\n",
            "\t\tinner()\n",
            "\tend\n",
            "end\n",
        )
    );
    let reparsed = parse(&SourceFile::new("formatted.veln", formatted.clone()));
    assert!(
        reparsed.diagnostics.is_empty(),
        "{:#?}",
        reparsed.diagnostics
    );
    assert_eq!(format_tree(&reparsed.tree), formatted);
}

#[test]
fn preserves_trailing_comments_on_multiline_handler_entries() {
    let source = SourceFile::new(
        "main.veln",
        concat!(
            "fn commented() -> Int\n",
            "  handle 1 with\n",
            "    outer(begin\n",
            "      1\n",
            "    end), # outer entry\n",
            "    inner(begin\n",
            "      2\n",
            "    end), # inner entry\n",
            "  end # handler list\n",
            "end\n",
        ),
    );

    let output = parse(&source);
    assert!(output.diagnostics.is_empty(), "{:#?}", output.diagnostics);
    let formatted = format_tree(&output.tree);
    assert_eq!(
        formatted,
        concat!(
            "fn commented() -> Int\n",
            "\thandle 1 with\n",
            "\t\touter(begin\n",
            "\t\t\t1\n",
            "\t\tend),  # outer entry\n",
            "\t\tinner(begin\n",
            "\t\t\t2\n",
            "\t\tend)  # inner entry\n",
            "\tend  # handler list\n",
            "end\n",
        )
    );
    let reparsed = parse(&SourceFile::new("formatted.veln", formatted.clone()));
    assert!(
        reparsed.diagnostics.is_empty(),
        "{:#?}",
        reparsed.diagnostics
    );
    assert_eq!(format_tree(&reparsed.tree), formatted);
}

#[test]
fn contextual_handler_names_remain_terminated_handler_entries() {
    let source = SourceFile::new(
        "main.veln",
        concat!(
            "fn contextual() -> Int\n",
            "  handle 1 with\n",
            "    handler(),\n",
            "    handler::qualified()\n",
            "  end\n",
            "end\n",
        ),
    );

    let output = parse(&source);
    assert!(output.diagnostics.is_empty(), "{:#?}", output.diagnostics);
    let SyntaxItem::Function(function) = &output.tree.items[0] else {
        panic!("expected function");
    };
    let BodyLine::Expr { expr, .. } = &function.body[0] else {
        panic!("expected handle expression");
    };
    let ExprKind::Handle { entries, .. } = &expr.kind else {
        panic!("expected handle expression");
    };
    assert_eq!(entries[0].handler, ["handler"]);
    assert_eq!(entries[1].handler, ["handler", "qualified"]);
}

#[test]
fn malformed_terminated_handler_stops_before_handler_declaration() {
    let source = SourceFile::new(
        "main.veln",
        concat!(
            "fn broken() -> Int\n",
            "  handle 1 with\n",
            "    outer()\n",
            "handler declared() for Example\n",
            "  value() => 1\n",
            "end\n",
        ),
    );

    let output = parse(&source);
    assert!(!output.diagnostics.is_empty());
    assert_eq!(output.tree.items.len(), 2, "{:#?}", output.diagnostics);
    let SyntaxItem::Handler(handler) = &output.tree.items[1] else {
        panic!("expected following handler declaration");
    };
    assert_eq!(handler.name.as_deref(), Some("declared"));
}

#[test]
fn terminated_handler_entries_and_arguments_have_exact_spans() {
    let cases = [
        (
            concat!(
                "fn spans() -> Int\n",
                "  handle body() with\n",
                "    outer(first(), second()),\n",
                "    ns::inner(third())\n",
                "  end\n",
                "end\n",
            ),
            [(43, 67, 3, 5, 3, 29), (73, 91, 4, 5, 4, 23)],
            [(43, 48, 3, 5, 3, 10), (73, 82, 4, 5, 4, 14)],
            [
                vec![(49, 56, 3, 11, 3, 18), (58, 66, 3, 20, 3, 28)],
                vec![(83, 90, 4, 15, 4, 22)],
            ],
        ),
        (
            concat!(
                "fn block() -> Int\n",
                "  handle\n",
                "    value()\n",
                "  with\n",
                "    outer(first(), second()),\n",
                "    ns::inner(third())\n",
                "  end\n",
                "end\n",
            ),
            [(50, 74, 5, 5, 5, 29), (80, 98, 6, 5, 6, 23)],
            [(50, 55, 5, 5, 5, 10), (80, 89, 6, 5, 6, 14)],
            [
                vec![(56, 63, 5, 11, 5, 18), (65, 73, 5, 20, 5, 28)],
                vec![(90, 97, 6, 15, 6, 22)],
            ],
        ),
    ];

    for (source_text, entry_spans, handler_spans, argument_spans) in cases {
        let output = parse(&SourceFile::new("spans.veln", source_text));
        assert!(output.diagnostics.is_empty(), "{:#?}", output.diagnostics);
        let SyntaxItem::Function(function) = &output.tree.items[0] else {
            panic!("expected function");
        };
        let BodyLine::Expr { expr, .. } = &function.body[0] else {
            panic!("expected handle expression");
        };
        let ExprKind::Handle { entries, .. } = &expr.kind else {
            panic!("expected handle expression");
        };
        for (index, entry) in entries.iter().enumerate() {
            assert_source_span(&entry.span, entry_spans[index]);
            assert_source_span(&entry.handler_span, handler_spans[index]);
            for (argument, expected) in entry.args.iter().zip(&argument_spans[index]) {
                assert_source_span(&argument.span, *expected);
            }
        }
    }
}

fn assert_source_span(
    span: &veln_source::SourceSpan,
    expected: (usize, usize, usize, usize, usize, usize),
) {
    assert_eq!(
        (
            span.start.offset,
            span.end.offset,
            span.start.line,
            span.start.column,
            span.end.line,
            span.end.column,
        ),
        expected,
    );
}

#[test]
fn qualified_handle_leaf_does_not_start_a_terminated_handler() {
    let source = SourceFile::new(
        "main.veln",
        concat!(
            "fn qualified() -> Int\n",
            "  let callable = namespace::handle\n",
            "  callable()\n",
            "end\n",
        ),
    );

    let output = parse(&source);
    assert!(output.diagnostics.is_empty(), "{:#?}", output.diagnostics);
}

#[test]
fn parses_terminated_handlers_inside_calls_and_records() {
    let source = SourceFile::new(
        "main.veln",
        concat!(
            "fn embedded() -> { call: Int, field: Int }\n",
            "  {\n",
            "    call: consume(handle value() with\n",
            "      outer()\n",
            "    end),\n",
            "    field: handle value() with\n",
            "      outer(),\n",
            "    end,\n",
            "  }\n",
            "end\n",
        ),
    );

    let output = parse(&source);
    assert!(output.diagnostics.is_empty(), "{:#?}", output.diagnostics);
    let SyntaxItem::Function(function) = &output.tree.items[0] else {
        panic!("expected function");
    };
    let BodyLine::Expr { expr, .. } = &function.body[0] else {
        panic!("expected record expression");
    };
    let ExprKind::Record(fields) = &expr.kind else {
        panic!("expected record");
    };
    assert_eq!(fields.len(), 2);
    assert!(matches!(
        fields[0].expr.kind,
        ExprKind::Call { ref args, .. }
            if matches!(args[0].kind, ExprKind::Handle { terminated: true, .. })
    ));
    assert!(matches!(
        fields[1].expr.kind,
        ExprKind::Handle {
            terminated: true,
            ..
        }
    ));
}
