use super::*;

const PAIRED: &str = include_str!(
    "../../../../../docs/specification/source-surface-fixtures/accepted/paired-defer.veln"
);

#[test]
fn paired_defer_selects_by_logical_newline_and_preserves_spans_and_tokens() {
    let parsed = parse(&SourceFile::new("paired.veln", PAIRED));
    assert!(parsed.diagnostics.is_empty(), "{:#?}", parsed.diagnostics);
    let function = first_function(&parsed);
    assert_eq!(function.body.len(), 4);
    let BodyLine::Defer {
        form,
        body,
        block_span,
        keyword_span,
        ..
    } = &function.body[0]
    else {
        panic!("short defer");
    };
    assert_eq!(*form, DeferForm::Expression);
    assert_eq!(body.len(), 1);
    assert_eq!(
        &PAIRED[keyword_span.start.offset..keyword_span.end.offset],
        "defer"
    );
    assert_eq!(
        &PAIRED[block_span.start.offset..block_span.end.offset],
        "call(\n  1,\n  2\n )"
    );
    assert!(
        matches!(&function.body[1], BodyLine::Defer { form: DeferForm::Block, body, .. } if body.is_empty())
    );
    let BodyLine::Expr { expr, .. } = &function.body[2] else {
        panic!("begin line")
    };
    let ExprKind::Begin { body, .. } = &expr.kind else {
        panic!("begin expression")
    };
    assert_eq!(
        body.len(),
        4,
        "short forms must not consume subsequent statements"
    );
    for line in &body[..3] {
        assert!(
            matches!(line, BodyLine::Defer { form: DeferForm::Expression, body, .. } if body.len() == 1)
        );
    }
    assert_eq!(
        parsed
            .tree
            .lossless_tokens()
            .filter(|t| t.kind != TokenKind::Eof)
            .map(|t| t.text.as_str())
            .collect::<String>(),
        PAIRED
    );
    assert_eq!(
        parsed
            .tree
            .descendant_nodes()
            .filter(|n| n.kind == SyntaxNodeKind::DeferStatement)
            .count(),
        5
    );
}

#[test]
fn paired_defer_is_independent_of_leading_indentation() {
    let flat = PAIRED
        .lines()
        .map(str::trim_start)
        .collect::<Vec<_>>()
        .join("\n")
        + "\n";
    let indented = parse(&SourceFile::new("paired.veln", PAIRED));
    let flattened = parse(&SourceFile::new("paired.veln", flat));
    assert!(
        flattened.diagnostics.is_empty(),
        "{:#?}",
        flattened.diagnostics
    );
    assert_eq!(format_tree(&indented.tree), format_tree(&flattened.tree));
}

#[test]
fn paired_defer_preserves_both_canonical_forms_and_comments() {
    let source = include_str!("../../../../../examples/specification/fmt/paired-defer/main.veln");
    let expected = include_str!(
        "../../../../../examples/specification/fmt/paired-defer/case-text/formatted.txt"
    );
    let parsed = parse(&SourceFile::new("paired.veln", source));
    assert!(parsed.diagnostics.is_empty(), "{:#?}", parsed.diagnostics);
    let formatted = format_tree(&parsed.tree);
    assert_eq!(formatted, expected);
    let reparsed = parse(&SourceFile::new("paired.veln", formatted.clone()));
    assert!(
        reparsed.diagnostics.is_empty(),
        "{:#?}",
        reparsed.diagnostics
    );
    assert_eq!(format_tree(&reparsed.tree), formatted);
}

#[test]
fn paired_defer_works_in_all_existing_direct_body_positions() {
    for (prefix, suffix) in [
        ("fn demo()\n", "end\n"),
        ("test demo()\n", "end\n"),
        ("fn demo()\n begin\n", " end\nend\n"),
        ("fn demo()\n handle\n", " with\n  probe()\n end\nend\n"),
        (
            "handler demo() for Probe\n value() => begin\n",
            " end\nend\n",
        ),
    ] {
        let text = format!("{prefix}defer call() # short\ndefer # block\nend\n()\n{suffix}");
        let parsed = parse(&SourceFile::new("paired.veln", text));
        assert!(parsed.diagnostics.is_empty(), "{:#?}", parsed.diagnostics);
        // Handled bodies retain lossless tokens without dedicated body nodes.
        if !prefix.contains("handle\n") {
            assert_eq!(
                parsed
                    .tree
                    .descendant_nodes()
                    .filter(|n| n.kind == SyntaxNodeKind::DeferStatement)
                    .count(),
                2,
                "{prefix}"
            );
        }
        let formatted = format_tree(&parsed.tree);
        assert!(formatted.contains("defer call()"), "{formatted}");
        assert!(formatted.contains("defer  # block"), "{formatted}");
    }
}

#[test]
fn malformed_short_defer_preserves_following_declarations_and_lossless_tokens() {
    for body in [
        "defer end\n",
        "defer let value = 1\n",
        "defer (\n",
        "defer begin\n ()\n",
        "defer if true\n ()\n",
        "defer match 1\n 1 => ()\n",
        "consume(defer ())\n",
    ] {
        let text = format!("fn broken()\n {body}end\nfn following()\n ()\nend\n");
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

#[test]
fn overdeep_recovery_counts_only_block_defer_delimiters() {
    let mut text = String::from("fn deep()\n");
    for _ in 0..140 {
        text.push_str("begin\ndefer ()\n");
    }
    text.push_str("()\n");
    for _ in 0..140 {
        text.push_str("end\n");
    }
    text.push_str("end\nfn following()\n ()\nend\n");
    let parsed = parse(&SourceFile::new("deep.veln", text));
    assert!(
        parsed
            .diagnostics
            .iter()
            .any(|d| d.id == "parse.cleanup_nesting_limit")
    );
    assert!(parsed.tree.items.iter().any(
        |item| matches!(item, SyntaxItem::Function(f) if f.name.as_deref() == Some("following"))
    ));
}

#[test]
fn short_defer_control_expression_comments_keep_their_headers_and_delimiters() {
    for (operand, canonical) in [
        (
            "if true # condition\n () # then\nelse # else\n () # fallback\nend # conditional end",
            "if true  # condition\n\t\t()  # then\n\telse  # else\n\t\t()  # fallback\n\tend  # conditional end",
        ),
        (
            "match 1 # match\n 1 => () # arm\n _ => () # fallback\nend # match end",
            "match 1  # match\n\t\t1 => ()  # arm\n\t\t_ => ()  # fallback\n\tend  # match end",
        ),
    ] {
        let source = format!("fn demo()\n defer {operand}\n () # next\nend\n");
        let parsed = parse(&SourceFile::new("paired.veln", source));
        assert!(parsed.diagnostics.is_empty(), "{:#?}", parsed.diagnostics);
        let formatted = format_tree(&parsed.tree);
        let expected = format!("fn demo()\n\tdefer {canonical}\n\t()  # next\nend\n");
        assert_eq!(formatted, expected);
        let reparsed = parse(&SourceFile::new("paired.veln", formatted.clone()));
        assert!(
            reparsed.diagnostics.is_empty(),
            "{:#?}",
            reparsed.diagnostics
        );
        assert_eq!(format_tree(&reparsed.tree), formatted);
    }
}
