use super::*;

#[test]
fn unmatched_generic_return_recovers_at_effects_after_a_function_argument() {
    let source = SourceFile::new(
        "main.veln",
        "fn broken() -> Result<fn(Int) -> Int, Error effects [db::Load]\n  Ok(identity)\nend\n",
    );

    let output = parse(&source);
    assert!(output.diagnostics.iter().any(|diagnostic| {
        diagnostic.id == "parse.variant_refinement_type"
            && diagnostic.message == "generic type arguments are missing a closing `>`"
    }));
    let function = first_function(&output);
    assert_eq!(
        function.return_type.as_deref(),
        Some("Result<fn(Int) -> Int, Error")
    );
    assert_eq!(function.effects.as_ref().unwrap(), &["db::Load"]);
}

#[test]
fn rejects_pipes_inside_nested_effect_lists() {
    let source = SourceFile::new(
        "main.veln",
        "fn invalid(callback: fn() -> () effects [Logging::Audit | Tracing::Span]) -> ()\n  ()\nend\n",
    );

    let output = parse(&source);
    let diagnostic = output
        .diagnostics
        .iter()
        .find(|diagnostic| {
            diagnostic.id == "parse.variant_refinement_type"
                && diagnostic.message
                    == "`|` must join complete ADT variant refinement alternatives"
        })
        .expect("a pipe in an effect list must remain invalid type syntax");
    let span = diagnostic.span.as_ref().expect("pipe diagnostic span");
    assert_eq!(&source.text()[span.start.offset..span.end.offset], "|");
    assert!(first_function(&output).params[0].ty_refinements.is_empty());
}

#[test]
fn rejects_malformed_variant_refinement_forms() {
    let cases = [
        "State::Ready |> State::Closed",
        "Connection::Connected | Int",
        "Int | Connection::Connected",
        "Connection::Connected |",
        "| Connection::Connected",
        "Connection::Connected || Connection::Closed",
        "Connection::",
        "::Connected",
        "Connection::Connected<Int> | Connection::Closed",
        "Result<>::Ok",
        "Result<Int> Ok",
        "Result<Int>>::Ok",
        "Result<Int>>::Ok | Result<Int>>::Err",
        "List<Connection::>",
        "{state: Connection::}",
        "fn(Connection::) -> ()",
        "State<, Int>::Ready",
        "State<Int,, Error>::Ready",
        "State<Int,>::Ready",
        "Result<Int>::Ok<Error>",
        "Result<Int>::Ok::Bad",
        "State::Ready>",
        "State::Ready>>",
    ];

    for annotation in cases {
        let source = SourceFile::new(
            "main.veln",
            format!("fn invalid(value: {annotation}) -> ()\n  ()\nend\n"),
        );
        let output = parse(&source);
        assert!(
            output
                .diagnostics
                .iter()
                .any(|diagnostic| diagnostic.id == "parse.variant_refinement_type"),
            "expected variant refinement diagnostic for `{annotation}`: {:#?}",
            output.diagnostics
        );
    }
}

#[test]
fn unmatched_generic_opener_recovers_before_the_next_function() {
    let source = SourceFile::new(
        "main.veln",
        concat!(
            "fn broken(value: Result<Int, Error::Ok) -> ()\n",
            "  ()\n",
            "end\n",
            "\n",
            "fn survivor() -> ()\n",
            "  ()\n",
            "end\n",
        ),
    );

    let output = parse(&source);
    let diagnostic = output
        .diagnostics
        .iter()
        .find(|diagnostic| {
            diagnostic.id == "parse.variant_refinement_type"
                && diagnostic.message == "generic type arguments are missing a closing `>`"
        })
        .expect("the unmatched generic opener should be diagnosed");
    let span = diagnostic
        .span
        .as_ref()
        .expect("the enclosing annotation boundary should be highlighted");
    assert_eq!(&source.text()[span.start.offset..span.end.offset], ")");

    assert_eq!(output.tree.items.len(), 2, "{:#?}", output.diagnostics);
    let SyntaxItem::Function(survivor) = &output.tree.items[1] else {
        panic!("expected the following item to remain a function");
    };
    assert_eq!(survivor.name.as_deref(), Some("survivor"));
}

#[test]
fn deeply_nested_unmatched_generic_openers_recover_at_one_boundary() {
    const DEPTH: usize = 4_096;
    let annotation = format!("{}State::Ready", "Layer<".repeat(DEPTH));
    let source = SourceFile::new(
        "main.veln",
        format!(
            "fn broken(value: {annotation}) -> ()\n  ()\nend\n\nfn survivor() -> ()\n  ()\nend\n"
        ),
    );

    let output = parse(&source);
    let missing_closer_diagnostics = output
        .diagnostics
        .iter()
        .filter(|diagnostic| {
            diagnostic.id == "parse.variant_refinement_type"
                && diagnostic.message == "generic type arguments are missing a closing `>`"
        })
        .count();
    assert_eq!(missing_closer_diagnostics, 1, "{:#?}", output.diagnostics);
    assert_eq!(output.tree.items.len(), 2, "{:#?}", output.diagnostics);
    let SyntaxItem::Function(survivor) = &output.tree.items[1] else {
        panic!("expected the following item to remain a function");
    };
    assert_eq!(survivor.name.as_deref(), Some("survivor"));
}

