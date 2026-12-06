use super::*;

fn without_indentation(text: &str) -> String {
    text.lines()
        .map(str::trim_start)
        .collect::<Vec<_>>()
        .join("\n")
        + "\n"
}

#[test]
fn conditional_argument_does_not_treat_later_match_argument_as_sibling_arm() {
    for (ty, branch, fallback, other) in [("Int", "1", "else\n 2\n ", "3"), ("()", "()", "", "()")]
    {
        let text = format!(
            "fn wrap(left: {ty}, right: {ty}) -> {ty}\n left\nend\nfn f(flag: Bool) -> {ty}\n match 0\n  _ => wrap(if flag\n   {branch}\n  {fallback}end, match 1 _ => {other}\n  end)\n end\nend\n"
        );
        for input in [text.clone(), without_indentation(&text)] {
            let source = SourceFile::new("arguments.veln", input);
            let parsed = parse(&source);
            assert!(parsed.diagnostics.is_empty(), "{:#?}", parsed.diagnostics);
            let SyntaxItem::Function(function) = &parsed.tree.items[1] else {
                panic!("expected function");
            };
            let BodyLine::Expr { expr, .. } = &function.body[0] else {
                panic!("expected expression");
            };
            let ExprKind::Match { arms, .. } = &expr.kind else {
                panic!("expected match");
            };
            let ExprKind::Call { args, .. } = &arms[0].expr.kind else {
                panic!("expected call");
            };
            assert_eq!(args.len(), 2);
            let ExprKind::If { else_branch, .. } = &args[0].kind else {
                panic!("expected first conditional argument");
            };
            assert_eq!(else_branch.is_some(), !fallback.is_empty());
            assert!(matches!(args[1].kind, ExprKind::Match { .. }));
            assert_eq!(
                parsed.tree.lossless_tokens().cloned().collect::<Vec<_>>(),
                lex(&source).tokens
            );
        }
    }
}

#[test]
fn conditional_with_one_missing_end_preserves_following_declaration() {
    for fallback in ["", " else\n  ()\n"] {
        for conditional_end in ["", " end\n"] {
            let text = format!(
                "fn broken() -> ()\n if true\n  ()\n{fallback}{conditional_end}end\nfn following() -> ()\n ()\nend\n"
            );
            for input in [text.clone(), without_indentation(&text)] {
                let source = SourceFile::new("recovery.veln", input);
                let parsed = parse(&source);
                let diagnostic_ids = parsed.diagnostics.iter().map(|d| d.id).collect::<Vec<_>>();
                if conditional_end.is_empty() {
                    assert_eq!(diagnostic_ids, ["parse.if_missing_end"]);
                } else {
                    assert!(diagnostic_ids.is_empty(), "{diagnostic_ids:?}");
                }
                let functions = parsed
                    .tree
                    .items
                    .iter()
                    .filter_map(|item| match item {
                        SyntaxItem::Function(f) => Some(f.as_ref()),
                        _ => None,
                    })
                    .collect::<Vec<_>>();
                assert_eq!(
                    functions
                        .iter()
                        .filter_map(|f| f.name.as_deref())
                        .collect::<Vec<_>>(),
                    ["broken", "following"]
                );
                assert!(functions.iter().all(|f| f.end_present));
                assert!(matches!(
                    functions[1].body.as_slice(),
                    [BodyLine::Expr {
                        expr: Expr {
                            kind: ExprKind::Unit,
                            ..
                        },
                        ..
                    }]
                ));
                assert_eq!(functions[1].span.end.offset, source.len());
                assert_eq!(
                    parsed.tree.lossless_tokens().cloned().collect::<Vec<_>>(),
                    lex(&source).tokens
                );
            }
        }
    }
}

