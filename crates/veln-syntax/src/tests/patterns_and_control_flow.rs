use super::*;

#[test]
fn parses_and_formats_qualified_builtin_constructors() {
    let source = SourceFile::new(
        "main.veln",
        concat!(
            "fn describe(value: Result<Option<Int>, String>) -> Result<String, String>\n",
            "\tmatch value\n",
            "\t\tResult::Ok(Option::Some(count)) => Result::Ok(\"some\")\n",
            "\t\tResult::Ok(Option::None) => Result::Ok(\"none\")\n",
            "\t\tResult::Err(error) => Result::Err(error)\n",
            "\tend\n",
            "end\n",
        ),
    );

    let output = parse(&source);

    assert!(output.diagnostics.is_empty(), "{:#?}", output.diagnostics);
    let function = first_function(&output);
    let BodyLine::Expr { expr, .. } = &function.body[0] else {
        panic!("expected expression line");
    };
    let ExprKind::Match { arms, .. } = &expr.kind else {
        panic!("expected match expression");
    };
    assert_eq!(arms.len(), 3);
    assert!(matches!(
        &arms[0].pattern.kind,
        PatternKind::Constructor { name, args, .. } if name == &vec!["Result".to_string(), "Ok".to_string()]
            && matches!(
                &args[0].kind,
                PatternKind::Constructor { name, .. } if name == &vec!["Option".to_string(), "Some".to_string()]
            )
    ));
    let ExprKind::Call { callee, .. } = &arms[0].expr.kind else {
        panic!("expected constructor call");
    };
    assert!(matches!(
        &callee.kind,
        ExprKind::NamePath { segments, .. } if segments == &vec!["Result".to_string(), "Ok".to_string()]
    ));
    assert_eq!(
        format_tree(&output.tree),
        concat!(
            "fn describe(value: Result<Option<Int>, String>) -> Result<String, String>\n",
            "\tmatch value\n",
            "\t\tResult::Ok(Option::Some(count)) => Result::Ok(\"some\")\n",
            "\t\tResult::Ok(Option::None) => Result::Ok(\"none\")\n",
            "\t\tResult::Err(error) => Result::Err(error)\n",
            "\tend\n",
            "end\n",
        )
    );
}

#[test]
fn parses_lowercase_qualified_pattern_as_recovery_constructor() {
    let source = SourceFile::new(
        "main.veln",
        concat!(
            "fn describe(value: Item) -> Int\n",
            "\tmatch value\n",
            "\t\tItem::some(payload) => payload\n",
            "\tend\n",
            "end\n",
        ),
    );

    let output = parse(&source);

    assert!(output.diagnostics.is_empty(), "{:#?}", output.diagnostics);
    let function = first_function(&output);
    let BodyLine::Expr { expr, .. } = &function.body[0] else {
        panic!("expected expression line");
    };
    let ExprKind::Match { arms, .. } = &expr.kind else {
        panic!("expected match expression");
    };
    let PatternKind::Constructor {
        name,
        name_spans,
        args,
    } = &arms[0].pattern.kind
    else {
        panic!("expected recovery constructor pattern");
    };
    assert_eq!(name, &vec!["Item".to_string(), "some".to_string()]);
    assert_eq!(args.len(), 1);
    assert_eq!(name_spans.len(), 2);
    assert_eq!(
        (
            name_spans[1].start.line,
            name_spans[1].start.column,
            name_spans[1].end.column
        ),
        (3, 9, 13)
    );
}

#[test]
fn parses_lowercase_qualified_nullary_pattern_as_recovery_constructor() {
    let source = SourceFile::new(
        "main.veln",
        concat!(
            "fn describe(value: Item) -> Int\n",
            "\tmatch value\n",
            "\t\tItem::none => 0\n",
            "\tend\n",
            "end\n",
        ),
    );

    let output = parse(&source);

    assert!(output.diagnostics.is_empty(), "{:#?}", output.diagnostics);
    let function = first_function(&output);
    let BodyLine::Expr { expr, .. } = &function.body[0] else {
        panic!("expected expression line");
    };
    let ExprKind::Match { arms, .. } = &expr.kind else {
        panic!("expected match expression");
    };
    let PatternKind::Constructor {
        name,
        name_spans,
        args,
    } = &arms[0].pattern.kind
    else {
        panic!("expected recovery constructor pattern");
    };
    assert_eq!(name, &vec!["Item".to_string(), "none".to_string()]);
    assert!(args.is_empty());
    assert_eq!(name_spans.len(), 2);
    assert_eq!(
        (
            name_spans[1].start.line,
            name_spans[1].start.column,
            name_spans[1].end.column
        ),
        (3, 9, 13)
    );
}

