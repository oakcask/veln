use super::*;

const BRANCH_HEADERS: [&str; 3] = [
    "if true\n",
    "if true\n()\nelse if false\n",
    "if true\n()\nelse\n",
];
const BODY_PREFIXES: [&str; 2] = ["let x = ", "defer "];
const INCOMPLETE_PERFORMS: [&str; 6] = [
    "perform",
    "perform Ask",
    "perform Ask::",
    "perform Ask::read",
    "perform Ask::read(",
    "perform Ask::read(1,",
];

#[test]
fn direct_conditional_perform_at_eof_reports_diagnostics_and_preserves_tokens() {
    for header in BRANCH_HEADERS {
        for prefix in BODY_PREFIXES {
            for operand in INCOMPLETE_PERFORMS {
                for trailing in ["", " "] {
                    // Exercise the actual token-slice end, without a synthetic newline or end.
                    check_perform_eof(
                        &format!("fn broken()\n{header}{prefix}{operand}{trailing}"),
                        operand,
                    );
                }
            }
            // Newline-terminated inputs are controls, not substitutes for actual EOF.
            check_perform_eof(
                &format!("fn broken()\n{header}{prefix}perform\n"),
                "perform",
            );
        }
    }
}

fn check_perform_eof(input: &str, operand: &str) {
    let source = SourceFile::new("eof.veln", input);
    let parsed = parse(&source);
    let expected_message = match operand {
        "perform" | "perform Ask" | "perform Ask::" => {
            "perform expression requires `Effect::operation`"
        }
        "perform Ask::read" => "perform expression is missing `(`",
        _ => "perform expression is missing `)`",
    };
    assert!(
        parsed
            .diagnostics
            .iter()
            .any(|diagnostic| diagnostic.id == "parse.perform_expression"
                && diagnostic.message == expected_message),
        "{input:?}: {:#?}",
        parsed.diagnostics
    );
    if matches!(operand, "perform" | "perform Ask::") {
        assert!(
            parsed
                .diagnostics
                .iter()
                .any(|diagnostic| diagnostic.id == "parse.name_path")
        );
    }
    let missing_end = parsed
        .diagnostics
        .iter()
        .find(|diagnostic| diagnostic.id == "parse.if_missing_end")
        .unwrap_or_else(|| panic!("{input:?}: {:#?}", parsed.diagnostics));
    assert_eq!(missing_end.related.len(), 1, "{input:?}");
    let (message, opener) = &missing_end.related[0];
    assert!(message.contains("This conditional starts here"));
    assert_eq!(opener.start.offset, input.find("if").unwrap());
    assert_eq!(&input[opener.start.offset..opener.end.offset], "if");
    for diagnostic in &parsed.diagnostics {
        for span in diagnostic
            .span
            .iter()
            .chain(diagnostic.related.iter().map(|(_, span)| span))
        {
            assert!(span.start.offset <= span.end.offset, "{input:?}");
            assert!(span.end.offset <= input.len(), "{input:?}");
        }
    }
    assert_eq!(
        parsed.tree.lossless_tokens().cloned().collect::<Vec<_>>(),
        lex(&source).tokens,
        "{input:?}"
    );
}

#[test]
fn direct_conditional_incomplete_perform_recovers_siblings_and_following_declarations() {
    for prefix in BODY_PREFIXES {
        for operand in INCOMPLETE_PERFORMS {
            let input = format!(
                "fn broken()\nif true\n{prefix}{operand}\nelse\n42\nend\nend\nfn following()\n()\nend\n"
            );
            let source = SourceFile::new("recovery.veln", &input);
            let parsed = parse(&source);
            assert!(!parsed.diagnostics.is_empty(), "{input:?}");
            assert!(parsed.tree.items.iter().any(
                |item| matches!(item, SyntaxItem::Function(f) if f.name.as_deref() == Some("following"))
            ), "{input:?}: {:#?}", parsed.tree.items);
            let SyntaxItem::Function(function) = &parsed.tree.items[0] else {
                panic!("expected broken function");
            };
            let BodyLine::Expr { expr, .. } = &function.body[0] else {
                panic!("expected conditional");
            };
            let ExprKind::If {
                else_branch: Some(branch),
                ..
            } = &expr.kind
            else {
                panic!("{input:?}: lost sibling branch: {expr:#?}");
            };
            let ExprKind::BranchBody { body, .. } = &branch.kind else {
                panic!("expected direct sibling body");
            };
            assert!(
                matches!(body.as_slice(), [BodyLine::Expr { expr, .. }]
                if matches!(&expr.kind, ExprKind::IntLiteral(value) if value == "42")),
                "{input:?}: {body:#?}"
            );
            assert_eq!(
                parsed.tree.lossless_tokens().cloned().collect::<Vec<_>>(),
                lex(&source).tokens,
                "{input:?}"
            );
        }
    }
}

#[test]
fn direct_conditional_perform_arguments_keep_nested_expressions_and_path_spans() {
    let input = "fn choose()\nif true\nlet x = perform Ask::read(\n1,\nif false\n2\nelse\n3\nend,\n)\nx\nelse\n0\nend\nend\n";
    let source = SourceFile::new("valid.veln", input);
    let parsed = parse(&source);
    assert!(parsed.diagnostics.is_empty(), "{:#?}", parsed.diagnostics);
    let BodyLine::Expr { expr, .. } = &first_function(&parsed).body[0] else {
        panic!("expected conditional");
    };
    let ExprKind::If { then_branch, .. } = &expr.kind else {
        panic!("expected conditional");
    };
    let ExprKind::BranchBody { body, .. } = &then_branch.kind else {
        panic!("expected direct body");
    };
    let BodyLine::Let { expr, .. } = &body[0] else {
        panic!("expected binding");
    };
    let ExprKind::Perform {
        effect,
        effect_span,
        operation,
        operation_span,
        recovered,
        args,
    } = &expr.kind
    else {
        panic!("expected perform");
    };
    assert_eq!(effect, &["Ask"]);
    assert_eq!(operation, "read");
    assert!(!recovered);
    assert_eq!(
        &input[effect_span.start.offset..effect_span.end.offset],
        "Ask"
    );
    assert_eq!(
        &input[operation_span.start.offset..operation_span.end.offset],
        "read"
    );
    assert_eq!(args.len(), 2);
    assert!(matches!(&args[0].kind, ExprKind::IntLiteral(value) if value == "1"));
    assert!(matches!(&args[1].kind, ExprKind::If { .. }));
    let formatted = format_tree(&parsed.tree);
    let again = parse(&SourceFile::new("valid.veln", &formatted));
    assert!(again.diagnostics.is_empty(), "{:#?}", again.diagnostics);
    assert_eq!(format_tree(&again.tree), formatted);
}