#[test]
fn conditional_end_before_handler_call_keeps_both_expressions() {
    for fallback in ["", " else\n  ()\n"] {
        let text = format!(
            "fn handler() -> ()\n ()\nend\n\nfn f() -> ()\n if true\n  ()\n{fallback} end\n handler()\nend\n"
        );
        for input in [text.clone(), without_indentation(&text)] {
            let source = SourceFile::new("handler-call.veln", input);
            let parsed = parse(&source);
            assert!(parsed.diagnostics.is_empty(), "{:#?}", parsed.diagnostics);
            assert_eq!(parsed.tree.items.len(), 2);
            let SyntaxItem::Function(function) = &parsed.tree.items[1] else {
                panic!("expected function");
            };
            assert_eq!(function.name.as_deref(), Some("f"));
            assert!(function.end_present);
            let [
                BodyLine::Expr {
                    expr: conditional, ..
                },
                BodyLine::Expr { expr: call, .. },
            ] = function.body.as_slice()
            else {
                panic!("expected conditional followed by call: {:?}", function.body);
            };
            let ExprKind::If { else_branch, .. } = &conditional.kind else {
                panic!("expected conditional");
            };
            assert_eq!(else_branch.is_some(), !fallback.is_empty());
            let ExprKind::Call { callee, args } = &call.kind else {
                panic!("expected call");
            };
            assert!(args.is_empty());
            assert!(
                matches!(&callee.kind, ExprKind::NamePath { segments, .. } if segments == &["handler"])
            );
            assert_eq!(
                parsed.tree.lossless_tokens().cloned().collect::<Vec<_>>(),
                lex(&source).tokens
            );
        }
    }
}

#[test]
fn conditional_end_before_local_and_contextual_call_keeps_function_body() {
    for name in ["handler", "callsite"] {
        for annotation in ["", ": ()"] {
            for fallback in ["", " else\n  ()\n"] {
                let text = format!(
                    "fn {name}() -> ()\n ()\nend\n\nfn f() -> ()\n if true\n  ()\n{fallback} end\n let local{annotation} = ()\n {name}()\nend\n"
                );
                for input in [text.clone(), without_indentation(&text)] {
                    let source = SourceFile::new("local-call.veln", input);
                    let parsed = parse(&source);
                    assert!(
                        parsed.diagnostics.is_empty(),
                        "{name}/{annotation}: {:#?}",
                        parsed.diagnostics
                    );
                    assert_eq!(parsed.tree.items.len(), 2);
                    let SyntaxItem::Function(function) = &parsed.tree.items[1] else {
                        panic!("expected function");
                    };
                    assert_eq!(function.name.as_deref(), Some("f"));
                    assert!(function.end_present);
                    assert_eq!(function.span.end.offset, source.len());
                    let [
                        BodyLine::Expr {
                            expr: conditional, ..
                        },
                        BodyLine::Let {
                            pattern,
                            annotation: actual_annotation,
                            expr: initializer,
                            ..
                        },
                        BodyLine::Expr { expr: call, .. },
                    ] = function.body.as_slice()
                    else {
                        panic!("expected conditional, local, and call: {:?}", function.body);
                    };
                    let ExprKind::If { else_branch, .. } = &conditional.kind else {
                        panic!("expected conditional");
                    };
                    assert_eq!(else_branch.is_some(), !fallback.is_empty());
                    assert!(matches!(&pattern.kind, PatternKind::Binding(name) if name == "local"));
                    assert_eq!(
                        actual_annotation.as_deref(),
                        (!annotation.is_empty()).then_some("()")
                    );
                    assert!(matches!(initializer.kind, ExprKind::Unit));
                    let ExprKind::Call { callee, args } = &call.kind else {
                        panic!("expected call");
                    };
                    assert!(args.is_empty());
                    assert!(
                        matches!(&callee.kind, ExprKind::NamePath { segments, .. } if segments == &[name])
                    );
                    assert_eq!(
                        parsed.tree.lossless_tokens().cloned().collect::<Vec<_>>(),
                        lex(&source).tokens
                    );
                }
            }
        }
    }
}

