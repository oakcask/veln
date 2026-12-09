use super::*;

mod explicit_calls;
mod formatting;
mod record_paths;
mod recovery;
mod scaling;

#[test]
fn parses_variant_refinements_across_nested_type_forms() {
    let source = SourceFile::new(
        "main.veln",
        concat!(
            "type Envelope\n",
            "  Wrapped(value: protocol::Result<List<domain::Item>, Wrapper<State::Ready | State::Closed>>::Ok | protocol::Result<List<Int>, DecodeError>::Err)\n",
            "end\n",
            "fn transition(state: protocol::Connection::Connected | protocol::Connection::Closed, nested: List<Connection::Connected | Connection::Closed>, callback: fn(Connection::Connected | Connection::Closed) -> Connection::Disconnected, record: {state: Connection::Connected | Connection::Closed}) -> Result<Int, DecodeError>::Ok\n",
            "  let current: Connection::Connected | Connection::Connected = state\n",
            "  current\n",
            "end\n",
        ),
    );

    let output = parse(&source);
    assert!(output.diagnostics.is_empty(), "{:#?}", output.diagnostics);

    let SyntaxItem::Type(envelope) = &output.tree.items[0] else {
        panic!("expected type declaration");
    };
    assert_nested_payload_union(&envelope.variants[0].fields[0].ty_refinements[0], &source);

    let SyntaxItem::Function(function) = &output.tree.items[1] else {
        panic!("expected function declaration");
    };
    assert_eq!(function.params[0].ty_refinements[0].alternatives.len(), 2);
    assert_eq!(function.params[1].ty_refinements[0].alternatives.len(), 2);
    assert_eq!(function.params[2].ty_refinements.len(), 2);
    assert_eq!(function.params[3].ty_refinements[0].alternatives.len(), 2);
    assert_eq!(
        function.params[3].ty_refinements[0].record_field_path,
        Some(RecordFieldPath {
            shared_prefix_len: 0,
            suffix: vec!["state".to_string()],
        })
    );
    assert!(
        function.params[1].ty_refinements[0]
            .record_field_path
            .is_none()
    );
    assert!(
        function.params[2].ty_refinements[0]
            .record_field_path
            .is_none()
    );
    assert_eq!(
        function.return_type_refinements[0].alternatives[0].variant,
        "Ok"
    );
    let BodyLine::Let {
        annotation_structure,
        ..
    } = &function.body[0]
    else {
        panic!("expected annotated let");
    };
    assert_eq!(
        annotation_structure.variant_refinements[0]
            .alternatives
            .len(),
        2
    );
    assert_eq!(
        annotation_structure.variant_refinements[0].alternatives[0].variant,
        "Connected"
    );
    assert_eq!(
        annotation_structure.variant_refinements[0].alternatives[1].variant,
        "Connected"
    );
}

#[test]
fn parses_test_results_and_handler_parameters_as_variant_refinements() {
    let source = SourceFile::new(
        "main.veln",
        concat!(
            "effect Transition\n",
            "  move(value: State) -> State\n",
            "end\n",
            "handler gate(state: State::Ready | State::Closed) for Transition\n",
            "  move(value) => value\n",
            "end\n",
            "test exact_result() -> Result<Int, Error>::Ok\n",
            "  Ok(1)\n",
            "end\n",
        ),
    );

    let output = parse(&source);
    assert!(output.diagnostics.is_empty(), "{:#?}", output.diagnostics);
    let SyntaxItem::Handler(handler) = &output.tree.items[1] else {
        panic!("expected handler declaration");
    };
    let handler_union = &handler.params[0].ty_refinements[0];
    assert_eq!(handler_union.alternatives.len(), 2);
    assert_eq!(handler_union.alternatives[0].variant, "Ready");
    assert_eq!(handler_union.alternatives[1].variant, "Closed");
    assert_eq!(
        &source.text()
            [handler_union.pipe_spans[0].start.offset..handler_union.pipe_spans[0].end.offset],
        "|"
    );

    let SyntaxItem::Function(test) = &output.tree.items[2] else {
        panic!("expected test declaration");
    };
    assert_eq!(test.kind, FunctionKind::Test);
    let result = &test.return_type_refinements[0].alternatives[0];
    assert_eq!(result.base.segments, ["Result"]);
    assert_eq!(result.type_arguments.len(), 2);
    assert_eq!(result.variant, "Ok");
    assert_eq!(
        &source.text()[result.variant_span.start.offset..result.variant_span.end.offset],
        "Ok"
    );
}

