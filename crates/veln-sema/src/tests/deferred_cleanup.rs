use super::*;

fn diagnostics_for(source: &str) -> Vec<Diagnostic> {
    let source = SourceFile::new("main.veln", source);
    let parsed = parse(&source);
    assert!(parsed.diagnostics.is_empty(), "{:#?}", parsed.diagnostics);
    analyze_surface_module(&lower_surface_ast(&parsed.tree))
}

#[test]
fn defer_sees_only_bindings_visible_at_the_statement() {
    let diagnostics = diagnostics_for(concat!(
        "fn main() -> ()\n",
        "  let earlier: Int = 1\n",
        "  defer\n",
        "    let copy: Int = earlier\n",
        "    ()\n",
        "  end\n",
        "  ()\n",
        "end\n",
    ));

    assert!(diagnostics.is_empty(), "{diagnostics:#?}");

    let diagnostics = diagnostics_for(concat!(
        "fn main() -> ()\n",
        "  defer\n",
        "    let copy: Int = later\n",
        "    ()\n",
        "  end\n",
        "  let later: Int = 1\n",
        "  ()\n",
        "end\n",
    ));

    assert!(
        diagnostics.iter().any(|diagnostic| {
            diagnostic.id == "name.unresolved" && diagnostic.message.contains("later")
        }),
        "{diagnostics:#?}"
    );
}

#[test]
fn defer_capture_allows_a_later_local_to_shadow_the_captured_binding() {
    let diagnostics = diagnostics_for(concat!(
        "fn consume(value: Int) -> ()\n",
        "  ()\n",
        "end\n",
        "fn main() -> String\n",
        "  let value: Int = 1\n",
        "  defer\n",
        "    consume(value)\n",
        "  end\n",
        "  let value: String = \"later\"\n",
        "  value\n",
        "end\n",
    ));

    assert!(diagnostics.is_empty(), "{diagnostics:#?}");
}

#[test]
fn defer_capture_allows_a_later_cleanup_local_to_shadow_the_captured_binding() {
    let diagnostics = diagnostics_for(concat!(
        "fn consume(value: Int) -> ()\n",
        "  ()\n",
        "end\n",
        "fn main() -> ()\n",
        "  let value: Int = 1\n",
        "  defer\n",
        "    consume(value)\n",
        "    let value: String = \"cleanup local\"\n",
        "    let copied: String = value\n",
        "    ()\n",
        "  end\n",
        "  ()\n",
        "end\n",
    ));

    assert!(diagnostics.is_empty(), "{diagnostics:#?}");
}

#[test]
fn nested_begin_defer_capture_allows_a_later_cleanup_local_to_shadow_it() {
    let diagnostics = diagnostics_for(concat!(
        "fn consume(value: Int) -> ()\n",
        "  ()\n",
        "end\n",
        "fn main() -> ()\n",
        "  let value: Int = 1\n",
        "  defer\n",
        "    begin\n",
        "      consume(value)\n",
        "      ()\n",
        "    end\n",
        "    let value: String = \"cleanup local\"\n",
        "    let copied: String = value\n",
        "    ()\n",
        "  end\n",
        "  ()\n",
        "end\n",
    ));

    assert!(diagnostics.is_empty(), "{diagnostics:#?}");
}

#[test]
fn nested_match_defer_capture_allows_a_later_cleanup_local_to_shadow_it() {
    let diagnostics = diagnostics_for(concat!(
        "fn consume(value: Int) -> ()\n",
        "  ()\n",
        "end\n",
        "fn main() -> ()\n",
        "  let value: Int = 1\n",
        "  defer\n",
        "    match true\n",
        "      true => consume(value)\n",
        "      false => ()\n",
        "    end\n",
        "    let value: String = \"cleanup local\"\n",
        "    let copied: String = value\n",
        "    ()\n",
        "  end\n",
        "  ()\n",
        "end\n",
    ));

    assert!(diagnostics.is_empty(), "{diagnostics:#?}");
}

#[test]
fn defer_capture_does_not_allow_the_replacement_binding_to_be_shadowed_again() {
    let diagnostics = diagnostics_for(concat!(
        "fn consume(value: Int) -> ()\n",
        "  ()\n",
        "end\n",
        "fn main() -> String\n",
        "  let value: Int = 1\n",
        "  defer\n",
        "    consume(value)\n",
        "  end\n",
        "  let value: String = \"first replacement\"\n",
        "  let value: String = \"second replacement\"\n",
        "  value\n",
        "end\n",
    ));

    assert!(
        diagnostics.iter().any(|diagnostic| {
            diagnostic.id == "name.duplicate"
                && diagnostic.message == "duplicate local binding name `value`"
        }),
        "{diagnostics:#?}"
    );
}

#[test]
fn defer_capture_does_not_allow_a_match_pattern_to_shadow_the_binding() {
    let diagnostics = diagnostics_for(concat!(
        "fn consume(value: Int) -> ()\n",
        "  ()\n",
        "end\n",
        "fn main(value: Int) -> Int\n",
        "  defer\n",
        "    consume(value)\n",
        "  end\n",
        "  match value\n",
        "    value => value\n",
        "  end\n",
        "end\n",
    ));

    assert!(
        diagnostics.iter().any(|diagnostic| {
            diagnostic.id == "name.duplicate"
                && diagnostic.message == "duplicate pattern binding name `value`"
        }),
        "{diagnostics:#?}"
    );
}