#[test]
fn conditional_with_one_missing_end_preserves_following_handler_declaration() {
    for name in ["ask", "handler", "callsite", "handle"] {
        for fallback in ["", " else\n  ()\n"] {
            for conditional_end in ["", " end\n"] {
                let text = format!(
                    "fn broken() -> ()\n if true\n  ()\n{fallback}{conditional_end}end\nhandler {name}() for Ask\n value() => ()\nend\n"
                );
                for input in [text.clone(), without_indentation(&text)] {
                    let function_end = input.find(&format!("handler {name}")).unwrap();
                    let reserved_end = input[..function_end].rfind("end").unwrap();
                    let source = SourceFile::new("handler-recovery.veln", input);
                    let parsed = parse(&source);
                    assert_conditional_end_diagnostic(
                        &parsed,
                        conditional_end.is_empty(),
                        reserved_end,
                        name,
                    );
                    let [SyntaxItem::Function(function), SyntaxItem::Handler(handler)] =
                        parsed.tree.items.as_slice()
                    else {
                        panic!("expected function followed by handler");
                    };
                    assert_eq!(function.name.as_deref(), Some("broken"));
                    assert!(function.end_present);
                    assert_eq!(function.span.end.offset, function_end);
                    let [BodyLine::Expr { expr, .. }] = function.body.as_slice() else {
                        panic!("expected conditional");
                    };
                    let ExprKind::If { else_branch, .. } = &expr.kind else {
                        panic!("expected conditional");
                    };
                    assert_eq!(else_branch.is_some(), !fallback.is_empty());
                    assert_following_handler(handler, name, source.len());
                    assert_eq!(
                        parsed.tree.lossless_tokens().cloned().collect::<Vec<_>>(),
                        lex(&source).tokens
                    );
                }
            }
        }
    }
}

fn assert_conditional_end_diagnostic(
    parsed: &ParseOutput,
    missing_end: bool,
    reserved_end: usize,
    name: &str,
) {
    let diagnostic_ids = parsed.diagnostics.iter().map(|d| d.id).collect::<Vec<_>>();
    if missing_end {
        assert_eq!(diagnostic_ids, ["parse.if_missing_end"], "name={name}");
        let span = parsed.diagnostics[0].span.as_ref().unwrap();
        assert_eq!(span.start.offset, reserved_end);
        assert_eq!(span.end.offset, reserved_end);
    } else {
        assert!(diagnostic_ids.is_empty(), "{diagnostic_ids:?}");
    }
}

fn assert_following_handler(handler: &HandlerDecl, name: &str, source_end: usize) {
    assert_eq!(handler.name.as_deref(), Some(name));
    assert_eq!(handler.effect, ["Ask"]);
    assert!(handler.end_present);
    let [operation] = handler.operation_clauses.as_slice() else {
        panic!("expected one operation");
    };
    assert_eq!(operation.operation.as_deref(), Some("value"));
    assert!(matches!(operation.body.kind, ExprKind::Unit));
    assert_eq!(handler.span.end.offset, source_end);
}

#[test]
fn match_arm_lookahead_stays_within_the_current_pattern() {
    for pattern in [
        "()",
        "Some(value, ())",
        "{ field: Some(value, ()), other: _ }",
        "Type::Variant(_)",
    ] {
        let source = SourceFile::new("pattern.veln", format!("{pattern} => ()\n"));
        let tokens = lex(&source)
            .tokens
            .into_iter()
            .filter(|t| !t.kind.is_trivia())
            .collect::<Vec<_>>();
        assert!(
            crate::parser::line_starts_match_arm(&tokens, 0),
            "{pattern}"
        );
    }
    for expression in [
        "2 end, match 1 _ => ()",
        "() end, match 1 _ => ()",
        "value, match 1 _ => ()",
        "value) _ => ()",
        "value + match 1 _ => ()",
        "_value satisfy candidate => candidate == 1",
    ] {
        let source = SourceFile::new("expression.veln", format!("{expression}\n"));
        let tokens = lex(&source)
            .tokens
            .into_iter()
            .filter(|t| !t.kind.is_trivia())
            .collect::<Vec<_>>();
        assert!(
            !crate::parser::line_starts_match_arm(&tokens, 0),
            "{expression}"
        );
    }
}
