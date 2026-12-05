use super::*;

#[test]
fn terminated_handler_recovery_preserves_the_enclosing_function_end_and_next_item() {
    for invalid in [
        "handle value() with\nend",
        "handle value() with\n  outer()\n  inner()\nend",
        "handle value() with\n  outer\nend",
        "handle value() with outer(), inner()",
        "handle value() with\n  outer()",
        "handle\n  value()\nwith outer()\nend",
    ] {
        let source = SourceFile::new(
            "main.veln",
            format!("fn broken() -> Int\n  {invalid}\nend\n\nfn survivor() -> Int\n  1\nend\n"),
        );
        let output = parse(&source);
        assert!(!output.diagnostics.is_empty(), "{invalid}");
        assert_eq!(
            output.tree.items.len(),
            2,
            "{invalid}: {:#?}",
            output.diagnostics
        );
        let SyntaxItem::Function(survivor) = &output.tree.items[1] else {
            panic!("expected following function for {invalid}");
        };
        assert_eq!(survivor.name.as_deref(), Some("survivor"), "{invalid}");
    }
}

#[test]
fn missing_handler_application_at_eof_reports_a_diagnostic_without_panicking() {
    let source = SourceFile::new("main.veln", "fn broken() -> Int\n  handle 1 with");

    let output = parse(&source);

    assert!(
        output
            .diagnostics
            .iter()
            .any(|diagnostic| diagnostic.id == "parse.handle_expression")
    );
}

#[test]
fn handled_block_missing_with_recovers_at_synthetic_boundaries_without_panicking() {
    for (source_text, expected_items) in [
        (
            concat!(
                "fn broken() -> Int\n",
                "  handle\n",
                "    1\n",
                "end\n\n",
                "fn survivor() -> Int\n",
                "  1\n",
                "end\n",
            ),
            2,
        ),
        ("fn broken() -> Int\n  handle\n    1", 1),
        (
            concat!(
                "fn broken() -> Int\n",
                "  handle\n",
                "    1\n",
                "fn survivor() -> Int\n",
                "  1\n",
                "end\n",
            ),
            2,
        ),
    ] {
        let output = parse(&SourceFile::new("main.veln", source_text));

        assert!(
            output
                .diagnostics
                .iter()
                .any(|diagnostic| diagnostic.id == "parse.handle_expression"),
            "{:#?}",
            output.diagnostics
        );
        assert_eq!(
            output.tree.items.len(),
            expected_items,
            "{:#?}",
            output.diagnostics
        );
        if expected_items == 2 {
            assert!(matches!(
                &output.tree.items[1],
                SyntaxItem::Function(function)
                    if function.name.as_deref() == Some("survivor")
            ));
        }
    }
}

#[test]
fn missing_handler_end_preserves_enclosing_control_flow_boundaries() {
    for (control, unexpected_diagnostic) in [
        (
            concat!(
                "if true\n",
                "    handle 1 with\n",
                "      outer()\n",
                "  else\n",
                "    2\n",
                "  end",
            ),
            "parse.if_missing_else",
        ),
        (
            concat!(
                "match 0\n",
                "    0 => handle 1 with\n",
                "      outer()\n",
                "    _ => 2\n",
                "  end",
            ),
            "parse.match_arm",
        ),
    ] {
        let source = SourceFile::new(
            "main.veln",
            format!("fn broken() -> Int\n  {control}\nend\n\nfn survivor() -> Int\n  1\nend\n"),
        );
        let output = parse(&source);
        let diagnostic_ids = output
            .diagnostics
            .iter()
            .map(|diagnostic| diagnostic.id)
            .collect::<Vec<_>>();

        assert!(
            diagnostic_ids.contains(&"parse.handle_missing_end"),
            "{:#?}",
            output.diagnostics
        );
        assert!(
            !diagnostic_ids.contains(&unexpected_diagnostic),
            "{:#?}",
            output.diagnostics
        );
        assert!(matches!(
            output.tree.items.as_slice(),
            [SyntaxItem::Function(broken), SyntaxItem::Function(survivor)]
                if broken.name.as_deref() == Some("broken")
                    && broken.end_present
                    && survivor.name.as_deref() == Some("survivor")
                    && survivor.end_present
        ));
    }
}

