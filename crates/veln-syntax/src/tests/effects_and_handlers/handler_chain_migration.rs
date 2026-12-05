use super::*;

#[test]
fn formatter_keeps_non_direct_short_handler_chains_nested() {
    let cases = [(
        concat!(
            "fn call_boundary() -> Int\n",
            "  handle wrap(handle value() with inner()) with outer()\n",
            "end\n",
        ),
        "handle wrap(handle value() with inner()) with outer()",
    )];

    for (source_text, retained) in cases {
        let source = SourceFile::new("main.veln", source_text);
        let output = parse(&source);
        assert!(output.diagnostics.is_empty(), "{:#?}", output.diagnostics);

        let formatted = format_tree(&output.tree);
        assert!(formatted.contains(retained), "{formatted}");
    }
}

#[test]
fn formatter_migrates_mixed_handler_chains_in_both_directions() {
    let source = SourceFile::new(
        "main.veln",
        concat!(
            "fn short_over_list() -> Int\n",
            "  handle (handle value() with\n",
            "    middle(),\n",
            "    inner()\n",
            "  end) with outer()\n",
            "end\n\n",
            "fn list_over_short() -> Int\n",
            "  handle (handle value() with inner()) with\n",
            "    outer(),\n",
            "    middle()\n",
            "  end\n",
            "end\n",
        ),
    );
    let output = parse(&source);
    assert!(output.diagnostics.is_empty(), "{:#?}", output.diagnostics);

    let formatted = format_tree(&output.tree);
    assert_eq!(
        formatted,
        concat!(
            "fn short_over_list() -> Int\n",
            "\thandle value() with\n",
            "\t\touter(),\n",
            "\t\tmiddle(),\n",
            "\t\tinner()\n",
            "\tend\n",
            "end\n\n",
            "fn list_over_short() -> Int\n",
            "\thandle value() with\n",
            "\t\touter(),\n",
            "\t\tmiddle(),\n",
            "\t\tinner()\n",
            "\tend\n",
            "end\n",
        )
    );

    let reparsed = parse(&SourceFile::new("formatted.veln", formatted.clone()));
    assert!(
        reparsed.diagnostics.is_empty(),
        "{:#?}",
        reparsed.diagnostics
    );
    assert_eq!(format_tree(&reparsed.tree), formatted);
}

#[test]
fn formatter_preserves_multi_entry_level_order_across_short_and_block_chains() {
    for (terminal, expected_body) in [
        (
            "value() with\n    inner_first(),\n    inner_last()\n  end",
            "handle value() with\n",
        ),
        (
            "begin\n    value()\n  end with\n    inner_first(),\n    inner_last()\n  end",
            "handle\n\t\tvalue()\n\twith\n",
        ),
        (
            "\n    value()\n  with\n    inner_first(),\n    inner_last()\n  end",
            "handle\n\t\tvalue()\n\twith\n",
        ),
    ] {
        let source = format!(
            "fn ordered() -> Int\n  handle (handle (handle {terminal}) with middle()) with\n    outer_first(),\n    outer_last()\n  end\nend\n"
        );
        let expected = format!(
            "fn ordered() -> Int\n\t{expected_body}\t\touter_first(),\n\t\touter_last(),\n\t\tmiddle(),\n\t\tinner_first(),\n\t\tinner_last()\n\tend\nend\n"
        );
        assert_commented_format_round_trip(&source, &expected);
    }
}

#[test]
fn formatter_migrates_handler_chains_to_explicit_block_bodies() {
    let source = SourceFile::new(
        "main.veln",
        concat!(
            "fn begin_body() -> Int\n",
            "  handle (handle begin\n",
            "    let result = value()\n",
            "    result\n",
            "  end with inner()) with outer()\n",
            "end\n\n",
            "fn existing_block() -> Int\n",
            "  handle (handle\n",
            "    let result = value()\n",
            "    result\n",
            "  with\n",
            "    inner()\n",
            "  end) with\n",
            "    outer(),\n",
            "    middle()\n",
            "  end\n",
            "end\n\n",
            "fn mixed_existing_block() -> Int\n",
            "  handle (handle (handle\n",
            "    let result = value()\n",
            "    result\n",
            "  with\n",
            "    inner()\n",
            "  end) with middle()) with\n",
            "    outer()\n",
            "  end\n",
            "end\n\n",
            "fn single_begin_handler() -> Int\n",
            "  handle begin\n",
            "    let result = value()\n",
            "    result\n",
            "  end with outer()\n",
            "end\n",
        ),
    );
    let output = parse(&source);
    assert!(output.diagnostics.is_empty(), "{:#?}", output.diagnostics);

    let formatted = format_tree(&output.tree);
    assert_eq!(
        formatted,
        concat!(
            "fn begin_body() -> Int\n",
            "\thandle\n",
            "\t\tlet result = value()\n",
            "\t\tresult\n",
            "\twith\n",
            "\t\touter(),\n",
            "\t\tinner()\n",
            "\tend\n",
            "end\n\n",
            "fn existing_block() -> Int\n",
            "\thandle\n",
            "\t\tlet result = value()\n",
            "\t\tresult\n",
            "\twith\n",
            "\t\touter(),\n",
            "\t\tmiddle(),\n",
            "\t\tinner()\n",
            "\tend\n",
            "end\n\n",
            "fn mixed_existing_block() -> Int\n",
            "\thandle\n",
            "\t\tlet result = value()\n",
            "\t\tresult\n",
            "\twith\n",
            "\t\touter(),\n",
            "\t\tmiddle(),\n",
            "\t\tinner()\n",
            "\tend\n",
            "end\n\n",
            "fn single_begin_handler() -> Int\n",
            "\thandle begin\n",
            "\t\tlet result = value()\n",
            "\t\tresult\n",
            "\tend with outer()\n",
            "end\n",
        )
    );

    let reparsed = parse(&SourceFile::new("formatted.veln", formatted.clone()));
    assert!(
        reparsed.diagnostics.is_empty(),
        "{:#?}",
        reparsed.diagnostics
    );
    assert_eq!(format_tree(&reparsed.tree), formatted);
}

