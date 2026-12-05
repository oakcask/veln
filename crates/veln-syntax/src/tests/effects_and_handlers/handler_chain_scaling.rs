use super::*;

#[test]
fn formatter_preserves_parseability_at_cleanup_nesting_limit() {
    for terminal in [
        HandlerChainTerminal::Begin,
        HandlerChainTerminal::Block,
        HandlerChainTerminal::Match,
        HandlerChainTerminal::If,
    ] {
        let safe = handler_chain_with_nested_context(terminal, 127);
        let parsed = parse(&SourceFile::new("safe.veln", safe.clone()));
        assert!(parsed.diagnostics.is_empty(), "{:#?}", parsed.diagnostics);
        let formatted = format_tree(&parsed.tree);
        assert_ne!(formatted, safe);
        let reparsed = parse(&SourceFile::new("safe-formatted.veln", formatted));
        assert!(
            reparsed.diagnostics.is_empty(),
            "{:#?}",
            reparsed.diagnostics
        );

        let boundary = handler_chain_with_nested_context(terminal, 128);
        let parsed = parse(&SourceFile::new("boundary.veln", boundary.clone()));
        assert!(parsed.diagnostics.is_empty(), "{:#?}", parsed.diagnostics);
        assert_eq!(format_tree(&parsed.tree), boundary);
    }
}

#[test]
fn formatter_preserves_parseability_when_migrations_combine_cleanup_depth() {
    let safe = nested_migrating_handler_chains(126);
    let parsed = parse(&SourceFile::new("combined-safe.veln", safe.clone()));
    assert!(parsed.diagnostics.is_empty(), "{:#?}", parsed.diagnostics);
    let formatted = format_tree(&parsed.tree);
    assert_ne!(formatted, safe);
    let reparsed = parse(&SourceFile::new("combined-safe-formatted.veln", formatted));
    assert!(
        reparsed.diagnostics.is_empty(),
        "{:#?}",
        reparsed.diagnostics
    );

    let boundary = nested_migrating_handler_chains(127);
    let parsed = parse(&SourceFile::new("combined-boundary.veln", boundary.clone()));
    assert!(parsed.diagnostics.is_empty(), "{:#?}", parsed.diagnostics);
    assert_eq!(format_tree(&parsed.tree), boundary);
}

#[derive(Clone, Copy)]
enum HandlerChainTerminal {
    Begin,
    Block,
    Match,
    If,
}

fn handler_chain_with_nested_context(terminal: HandlerChainTerminal, depth: usize) -> String {
    let terminal = match terminal {
        HandlerChainTerminal::Begin => {
            "handle (handle begin\n    1\n  end with inner()) with outer".to_string()
        }
        HandlerChainTerminal::Block => {
            "handle (handle\n    1\n  with\n    inner()\n  end) with outer".to_string()
        }
        HandlerChainTerminal::Match => {
            "handle (handle (match 1\n    _ => 1\n  end) with inner()) with outer".to_string()
        }
        HandlerChainTerminal::If => {
            "handle (handle (if true\n    1\n  else\n    2\n  end) with inner()) with outer"
                .to_string()
        }
    };
    format!(
        "fn sample() -> Int\n  {terminal}({})\nend\n",
        nested_begin_expression(depth)
    )
}

fn nested_migrating_handler_chains(depth: usize) -> String {
    let inner = format!(
        "handle (handle begin\n      2\n    end with second_inner()) with second_outer({})",
        nested_begin_expression(depth)
    );
    format!(
        "fn combined() -> Int\n  handle (handle begin\n    1\n  end with first_inner()) with first_outer({inner})\nend\n"
    )
}

fn nested_begin_expression(depth: usize) -> String {
    format!("{}0{}", "begin\n".repeat(depth), "\nend".repeat(depth))
}

#[test]
fn formatter_stabilizes_nested_migrations_across_call_boundaries() {
    assert_nested_call_boundary_format_stable(2);
}