#[test]
fn nested_begin_allows_a_later_local_to_shadow_its_defer_capture() {
    let diagnostics = diagnostics_for(concat!(
        "fn consume(value: Int) -> ()\n",
        "  ()\n",
        "end\n",
        "fn main() -> String\n",
        "  let value: Int = 1\n",
        "  defer\n",
        "    consume(value)\n",
        "  end\n",
        "  begin\n",
        "    let value: String = \"later\"\n",
        "    value\n",
        "  end\n",
        "end\n",
    ));

    assert!(diagnostics.is_empty(), "{diagnostics:#?}");
}

#[test]
fn begin_returns_its_tail_value_without_leaking_local_bindings() {
    let diagnostics = diagnostics_for(concat!(
        "fn main() -> Int\n",
        "  let value: Int = begin\n",
        "    let local: Int = 41\n",
        "    local + 1\n",
        "  end\n",
        "  value\n",
        "end\n",
    ));

    assert!(diagnostics.is_empty(), "{diagnostics:#?}");

    let diagnostics = diagnostics_for(concat!(
        "fn main() -> Int\n",
        "  let value: Int = begin\n",
        "    let local: Int = 41\n",
        "    local + 1\n",
        "  end\n",
        "  local\n",
        "end\n",
    ));

    assert!(
        diagnostics.iter().any(|diagnostic| {
            diagnostic.id == "name.unresolved" && diagnostic.message.contains("local")
        }),
        "{diagnostics:#?}"
    );
}

#[test]
fn begin_restores_the_outer_name_after_repeated_local_shadowing() {
    let diagnostics = diagnostics_for(concat!(
        "fn consume(value: Int) -> ()\n",
        "  ()\n",
        "end\n",
        "fn main() -> String\n",
        "  begin\n",
        "    let value: Int = 1\n",
        "    defer\n",
        "      consume(value)\n",
        "    end\n",
        "    let value: String = \"replacement\"\n",
        "    ()\n",
        "  end\n",
        "  let value: String = \"after begin\"\n",
        "  value\n",
        "end\n",
    ));

    assert!(diagnostics.is_empty(), "{diagnostics:#?}");
}

#[test]
fn begin_without_tail_expression_has_unit_type() {
    let diagnostics = diagnostics_for(concat!(
        "fn main() -> ()\n",
        "  let value: () = begin\n",
        "    let local: Int = 41\n",
        "  end\n",
        "  value\n",
        "end\n",
    ));

    assert!(diagnostics.is_empty(), "{diagnostics:#?}");
}

#[test]
fn defer_rejects_non_unit_result_with_repair_note() {
    let diagnostics = diagnostics_for(concat!(
        "fn main() -> ()\n",
        "  defer\n",
        "    1\n",
        "  end\n",
        "  ()\n",
        "end\n",
    ));

    let diagnostic = diagnostics
        .iter()
        .find(|diagnostic| diagnostic.id == "defer.non_unit")
        .expect("non-unit deferred block should be rejected");
    assert_eq!(
        diagnostic.message,
        "deferred block must have type `()`, but found `Int`"
    );
    assert_eq!(diagnostic.kind, DiagnosticKind::Type);
    let span = diagnostic.span.as_ref().expect("non-unit result span");
    assert_eq!((span.start.line, span.start.column), (3, 5));
    assert_eq!(diagnostic.related.len(), 1);
    assert!(diagnostic.related[0].to_json().contains("repair_hint"));
}

#[test]
fn defer_rejects_result_propagation_with_repair_note() {
    let diagnostics = diagnostics_for(concat!(
        "fn parse() -> Result<(), String>\n",
        "  Ok(())\n",
        "end\n",
        "fn main() -> Result<(), String>\n",
        "  defer\n",
        "    parse()?\n",
        "  end\n",
        "  Ok(())\n",
        "end\n",
    ));

    let diagnostic = diagnostics
        .iter()
        .find(|diagnostic| diagnostic.id == "defer.propagation")
        .expect("result propagation in deferred block should be rejected");
    assert_eq!(diagnostic.message, "deferred block cannot use `?`");
    let span = diagnostic.span.as_ref().expect("question-mark span");
    assert_eq!(
        (
            span.start.line,
            span.start.column,
            span.end.line,
            span.end.column
        ),
        (6, 12, 6, 13)
    );
    assert_eq!(diagnostic.related.len(), 1);
    assert!(diagnostic.related[0].to_json().contains("repair_hint"));
}

