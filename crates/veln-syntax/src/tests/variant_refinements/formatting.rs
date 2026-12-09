use super::*;

#[test]
fn malformed_pipeline_separator_is_preserved_by_repeated_formatting() {
    let source = SourceFile::new(
        "main.veln",
        "fn invalid(value: State::Ready|>State::Closed) -> ()\n  ()\nend\n",
    );
    let parsed = parse(&source);
    let diagnostic = parsed
        .diagnostics
        .iter()
        .find(|diagnostic| diagnostic.id == "parse.variant_refinement_type")
        .expect("pipeline separator should be rejected as refinement syntax");
    assert_eq!(
        diagnostic.message,
        "`|>` cannot separate ADT variant refinement alternatives"
    );
    let span = diagnostic.span.as_ref().expect("diagnostic span");
    assert_eq!(&source.text()[span.start.offset..span.end.offset], "|>");

    let formatted = format_tree(&parsed.tree);
    assert!(
        formatted.contains("State::Ready |> State::Closed")
            && !formatted.contains("State::Ready | > State::Closed"),
        "{formatted}"
    );
    let reparsed = parse(&SourceFile::new("main.veln", formatted.clone()));
    assert_eq!(format_tree(&reparsed.tree), formatted);
}

#[test]
fn formatter_uses_structured_refinements_instead_of_display_text() {
    let source = SourceFile::new(
        "main.veln",
        "fn transition(state: State::Ready|State::Closed) -> ()\n  ()\nend\n",
    );
    let mut parsed = parse(&source);
    let SyntaxItem::Function(function) = &mut parsed.tree.items[0] else {
        panic!("expected function declaration");
    };
    function.params[0].ty_refinements[0].alternatives[0].variant = "ChangedInStructure".to_string();

    let formatted = format_tree(&parsed.tree);
    assert!(formatted.contains("State::ChangedInStructure | State::Closed"));
    assert!(!formatted.contains("State::Ready"));

    assert_eq!(canonical_type_text("State::Ready|Int"), "State::Ready|Int");
    assert_eq!(
        canonical_type_text("State::Ready|>State::Closed"),
        "State::Ready|>State::Closed"
    );
}

#[test]
fn documentation_canonicalizes_complete_types_around_structured_refinements() {
    let source = SourceFile::new(
        "main.veln",
        concat!(
            "type State\n",
            "  Ready\n",
            "  Closed\n",
            "end\n",
            "type Envelope\n",
            "  Live(value: Bundle<Unit, State::Ready, State::Ready, Unit>)\n",
            "end\n",
            "fn mixed(value: Bundle<Unit, State::Ready, State::Ready, Unit>) -> Unit\n",
            "  ()\n",
            "end\n",
        ),
    );
    let parsed = parse(&source);
    assert!(parsed.diagnostics.is_empty(), "{:#?}", parsed.diagnostics);

    let SyntaxItem::Type(envelope) = &parsed.tree.items[1] else {
        panic!("expected envelope type declaration");
    };
    assert_eq!(
        declaration_variant_signature_from_source(&envelope.variants[0], &source),
        "Live { value: Bundle<(), State::Ready, State::Ready, ()> }"
    );

    let SyntaxItem::Function(function) = &parsed.tree.items[2] else {
        panic!("expected mixed function declaration");
    };
    assert_eq!(
        declaration_function_signature_from_source(function, false, &source),
        "fn mixed(value: Bundle<(), State::Ready, State::Ready, ()>) -> ()"
    );
}

#[test]
fn formats_variant_unions_idempotently_without_reordering_or_deduplicating() {
    let source = SourceFile::new(
        "main.veln",
        concat!(
            "fn preserve(value: Alias::Ready|protocol::State::Closed |Alias::Ready) -> List<State::Open| State::Closed>\n",
            "  let nested: {callback: fn(State::Open|State::Closed) -> State::Open} = value\n",
            "  nested\n",
            "end\n",
        ),
    );
    let parsed = parse(&source);
    assert!(parsed.diagnostics.is_empty(), "{:#?}", parsed.diagnostics);

    let formatted = format_tree(&parsed.tree);
    assert!(formatted.contains("Alias::Ready | protocol::State::Closed | Alias::Ready"));
    assert!(formatted.contains("List<State::Open | State::Closed>"));
    assert!(formatted.contains("fn(State::Open | State::Closed) -> State::Open"));

    let reparsed = parse(&SourceFile::new("main.veln", formatted.clone()));
    assert!(
        reparsed.diagnostics.is_empty(),
        "{:#?}",
        reparsed.diagnostics
    );
    assert_eq!(format_tree(&reparsed.tree), formatted);
}

#[test]
fn formats_nested_generic_arguments_consistently_at_refinement_boundaries() {
    let source = SourceFile::new(
        "main.veln",
        concat!(
            "fn compare(ordinary: Result< List < Int > , Error >, refined: Result< List < Int > , Error >::Ok, rest: ...Result< List < Int > , Error >::Err) -> ()\n",
            "  ()\n",
            "end\n",
        ),
    );
    let parsed = parse(&source);
    assert!(parsed.diagnostics.is_empty(), "{:#?}", parsed.diagnostics);
    assert!(first_function(&parsed).params[2].is_variadic);
    assert_eq!(first_function(&parsed).params[2].ty_refinements.len(), 1);

    let formatted = format_tree(&parsed.tree);
    assert_eq!(
        formatted,
        concat!(
            "fn compare(ordinary: Result<List<Int>, Error>, refined: Result<List<Int>, Error>::Ok, rest: ...Result<List<Int>, Error>::Err) -> ()\n",
            "\t()\n",
            "end\n",
        )
    );

    let reparsed = parse(&SourceFile::new("main.veln", formatted.clone()));
    assert!(
        reparsed.diagnostics.is_empty(),
        "{:#?}",
        reparsed.diagnostics
    );
    assert_eq!(format_tree(&reparsed.tree), formatted);
}

#[test]
fn formats_nested_generic_fragments_without_discarding_malformed_type_text() {
    let source = SourceFile::new(
        "main.veln",
        "fn malformed(value: Result< List < State::ready > , Error >::Ok) -> ()\n  ()\nend\n",
    );
    let parsed = parse(&source);
    assert!(parsed.diagnostics.iter().any(|diagnostic| {
        diagnostic.id == "parse.variant_refinement_type"
            && diagnostic.message
                == "variant refinement final segment must start with an ASCII uppercase letter"
    }));

    let formatted = format_tree(&parsed.tree);
    assert!(
        formatted.contains("Result<List<State::ready>, Error>::Ok"),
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
