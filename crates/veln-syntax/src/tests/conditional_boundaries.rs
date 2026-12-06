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
    for (ty, branch, fallback, other) in [("Int", "1", "else 2 ", "3"), ("()", "()", "", "()")] {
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
