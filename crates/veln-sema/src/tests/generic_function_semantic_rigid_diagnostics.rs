use super::*;
use veln_diagnostics::{JsonValue, source_span_to_json};
use veln_source::SourceSpan;

fn analyze(source_text: &str) -> (SurfaceModule, Vec<Diagnostic>) {
    let source = SourceFile::new("main.veln", source_text);
    let parsed = parse(&source);
    assert!(parsed.diagnostics.is_empty(), "{:#?}", parsed.diagnostics);
    let module = lower_surface_ast(&parsed.tree);
    let diagnostics = analyze_surface_module(&module);
    (module, diagnostics)
}

#[test]
fn distinct_rigid_local_callable_mismatch_identifies_both_binder_owners() {
    let (_, diagnostics) = analyze(concat!(
        "fn second<T, effect E>(value: T) -> T\n",
        "  value\n",
        "end\n",
        // Joint type/row declarations remain outside ordinary scheme selection.
        "pub fn second_alias = second\n",
        "fn passes_to_second<T>(value: T) -> ()\n",
        "  let monomorphic = second_alias\n  monomorphic(value)\n",
        "  ()\n",
        "end\n",
    ));

    let mismatch = diagnostics
        .iter()
        .find(|diagnostic| {
            diagnostic.id == "type.mismatch" && diagnostic.message == "expected `T`, but found `T`"
        })
        .expect("distinct rigid argument mismatch");
    assert_eq!(
        mismatch
            .span
            .as_ref()
            .map(|span| (span.start.line, span.start.column)),
        Some((7, 15))
    );
    assert_eq!(mismatch.related.len(), 2, "{mismatch:#?}");
    let expected = mismatch.related[0].to_json();
    assert!(
        expected.contains("\"kind\":\"expected_rigid_type_parameter\"")
            && expected.contains(
                "\"message\":\"Expected type parameter `T` is declared by function `second` here.\""
            )
            && expected.contains("\"line\":1")
            && expected.contains("\"column\":11"),
        "{mismatch:#?}"
    );
    let actual = mismatch.related[1].to_json();
    assert!(
        actual.contains("\"kind\":\"actual_rigid_type_parameter\"")
            && actual.contains(
                "\"message\":\"Actual type parameter `T` is declared by function `passes_to_second` here.\""
            )
            && actual.contains("\"line\":5")
            && actual.contains("\"column\":21"),
        "{mismatch:#?}"
    );
}

#[test]
fn distinct_rigid_provenance_work_is_bounded_by_binders_and_identity_probes() {
    fn source_with_mismatched_pairs(pair_count: usize) -> String {
        let mut source = String::new();
        for index in 0..pair_count {
            source.push_str(&format!(
                "fn expected{index}<T, effect E>(value: T) -> T\n  value\nend\n"
            ));
            source.push_str(&format!(
                "pub fn alias{index} = expected{index}\nfn actual{index}<T>(value: T) -> ()\n  let monomorphic = alias{index}\n  monomorphic(value)\n  ()\nend\n"
            ));
        }
        source
    }

    fn provenance_work(pair_count: usize) -> ((usize, usize), usize) {
        let source = SourceFile::new("main.veln", source_with_mismatched_pairs(pair_count));
        let parsed = parse(&source);
        assert!(parsed.diagnostics.is_empty(), "{:#?}", parsed.diagnostics);
        let module = lower_surface_ast(&parsed.tree);
        crate::types::reset_function_type_parameter_provenance_work();
        let diagnostics = analyze_surface_module(&module);
        let mismatch_count = diagnostics
            .iter()
            .filter(|diagnostic| {
                diagnostic.id == "type.mismatch"
                    && diagnostic.message == "expected `T`, but found `T`"
            })
            .count();
        (
            crate::types::take_function_type_parameter_provenance_work(),
            mismatch_count,
        )
    }

    let (smaller_work, smaller_mismatches) = provenance_work(16);
    let (larger_work, larger_mismatches) = provenance_work(32);
    assert_eq!(smaller_mismatches, 16);
    assert_eq!(larger_mismatches, 32);
    assert!(smaller_work.0 >= 32, "{smaller_work:?}");
    assert!(larger_work.0 >= 64, "{larger_work:?}");
    assert!(smaller_work.0 <= 32 * 8, "{smaller_work:?}");
    assert!(larger_work.0 <= 64 * 8, "{larger_work:?}");
    assert!(
        larger_work.0 <= smaller_work.0 * 2,
        "{smaller_work:?} {larger_work:?}"
    );
    assert_eq!(smaller_work.1, smaller_mismatches * 2);
    assert_eq!(larger_work.1, larger_mismatches * 2);
}