#[test]
fn formatter_scales_across_repeated_call_boundary_migrations() {
    assert_nested_call_boundary_format_stable(16);
    assert_nested_call_boundary_format_stable(20);

    let original = mixed_call_boundary_candidate_visits(8);
    let larger = mixed_call_boundary_candidate_visits(16);
    assert!(original <= 2 * 8, "unexpected original visits: {original}");
    assert!(larger <= 2 * 16, "unexpected larger visits: {larger}");
    assert!(
        larger <= original.saturating_mul(2),
        "doubling mixed call-boundary depth grew visits from {original} to {larger}"
    );
}

fn assert_nested_call_boundary_format_stable(depth: usize) {
    let mut expr = "value()".to_string();
    for _ in 0..depth {
        expr = format!("handle (handle wrap({expr}) with inner()) with outer()");
    }
    let source = SourceFile::new(
        "main.veln",
        format!("fn nested_call_boundary() -> Int\n  {expr}\nend\n"),
    );
    let output = parse(&source);
    assert!(output.diagnostics.is_empty(), "{:#?}", output.diagnostics);

    let formatted = format_tree(&output.tree);
    assert!(formatted.contains("outer(),\n"), "{formatted}");

    let reparsed = parse(&SourceFile::new("formatted.veln", formatted.clone()));
    assert!(
        reparsed.diagnostics.is_empty(),
        "{:#?}",
        reparsed.diagnostics
    );
    assert_eq!(format_tree(&reparsed.tree), formatted);
}

fn mixed_call_boundary_candidate_visits(depth: usize) -> usize {
    let mut expr = "value()".to_string();
    for _ in 0..depth {
        expr = format!("handle (handle wrap({expr}) with\n  inner()\nend) with outer()");
    }
    let source = SourceFile::new(
        "main.veln",
        format!("fn nested_mixed_call_boundary() -> Int\n  {expr}\nend\n"),
    );
    let output = parse(&source);
    assert!(output.diagnostics.is_empty(), "{:#?}", output.diagnostics);

    crate::format::reset_mixed_handle_chain_candidates();
    let formatted = format_tree(&output.tree);
    assert!(formatted.contains("outer()"), "{formatted}");
    crate::format::mixed_handle_chain_candidates()
}