#[test]
fn defer_rejects_nested_registration_with_repair_note() {
    let diagnostics = diagnostics_for(concat!(
        "fn main() -> ()\n",
        "  defer\n",
        "    defer\n",
        "      ()\n",
        "    end\n",
        "    ()\n",
        "  end\n",
        "  ()\n",
        "end\n",
    ));

    let diagnostic = diagnostics
        .iter()
        .find(|diagnostic| diagnostic.id == "defer.nested")
        .expect("nested deferred block should be rejected");
    assert_eq!(
        diagnostic.message,
        "deferred block cannot register another deferred block"
    );
    let span = diagnostic.span.as_ref().expect("nested defer keyword span");
    assert_eq!(
        (
            span.start.line,
            span.start.column,
            span.end.line,
            span.end.column
        ),
        (3, 5, 3, 10)
    );
    assert_eq!(diagnostic.related.len(), 1);
    let related = diagnostic.related[0].to_json();
    assert!(related.contains("repair_hint"));
    assert!(related.contains("\"start\":{\"line\":3,\"column\":1"));
}

#[test]
fn deferred_capture_uses_the_refined_local_binding_type() {
    let source = SourceFile::new(
        "main.veln",
        concat!(
            "fn consume(value: Int) -> ()\n",
            "  ()\n",
            "end\n",
            "fn cleanup(value) -> ()\n",
            "  defer\n",
            "    consume(value)\n",
            "  end\n",
            "  ()\n",
            "end\n",
        ),
    );
    let parsed = parse(&source);
    assert!(parsed.diagnostics.is_empty(), "{:#?}", parsed.diagnostics);
    let lowered = lower_checked_surface_module(&lower_surface_ast(&parsed.tree));
    assert!(lowered.diagnostics.is_empty(), "{:#?}", lowered.diagnostics);
    let core = lowered.core.expect("checked core should be available");
    let cleanup = core
        .functions
        .iter()
        .find(|function| function.name == "cleanup")
        .expect("cleanup core function");
    let CoreStmtKind::Defer(block) = &cleanup.body[0].kind else {
        panic!("cleanup body should retain deferred registration");
    };
    assert!(matches!(
        block.captures.as_slice(),
        [capture] if capture.name == "value" && capture.ty == CoreType::int()
    ));
}

#[test]
fn nested_cleanup_binding_environment_retention_grows_linearly() {
    fn source_with_depth(depth: usize) -> String {
        let mut source = String::from("fn identity(value)\n");
        for level in 0..depth {
            source.push_str(&"  ".repeat(level + 1));
            source.push_str("begin\n");
            source.push_str(&"  ".repeat(level + 2));
            source.push_str(&format!("let value_{level}: Int = value\n"));
        }
        source.push_str(&"  ".repeat(depth + 1));
        source.push_str("value\n");
        for level in (0..depth).rev() {
            source.push_str(&"  ".repeat(level + 1));
            source.push_str("end\n");
        }
        source.push_str("end\n\nfn main() -> Int\n  identity(1)\nend\n");
        source
    }

    fn binding_work(depth: usize) -> (usize, usize) {
        crate::semantic_model::reset_binding_clone_count();
        let diagnostics = diagnostics_for(&source_with_depth(depth));
        assert!(diagnostics.is_empty(), "depth {depth}: {diagnostics:#?}");
        (
            crate::semantic_model::binding_clone_count(),
            crate::semantic_model::max_scoped_binding_count(),
        )
    }

    let (shallow_clones, shallow) = binding_work(12);
    let (medium_clones, medium) = binding_work(24);
    let (deep_clones, deep) = binding_work(48);
    assert_eq!(
        (shallow_clones, medium_clones, deep_clones),
        (0, 0, 0),
        "nested cleanup traversal must not clone binding environments"
    );
    assert!(
        shallow < medium && medium < deep,
        "generated nesting must exercise scoped binding retention: \
         shallow={shallow}, medium={medium}, deep={deep}"
    );
    let first_growth = medium - shallow;
    let second_growth = deep - medium;

    assert!(
        second_growth <= first_growth * 3,
        "retained binding slots must remain linear across nested cleanup regions: \
         shallow={shallow}, medium={medium}, deep={deep}"
    );
}

#[test]
fn paired_defer_shares_result_effect_and_recursive_restrictions() {
    for (operand, expected) in [
        ("1", "defer.non_unit"),
        ("parse()?", "defer.propagation"),
        ("begin\n defer ()\n ()\nend", "defer.nested"),
        (
            "begin\n let value = begin\n  defer ()\n  ()\n end\n ()\nend",
            "defer.nested",
        ),
        ("begin\n parse()?\n ()\nend", "defer.propagation"),
        ("consume(later)", "name.unresolved"),
        ("perform Log::write()", "effect.missing_public"),
    ] {
        for deferred in [
            format!("defer {operand}\n"),
            format!("defer\n{operand}\nend\n"),
        ] {
            let text = format!(
                "effect Log\n write() -> ()\nend\nfn parse() -> Result<(), String>\n Ok(())\nend\nfn consume(value: Int) -> ()\n ()\nend\npub fn main() -> Result<(), String>\n{deferred}let later = 1\nOk(())\nend\n"
            );
            let diagnostics = diagnostics_for(&text);
            assert!(
                diagnostics.iter().any(|d| d.id == expected),
                "{text}: {diagnostics:#?}"
            );
        }
    }
}

mod checked_lowering;
mod effects_and_annotations;
