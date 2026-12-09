use super::*;

#[test]
fn surface_wire_preserves_interleaved_source_and_generated_origin_paths() {
    let mut module = lower_source("fn first() -> Int\n  1\nend\n");
    let other = SourceFile::new("other.veln", "fn second() -> Int\n  2\nend\n");
    module
        .functions
        .extend(lower_surface_ast(&parse(&other).tree).functions);
    let origin = std::sync::Arc::new(veln_source::GeneratedSpanOrigin::new(
        Some(veln_source::SourcePath::new("origin.veln")),
        Some(module.functions[0].span.start),
        Some(module.functions[0].span.end),
    ));
    for function in &mut module.functions {
        function.span.generated_origin = Some(origin.clone());
    }

    let encoded = encode_surface_module(&module);
    let decoded = decode_surface_module(&encoded).expect("mixed paths should decode");
    assert_eq!(encode_surface_module(&decoded), encoded);
    for (expected, actual) in module.functions.iter().zip(&decoded.functions) {
        assert_eq!(actual.span, expected.span);
        assert_eq!(actual.body[0].span, expected.body[0].span);
    }
    assert_ne!(
        decoded.functions[0].span.file,
        decoded.functions[1].span.file
    );
    assert_eq!(
        decoded.functions[0].span.original_path(),
        decoded.functions[1].span.original_path()
    );
}

#[test]
fn surface_wire_rejects_the_previous_layout_header() {
    let mut encoded = encode_surface_module(&lower_source("fn main() -> ()\n  ()\nend\n"));
    assert_eq!(&encoded[..9], b"VLNAST33\n");
    encoded.splice(..9, b"VLNAST32\n".iter().copied());

    let error =
        decode_surface_module(&encoded).expect_err("previous wire layout should be rejected");
    assert_eq!(error, "invalid surface module wire header");
}

#[test]
fn surface_wire_preserves_function_type_binders() {
    let module = lower_source("fn identity<T, U>(first: T, second: U) -> T\n  first\nend\n");
    let encoded = encode_surface_module(&module);
    let decoded = decode_surface_module(&encoded).expect("wire round trip should decode");
    let binders = &decoded.functions[0].type_binders;
    assert_eq!(
        binders
            .iter()
            .map(|binder| binder.name.as_str())
            .collect::<Vec<_>>(),
        ["T", "U"]
    );
    assert_eq!(binders[0].span.start.column, 13);
    assert_eq!(binders[1].span.start.column, 16);
}

#[test]
fn surface_wire_preserves_schema_validate_expression() {
    let module = lower_source(
        "fn check(value: {state: State}, offset: ByteOffset) -> ()\n  validate Packet from value at offset\nend\n",
    );
    let encoded = encode_surface_module(&module);
    let decoded = decode_surface_module(&encoded).expect("wire round trip should decode");
    assert_eq!(encode_surface_module(&decoded), encoded);
    let BodyLineKind::Expr { expr } = &decoded.functions[0].body[0].kind else {
        panic!("expected expression body line");
    };
    let ExprKind::SchemaValidate {
        schema,
        schema_spans,
        ..
    } = &expr.kind
    else {
        panic!("expected schema validation expression");
    };
    assert_eq!(schema, &["Packet"]);
    assert_eq!(schema_spans.len(), 1);
    assert_eq!(
        (schema_spans[0].start.column, schema_spans[0].end.column),
        (12, 18)
    );
}

#[test]
fn surface_wire_preserves_explicit_import_alias_provenance() {
    let module = lower_source("use transport::net as wire from \"std\"\n");
    let use_decl = &module.uses[0];
    assert_eq!(use_decl.written_name, "transport::net");
    assert_eq!(use_decl.alias, "wire");
    assert!(use_decl.has_explicit_alias());

    let encoded = encode_surface_module(&module);
    let decoded = decode_surface_module(&encoded).expect("wire round trip should decode");
    assert_eq!(decoded.uses[0].written_name, "transport::net");
    assert_eq!(decoded.uses[0].alias, "wire");
    assert!(decoded.uses[0].has_explicit_alias());
    assert_eq!(encode_surface_module(&decoded), encoded);
}