#[test]
fn terminated_handler_suppression_stops_at_an_independent_expression_boundary() {
    let source = SourceFile::new(
        "main.veln",
        concat!(
            "fn independent_call() -> Int\n",
            "  handle wrap(handle (handle value() with inner()) with middle()) with\n",
            "    listed()\n",
            "  end\n",
            "end\n",
        ),
    );
    let output = parse(&source);
    assert!(output.diagnostics.is_empty(), "{:#?}", output.diagnostics);

    let formatted = format_tree(&output.tree);
    assert!(
        formatted.contains(concat!(
            "wrap(handle value() with\n",
            "\t\tmiddle(),\n",
            "\t\tinner()\n",
            "\tend)"
        )),
        "{formatted}"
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
fn short_handler_comment_lookup_work_scales_with_candidates_not_comments() {
    let original = short_handler_comment_range_queries(32, 32);
    let larger = short_handler_comment_range_queries(64, 64);

    assert!(
        original.0 <= 2 * 32,
        "unexpected original range queries: {}",
        original.0
    );
    assert!(
        larger.0 <= 2 * 64,
        "unexpected larger range queries: {}",
        larger.0
    );
    assert!(
        larger.0 <= original.0.saturating_mul(2),
        "doubling comments and candidates grew range queries from {} to {}",
        original.0,
        larger.0
    );
    assert_eq!(
        original.1, 0,
        "unrelated comment keys entered a candidate range"
    );
    assert_eq!(
        larger.1, 0,
        "unrelated comment keys entered a candidate range"
    );
}

fn short_handler_comment_range_queries(comment_count: usize, chain_count: usize) -> (usize, usize) {
    let mut source_text = String::new();
    for index in 0..chain_count {
        source_text.push_str(&format!(
            "fn chain{index}() -> Int\n  handle (handle value() with inner()) with outer()\nend\n\n"
        ));
    }
    for index in 0..comment_count {
        source_text.push_str(&format!(
            "# unrelated {index}\nfn unrelated{index}() -> Int\n  {index}\nend\n\n"
        ));
    }

    let source = SourceFile::new("main.veln", source_text);
    let output = parse(&source);
    assert!(output.diagnostics.is_empty(), "{:#?}", output.diagnostics);

    crate::format::reset_comment_range_queries();
    let formatted = format_tree(&output.tree);
    assert_eq!(formatted.matches("\t\touter(),").count(), chain_count);
    (
        crate::format::comment_range_queries(),
        crate::format::comment_range_keys_inspected(),
    )
}

#[test]
fn formatter_preserves_cleanup_limit_for_commented_existing_blocks() {
    for (depth, migrates) in [(127, true), (128, false)] {
        let source = handler_chain_with_nested_context(HandlerChainTerminal::Block, depth)
            .replacen("    1\n", "    1 # retained body\n", 1);
        let parsed = parse(&SourceFile::new("commented.veln", source.clone()));
        assert!(parsed.diagnostics.is_empty(), "{:#?}", parsed.diagnostics);
        let formatted = format_tree(&parsed.tree);
        assert_eq!(formatted != source, migrates);
        assert_commented_format_round_trip(&source, &formatted);
    }
}

#[test]
fn commented_block_terminal_lookup_does_not_scan_unrelated_later_comments() {
    for closing_comments in [false, true] {
        let original = commented_block_terminal_queries(32, closing_comments);
        let larger = commented_block_terminal_queries(64, closing_comments);
        assert_eq!(
            original.0, 33,
            "each block and the function query their end"
        );
        assert_eq!(larger.0, 65, "each block and the function query their end");
        assert!(larger.0 <= original.0 * 2);
        assert_eq!(original.1, if closing_comments { 32 } else { 0 });
        assert_eq!(larger.1, if closing_comments { 64 } else { 0 });
        assert!(larger.1 <= original.1 * 2);
    }
}

fn commented_block_terminal_queries(count: usize, closing_comments: bool) -> (usize, usize) {
    // All candidates and unrelated comments share a function: declaration-end
    // emission must not consume the later comments before the block lookups.
    let mut source = String::from("fn sample() -> Int\n");
    for index in 0..count {
        source.push_str(&format!(
            "handle (handle\n1 # body {index}\nwith\ninner()\n{}end) with outer()\n",
            if closing_comments {
                format!("# closing {index}\n")
            } else {
                String::new()
            },
        ));
    }
    for index in 0..count {
        source.push_str(&format!("# later {index}\n1\n"));
    }
    source.push_str("end\n");
    let parsed = parse(&SourceFile::new("sample.veln", source.clone()));
    assert!(parsed.diagnostics.is_empty(), "{:#?}", parsed.diagnostics);

    crate::format::reset_before_comment_queries();
    crate::format::reset_commented_block_validation();
    let formatted = format_tree(&parsed.tree);
    let queries = crate::format::before_comment_queries();
    assert_eq!(
        crate::format::commented_block_validation(),
        (1, formatted.len()),
        "validate the candidate once per file, not once per chain",
    );
    assert_eq!(formatted.matches("\thandle\n").count(), count);
    assert_eq!(
        formatted.matches("\t\touter(),\n\t\tinner()\n").count(),
        count
    );
    for index in 0..count {
        assert!(formatted.contains(&format!("\t\t1  # body {index}\n")));
        assert!(formatted.contains(&format!("\t# later {index}\n\t1\n")));
        if closing_comments {
            assert!(formatted.contains(&format!("\t\tinner()\n\t\t# closing {index}\n\tend\n")));
        }
    }
    assert_eq!(formatted.matches("# later ").count(), count);
    assert_commented_format_round_trip(&source, &formatted);
    eprintln!("block terminal lookup count={count} closing={closing_comments}: {queries:?}");
    queries
}