#[test]
fn parses_and_formats_record_patterns() {
    let source = SourceFile::new(
        "main.veln",
        concat!(
            "fn describe(value: {count: Int, label: String}) -> String\n",
            "\tmatch value\n",
            "\t\t{count: 0, label: name} => name\n",
            "\t\t{count: count, label: _} => \"many\"\n",
            "\tend\n",
            "end\n",
        ),
    );

    let output = parse(&source);

    assert!(output.diagnostics.is_empty(), "{:#?}", output.diagnostics);
    assert_eq!(
        format_tree(&output.tree),
        concat!(
            "fn describe(value: { count : Int, label : String }) -> String\n",
            "\tmatch value\n",
            "\t\t{ count: 0, label: name } => name\n",
            "\t\t{ count: count, label: _ } => \"many\"\n",
            "\tend\n",
            "end\n",
        )
    );
    let function = first_function(&output);
    let BodyLine::Expr { expr, .. } = &function.body[0] else {
        panic!("expected expression line");
    };
    let ExprKind::Match { arms, .. } = &expr.kind else {
        panic!("expected match expression");
    };
    let PatternKind::Record(fields) = &arms[0].pattern.kind else {
        panic!("expected record pattern");
    };
    assert_eq!(fields.len(), 2);
    assert_eq!(fields[0].name, "count");
    assert!(matches!(
        &fields[0].pattern.kind,
        PatternKind::IntLiteral(value) if value == "0"
    ));
    assert!(matches!(
        &fields[1].pattern.kind,
        PatternKind::Binding(name) if name == "name"
    ));
}

#[test]
fn reports_missing_record_pattern_field_colon_and_keeps_field_pattern() {
    let source = SourceFile::new(
        "main.veln",
        concat!(
            "fn describe(value: {count: Int}) -> String\n",
            "  match value\n",
            "    {count 0} => \"zero\"\n",
            "  end\n",
            "end\n",
        ),
    );

    let output = parse(&source);

    let diagnostic = output
        .diagnostics
        .iter()
        .find(|diagnostic| diagnostic.id == "parse.pattern")
        .expect("expected missing record field colon diagnostic");
    assert_eq!(diagnostic.message, "record pattern field is missing `:`");
    assert_eq!(diagnostic.parser_context, "expression_line");
    assert_eq!(diagnostic.unexpected.text, "0");
    assert_eq!(diagnostic.expected, vec![":"]);
    assert_eq!(diagnostic.recovery.strategy, RecoveryStrategy::InsertToken);

    let function = first_function(&output);
    let BodyLine::Expr { expr, .. } = &function.body[0] else {
        panic!("expected expression line");
    };
    let ExprKind::Match { arms, .. } = &expr.kind else {
        panic!("expected match expression");
    };
    let PatternKind::Record(fields) = &arms[0].pattern.kind else {
        panic!("expected record pattern");
    };
    assert_eq!(fields[0].name, "count");
    assert!(matches!(
        &fields[0].pattern.kind,
        PatternKind::IntLiteral(value) if value == "0"
    ));
    assert!(matches!(
        &arms[0].expr.kind,
        ExprKind::StringLiteral(value) if value == "\"zero\""
    ));
}

#[test]
fn parses_if_else_expression_chain_as_distinct_surface_expr() {
    let source = SourceFile::new(
        "main.veln",
        concat!(
            "fn choose(first: Bool, second: Bool) -> Int\n",
            "  if first\n",
            "    1\n",
            "  else if second\n",
            "    2\n",
            "  else\n",
            "    3\n",
            "  end\n",
            "end\n",
        ),
    );

    let output = parse(&source);

    assert!(output.diagnostics.is_empty(), "{:#?}", output.diagnostics);
    assert_eq!(
        format_tree(&output.tree),
        concat!(
            "fn choose(first: Bool, second: Bool) -> Int\n",
            "\tif first\n",
            "\t\t1\n",
            "\telse if second\n",
            "\t\t2\n",
            "\telse\n",
            "\t\t3\n",
            "\tend\n",
            "end\n",
        )
    );
    let function = first_function(&output);
    let BodyLine::Expr { expr, .. } = &function.body[0] else {
        panic!("expected expression line");
    };
    let ExprKind::If {
        condition,
        then_branch,
        else_if_branches,
        else_branch,
    } = &expr.kind
    else {
        panic!("expected if expression");
    };
    assert!(
        matches!(&condition.kind, ExprKind::NamePath { segments, .. } if segments == &vec!["first".to_string()])
    );
    assert!(matches!(&branch_tail(then_branch).kind, ExprKind::IntLiteral(value) if value == "1"));
    assert_eq!(else_if_branches.len(), 1);
    assert!(
        matches!(&else_if_branches[0].condition.kind, ExprKind::NamePath { segments, .. } if segments == &vec!["second".to_string()])
    );
    assert!(
        matches!(&branch_tail(&else_if_branches[0].expr).kind, ExprKind::IntLiteral(value) if value == "2")
    );
    assert!(
        matches!(&branch_tail(else_branch.as_ref().unwrap()).kind, ExprKind::IntLiteral(value) if value == "3")
    );
}