#[test]
fn surface_wire_preserves_recovered_import_alias_provenance() {
    for (source, expected_alias, expected_package) in [
        ("use a as from \"pkg\"\n", None, Some("pkg")),
        ("use a as b::c\n", Some("b"), None),
        ("use a as b as c\n", Some("b"), None),
    ] {
        let module = lower_source_allowing_diagnostics(source);
        let use_decl = &module.uses[0];
        assert_eq!(use_decl.written_name, "a", "{source:?}");
        assert_eq!(use_decl.name_spans.len(), 1, "{source:?}");
        assert_eq!(
            use_decl
                .alias_span
                .as_ref()
                .map(|_| use_decl.alias.as_str()),
            expected_alias,
            "{source:?}"
        );
        if expected_alias.is_none() {
            assert!(use_decl.alias.is_empty(), "{source:?}");
        }
        assert_eq!(use_decl.package.as_deref(), expected_package, "{source:?}");
        assert_eq!(
            use_decl.package_span.is_some(),
            expected_package.is_some(),
            "{source:?}"
        );
        assert_eq!(
            (use_decl.span.start.line, use_decl.span.start.column),
            (1, 1)
        );
        assert_eq!((use_decl.span.end.line, use_decl.span.end.column), (2, 1));
        assert!(use_decl.recovered, "{source:?}");

        let encoded = encode_surface_module(&module);
        let decoded = decode_surface_module(&encoded).expect("wire round trip should decode");
        let decoded_use = &decoded.uses[0];
        assert_eq!(decoded_use.written_name, use_decl.written_name);
        assert_eq!(decoded_use.name_spans, use_decl.name_spans);
        assert_eq!(decoded_use.alias, use_decl.alias);
        assert_eq!(decoded_use.alias_span, use_decl.alias_span);
        assert_eq!(decoded_use.package, use_decl.package);
        assert_eq!(decoded_use.package_span, use_decl.package_span);
        assert_eq!(decoded_use.span, use_decl.span);
        assert_eq!(decoded_use.recovered, use_decl.recovered);
        assert_eq!(encode_surface_module(&decoded), encoded);
    }
}

#[test]
fn surface_wire_preserves_remainder_token_source_coordinates() {
    let source = concat!(
        "fn checked() -> Int\n",
        "require (2*true) % 3 == 0\n",
        "  let result: Int = _value satisfy candidate => candidate % (2    *    true) == 0\n",
        "  result\n",
        "end\n",
    );
    let module = lower_source(source);
    let encoded = encode_surface_module(&module);
    let decoded = decode_surface_module(&encoded).expect("wire round trip should decode");
    let function = &decoded.functions[0];
    let contract_true = source.find("true").expect("contract leaf");
    assert!(function.contracts[0].predicate_tokens.iter().any(|token| {
        token.source_span.start.offset == contract_true
            && token.source_span.end.offset == contract_true + 4
    }));
    let BodyLineKind::Let { expr, .. } = &function.body[0].kind else {
        panic!("expected satisfy let binding");
    };
    let ExprKind::Hole {
        satisfy: Some(satisfy),
        ..
    } = &expr.kind
    else {
        panic!("expected satisfy hole");
    };
    let satisfy_true = source.rfind("true").expect("satisfy leaf");
    assert!(satisfy.predicate_tokens.iter().any(|token| {
        token.source_span.start.offset == satisfy_true
            && token.source_span.end.offset == satisfy_true + 4
    }));
    assert_eq!(encode_surface_module(&decoded), encoded);
}