#[test]
fn distinct_rigid_mismatch_through_alias_uses_original_binder_owner() {
    let (_, diagnostics) = analyze(concat!(
        "pub fn second<T, effect E>(value: T) -> T\n",
        "  value\n",
        "end\n",
        "pub fn second_alias = second\n",
        "fn passes_to_alias<T>(value: T) -> ()\n",
        "  second_alias(value)\n",
        "  ()\n",
        "end\n",
    ));

    let mismatch = diagnostics
        .iter()
        .find(|diagnostic| {
            diagnostic.id == "type.mismatch" && diagnostic.message == "expected `T`, but found `T`"
        })
        .expect("distinct rigid argument mismatch through alias");
    assert_eq!(mismatch.related.len(), 2, "{mismatch:#?}");
    let expected = mismatch.related[0].to_json();
    assert!(
        expected.contains(
            "\"message\":\"Expected type parameter `T` is declared by function `second` here.\""
        ) && expected.contains("\"line\":1")
            && expected.contains("\"column\":15"),
        "{mismatch:#?}"
    );
    let actual = mismatch.related[1].to_json();
    assert!(
        actual.contains(
            "\"message\":\"Actual type parameter `T` is declared by function `passes_to_alias` here.\""
        ) && actual.contains("\"line\":5")
            && actual.contains("\"column\":20"),
        "{mismatch:#?}"
    );
}

fn assert_single_rigid_context(
    diagnostic: &Diagnostic,
    kind: &str,
    message: &str,
    binder: &SourceSpan,
) {
    assert_eq!(
        JsonValue::array(diagnostic.related.clone()).to_json(),
        JsonValue::array([JsonValue::object([
            ("kind", JsonValue::string(kind)),
            ("message", JsonValue::string(message)),
            ("span", source_span_to_json(binder)),
        ])])
        .to_json(),
        "{diagnostic:#?}"
    );
    let json = veln_diagnostics::diagnostic_to_json(diagnostic).to_json();
    assert!(!json.contains("type-parameter:"), "{json}");
}

#[test]
fn rigid_body_result_and_operands_identify_only_the_compared_binder() {
    let (module, diagnostics) = analyze(concat!(
        "fn unrelated<T>(value: T) -> T\n  value\nend\n",
        "fn invalid_result<T>(value: T) -> T\n  0\nend\n",
        "fn invalid_body<T>(value: T) -> T\n  value + 1\nend\n",
        "fn invalid_contract<T>(value: T) -> result: T\n",
        "ensure result % 2 == 0\n  value\nend\n",
        "fn concrete_caller() -> Int\n  invalid_body(1)\nend\n",
    ));
    for (line, column, expected, actual, owner, side) in [
        (5, 3, "T", "Int", 1, "Expected"),
        (8, 3, "Int", "T", 2, "Actual"),
        (11, 8, "Int", "T", 3, "Actual"),
    ] {
        let mismatch = diagnostics
            .iter()
            .find(|diagnostic| {
                diagnostic.id == "type.mismatch"
                    && diagnostic
                        .span
                        .as_ref()
                        .is_some_and(|span| (span.start.line, span.start.column) == (line, column))
                    && diagnostic.message == format!("expected `{expected}`, but found `{actual}`")
            })
            .expect("body or contract type mismatch");
        let function = &module.functions[owner];
        assert_single_rigid_context(
            mismatch,
            if side == "Expected" {
                "expected_rigid_type_parameter"
            } else {
                "actual_rigid_type_parameter"
            },
            &format!(
                "{side} type parameter `T` is declared by function `{}` here.",
                function.name.as_deref().expect("named function")
            ),
            &function.type_binders[0].span,
        );
        let details = mismatch.details.to_json();
        assert!(details.contains(&format!("\"expected_type\":\"{expected}\"")));
        assert!(details.contains(&format!("\"actual_type\":\"{actual}\"")));
    }
    assert!(
        !diagnostics.iter().any(|diagnostic| diagnostic
            .span
            .as_ref()
            .is_some_and(|span| span.start.line == 15)),
        "a concrete instance cannot specialize its rigid definition: {diagnostics:#?}"
    );
}