#[test]
fn terminated_handlers_preserve_module_values_and_nested_cleanup_blocks() {
    let source = SourceFile::new(
        "main.veln",
        concat!(
            "let answer: Int = handle 1 with\n",
            "  outer()\n",
            "end\n\n",
            "fn embedded() -> Int\n",
            "  consume(handle\n",
            "    defer\n",
            "      ()\n",
            "    end\n",
            "    1\n",
            "  with\n",
            "    outer()\n",
            "  end)\n",
            "end\n",
        ),
    );

    let output = parse(&source);
    assert!(output.diagnostics.is_empty(), "{:#?}", output.diagnostics);
    assert_eq!(output.tree.items.len(), 2);
}

#[test]
fn unterminated_handler_recovery_stops_before_the_next_top_level_item() {
    let source = SourceFile::new(
        "main.veln",
        concat!(
            "fn broken() -> Int\n",
            "  handle value() with\n",
            "    outer()\n",
            "fn survivor() -> Int\n",
            "  1\n",
            "end\n",
        ),
    );

    let output = parse(&source);
    assert!(!output.diagnostics.is_empty());
    assert_eq!(output.tree.items.len(), 2, "{:#?}", output.diagnostics);
    let SyntaxItem::Function(survivor) = &output.tree.items[1] else {
        panic!("expected following function");
    };
    assert_eq!(survivor.name.as_deref(), Some("survivor"));
}

#[test]
fn unterminated_handler_preserves_following_module_value_and_function_items() {
    let source_text = concat!(
        "fn broken() -> Int\n",
        "  handle 1 with\n",
        "    outer()\n",
        "let survivor: Int = handle 1 with\n",
        "  outer()\n",
        "end\n\n",
        "fn after() -> Int\n",
        "  survivor\n",
        "end\n",
    );
    let survivor_start = source_text.find("let survivor").expect("survivor offset");

    let output = parse(&SourceFile::new("main.veln", source_text));

    assert!(!output.diagnostics.is_empty());
    assert!(matches!(
        output.tree.items.as_slice(),
        [
            SyntaxItem::Function(broken),
            SyntaxItem::ModuleValue(survivor),
            SyntaxItem::Function(after),
        ] if broken.name.as_deref() == Some("broken")
            && survivor.name.as_deref() == Some("survivor")
            && after.name.as_deref() == Some("after")
    ));
    assert!(
        output.diagnostics.iter().all(|diagnostic| diagnostic
            .span
            .as_ref()
            .is_none_or(|span| span.start.offset <= survivor_start)),
        "{:#?}",
        output.diagnostics
    );
}

#[test]
fn unterminated_handler_argument_preserves_both_function_boundaries() {
    let source_text = concat!(
        "fn broken() -> Int\n",
        "  handle 1 with\n",
        "    outer(\n",
        "  end\n",
        "end\n\n",
        "fn survivor() -> Int\n",
        "  1\n",
        "end\n",
    );
    let survivor_start = source_text.find("fn survivor").expect("survivor offset");
    let output = parse(&SourceFile::new("main.veln", source_text));

    assert!(!output.diagnostics.is_empty());
    assert!(matches!(
        output.tree.items.as_slice(),
        [SyntaxItem::Function(broken), SyntaxItem::Function(survivor)]
            if broken.name.as_deref() == Some("broken")
                && broken.end_present
                && survivor.name.as_deref() == Some("survivor")
                && survivor.end_present
    ));
    assert!(
        output.diagnostics.iter().all(|diagnostic| diagnostic
            .span
            .as_ref()
            .is_none_or(|span| span.end.offset <= survivor_start)),
        "{:#?}",
        output.diagnostics
    );
}
