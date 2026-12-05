use super::*;

#[test]
fn malformed_multiline_match_recovery_lookahead_grows_linearly() {
    fn lookahead_work(line_count: usize) -> (usize, usize) {
        let mut text = String::from("fn malformed(value: Int) -> Int\n  match value\n");
        for _ in 0..line_count {
            text.push_str("    (\n");
        }
        text.push_str("  end\nend\n");
        let source = SourceFile::new("cleanup.veln", text);
        let token_count = lex(&source).tokens.len();

        crate::parser::reset_match_arm_lookahead_token_visits();
        let output = parse(&source);
        assert_eq!(output.tree.lossless_tokens().count(), token_count);
        (
            crate::parser::match_arm_lookahead_token_visits(),
            token_count,
        )
    }

    let (shallow_work, shallow_tokens) = lookahead_work(32);
    let (deep_work, deep_tokens) = lookahead_work(64);
    assert!(
        shallow_work > 0 && deep_work > shallow_work,
        "generated malformed matches must exercise recovery lookahead: \
         shallow={shallow_work}/{shallow_tokens}, deep={deep_work}/{deep_tokens}"
    );
    assert!(
        deep_work <= shallow_work * 2,
        "match-arm recovery lookahead must remain linear: \
         shallow={shallow_work}/{shallow_tokens}, deep={deep_work}/{deep_tokens}"
    );
    assert!(
        shallow_work <= shallow_tokens * 2 && deep_work <= deep_tokens * 2,
        "match-arm recovery lookahead must remain proportional to input tokens: \
         shallow={shallow_work}/{shallow_tokens}, deep={deep_work}/{deep_tokens}"
    );
}

#[test]
fn repeated_cleanup_and_typed_local_boundary_classification_is_linear() {
    fn boundary_work(pair_count: usize) -> usize {
        let mut text = String::from("fn repeated() -> Int\n");
        for index in 0..pair_count {
            text.push_str(" defer\n  release()\n end\n");
            text.push_str(&format!(" let value{index}: Int = {index}\n"));
        }
        text.push_str(" 0\nend\n");
        let source = SourceFile::new("cleanup.veln", text);
        let expected_token_count = lex(&source).tokens.len();

        crate::parser::reset_cleanup_boundary_classifier_work();
        let output = parse(&source);
        assert!(output.diagnostics.is_empty(), "{:#?}", output.diagnostics);
        assert_eq!(output.tree.items.len(), 1);
        assert_eq!(output.tree.lossless_tokens().count(), expected_token_count);
        crate::parser::cleanup_boundary_classifier_work()
    }

    let pair_counts = [64, 128];
    let work = pair_counts.map(boundary_work);

    assert!(
        work[0] > 0 && work[1] > work[0],
        "generated cleanup/local pairs must exercise boundary classification: \
         pairs={pair_counts:?}, work={work:?}"
    );
    assert!(
        work[1] <= work[0] * 2 + pair_counts[1],
        "doubling adjacent cleanup/local pairs must add only linear boundary work: \
         pairs={pair_counts:?}, work={work:?}"
    );
}

#[test]
fn rejects_excessive_cleanup_nesting_without_aborting() {
    let depth = 800;
    let mut text = String::from("fn deeply_nested() -> ()\n ");
    for _ in 0..depth {
        text.push_str("begin\n ");
    }
    text.push_str("()\n");
    for _ in 0..depth {
        text.push_str(" end\n");
    }
    text.push_str("end\n");

    let source = SourceFile::new("deep-cleanup.veln", text);
    let output = parse(&source);

    assert!(
        output
            .diagnostics
            .iter()
            .any(|diagnostic| diagnostic.id == "parse.cleanup_nesting_limit")
    );
    assert_eq!(
        output.tree.lossless_tokens().count(),
        lex(&source).tokens.len()
    );
}