#[test]
fn preserves_qualified_generic_types_without_a_final_variant() {
    for annotation in [
        "Prelude::Option<Int>",
        "Alias::Container<Int>",
        "alias::Container<Int>",
        "domain::Alias::Container<Int>",
    ] {
        let source = SourceFile::new(
            "main.veln",
            format!("fn inspect(value: {annotation}) -> ()\n  ()\nend\n"),
        );

        let output = parse(&source);
        assert!(
            output.diagnostics.is_empty(),
            "qualified generic type `{annotation}` should remain parseable: {:#?}",
            output.diagnostics
        );
        assert!(first_function(&output).params[0].ty_refinements.is_empty());
    }
}

#[test]
fn excludes_qualified_effect_paths_from_variant_refinements() {
    let source = SourceFile::new(
        "main.veln",
        "fn inspect(callback: fn() -> () effects [Logging::Audit]) -> ()\n  ()\nend\n",
    );

    let output = parse(&source);
    assert!(output.diagnostics.is_empty(), "{:#?}", output.diagnostics);
    assert!(
        first_function(&output).params[0].ty_refinements.is_empty(),
        "effect paths must not become variant refinement nodes"
    );
}

#[test]
fn preserves_nested_effectful_function_types_in_return_refinements() {
    let source = SourceFile::new(
        "main.veln",
        "fn load() -> Result<fn(Int) -> Int effects [io::Read], Error>::Ok effects [db::Load]\n  Ok(identity)\nend\n",
    );

    let output = parse(&source);
    assert!(output.diagnostics.is_empty(), "{:#?}", output.diagnostics);
    let function = first_function(&output);
    assert_eq!(
        function.return_type.as_deref(),
        Some("Result<fn(Int) -> Int effects [io::Read], Error>::Ok")
    );
    assert_eq!(function.effects.as_ref().unwrap(), &["db::Load"]);
    let result = &function.return_type_refinements[0].alternatives[0];
    assert_eq!(result.base.segments, ["Result"]);
    assert_eq!(result.variant, "Ok");
    assert_eq!(
        result.type_arguments[0].ty_fragments,
        ["fn(Int) -> Int effects [io::Read]"]
    );
    assert_eq!(
        result.type_arguments[0]
            .ty_paths
            .iter()
            .map(|path| path.segments.as_slice())
            .collect::<Vec<_>>(),
        [&["Int"][..], &["Int"][..]]
    );

    let formatted = format_tree(&output.tree);
    assert!(formatted.contains(
        "fn load() -> Result<fn(Int) -> Int effects [io::Read], Error>::Ok effects [db::Load]\n"
    ));
    let reparsed = parse(&SourceFile::new("main.veln", formatted.clone()));
    assert!(
        reparsed.diagnostics.is_empty(),
        "{:#?}",
        reparsed.diagnostics
    );
    assert_eq!(format_tree(&reparsed.tree), formatted);
}

#[test]
fn preserves_generic_refinements_with_lowercase_base_leaves_for_semantic_recovery() {
    let source = SourceFile::new(
        "main.veln",
        "fn invalid(value: genericEmpty<Int>::missing) -> ()\n  ()\nend\n",
    );
    let output = parse(&source);

    let refinement = &first_function(&output).params[0].ty_refinements[0];
    let alternative = &refinement.alternatives[0];
    assert_eq!(alternative.base.segments, ["genericEmpty"]);
    assert_eq!(alternative.type_arguments.len(), 1);
    assert_eq!(alternative.type_arguments[0].ty_fragments, ["Int"]);
    assert_eq!(alternative.variant, "missing");
    assert_eq!(
        &source.text()[alternative.type_arguments[0].span.start.offset
            ..alternative.type_arguments[0].span.end.offset],
        "Int"
    );
    assert_eq!(
        &source.text()[alternative.span.start.offset..alternative.span.end.offset],
        "genericEmpty<Int>::missing"
    );
    assert_eq!(alternative.span, refinement.span);
    let diagnostic = output
        .diagnostics
        .iter()
        .find(|diagnostic| diagnostic.id == "parse.variant_refinement_type")
        .expect("lowercase final remains a recoverable parse failure");
    assert!(diagnostic.allows_semantic_analysis());
    assert_eq!(diagnostic.span.as_ref(), Some(&alternative.variant_span));
    assert_eq!(
        &source.text()[alternative.variant_span.start.offset..alternative.variant_span.end.offset],
        "missing"
    );
    assert_eq!(
        &source.text()[alternative.base.segment_spans[0].start.offset
            ..alternative.base.segment_spans[0].end.offset],
        "genericEmpty"
    );
}