#[test]
fn accepts_if_expression_without_else_even_for_nonunit_syntax() {
    for branch in ["()", "1"] {
        let source = SourceFile::new(
            "main.veln",
            format!("fn choose(first: Bool)\n if first\n {branch}\n end\nend\n"),
        );
        let output = parse(&source);
        assert!(output.diagnostics.is_empty(), "{:#?}", output.diagnostics);
        let BodyLine::Expr { expr, .. } = &first_function(&output).body[0] else {
            panic!("expected expression")
        };
        let ExprKind::If { else_branch, .. } = &expr.kind else {
            panic!("expected if")
        };
        assert!(else_branch.is_none());
    }
}

#[test]
fn omitted_else_nested_boundaries_ignore_indentation() {
    let input = "fn nested(flag: Bool) -> ()\n match flag\n true => if flag\n  begin\n   if flag\n    ()\n   end\n  end\n else if flag\n  ()\n end\n false => ()\n end\nend\n";
    let flat = input
        .lines()
        .map(str::trim_start)
        .collect::<Vec<_>>()
        .join("\n")
        + "\n";
    let mut formatted = Vec::new();
    for text in [input, flat.as_str()] {
        let source = SourceFile::new("nested.veln", text);
        let parsed = parse(&source);
        assert!(parsed.diagnostics.is_empty(), "{:#?}", parsed.diagnostics);
        assert_eq!(
            parsed.tree.lossless_tokens().count(),
            lex(&source).tokens.len()
        );
        let BodyLine::Expr { expr, .. } = &first_function(&parsed).body[0] else {
            panic!("expected match")
        };
        let ExprKind::Match { arms, .. } = &expr.kind else {
            panic!("expected match")
        };
        assert_eq!(arms.len(), 2);
        let ExprKind::If {
            then_branch,
            else_if_branches,
            else_branch,
            ..
        } = &arms[0].expr.kind
        else {
            panic!("expected conditional arm")
        };
        assert!(else_branch.is_none());
        assert_eq!(else_if_branches.len(), 1);
        assert!(matches!(
            branch_tail(then_branch).kind,
            ExprKind::Begin { .. }
        ));
        formatted.push(format_tree(&parsed.tree));
    }
    assert_eq!(formatted[0], formatted[1]);
}

#[test]
fn omitted_else_does_not_accept_empty_written_branches_or_missing_boundaries() {
    for (expression, diagnostic) in [
        ("if true\nend", "parse.if_branch"),
        ("if true\n# comment only\nend", "parse.if_branch"),
        ("if true\n()\nelse if false\nend", "parse.if_branch"),
        (
            "if true\n()\nelse\n# empty fallback\nend",
            "parse.if_branch",
        ),
        ("if\n()\nend", "parse.if_condition"),
        ("if true\n()\nelse if\n()\nend", "parse.if_condition"),
        ("if true\n()", "parse.if_missing_end"),
    ] {
        let source = SourceFile::new(
            "invalid.veln",
            format!(
                "fn broken()\n{expression}\n{}\nfn following() -> ()\n()\nend\n",
                if diagnostic == "parse.if_missing_end" {
                    ""
                } else {
                    "end"
                }
            ),
        );
        let parsed = parse(&source);
        assert!(
            parsed.diagnostics.iter().any(|d| d.id == diagnostic),
            "{expression}: {:#?}",
            parsed.diagnostics
        );
        assert!(parsed.tree.items.iter().any(|item| matches!(item, SyntaxItem::Function(f) if f.name.as_deref() == Some("following"))), "{expression}: {:#?}", parsed.diagnostics);
        assert_eq!(
            parsed.tree.lossless_tokens().count(),
            lex(&source).tokens.len()
        );
    }
}

#[test]
fn missing_if_end_in_match_preserves_following_arm_and_declaration() {
    for branch in [" ()\n", ""] {
        let source = SourceFile::new(
            "recovery.veln",
            format!(
                "fn broken() -> ()\n match 0\n 0 => if true\n{branch} 1 => ()\n end\nend\nfn following() -> ()\n ()\nend\n"
            ),
        );
        let parsed = parse(&source);
        assert!(
            parsed
                .diagnostics
                .iter()
                .any(|d| d.id == "parse.if_missing_end")
        );
        assert_eq!(
            parsed.diagnostics.iter().any(|d| d.id == "parse.if_branch"),
            branch.is_empty()
        );
        let BodyLine::Expr { expr, .. } = &first_function(&parsed).body[0] else {
            panic!("expected expression")
        };
        let ExprKind::Match { arms, .. } = &expr.kind else {
            panic!("expected match")
        };
        assert_eq!(arms.len(), 2, "{:#?}", parsed.diagnostics);
        assert!(parsed.tree.items.iter().any(|item| matches!(item, SyntaxItem::Function(f) if f.name.as_deref() == Some("following"))), "{:#?}", parsed.diagnostics);
        assert_eq!(
            parsed.tree.lossless_tokens().count(),
            lex(&source).tokens.len()
        );
    }
}

fn branch_tail(expr: &Expr) -> &Expr {
    let ExprKind::BranchBody { body, .. } = &expr.kind else {
        panic!("expected branch body")
    };
    let Some(BodyLine::Expr { expr, .. }) = body.last() else {
        panic!("expected branch result")
    };
    expr
}