#[test]
fn surface_wire_round_trip_preserves_expression_families() {
    let sources = [
        concat!(
            "fn build(input: Int) -> ()\n",
            "  let data = {answer: [1, 2.5, -input?], check: _value satisfy candidate => candidate > 0}\n",
            "  let lookup = {\"one\": 1, \"two\": 2}\n",
            "  data.answer |> sink<String>(\"ok\", ())\n",
            "end\n",
        ),
        concat!(
            "schema Header\n",
            "  format binary\n",
            "  length: UInt8\n",
            "end\n",
            "fn decode_header(view: ByteView, base: ByteOffset) -> DecodeStep<{length: Int}>\n",
            "  decode Header from view at base\n",
            "end\n",
            "fn encode_header(packet: {length: Int}) -> Result<ByteChunk, EncodeError>\n",
            "  encode Header from packet\n",
            "end\n",
        ),
        concat!(
            "effect Ask\n",
            "  value() -> Int\n",
            "end\n",
            "fn handled() -> Int\n",
            "  handle perform Ask::value() with ask(41)\n",
            "end\n",
        ),
        concat!(
            "fn choose(first: Bool, second: Bool) -> Int\n",
            "  if first\n",
            "    match second\n",
            "      true => 1\n",
            "      false => 2\n",
            "    end\n",
            "  else if second\n",
            "    3\n",
            "  else\n",
            "    4\n",
            "  end\n",
            "end\n",
        ),
        concat!(
            "fn parse() -> Int\n",
            "  1\n",
            "end\n",
            "pub fn Exposed = api::Parse\n",
            "pub type Alias = api::_item\n",
            "pub schema Packet = api::packet\n",
        ),
        concat!(
            "fn cleanup() -> Int\n",
            "  let resource = 1\n",
            "  defer\n",
            "    ()\n",
            "  end\n",
            "  begin\n",
            "    let value = resource + 1\n",
            "    value\n",
            "  end\n",
            "end\n",
        ),
        concat!(
            "fn remainder(value: Int) -> Int\n",
            "require value %     3 == 1\n",
            "  let result: Int = _value satisfy candidate => candidate %     2 == 0\n",
            "  result\n",
            "end\n",
        ),
    ];

    for source in sources {
        let module = lower_source(source);
        let encoded = encode_surface_module(&module);
        let decoded = decode_surface_module(&encoded).expect("wire round trip should decode");
        assert_eq!(encode_surface_module(&decoded), encoded);
    }
}

#[test]
fn surface_wire_round_trip_preserves_callsite_modifier_span() {
    let module = lower_source("fn located() -> SourceLocation callsite\n  callsite\nend\n");
    let encoded = encode_surface_module(&module);
    let decoded = decode_surface_module(&encoded).expect("wire round trip should decode");

    let callsite = decoded.functions[0]
        .callsite
        .as_ref()
        .expect("callsite modifier span");
    assert_eq!((callsite.start.line, callsite.start.column), (1, 32));
    assert_eq!(encode_surface_module(&decoded), encoded);
}

#[test]
fn surface_wire_round_trip_preserves_dependency_package_identity() {
    let source = SourceFile::new(
        "shared.veln",
        concat!(
            "use helper\n",
            "let value: Int = 1\n",
            "effect Ask\n",
            "  value() -> Int\n",
            "end\n",
            "handler ask() for Ask\n",
            "  value() => 1\n",
            "end\n",
            "pub type Answer\n",
            "  Answer(Int)\n",
            "end\n",
            "pub schema Packet\n",
            "  value: Int\n",
            "end\n",
            "pub fn alias = helper::run\n",
            "fn located() -> SourceLocation callsite\n",
            "  callsite\n",
            "end\n",
        ),
    );
    let parsed = parse(&source);
    assert!(parsed.diagnostics.is_empty());
    let module = lower_surface_ast_with_package_module_identity(
        &parsed.tree,
        "example/dependency".to_string(),
        "shared".to_string(),
        source.span(veln_source::TextRange::new(0, 0)),
    );

    let encoded = encode_surface_module(&module);
    let decoded = decode_surface_module(&encoded).expect("wire round trip should decode");

    assert_eq!(
        decoded.functions[0].package_name.as_deref(),
        Some("example/dependency")
    );
    assert_eq!(
        decoded.handlers[0].package_name.as_deref(),
        Some("example/dependency")
    );
    assert_eq!(
        decoded.module_values[0].package_name.as_deref(),
        Some("example/dependency")
    );
    assert_eq!(
        decoded.effects[0].package_name.as_deref(),
        Some("example/dependency")
    );
    assert_eq!(
        decoded.types[0].package_name.as_deref(),
        Some("example/dependency")
    );
    assert_eq!(
        decoded.schemas[0].package_name.as_deref(),
        Some("example/dependency")
    );
    assert_eq!(
        decoded.uses[0].importing_package.as_deref(),
        Some("example/dependency")
    );
    assert_eq!(
        decoded.aliases[0].package_name.as_deref(),
        Some("example/dependency")
    );
    assert_eq!(encode_surface_module(&decoded), encoded);
}