#[test]
fn unmatched_generic_opener_preserves_following_named_siblings() {
    let source = SourceFile::new(
        "main.veln",
        concat!(
            "fn flat(first: Result<Int, second: String, third: Bool) -> ()\n",
            "  ()\n",
            "end\n",
            "fn nested(first: Wrapper<Result<Int, second: String) -> ()\n",
            "  ()\n",
            "end\n",
            "type Payload\n",
            "  Broken(first: Result<Int, second: String)\n",
            "end\n",
        ),
    );

    let output = parse(&source);
    let functions = output
        .tree
        .items
        .iter()
        .filter_map(|item| match item {
            SyntaxItem::Function(function) => Some(function),
            _ => None,
        })
        .collect::<Vec<_>>();
    assert_eq!(functions[0].params.len(), 3, "{:#?}", output.diagnostics);
    assert_eq!(functions[0].params[1].name, "second");
    assert_eq!(functions[0].params[1].ty.as_deref(), Some("String"));
    assert_eq!(functions[1].params.len(), 2, "{:#?}", output.diagnostics);
    assert_eq!(functions[1].params[1].name, "second");

    let SyntaxItem::Type(payload) = &output.tree.items[2] else {
        panic!("expected type declaration");
    };
    assert_eq!(
        payload.variants[0].fields.len(),
        2,
        "{:#?}",
        output.diagnostics
    );
    assert_eq!(payload.variants[0].fields[1].name, "second");
    assert_eq!(payload.variants[0].fields[1].ty, "String");

    assert_eq!(
        output
            .diagnostics
            .iter()
            .filter(|diagnostic| {
                diagnostic.id == "parse.variant_refinement_type"
                    && diagnostic.message == "generic type arguments are missing a closing `>`"
            })
            .count(),
        3,
        "{:#?}",
        output.diagnostics
    );
}

#[test]
fn deeply_nested_unmatched_generic_openers_preserve_a_following_parameter() {
    const DEPTH: usize = 4_096;
    let annotation = format!("{}Int", "Layer<".repeat(DEPTH));
    let source = SourceFile::new(
        "main.veln",
        format!("fn broken(first: {annotation}, survivor: String) -> ()\n  ()\nend\n"),
    );

    let output = parse(&source);
    let function = first_function(&output);
    assert_eq!(function.params.len(), 2, "{:#?}", output.diagnostics);
    assert_eq!(function.params[1].name, "survivor");
    assert_eq!(function.params[1].ty.as_deref(), Some("String"));
    assert_eq!(
        output
            .diagnostics
            .iter()
            .filter(|diagnostic| diagnostic.id == "parse.variant_refinement_type")
            .count(),
        1,
        "{:#?}",
        output.diagnostics
    );
}

#[test]
fn rejects_text_adjacent_to_variant_refinements() {
    let cases = [
        ("State::Ready State::Closed", "State"),
        ("State::Ready | State::Closed Int", "Int"),
        ("Int State::Ready", "Int"),
        ("List<State::Ready Int>", "Int"),
        ("List<State::Ready> Int", "Int"),
        ("fn(State::Ready Int) -> State::Closed", "Int"),
        ("{state: State::Ready Int}", "Int"),
        ("{state: State::Ready} Int", "Int"),
    ];

    for (annotation, unexpected) in cases {
        let source = SourceFile::new(
            "main.veln",
            format!("fn invalid(value: {annotation}) -> ()\n  ()\nend\n"),
        );
        let output = parse(&source);
        let diagnostic = output
            .diagnostics
            .iter()
            .find(|diagnostic| {
                diagnostic.id == "parse.variant_refinement_type"
                    && diagnostic.message
                        == "variant refinement must be complete at its structural type position"
            })
            .unwrap_or_else(|| {
                panic!(
                    "expected adjacent-text diagnostic for `{annotation}`: {:#?}",
                    output.diagnostics
                )
            });
        let span = diagnostic.span.as_ref().expect("diagnostic span");
        assert_eq!(
            &source.text()[span.start.offset..span.end.offset],
            unexpected,
            "{annotation}"
        );
    }
}

#[test]
fn rejects_type_arguments_after_a_structurally_complete_generic_refinement() {
    let source = SourceFile::new(
        "main.veln",
        "fn invalid(value: State<Int>::Ready<Payload>) -> ()\n  ()\nend\n",
    );

    let output = parse(&source);
    assert!(output.diagnostics.iter().any(|diagnostic| {
        diagnostic.id == "parse.variant_refinement_type"
            && diagnostic.message
                == "variant refinement type arguments must precede the final `::Variant` segment"
    }));
}

