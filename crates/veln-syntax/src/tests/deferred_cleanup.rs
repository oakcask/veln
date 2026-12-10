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

mod annotation_paths;
mod control_flow_recovery;
mod declaration_boundaries;
mod formatting;
mod lossless_begins;
mod multiline_operands;
mod scaling;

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
        form: DeferForm::Block,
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

mod paired_forms;

#[test]
fn begin_header_at_eof_reports_missing_newline_and_end() {
    let input = "fn broken()\nbegin";
    let source = SourceFile::new("eof.veln", input);
    let parsed = parse(&source);
    for id in ["parse.expected_newline", "parse.begin_missing_end"] {
        let diagnostic = parsed
            .diagnostics
            .iter()
            .find(|d| d.id == id)
            .unwrap_or_else(|| panic!("missing {id}: {:#?}", parsed.diagnostics));
        let span = diagnostic.span.as_ref().expect("EOF diagnostic span");
        assert_eq!(span.start.offset, input.len());
        assert_eq!(span.end.offset, input.len());
    }
    assert_eq!(
        parsed.tree.lossless_tokens().cloned().collect::<Vec<_>>(),
        lex(&source).tokens
    );
}

#[test]
fn block_function_annotations_do_not_classify_effect_labels_as_type_paths() {
    // Keep the real qualified payload path while excluding qualified labels
    // and row tails from metadata consumed by semantic annotation validation.
    let source = SourceFile::new(
        "cleanup.veln",
        "fn wrapper() -> ()\n begin\n let cb: fn(api::Input) -> api::Output effects [signals::Ask, ...E] = callback\n ()\n end\nend\n",
    );
    let output = parse(&source);
    assert!(output.diagnostics.is_empty(), "{:#?}", output.diagnostics);
    let BodyLine::Expr { expr, .. } = &first_function(&output).body[0] else {
        panic!()
    };
    let ExprKind::Begin { body, .. } = &expr.kind else {
        panic!()
    };
    let BodyLine::Let {
        annotation_structure,
        ..
    } = &body[0]
    else {
        panic!()
    };
    assert_eq!(
        annotation_structure
            .paths
            .iter()
            .map(|p| p.segments.join("::"))
            .collect::<Vec<_>>(),
        ["api::Input", "api::Output"]
    );
    assert!(annotation_structure.variant_refinements.is_empty());
}