#[test]
fn surface_wire_round_trip_preserves_generated_origin_boundaries() {
    let text = concat!(
        "fn located() -> SourceLocation callsite\n",
        "  callsite\n",
        "end\n",
        "fn caller() -> SourceLocation\n",
        "  located()\n",
        "end\n",
    );
    let call_start = text.rfind("located()").expect("call expression start");
    let call_end = call_start + "located()".len();
    let original_start = veln_source::LineCol {
        line: 41,
        column: 7,
        offset: 1_001,
    };
    let original_end = veln_source::LineCol {
        line: 43,
        column: 19,
        offset: 1_099,
    };
    let source = SourceFile::generated_with_mappings(
        "virtual/generated.veln",
        text,
        veln_source::SourcePath::new("templates/original.veln"),
        [(call_start, original_start), (call_end, original_end)],
    );
    let parsed = parse(&source);
    assert!(parsed.diagnostics.is_empty());
    let module = lower_surface_ast(&parsed.tree);

    let encoded = encode_surface_module(&module);
    let decoded = decode_surface_module(&encoded).expect("wire round trip should decode");
    let BodyLineKind::Expr { expr } = &decoded.functions[1].body[0].kind else {
        panic!("expected call expression body");
    };
    assert!(expr.span.generated_origin.is_some());
    assert_eq!(
        expr.span
            .original_path()
            .map(veln_source::SourcePath::as_str),
        Some("templates/original.veln")
    );
    assert_eq!(expr.span.original_start(), Some(original_start));
    assert_eq!(expr.span.original_end(), Some(original_end));
    let resolved = expr.span.resolved_origin().expect("complete mapped span");
    assert_eq!(resolved.file.as_str(), "templates/original.veln");
    assert_eq!(resolved.start, original_start);
    assert_eq!(resolved.end, original_end);
    assert_eq!(encode_surface_module(&decoded), encoded);
}

#[test]
fn surface_wire_round_trip_preserves_incomplete_generated_origin_fallback() {
    let text = concat!(
        "fn located() -> SourceLocation callsite\n",
        "  callsite\n",
        "end\n",
        "fn caller() -> SourceLocation\n",
        "  located()\n",
        "end\n",
    );
    let call_start = text.rfind("located()").expect("call expression start");
    let call_end = call_start + "located()".len();
    let original = veln_source::LineCol {
        line: 41,
        column: 7,
        offset: 1_001,
    };
    let cases = [
        SourceFile::generated(
            "virtual/path-only.veln",
            text,
            Some(veln_source::SourcePath::new("templates/original.veln")),
        ),
        SourceFile::generated_with_mappings(
            "virtual/missing-end.veln",
            text,
            veln_source::SourcePath::new("templates/original.veln"),
            [(call_start, original)],
        ),
        SourceFile::generated_with_mappings(
            "virtual/missing-start.veln",
            text,
            veln_source::SourcePath::new("templates/original.veln"),
            [(call_end, original)],
        ),
    ];

    for source in cases {
        let generated = source.span(veln_source::TextRange::new(call_start, call_end));
        let parsed = parse(&source);
        assert!(parsed.diagnostics.is_empty());
        let module = lower_surface_ast(&parsed.tree);
        let encoded = encode_surface_module(&module);
        let decoded = decode_surface_module(&encoded).expect("wire round trip should decode");
        let BodyLineKind::Expr { expr } = &decoded.functions[1].body[0].kind else {
            panic!("expected call expression body");
        };

        assert_eq!(expr.span, generated);
        assert!(expr.span.generated_origin.is_some());
        assert!(expr.span.resolved_origin().is_none());
        assert_eq!(expr.span.resolved_or_generated(), generated);
        assert_eq!(encode_surface_module(&decoded), encoded);
    }
}

#[test]
fn surface_wire_round_trip_preserves_contract_callsite_reference_span() {
    let module = lower_source("fn guarded() -> ()\nrequire callsite\n  ()\nend\n");
    let encoded = encode_surface_module(&module);
    let decoded = decode_surface_module(&encoded).expect("wire round trip should decode");

    let reference = &decoded.functions[0].contracts[0].callsite_reference_spans[0];
    assert_eq!((reference.start.line, reference.start.column), (2, 9));
    assert_eq!((reference.end.line, reference.end.column), (2, 17));
    assert_eq!(encode_surface_module(&decoded), encoded);
}