#[test]
fn rejects_two_thousand_directly_nested_defer_statements_without_aborting() {
    let depth = 2_000;
    let mut text = String::from("fn deeply_deferred() -> ()\n");
    for _ in 0..depth {
        text.push_str(" defer\n");
    }
    text.push_str(" ()\n");
    for _ in 0..depth {
        text.push_str(" end\n");
    }
    text.push_str("end\n");

    let source = SourceFile::new("deep-defer.veln", text);
    let output = parse(&source);

    assert!(
        output
            .diagnostics
            .iter()
            .any(|diagnostic| diagnostic.id == "parse.cleanup_nesting_limit")
    );
    assert_eq!(
        output.tree.lossless_tokens().count(),
        lex(&source).tokens.len()
    );
}

#[test]
fn shares_cleanup_nesting_limit_across_defer_and_begin_parsers() {
    for (total_forms, expect_limit) in [(128, false), (129, true)] {
        let mut text = String::from("fn mixed_cleanup() -> ()\n defer\n");
        for _ in 1..total_forms {
            text.push_str(" begin\n");
        }
        text.push_str(" ()\n");
        for _ in 1..total_forms {
            text.push_str(" end\n");
        }
        text.push_str(" end\nend\n");

        let source = SourceFile::new("mixed-cleanup.veln", text);
        let expected_token_count = lex(&source).tokens.len();
        let output = parse(&source);
        let has_limit = output
            .diagnostics
            .iter()
            .any(|diagnostic| diagnostic.id == "parse.cleanup_nesting_limit");

        assert_eq!(has_limit, expect_limit, "{:#?}", output.diagnostics);
        if !expect_limit {
            assert!(output.diagnostics.is_empty(), "{:#?}", output.diagnostics);
        }
        assert_eq!(output.tree.lossless_tokens().count(), expected_token_count);
    }
}

#[test]
fn shares_cleanup_nesting_limit_with_handled_blocks() {
    for (total_forms, expect_limit) in [(128, false), (129, true)] {
        let mut text = String::from("fn handled_cleanup() -> ()\n");
        for _ in 0..total_forms {
            text.push_str(" handle\n");
        }
        text.push_str(" ()\n");
        for _ in 0..total_forms {
            text.push_str(" with\n  handler()\n end\n");
        }
        text.push_str("end\n");

        let source = SourceFile::new("handled-cleanup.veln", text);
        let expected_token_count = lex(&source).tokens.len();
        let output = parse(&source);
        let has_limit = output
            .diagnostics
            .iter()
            .any(|diagnostic| diagnostic.id == "parse.cleanup_nesting_limit");

        assert_eq!(has_limit, expect_limit, "{:#?}", output.diagnostics);
        if !expect_limit {
            assert!(output.diagnostics.is_empty(), "{:#?}", output.diagnostics);
        }
        assert_eq!(output.tree.lossless_tokens().count(), expected_token_count);
    }
}

#[test]
fn shares_cleanup_nesting_limit_across_begin_defer_and_handled_blocks() {
    for (total_forms, expect_limit) in [(128, false), (129, true)] {
        let mut text = String::from("fn mixed_handled_cleanup() -> ()\n");
        let mut forms = Vec::with_capacity(total_forms);
        for index in 0..total_forms {
            let form = match index % 3 {
                0 => "begin",
                1 => "defer",
                _ => "handle",
            };
            forms.push(form);
            text.push(' ');
            text.push_str(form);
            text.push('\n');
        }
        text.push_str(" ()\n");
        for form in forms.into_iter().rev() {
            if form == "handle" {
                text.push_str(" with\n  handler()\n");
            }
            text.push_str(" end\n");
        }
        text.push_str("end\n");

        let source = SourceFile::new("mixed-handled-cleanup.veln", text);
        let expected_token_count = lex(&source).tokens.len();
        let output = parse(&source);
        let has_limit = output
            .diagnostics
            .iter()
            .any(|diagnostic| diagnostic.id == "parse.cleanup_nesting_limit");

        assert_eq!(has_limit, expect_limit, "{:#?}", output.diagnostics);
        if !expect_limit {
            assert!(output.diagnostics.is_empty(), "{:#?}", output.diagnostics);
        }
        assert_eq!(output.tree.lossless_tokens().count(), expected_token_count);
    }
}