#[test]
fn formatter_emits_migrated_and_listed_handler_entries_identically() {
    let source = SourceFile::new(
        "main.veln",
        concat!(
            "fn migrated() -> Int\n",
            "  handle (handle value() with handlers::inner(1)) with handlers::outer(2)\n",
            "end\n\n",
            "fn listed() -> Int\n",
            "  handle value() with\n",
            "    handlers::outer(2),\n",
            "    handlers::inner(1)\n",
            "  end\n",
            "end\n",
        ),
    );
    let output = parse(&source);
    assert!(output.diagnostics.is_empty(), "{:#?}", output.diagnostics);

    let formatted = format_tree(&output.tree);
    assert_eq!(
        formatted,
        concat!(
            "fn migrated() -> Int\n",
            "\thandle value() with\n",
            "\t\thandlers::outer(2),\n",
            "\t\thandlers::inner(1)\n",
            "\tend\n",
            "end\n\n",
            "fn listed() -> Int\n",
            "\thandle value() with\n",
            "\t\thandlers::outer(2),\n",
            "\t\thandlers::inner(1)\n",
            "\tend\n",
            "end\n",
        )
    );
}

#[test]
fn formatter_migrates_alternating_match_terminal_handler_chain_layers() {
    let source = SourceFile::new(
        "main.veln",
        concat!(
            "fn alternating_layers() -> Int\n",
            "  handle (handle (handle (handle (match value()\n",
            "    0 => 1\n",
            "    _ => 2\n",
            "  end) with inner()) with\n",
            "    inner_listed()\n",
            "  end) with middle()) with\n",
            "    outer_listed()\n",
            "  end\n",
            "end\n",
        ),
    );
    let output = parse(&source);
    assert!(output.diagnostics.is_empty(), "{:#?}", output.diagnostics);

    let formatted = format_tree(&output.tree);
    assert_eq!(
        formatted,
        concat!(
            "fn alternating_layers() -> Int\n",
            "\thandle\n",
            "\t\tmatch value()\n",
            "\t\t\t0 => 1\n",
            "\t\t\t_ => 2\n",
            "\t\tend\n",
            "\twith\n",
            "\t\touter_listed(),\n",
            "\t\tmiddle(),\n",
            "\t\tinner_listed(),\n",
            "\t\tinner()\n",
            "\tend\n",
            "end\n",
        )
    );
    let reparsed = parse(&SourceFile::new("formatted.veln", formatted.clone()));
    assert!(
        reparsed.diagnostics.is_empty(),
        "{:#?}",
        reparsed.diagnostics
    );
    assert_eq!(format_tree(&reparsed.tree), formatted);
}