#[test]
fn surface_wire_round_trip_preserves_contract_call_callee_spans() {
    let module = lower_source(concat!(
        "fn guarded() -> Bool\n",
        "require outer(inner::ready())\n",
        "  true\n",
        "end\n",
    ));
    let encoded = encode_surface_module(&module);
    let decoded = decode_surface_module(&encoded).expect("wire round trip should decode");

    let calls = &decoded.functions[0].contracts[0].call_callee_spans;
    assert_eq!(calls.len(), 2);
    assert_eq!(calls[0].0, "outer");
    assert_eq!((calls[0].1.start.line, calls[0].1.start.column), (2, 9));
    assert_eq!(calls[1].0, "inner::ready");
    assert_eq!((calls[1].1.start.line, calls[1].1.start.column), (2, 15));
    assert_eq!(encode_surface_module(&decoded), encoded);
}

#[test]
fn surface_wire_round_trip_preserves_cleanup_introducer_spans() {
    let source = concat!(
        "fn parse() -> Result<(), String>\n",
        "  Ok(())\n",
        "end\n",
        "fn cleanup() -> ()\n",
        "  defer\n",
        "    parse()?\n",
        "  end\n",
        "  ()\n",
        "end\n",
    );
    let module = lower_source(source);
    let encoded = encode_surface_module(&module);
    let decoded = decode_surface_module(&encoded).expect("wire round trip should decode");

    let BodyLineKind::Defer {
        body,
        keyword_span,
        block_span,
    } = &decoded.functions[1].body[0].kind
    else {
        panic!("expected defer statement");
    };
    assert_eq!(
        &source[keyword_span.start.offset..keyword_span.end.offset],
        "defer"
    );
    assert_eq!(
        &source[block_span.start.offset..block_span.end.offset],
        "    parse()?\n  "
    );

    let BodyLineKind::Expr { expr } = &body[0].kind else {
        panic!("expected deferred expression");
    };
    let ExprKind::Try { question_span, .. } = &expr.kind else {
        panic!("expected try expression");
    };
    assert_eq!(
        &source[question_span.start.offset..question_span.end.offset],
        "?"
    );
}

#[test]
fn surface_wire_round_trip_preserves_short_defer_operand_and_binding_spans() {
    let source = "fn cleanup()\n let value = 1\n defer consume(value)\n let value = 2\n ()\nend\n";
    let module = lower_source(source);
    let encoded = encode_surface_module(&module);
    let decoded = decode_surface_module(&encoded).expect("short defer wire round trip");
    assert_eq!(encode_surface_module(&decoded), encoded);
    let BodyLineKind::Defer {
        body,
        keyword_span,
        block_span,
    } = &decoded.functions[0].body[1].kind
    else {
        panic!("defer statement")
    };
    assert_eq!(body.len(), 1);
    assert_eq!(
        &source[keyword_span.start.offset..keyword_span.end.offset],
        "defer"
    );
    assert_eq!(
        &source[block_span.start.offset..block_span.end.offset],
        "consume(value)"
    );
    let BodyLineKind::Expr { expr } = &body[0].kind else {
        panic!("operand")
    };
    assert_eq!(
        &source[expr.span.start.offset..expr.span.end.offset],
        "consume(value)"
    );
}

#[test]
fn surface_wire_distinguishes_omitted_else_and_written_unit() {
    for fallback in ["", "else\n ()\n"] {
        let text = format!(
            "fn act(flag: Bool) -> ()\n if flag\n ()\n else if flag\n ()\n {fallback}end\nend\n"
        );
        let module = lower_source(&text);
        let encoded = encode_surface_module(&module);
        let decoded = decode_surface_module(&encoded).expect("optional else round trip");
        assert_eq!(encode_surface_module(&decoded), encoded);
        let original = expr_line(&module.functions[0], 0);
        let expr = expr_line(&decoded.functions[0], 0);
        assert_eq!(expr.span, original.span);
        let ExprKind::If {
            else_branch,
            else_if_branches,
            ..
        } = &expr.kind
        else {
            panic!("expected if")
        };
        assert_eq!(else_branch.is_some(), !fallback.is_empty());
        assert_eq!(else_if_branches.len(), 1);
        if let Some(branch) = else_branch {
            assert_eq!(
                &text[branch.span.start.offset..branch.span.end.offset],
                "()"
            );
        }
        let mut children = Vec::new();
        expr.for_each_child(&mut |child| children.push(child.node_id));
        assert_eq!(children.len(), if fallback.is_empty() { 4 } else { 5 });
        assert_eq!(
            node_id_inventory::collect_module_node_ids(&module),
            node_id_inventory::collect_module_node_ids(&decoded)
        );
    }
}