#[test]
fn rejects_deep_and_mixed_handled_cleanup_without_aborting() {
    for mixed in [false, true] {
        let total_forms = 800;
        let mut text = String::from("fn handled_cleanup() -> ()\n");
        let mut forms = Vec::with_capacity(total_forms);
        for index in 0..total_forms {
            let form = if mixed && index % 3 == 0 {
                "begin"
            } else if mixed && index % 3 == 1 {
                "defer"
            } else {
                "handle"
            };
            forms.push(form);
            text.push(' ');
            text.push_str(form);
            text.push('\n');
        }
        text.push_str(" ()\n");
        for form in forms.into_iter().rev() {
            if form == "handle" {
                text.push_str(" with\n  handler()\n");
            }
            text.push_str(" end\n");
        }
        text.push_str("end\n");

        let source = SourceFile::new("deep-handled-cleanup.veln", text);
        let expected_token_count = lex(&source).tokens.len();
        let output = parse(&source);
        assert!(
            output
                .diagnostics
                .iter()
                .any(|diagnostic| diagnostic.id == "parse.cleanup_nesting_limit"),
            "{:#?}",
            output.diagnostics
        );
        assert_eq!(output.tree.lossless_tokens().count(), expected_token_count);
    }
}

#[test]
fn rejects_excessive_alternating_cleanup_nesting_without_aborting() {
    let total_forms = 129;
    let mut text = String::from("fn alternating_cleanup() -> ()\n defer\n");
    for index in 1..total_forms {
        if index % 2 == 0 {
            text.push_str(" defer\n");
        } else {
            text.push_str(" begin\n");
        }
    }
    text.push_str(" ()\n");
    for _ in 1..total_forms {
        text.push_str(" end\n");
    }
    text.push_str(" end\nend\n");

    let source = SourceFile::new("alternating-cleanup.veln", text);
    let expected_token_count = lex(&source).tokens.len();
    let output = parse(&source);

    assert!(
        output
            .diagnostics
            .iter()
            .any(|diagnostic| diagnostic.id == "parse.cleanup_nesting_limit"),
        "{:#?}",
        output.diagnostics
    );
    assert_eq!(output.tree.lossless_tokens().count(), expected_token_count);
}

#[test]
fn overdeep_cleanup_recovery_preserves_the_following_declaration() {
    for form in ["begin", "defer"] {
        let total_forms = 129;
        let mut text = String::from("fn recovered() -> ()\n");
        for _ in 0..total_forms {
            text.push(' ');
            text.push_str(form);
            text.push('\n');
        }
        text.push_str(" ()\n");
        for _ in 0..total_forms {
            text.push_str(" end\n");
        }
        text.push_str("end\nfn following() -> Int\n  1\nend\n");

        let source = SourceFile::new("overdeep-recovery.veln", text);
        let expected_token_count = lex(&source).tokens.len();
        let output = parse(&source);
        let function_names = output
            .tree
            .items
            .iter()
            .filter_map(|item| match item {
                SyntaxItem::Function(function) => function.name.as_deref(),
                _ => None,
            })
            .collect::<Vec<_>>();

        assert!(
            output
                .diagnostics
                .iter()
                .any(|diagnostic| diagnostic.id == "parse.cleanup_nesting_limit"),
            "{form}: {:#?}",
            output.diagnostics
        );
        assert_eq!(function_names, ["recovered", "following"], "{form}");
        assert_eq!(
            output.tree.lossless_tokens().count(),
            expected_token_count,
            "{form}"
        );
    }
}

#[test]
fn lossless_tree_handles_large_flat_binary_expression_without_input_depth_recursion() {
    let term_count = 10_000;
    let mut text = String::from("fn flat() -> Int\n  0");
    for _ in 1..term_count {
        text.push_str(" + 0");
    }
    text.push_str("\nend\n");

    let source = SourceFile::new("flat.veln", text);
    let expected_token_count = lex(&source).tokens.len();
    let output = parse(&source);

    assert!(output.diagnostics.is_empty(), "{:#?}", output.diagnostics);
    assert_eq!(output.tree.lossless_tokens().count(), expected_token_count);

    // The parsed binary AST is deliberately left-deep. Avoid making its
    // recursive drop behavior part of this lossless-tree construction test.
    std::mem::forget(output);
}