#[test]
fn rejects_lowercase_final_variants_after_generic_adt_bases() {
    let cases = [
        "fn invalid(value: State::ready) -> ()\n  ()\nend\n",
        "fn invalid(value: protocol::State::ready) -> ()\n  ()\nend\n",
        "fn invalid(value: Result<Int, Error>::ok) -> ()\n  ()\nend\n",
        "fn invalid(value: protocol::Result<Int, Error>::error) -> ()\n  ()\nend\n",
        "fn invalid(value: State::ready | State::Closed) -> ()\n  ()\nend\n",
        "fn invalid(value: State) -> ()\n  sink<Result<Int, Error>::ok>(value)\nend\n",
    ];

    for text in cases {
        let source = SourceFile::new("main.veln", text);
        let output = parse(&source);
        let diagnostic = output
            .diagnostics
            .iter()
            .find(|diagnostic| diagnostic.id == "parse.variant_refinement_type")
            .unwrap_or_else(|| {
                panic!(
                    "expected lowercase final variant diagnostic: {:#?}",
                    output.diagnostics
                )
            });

        assert_eq!(
            diagnostic.message,
            "variant refinement final segment must start with an ASCII uppercase letter"
        );
        let span = diagnostic
            .span
            .as_ref()
            .expect("diagnostic should have a span");
        let written_name = &source.text()[span.start.offset..span.end.offset];
        assert!(
            matches!(written_name, "ready" | "ok" | "error"),
            "diagnostic should point at the lowercase final segment, got `{written_name}`"
        );

        let function = first_function(&output);
        let refinement = if text.contains("sink<") {
            let SyntaxItem::Function(function) = &output.tree.items[0] else {
                panic!("expected function");
            };
            let BodyLine::Expr { expr, .. } = &function.body[0] else {
                panic!("expected expression body line");
            };
            let ExprKind::Call { callee, .. } = &expr.kind else {
                panic!("expected call");
            };
            let ExprKind::TypeApply {
                type_arg_refinements,
                ..
            } = &callee.kind
            else {
                panic!("expected explicit type application");
            };
            &type_arg_refinements[0][0]
        } else {
            &function.params[0].ty_refinements[0]
        };
        let alternative = &refinement.alternatives[0];
        assert_eq!(alternative.variant, written_name);
        assert_eq!(alternative.variant_span, *span);
        if text.contains(" | ") {
            assert_eq!(
                refinement
                    .alternatives
                    .iter()
                    .map(|alternative| alternative.variant.as_str())
                    .collect::<Vec<_>>(),
                ["ready", "Closed"]
            );
            assert_eq!(refinement.pipe_spans.len(), 1);
            assert_eq!(
                output
                    .diagnostics
                    .iter()
                    .filter(|diagnostic| diagnostic.id == "parse.variant_refinement_type")
                    .count(),
                1,
                "{:#?}",
                output.diagnostics
            );
        }
    }
}

#[test]
fn rejects_invalid_final_initials_without_semantic_recovery() {
    let cases = [
        (
            "fn invalid(value: State::_ready) -> ()\n  ()\nend\n",
            "_ready",
        ),
        (
            "fn invalid(value: State::_Ready) -> ()\n  ()\nend\n",
            "_Ready",
        ),
        (
            "fn invalid(value: State<Int>::_ready) -> ()\n  ()\nend\n",
            "_ready",
        ),
        (
            "fn invalid(value: State<Int>::_Ready) -> ()\n  ()\nend\n",
            "_Ready",
        ),
    ];

    for (text, final_segment) in cases {
        let source = SourceFile::new("main.veln", text);
        let output = parse(&source);
        let diagnostic = output
            .diagnostics
            .iter()
            .find(|diagnostic| diagnostic.id == "parse.variant_refinement_type")
            .unwrap_or_else(|| {
                panic!(
                    "expected invalid-final diagnostic: {:#?}",
                    output.diagnostics
                )
            });

        assert_eq!(
            diagnostic.message,
            "variant refinement final segment must start with an ASCII uppercase letter"
        );
        assert!(!diagnostic.allows_semantic_analysis());
        let span = diagnostic.span.as_ref().expect("diagnostic span");
        assert_eq!(
            &source.text()[span.start.offset..span.end.offset],
            final_segment
        );
        assert!(first_function(&output).params[0].ty_refinements.is_empty());
    }
}

#[test]
fn rejects_the_first_refinement_beyond_the_lowering_and_wire_limit() {
    const DEPTH: usize = crate::MAX_VARIANT_REFINEMENT_NESTING + 1;
    let annotation = nested_annotation(DEPTH, "Layer<", "Leaf::Value", ">::Wrapped");
    let source = SourceFile::new(
        "main.veln",
        format!("fn nested(value: {annotation}) -> ()\n  ()\nend\n"),
    );

    let output = parse(&source);
    assert!(output.diagnostics.iter().any(|diagnostic| {
        diagnostic.id == "parse.variant_refinement_type"
            && diagnostic.message == "variant refinement types are nested too deeply"
    }));

    let function = first_function(&output);
    let mut refinements = function.params[0].ty_refinements.as_slice();
    let mut nesting = 0;
    while let Some(refinement) = refinements.first() {
        nesting += 1;
        refinements = refinement.alternatives[0]
            .type_arguments
            .first()
            .map_or(&[], |argument| argument.ty_refinements.as_slice());
    }
    assert_eq!(nesting, crate::MAX_VARIANT_REFINEMENT_NESTING + 1);
}