#[test]
fn surface_wire_preserves_direct_conditional_body_and_explicit_inner_scope() {
    let module = lower_source(
        "fn choose(flag: Bool) -> Int\nif flag\nlet value = 1\ndefer ()\nbegin\nvalue\nend\nelse\n2\nend\nend\n",
    );
    let encoded = encode_surface_module(&module);
    let decoded = decode_surface_module(&encoded).expect("branch body wire round trip");
    assert_eq!(encode_surface_module(&decoded), encoded);
    let ExprKind::If { then_branch, .. } = &expr_line(&decoded.functions[0], 0).kind else {
        panic!("conditional")
    };
    let ExprKind::BranchBody { body, .. } = &then_branch.kind else {
        panic!("implicit branch")
    };
    assert_eq!(body.len(), 3);
    assert!(
        matches!(&body[2].kind, BodyLineKind::Expr { expr } if matches!(expr.kind, ExprKind::Begin { .. }))
    );
}

#[test]
fn surface_wire_preserves_local_effect_label_spans_before_text_normalization() {
    let source = SourceFile::new(
        "main.veln",
        "fn main() -> ()\n let cb: fn()->Int effects [ ghost :: Absent ] = pure\n defer\n let nested: fn()->Int effects [...Missing] = pure\n ()\n end\n ()\nend\n",
    );
    let parsed = parse(&source);
    assert!(parsed.diagnostics.is_empty(), "{:#?}", parsed.diagnostics);
    let module = lower_surface_ast(&parsed.tree);
    let decoded = decode_surface_module(&encode_surface_module(&module)).unwrap();
    let body = &decoded.functions[0].body;
    let BodyLineKind::Let {
        annotation_structure,
        ..
    } = &body[0].kind
    else {
        panic!()
    };
    let (label, span) = &annotation_structure.effect_labels[0];
    assert_eq!(label, "ghost::Absent");
    assert_eq!(
        &source.text()[span.start.offset..span.end.offset],
        "ghost :: Absent"
    );
    let BodyLineKind::Defer { body, .. } = &body[1].kind else {
        panic!()
    };
    let BodyLineKind::Let {
        annotation_structure,
        ..
    } = &body[0].kind
    else {
        panic!()
    };
    let (label, span) = &annotation_structure.effect_labels[0];
    assert_eq!(label, "...Missing");
    assert_eq!(
        &source.text()[span.start.offset..span.end.offset],
        "...Missing"
    );
}

#[test]
fn surface_wire_preserves_explicit_type_argument_effect_entry_spans() {
    let source = "fn main() -> ()\n take<{ nested: Vec<fn() -> Int effects [api :: Label, ...R]> }, fn() -> () effects [fs]>(value)\nend\n";
    let module = lower_source(source);
    let encoded = encode_surface_module(&module);
    let decoded = decode_surface_module(&encoded).expect("effect entries should decode");
    assert_eq!(encode_surface_module(&decoded), encoded);
    let BodyLineKind::Expr { expr } = &decoded.functions[0].body[0].kind else {
        panic!()
    };
    let ExprKind::Call { callee, .. } = &expr.kind else {
        panic!()
    };
    let ExprKind::TypeApply {
        type_arg_effect_labels,
        type_arg_paths,
        ..
    } = &callee.kind
    else {
        panic!()
    };
    assert_eq!(type_arg_effect_labels.len(), 2);
    for (labels, expected) in type_arg_effect_labels.iter().zip([
        vec![("api::Label", "api :: Label"), ("...R", "...R")],
        vec![("fs", "fs")],
    ]) {
        assert_eq!(labels.len(), expected.len());
        for ((label, span), (canonical, written)) in labels.iter().zip(expected) {
            assert_eq!(label, canonical);
            assert_eq!(&source[span.start.offset..span.end.offset], written);
            assert_eq!(span.start.line, 2);
        }
    }
    // Effect labels remain separate from ordinary type name resolution.
    assert!(
        type_arg_paths
            .iter()
            .flatten()
            .all(|path| !matches!(path.segments.join("::").as_str(), "api::Label" | "fs" | "R"))
    );
}
