use super::*;

#[test]
fn parses_variant_refinements_in_explicit_call_type_arguments() {
    let source = SourceFile::new(
        "main.veln",
        concat!(
            "fn invoke(value: State) -> ()\n",
            "  sink<State::Ready | State::Closed, Result<Int, Error>::Ok>(value)\n",
            "end\n",
        ),
    );
    let output = parse(&source);
    assert!(output.diagnostics.is_empty(), "{:#?}", output.diagnostics);
    let function = first_function(&output);
    let BodyLine::Expr { expr, .. } = &function.body[0] else {
        panic!("expected expression line");
    };
    let ExprKind::Call { callee, .. } = &expr.kind else {
        panic!("expected call");
    };
    let ExprKind::TypeApply {
        type_arg_paths,
        type_arg_refinements,
        ..
    } = &callee.kind
    else {
        panic!("expected explicit type application");
    };
    assert_eq!(type_arg_refinements.len(), 2);
    assert_eq!(type_arg_paths.len(), 2);
    assert_eq!(type_arg_paths[0][0].segments, ["State", "Ready"]);
    assert_eq!(
        type_arg_paths[1]
            .iter()
            .map(|path| path.segments.as_slice())
            .collect::<Vec<_>>(),
        [&["Int"][..], &["Error"][..]]
    );
    assert_eq!(type_arg_refinements[0][0].alternatives.len(), 2);
    assert_eq!(type_arg_refinements[1][0].alternatives[0].variant, "Ok");
    assert!(
        format_tree(&output.tree)
            .contains("sink<State::Ready | State::Closed, Result<Int, Error>::Ok>(value)")
    );
}

#[test]
fn explicit_call_type_argument_finalization_preserves_spans_and_diagnostics() {
    let source = SourceFile::new(
        "main.veln",
        concat!(
            "fn invoke(value: State) -> ()\n",
            "  sink<State::Ready | Int, Result<Int>::ok>(value)\n",
            "end\n",
        ),
    );
    let output = parse(&source);
    let function = first_function(&output);
    let BodyLine::Expr { expr, .. } = &function.body[0] else {
        panic!("expected expression line");
    };
    let ExprKind::Call { callee, .. } = &expr.kind else {
        panic!("expected call");
    };
    let ExprKind::TypeApply {
        type_args,
        type_arg_spans,
        ..
    } = &callee.kind
    else {
        panic!("expected explicit type application");
    };

    assert_eq!(type_args, &["State::Ready|Int", "Result<Int>::ok"]);
    assert_eq!(type_arg_spans.len(), 2);
    assert_eq!(
        &source.text()[type_arg_spans[0].start.offset..type_arg_spans[0].end.offset],
        "State::Ready | Int"
    );
    assert_eq!(
        &source.text()[type_arg_spans[1].start.offset..type_arg_spans[1].end.offset],
        "Result<Int>::ok"
    );

    let refinement_diagnostics = output
        .diagnostics
        .iter()
        .filter(|diagnostic| diagnostic.id == "parse.variant_refinement_type")
        .collect::<Vec<_>>();
    assert_eq!(refinement_diagnostics.len(), 2, "{:#?}", output.diagnostics);
    assert_eq!(
        refinement_diagnostics[0].message,
        "`|` must join complete ADT variant refinement alternatives"
    );
    assert_eq!(
        refinement_diagnostics[1].message,
        "variant refinement final segment must start with an ASCII uppercase letter"
    );
}

#[test]
fn explicit_call_type_arguments_distinguish_nested_and_surplus_fused_closers() {
    let valid = SourceFile::new(
        "main.veln",
        "fn invoke(value: State) -> ()\n  sink<List<State::Ready>>(value)\nend\n",
    );
    let valid_output = parse(&valid);
    assert!(
        valid_output.diagnostics.is_empty(),
        "{:#?}",
        valid_output.diagnostics
    );
    let valid_formatted = format_tree(&valid_output.tree);
    assert!(
        valid_formatted.contains("sink<List<State::Ready>>(value)"),
        "{valid_formatted}"
    );
    let valid_reparsed = parse(&SourceFile::new("main.veln", valid_formatted.clone()));
    assert!(
        valid_reparsed.diagnostics.is_empty(),
        "{:#?}",
        valid_reparsed.diagnostics
    );
    assert_eq!(format_tree(&valid_reparsed.tree), valid_formatted);

    let invalid = SourceFile::new(
        "main.veln",
        "fn invoke(value: State) -> ()\n  sink<State::Ready>>(value)\nend\n",
    );
    let invalid_output = parse(&invalid);
    let diagnostic = invalid_output
        .diagnostics
        .iter()
        .find(|diagnostic| diagnostic.id == "parse.variant_refinement_type")
        .expect("surplus fused closer should be rejected as refinement syntax");
    assert_eq!(
        diagnostic.message,
        "variant refinement has surplus closing angle brackets after its final variant name"
    );
    let span = diagnostic.span.as_ref().expect("diagnostic span");
    assert_eq!(&invalid.text()[span.start.offset..span.end.offset], ">");
    assert_eq!(span.start.offset, invalid.text().find(">>").unwrap() + 1);
}

#[test]
fn formatter_preserves_surplus_fused_call_type_argument_closer() {
    let source = SourceFile::new(
        "main.veln",
        "fn invoke(value: State) -> ()\n  sink<State::Ready>>(value)\nend\n",
    );
    let parsed = parse(&source);
    assert!(
        parsed
            .diagnostics
            .iter()
            .any(|diagnostic| diagnostic.id == "parse.variant_refinement_type")
    );

    let formatted = format_tree(&parsed.tree);
    assert!(
        formatted.contains("sink<State::Ready>>(value)"),
        "{formatted}"
    );
    let reparsed = parse(&SourceFile::new("main.veln", formatted.clone()));
    assert!(
        reparsed
            .diagnostics
            .iter()
            .any(|diagnostic| diagnostic.id == "parse.variant_refinement_type")
    );
    assert_eq!(format_tree(&reparsed.tree), formatted);
}

#[test]
fn formats_nested_refinement_unions_in_every_explicit_call_type_argument() {
    let source = SourceFile::new(
        "main.veln",
        concat!(
            "fn invoke(value: State) -> ()\n",
            "  sink<State::Ready|State::Closed, Result<State::Ready|State::Closed, Error>::Ok>(value)\n",
            "end\n",
        ),
    );
    let output = parse(&source);
    assert!(output.diagnostics.is_empty(), "{:#?}", output.diagnostics);

    let expected = concat!(
        "fn invoke(value: State) -> ()\n",
        "\tsink<State::Ready | State::Closed, Result<State::Ready | State::Closed, Error>::Ok>(value)\n",
        "end\n",
    );
    let formatted = format_tree(&output.tree);
    assert_eq!(formatted, expected);

    let reparsed = parse(&SourceFile::new("main.veln", formatted.clone()));
    assert!(
        reparsed.diagnostics.is_empty(),
        "{:#?}",
        reparsed.diagnostics
    );
    assert_eq!(format_tree(&reparsed.tree), formatted);
}