#[test]
fn formatter_migrates_terminal_if_handler_chains_to_explicit_block_bodies() {
    let source = SourceFile::new(
        "main.veln",
        concat!(
            "fn single_handler() -> Int\n",
            "  handle (if first() == 1\n",
            "    1\n",
            "  else\n",
            "    2\n",
            "  end) with outer()\n",
            "end\n\n",
            "fn short_chain() -> Int\n",
            "  handle (handle (if first() == 1\n",
            "    1\n",
            "  else\n",
            "    2\n",
            "  end) with inner()) with outer()\n",
            "end\n\n",
            "fn alternating_layers() -> Int\n",
            "  handle (handle (handle (handle ((if first() == 0\n",
            "    0\n",
            "  else if second() == 2\n",
            "    if first() == 1\n",
            "      handle (handle first() with branch_inner()) with branch_outer()\n",
            "    else\n",
            "      3\n",
            "    end\n",
            "  else\n",
            "    handle (handle second() with fallback_inner()) with fallback_outer()\n",
            "  end)) with inner()) with\n",
            "    inner_listed()\n",
            "  end) with middle()) with\n",
            "    outer_listed()\n",
            "  end\n",
            "end\n",
        ),
    );
    let output = parse(&source);
    assert!(output.diagnostics.is_empty(), "{:#?}", output.diagnostics);

    let formatted = format_tree(&output.tree);
    assert_eq!(
        formatted,
        concat!(
            "fn single_handler() -> Int\n",
            "\thandle\n",
            "\t\tif first() == 1\n",
            "\t\t\t1\n",
            "\t\telse\n",
            "\t\t\t2\n",
            "\t\tend\n",
            "\twith\n",
            "\t\touter()\n",
            "\tend\n",
            "end\n\n",
            "fn short_chain() -> Int\n",
            "\thandle\n",
            "\t\tif first() == 1\n",
            "\t\t\t1\n",
            "\t\telse\n",
            "\t\t\t2\n",
            "\t\tend\n",
            "\twith\n",
            "\t\touter(),\n",
            "\t\tinner()\n",
            "\tend\n",
            "end\n\n",
            "fn alternating_layers() -> Int\n",
            "\thandle\n",
            "\t\tif first() == 0\n",
            "\t\t\t0\n",
            "\t\telse if second() == 2\n",
            "\t\t\tif first() == 1\n",
            "\t\t\t\thandle first() with\n",
            "\t\t\t\t\tbranch_outer(),\n",
            "\t\t\t\t\tbranch_inner()\n",
            "\t\t\t\tend\n",
            "\t\t\telse\n",
            "\t\t\t\t3\n",
            "\t\t\tend\n",
            "\t\telse\n",
            "\t\t\thandle second() with\n",
            "\t\t\t\tfallback_outer(),\n",
            "\t\t\t\tfallback_inner()\n",
            "\t\t\tend\n",
            "\t\tend\n",
            "\twith\n",
            "\t\touter_listed(),\n",
            "\t\tmiddle(),\n",
            "\t\tinner_listed(),\n",
            "\t\tinner()\n",
            "\tend\n",
            "end\n",
        )
    );
    let reparsed = parse(&SourceFile::new("formatted.veln", formatted.clone()));
    assert!(
        reparsed.diagnostics.is_empty(),
        "{:#?}",
        reparsed.diagnostics
    );
    assert_eq!(format_tree(&reparsed.tree), formatted);
}

#[test]
fn formatter_migrates_multiline_nested_short_handler_chains() {
    let source = SourceFile::new(
        "main.veln",
        concat!(
            "fn multiline_complete_chain() -> Int\n",
            "  handle (\n",
            "    handle (handle value() with inner()) with middle()\n",
            "  ) with outer()\n",
            "end\n",
        ),
    );
    let output = parse(&source);
    assert!(output.diagnostics.is_empty(), "{:#?}", output.diagnostics);

    let formatted = format_tree(&output.tree);
    assert_eq!(
        formatted,
        concat!(
            "fn multiline_complete_chain() -> Int\n",
            "\thandle value() with\n",
            "\t\touter(),\n",
            "\t\tmiddle(),\n",
            "\t\tinner()\n",
            "\tend\n",
            "end\n",
        )
    );

    let reparsed = parse(&SourceFile::new("formatted.veln", formatted.clone()));
    assert!(
        reparsed.diagnostics.is_empty(),
        "{:#?}",
        reparsed.diagnostics
    );
    assert_eq!(format_tree(&reparsed.tree), formatted);
}

#[test]
fn formatter_migrates_match_terminal_handler_chains_to_block_bodies() {
    let source = SourceFile::new(
        "main.veln",
        concat!(
            "fn short_only() -> Int\n",
            "  handle (handle (match value()\n",
            "    0 => handle (handle value() with arm_inner()) with arm_outer()\n",
            "    _ => 2\n",
            "  end) with inner()) with outer()\n",
            "end\n\n",
            "fn mixed_grouped() -> Int\n",
            "  handle (handle (match condition()\n",
            "    true => 3\n",
            "    false => 4\n",
            "  end) with\n",
            "    middle(),\n",
            "    inner()\n",
            "  end) with outer()\n",
            "end\n",
        ),
    );
    let output = parse(&source);
    assert!(output.diagnostics.is_empty(), "{:#?}", output.diagnostics);

    let formatted = format_tree(&output.tree);
    assert_eq!(
        formatted,
        concat!(
            "fn short_only() -> Int\n",
            "\thandle\n",
            "\t\tmatch value()\n",
            "\t\t\t0 => handle value() with\n",
            "\t\t\t\tarm_outer(),\n",
            "\t\t\t\tarm_inner()\n",
            "\t\t\tend\n",
            "\t\t\t_ => 2\n",
            "\t\tend\n",
            "\twith\n",
            "\t\touter(),\n",
            "\t\tinner()\n",
            "\tend\n",
            "end\n\n",
            "fn mixed_grouped() -> Int\n",
            "\thandle\n",
            "\t\tmatch condition()\n",
            "\t\t\ttrue => 3\n",
            "\t\t\tfalse => 4\n",
            "\t\tend\n",
            "\twith\n",
            "\t\touter(),\n",
            "\t\tmiddle(),\n",
            "\t\tinner()\n",
            "\tend\n",
            "end\n",
        )
    );

    let reparsed = parse(&SourceFile::new("formatted.veln", formatted.clone()));
    assert!(
        reparsed.diagnostics.is_empty(),
        "{:#?}",
        reparsed.diagnostics
    );
    assert_eq!(format_tree(&reparsed.tree), formatted);
}