#[test]
fn preserves_combined_lowercase_refinement_candidates_without_reclassifying_them() {
    let source = SourceFile::new(
        "main.veln",
        concat!(
            "fn latent(value: state::ready) -> ()\n  ()\nend\n",
            "fn generic(value: genericState<Int>::ready) -> ()\n  ()\nend\n",
        ),
    );
    let output = parse(&source);

    let latent = &first_function(&output).params[0];
    assert_eq!(latent.ty_paths[0].segments, ["state", "ready"]);
    let latent_alternative = &latent.ty_refinements[0].alternatives[0];
    assert_eq!(latent_alternative.base.segments, ["state"]);
    assert_eq!(latent_alternative.variant, "ready");
    assert!(
        output.diagnostics.iter().all(|diagnostic| {
            diagnostic.span.as_ref() != Some(&latent_alternative.variant_span)
        }),
        "a non-generic candidate remains resolution-dependent: {:#?}",
        output.diagnostics
    );

    let SyntaxItem::Function(generic) = &output.tree.items[1] else {
        panic!("expected generic function");
    };
    let generic_alternative = &generic.params[0].ty_refinements[0].alternatives[0];
    assert_eq!(generic_alternative.base.segments, ["genericState"]);
    assert_eq!(generic_alternative.variant, "ready");
    assert!(output.diagnostics.iter().any(|diagnostic| {
        diagnostic.id == "parse.variant_refinement_type"
            && diagnostic.span.as_ref() == Some(&generic_alternative.variant_span)
    }));
}

fn nested_annotation(depth: usize, opening: &str, leaf: &str, closing: &str) -> String {
    let mut annotation =
        String::with_capacity(depth * (opening.len() + closing.len()) + leaf.len());
    for _ in 0..depth {
        annotation.push_str(opening);
    }
    annotation.push_str(leaf);
    for _ in 0..depth {
        annotation.push_str(closing);
    }
    annotation
}

#[test]
fn parses_exact_fused_generic_closers_before_a_variant() {
    let source = SourceFile::new(
        "main.veln",
        "fn exact(value: Result<List<Int>>::Ok) -> ()\n  ()\nend\n",
    );

    let output = parse(&source);
    assert!(output.diagnostics.is_empty(), "{:#?}", output.diagnostics);
    let alternative = &first_function(&output).params[0].ty_refinements[0].alternatives[0];
    assert_eq!(alternative.base.segments, ["Result"]);
    assert_eq!(alternative.type_arguments.len(), 1);
    assert_eq!(
        &source.text()[alternative.type_arguments[0].span.start.offset
            ..alternative.type_arguments[0].span.end.offset],
        "List<Int>"
    );
}

fn assert_nested_payload_union(payload_union: &VariantRefinementType, source: &SourceFile) {
    assert_eq!(payload_union.alternatives.len(), 2);
    let ok = &payload_union.alternatives[0];
    assert_eq!(ok.base.segments, ["protocol", "Result"]);
    assert_eq!(ok.type_arguments.len(), 2);
    assert_eq!(ok.type_arguments[0].ty_fragments, ["List<domain::Item>"]);
    assert_eq!(ok.type_arguments[0].ty_paths[0].segments, ["List"]);
    assert_eq!(ok.type_arguments[0].ty_paths[0].type_argument_count, 1);
    assert_eq!(
        ok.type_arguments[0].ty_paths[1].segments,
        ["domain", "Item"]
    );
    assert_eq!(ok.type_arguments[1].ty_fragments, ["Wrapper<", ">"]);
    assert_eq!(ok.type_arguments[1].ty_refinements.len(), 1);
    assert_eq!(
        ok.type_arguments[1].ty_refinements[0].alternatives[0].variant,
        "Ready"
    );
    assert_eq!(
        ok.type_arguments[1].ty_refinements[0].alternatives[1].variant,
        "Closed"
    );
    assert_eq!(ok.variant, "Ok");
    assert_eq!(
        &source.text()[ok.variant_span.start.offset..ok.variant_span.end.offset],
        "Ok"
    );
    assert_eq!(
        &source.text()
            [payload_union.pipe_spans[0].start.offset..payload_union.pipe_spans[0].end.offset],
        "|"
    );
}