#[test]
fn implicit_unit_results_keep_function_diagnostics_and_expected_binder_context() {
    for body in ["", "  let copy = value\n"] {
        let (module, diagnostics) = analyze(&format!(
            "fn invalid<T>(value: T) -> T\n{body}end\n\
             fn unrelated<T>(value: T) -> T\n  value\nend\n"
        ));
        assert_eq!(diagnostics.len(), 1, "{diagnostics:#?}");
        let diagnostic = &diagnostics[0];
        let function = &module.functions[0];
        assert_eq!(diagnostic.id, "type.mismatch");
        assert_eq!(diagnostic.severity, veln_diagnostics::Severity::Error);
        assert_eq!(diagnostic.kind, veln_diagnostics::DiagnosticKind::Type);
        assert_eq!(diagnostic.message, "expected `T`, but found `()`");
        assert_eq!(diagnostic.span.as_ref(), Some(&function.span));
        let node_id = function.node_id.display("fn");
        assert_eq!(
            diagnostic.details.to_json(),
            format!(
                "{{\"phase\":\"type\",\"node_id\":\"{node_id}\",\
                 \"expected_type\":\"T\",\"actual_type\":\"()\",\
                 \"expected_type_source\":\"declared_return\",\
                 \"actual_type_source\":\"implicit_unit\",\"constraint\":\"return_value\",\
                 \"origin_node_ids\":[\"{node_id}\",\"{node_id}\"]}}"
            )
        );
        assert_single_rigid_context(
            diagnostic,
            "expected_rigid_type_parameter",
            "Expected type parameter `T` is declared by function `invalid` here.",
            &function.type_binders[0].span,
        );
        assert_eq!(
            source_span_to_json(&function.type_binders[0].span).to_json(),
            "{\"file\":\"main.veln\",\"start\":{\"line\":1,\"column\":12,\"offset\":11},\
             \"end\":{\"line\":1,\"column\":13,\"offset\":12}}"
        );
    }
}

#[test]
fn ordinary_implicit_unit_mismatches_and_valid_unit_results_have_no_binder_context() {
    let (module, diagnostics) = analyze(concat!(
        "fn ordinary() -> Int\nend\n",
        "fn concrete_result<T>(value: T) -> Int\n  let copy = value\nend\n",
        "fn valid_empty() -> ()\nend\n",
        "fn valid_let<T>(value: T) -> ()\n  let copy = value\nend\n",
        "fn identity<T>(value: T) -> T\n  value\nend\n",
    ));
    assert_eq!(diagnostics.len(), 2, "{diagnostics:#?}");
    for (diagnostic, function) in diagnostics.iter().zip(&module.functions) {
        assert_eq!(diagnostic.id, "type.mismatch");
        assert_eq!(diagnostic.message, "expected `Int`, but found `()`");
        assert_eq!(diagnostic.span.as_ref(), Some(&function.span));
        assert!(diagnostic.related.is_empty(), "{diagnostic:#?}");
        assert!(
            diagnostic
                .details
                .to_json()
                .contains("\"actual_type_source\":\"implicit_unit\"")
        );
    }
}

#[test]
fn ordinary_mismatches_and_valid_rigid_results_do_not_gain_binder_context() {
    let (_, diagnostics) = analyze(concat!(
        "fn identity<T>(value: T) -> T\n  value\nend\n",
        "fn invalid<T>(value: T) -> Int\n  true\nend\n",
        "fn ordinary(value: Bool) -> Int\n  value + 1\nend\n",
        "fn ordinary_contract(value: Bool) -> result: Bool\n",
        "ensure result % 2 == 0\n  value\nend\n",
    ));
    assert_eq!(diagnostics.len(), 3, "{diagnostics:#?}");
    for diagnostic in &diagnostics {
        assert_eq!(diagnostic.id, "type.mismatch");
        assert_eq!(diagnostic.message, "expected `Int`, but found `Bool`");
        assert!(diagnostic.related.is_empty(), "{diagnostic:#?}");
    }
}

#[test]
fn one_sided_rigid_provenance_work_is_bounded_by_binders_and_identity_probes() {
    fn work(count: usize) -> ((usize, usize), usize) {
        let mut source = String::new();
        for index in 0..count {
            source.push_str(&format!(
                "fn result{index}<T>(value: T) -> T\n  0\nend\n\
                 fn operand{index}<T>(value: T) -> Int\n  value + 1\nend\n\
                 fn contract{index}<T>(value: T) -> result: T\n\
                 ensure (result % 2) % 2 == 0\n  value\nend\n\
                 fn empty{index}<T>(value: T) -> T\nend\n\
                 fn let{index}<T>(value: T) -> T\n  let copy = value\nend\n"
            ));
        }
        crate::types::reset_function_type_parameter_provenance_work();
        let (_, diagnostics) = analyze(&source);
        assert_eq!(diagnostics.len(), count * 5, "{diagnostics:#?}");
        assert!(diagnostics.iter().all(|diagnostic| {
            diagnostic.id == "type.mismatch" && diagnostic.related.len() == 1
        }));
        (
            crate::types::take_function_type_parameter_provenance_work(),
            diagnostics.len(),
        )
    }
    let measurements = [16, 32, 64].map(work);
    for ((entries, probes), mismatches) in measurements {
        assert!(entries >= mismatches && entries <= mismatches * 8);
        assert_eq!(probes, mismatches);
    }
    for adjacent in measurements.windows(2) {
        assert!(adjacent[1].0.0 <= adjacent[0].0.0 * 2);
    }
    eprintln!("one-sided rigid provenance work for sizes 16/32/64: {measurements:?}");
}

#[test]
fn inferred_body_operand_and_textual_contract_keep_their_resolved_binder() {
    let (module, diagnostics) = analyze(concat!(
        "fn source<T>(value: T) -> T\n  value\nend\n",
        "fn body<T>(value: T) -> Int\n  source(value) + 1\nend\n",
        "fn contract<T>(value: T) -> result: T\n",
        "ensure source(value) % 2 == 0\n  value\nend\n",
    ));
    let operands = diagnostics
        .iter()
        .filter(|diagnostic| {
            diagnostic.id == "type.mismatch"
                && diagnostic.message == "expected `Int`, but found `T`"
        })
        .collect::<Vec<_>>();
    assert_eq!(operands.len(), 2, "{diagnostics:#?}");
    for (diagnostic, line, column, owner) in [(operands[0], 5, 10, 1), (operands[1], 8, 8, 0)] {
        let span = diagnostic.span.as_ref().expect("operand span");
        assert_eq!((span.start.line, span.start.column), (line, column));
        let provenance = diagnostic
            .related
            .iter()
            .find(|note| note.to_json().contains("actual_rigid_type_parameter"))
            .unwrap();
        let function = &module.functions[owner];
        assert!(
            provenance
                .to_json()
                .contains(&format!("function `{}`", function.name.as_deref().unwrap()))
        );
        assert!(provenance.to_json().contains(&format!(
            "\"line\":{}",
            function.type_binders[0].span.start.line
        )));
        assert!(
            !veln_diagnostics::diagnostic_to_json(diagnostic)
                .to_json()
                .contains("type-parameter:")
        );
    }
}

#[test]
fn rigid_context_preserves_explicit_instantiation_notes_without_repeating_them() {
    let (module, diagnostics) = analyze(concat!(
        "fn identity<U>(value: U) -> U\n  value\nend\n",
        "fn caller<T>(value: T) -> T\n  identity<T>(0)\nend\n",
    ));
    assert_eq!(diagnostics.len(), 1, "{diagnostics:#?}");
    let diagnostic = &diagnostics[0];
    assert_eq!(diagnostic.id, "type.mismatch");
    assert_eq!(diagnostic.message, "expected `T`, but found `Int`");
    assert_eq!(diagnostic.related.len(), 3, "{diagnostic:#?}");
    let mut provenance_only = diagnostic.clone();
    provenance_only.related.truncate(1);
    assert_single_rigid_context(
        &provenance_only,
        "expected_rigid_type_parameter",
        "Expected type parameter `T` is declared by function `caller` here.",
        &module.functions[1].type_binders[0].span,
    );
    assert!(
        diagnostic.related[1]
            .to_json()
            .contains("\"kind\":\"explicit_instantiation\"")
    );
    assert!(
        diagnostic.related[2]
            .to_json()
            .contains("\"kind\":\"type_parameter_declaration\"")
    );
    assert!(
        diagnostic.related[2]
            .to_json()
            .contains("Type parameter `U` declared here.")
    );
}
