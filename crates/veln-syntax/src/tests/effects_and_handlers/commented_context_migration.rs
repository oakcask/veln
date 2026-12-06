use super::commented_block_migration::assert_block_migration_preserves_comment_subjects;
use super::*;

#[test]
fn formatter_retains_block_chains_when_context_child_newlines_are_not_valid_at_destination() {
    // Calls and collections have different newline rules from the handler's
    // own argument list. Only parse-valid source is used in this matrix.
    for context in [
        "wrap(2 # final argument\n)",
        "wrap(2, # first argument\n3)",
        "wrap(1, 2, # middle argument\n3)",
        "[2 # final item\n]",
        "{ value: 2 # final field\n}",
        "{ \"key\": 2 # final value\n}",
        "wrap([2 # nested collection\n])",
    ] {
        let source = format!(
            "fn sample() -> Int\nhandle (handle\n1 # body\nwith\ninner()\nend) with outer({context})\nend\n"
        );
        assert_block_migration_preserves_comment_subjects(&source, &source);
    }
}

#[test]
fn formatter_retains_the_whole_file_and_direct_chain_on_invalid_context_migration() {
    let block = "handle\n1 # body\nwith\ninner()\nend";
    for chain in [
        format!("handle (handle ({block}) with middle(wrap(2 # middle argument\n))) with outer()"),
        format!(
            "handle (handle ({block}) with middle(wrap(2 # middle argument\n))) with\nouter()\nend"
        ),
        format!(
            "handle (handle ({block}) with\nmiddle()\nend) with outer(wrap(2 # outer argument\n))"
        ),
    ] {
        // Include an independently eligible chain and noncanonical bytes. A
        // failed candidate must discard all output, not redraw a direct suffix
        // or leave an independently formatted part of this file behind.
        let source = format!(
            "fn sample() -> Int\n  {chain}\nend\n\nfn   independent( )->Int\nhandle (handle\n3 # independent body\nwith\nother_inner()\nend) with other_outer()\nend\n"
        );
        assert_block_migration_preserves_comment_subjects(&source, &source);
    }
}

#[test]
fn formatter_migrates_safe_context_call_comments_at_every_chain_level() {
    let source = include_str!(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../examples/specification/fmt/multiple-handler-expressions/migrated_nested_context_comments.veln"
    ));
    let expected = include_str!(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../examples/specification/fmt/multiple-handler-expressions/case-text/migrated-nested-context-comments.txt"
    ));
    assert_block_migration_preserves_comment_subjects(source, expected);
    assert_eq!(expected.matches("\thandle\n").count(), 1);
    assert!(!expected.contains("handle (handle"));

    // Retain actual argument structure and values, not just comment strings or
    // absence of diagnostics (a recovery Missing expression is not an argument).
    for text in [source, expected] {
        let tree = parse(&SourceFile::new("contexts.veln", text)).tree;
        let SyntaxItem::Function(function) = tree.items.last().unwrap() else {
            panic!("expected sample function");
        };
        let BodyLine::Expr { expr, .. } = &function.body[0] else {
            panic!("expected handler chain");
        };
        let mut contexts = Vec::new();
        collect_contexts(expr, &mut contexts);
        assert_eq!(
            contexts,
            [
                ("outer".to_string(), "2".to_string()),
                ("middle".to_string(), "3".to_string()),
                ("inner".to_string(), "4".to_string())
            ],
        );
    }
}

fn collect_contexts(expr: &Expr, contexts: &mut Vec<(String, String)>) {
    if let ExprKind::Handle { entries, .. } = &expr.kind {
        for entry in entries {
            assert_eq!(entry.args.len(), 1);
            let ExprKind::Call { callee, args } = &entry.args[0].kind else {
                panic!("expected context call");
            };
            assert!(
                matches!(&callee.kind, ExprKind::NamePath { segments, .. } if segments == &["wrap"])
            );
            assert_eq!(args.len(), 1);
            let ExprKind::IntLiteral(value) = &args[0].kind else {
                panic!("expected original integer argument, not recovery");
            };
            contexts.push((entry.handler.join("::"), value.clone()));
        }
    }
    expr.for_each_child(&mut |child| collect_contexts(child, contexts));
}

#[test]
fn formatter_keeps_shared_entry_rendering_for_standalone_and_ordinary_handlers() {
    for (expression, changes) in [
        (
            "handle\n1\nwith\nouter(wrap(2) # context call\n)\nend",
            true,
        ),
        (
            "handle (handle 1 # body\nwith inner()) with outer(wrap(2)) # context entry",
            true,
        ),
        (
            "handle (handle 1 # body\nwith inner()) with outer(wrap(2) # context call\n)",
            false,
        ),
    ] {
        let source = format!("fn sample() -> Int\n{expression}\nend\n");
        let parsed = parse(&SourceFile::new("before.veln", source.clone()));
        assert!(parsed.diagnostics.is_empty(), "{:?}", parsed.diagnostics);
        crate::format::reset_commented_block_validation();
        let formatted = format_tree(&parsed.tree);
        assert_eq!(crate::format::commented_block_validation(), (0, 0));
        assert_eq!(formatted != source, changes);
        assert_block_migration_preserves_comment_subjects(&source, &formatted);
    }
}

#[test]
fn formatter_migrates_block_context_calls_with_their_own_delimited_begin() {
    let source = "fn sample() -> Int\nhandle (handle\n1 # body\nwith\ninner(wrap(begin\n2 # context value\nend))\nend) with outer()\nend\n";
    let expected = "fn sample() -> Int\n\thandle\n\t\t1  # body\n\twith\n\t\touter(),\n\t\tinner(wrap(begin\n\t\t\t2  # context value\n\t\tend))\n\tend\nend\n";
    assert_block_migration_preserves_comment_subjects(source, expected);
}

#[test]
fn formatter_keeps_completed_context_comments_out_of_begin_continuations() {
    for (context, rendered_context) in [
        (
            "handle begin\n2\nend with nested() # nested entry\n",
            "handle begin\n\t\t\t2\n\t\tend with nested()  # nested entry\n\t\t",
        ),
        (
            "wrap(begin\n2\nend, 3) # context call\n",
            "wrap(begin\n\t\t\t2\n\t\tend, 3)  # context call\n\t\t",
        ),
        (
            "wrap(2, 3) # context call\n",
            "wrap(2, 3)  # context call\n\t\t",
        ),
    ] {
        for terminal in ["begin\n101\nend with inner()", "\n101\nwith\ninner()\nend"] {
            for body_comment in ["", " # body"] {
                let terminal = terminal.replace("101", &format!("101{body_comment}"));
                for (outer_prefix, outer_suffix) in [(" ", ""), ("\n", "\nend")] {
                    let source = format!(
                        "fn sample() -> Int\nhandle (handle {terminal}) with{outer_prefix}outer({context}){outer_suffix}\nend\n"
                    );
                    let expected = format!(
                        "fn sample() -> Int\n\thandle\n\t\t101{comment}\n\twith\n\t\touter({rendered_context}),\n\t\tinner()\n\tend\nend\n",
                        comment = if body_comment.is_empty() {
                            ""
                        } else {
                            "  # body"
                        },
                    );
                    assert_block_migration_preserves_comment_subjects(&source, &expected);
                }
            }
        }
    }
}

#[test]
fn formatter_keeps_checked_context_continuation_owners() {
    let source = include_str!(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../examples/specification/fmt/multiple-handler-expressions/migrated_context_continuation_owners.veln"
    ));
    let expected = include_str!(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../examples/specification/fmt/multiple-handler-expressions/case-text/migrated-context-continuation-owners.txt"
    ));
    assert_block_migration_preserves_comment_subjects(source, expected);
}

#[test]
fn formatter_keeps_context_continuation_owners_in_standalone_handlers() {
    for context in [
        "handle begin\n2\nend with nested() # nested entry\n",
        "wrap(begin\n2\nend, 3) # context call\n",
        "wrap(2, 3) # context call\n",
    ] {
        for (expression, changes) in [
            (format!("handle 101 with outer({context})"), false),
            (format!("handle\n101\nwith\nouter({context})\nend"), true),
        ] {
            let source = format!("fn sample() -> Int\n{expression}\nend\n");
            let parsed = parse(&SourceFile::new("before.veln", source.clone()));
            assert!(parsed.diagnostics.is_empty(), "{:?}", parsed.diagnostics);
            let formatted = format_tree(&parsed.tree);
            assert_eq!(source != formatted, changes, "{formatted}");
            assert_block_migration_preserves_comment_subjects(&source, &formatted);
        }
    }
}

#[test]
fn formatter_keeps_actual_begin_closing_comment_continuation_behavior() {
    let source =
        "fn sample() -> Int\nhandle\n101\nwith\nouter(begin\n2\nend # closing begin\n)\nend\nend\n";
    let expected = "fn sample() -> Int\n\thandle\n\t\t101\n\twith\n\t\touter(begin\n\t\t\t2\n\t\tend)  # closing begin\n\tend\nend\n";
    // Unlike a completed context call/entry, the begin closing token is
    // intentionally handled by the pre-existing continuation renderer.
    assert_commented_format_round_trip(source, expected);
}

#[test]
fn formatter_migrates_terminated_context_handler_entry_comments() {
    for (context, rendered_context, nested_entries) in [
        (
            "handle\n2\nwith\nnested() # nested entry\nend",
            "handle\n\t\t\t2\n\t\twith\n\t\t\tnested()  # nested entry\n\t\tend",
            &["nested"][..],
        ),
        (
            "handle 2 with\nnested() # nested entry\nend",
            "handle 2 with\n\t\t\tnested()  # nested entry\n\t\tend",
            &["nested"][..],
        ),
        (
            "handle\n# body leading\n2 # body value\n# before with\nwith\n# entry leading\nnested(), # entry comma\nsecond() # final entry\n# before end\nend",
            "handle\n\t\t\t# body leading\n\t\t\t2  # body value\n\t\t\t# before with\n\t\twith\n\t\t\t# entry leading\n\t\t\tnested(),  # entry comma\n\t\t\tsecond()  # final entry\n\t\t\t# before end\n\t\tend",
            &["nested", "second"][..],
        ),
        (
            "handle 2 with\n# entry leading\nnested(), # entry comma\nsecond() # final entry\n# before end\nend",
            "handle 2 with\n\t\t\t# entry leading\n\t\t\tnested(),  # entry comma\n\t\t\tsecond()  # final entry\n\t\t\t# before end\n\t\tend",
            &["nested", "second"][..],
        ),
    ] {
        for terminal in ["begin\n1\nend with inner()", "\n1\nwith\ninner()\nend"] {
            for (outer_prefix, outer_suffix) in [(" ", ""), ("\n", "\nend")] {
                // No leading indentation: token boundaries, not indentation,
                // distinguish the nested end from the enclosing handler list.
                let source = format!(
                    "fn sample() -> Int\nhandle (handle {terminal}) with{outer_prefix}outer({context}){outer_suffix}\nend\n"
                );
                let expected = format!(
                    "fn sample() -> Int\n\thandle\n\t\t1\n\twith\n\t\touter({rendered_context}),\n\t\tinner()\n\tend\nend\n"
                );
                assert_block_migration_preserves_comment_subjects(&source, &expected);
                parse_complete_context_handler(&source);
                assert_terminated_context_structure(&expected, nested_entries);
            }
        }
    }
}

fn parse_complete_context_handler(text: &str) -> Expr {
    fn assert_complete(expr: &Expr) {
        assert!(!matches!(expr.kind, ExprKind::Missing), "{expr:?}");
        expr.for_each_child(&mut assert_complete);
    }
    let parsed = parse(&SourceFile::new("contexts.veln", text));
    assert!(parsed.diagnostics.is_empty(), "{:?}", parsed.diagnostics);
    let SyntaxItem::Function(function) = parsed.tree.items.last().unwrap() else {
        panic!("expected sample function");
    };
    let [BodyLine::Expr { expr, .. }] = function.body.as_slice() else {
        panic!("expected handler chain");
    };
    assert_complete(expr);
    expr.clone()
}

fn assert_terminated_context_structure(text: &str, nested_entries: &[&str]) {
    let expr = parse_complete_context_handler(text);
    let ExprKind::Handle {
        body: HandleBody::Block { body, .. },
        entries,
        terminated: true,
        ..
    } = &expr.kind
    else {
        panic!("expected migrated block list");
    };
    assert_eq!(
        entries
            .iter()
            .map(|entry| entry.handler.join("::"))
            .collect::<Vec<_>>(),
        ["outer", "inner"],
    );
    assert!(
        matches!(body.as_slice(), [BodyLine::Expr { expr, .. }] if matches!(&expr.kind, ExprKind::IntLiteral(value) if value == "1"))
    );
    let [context] = entries[0].args.as_slice() else {
        panic!("expected one context argument");
    };
    let ExprKind::Handle {
        body,
        entries,
        terminated: true,
        ..
    } = &context.kind
    else {
        panic!("expected retained terminated context handler");
    };
    assert_eq!(
        entries
            .iter()
            .map(|entry| entry.handler.join("::"))
            .collect::<Vec<_>>(),
        nested_entries,
    );
    let value = match body {
        HandleBody::Block { body, .. } => {
            let [BodyLine::Expr { expr, .. }] = body.as_slice() else {
                panic!("expected one context body line");
            };
            expr
        }
        HandleBody::Expression(expr) => expr,
    };
    assert!(matches!(&value.kind, ExprKind::IntLiteral(value) if value == "2"));
}

#[test]
fn formatter_retains_unsupported_terminated_context_handler_owners() {
    for context in [
        "handle\n2\nwith\nnested( # entry opening delimiter\n)\nend",
        "handle 2 with\nnested(\n# before entry closing delimiter\n)\nend",
        "(handle\n2\nwith\nnested()\n# grouped closing boundary\nend)",
        "handle\nmatch 2\n# match pattern\n_ => 2\nend\nwith\nnested()\nend",
        "handle\nwrap(begin\n2\nend, begin # competing continuation\n3\nend)\nwith\nnested()\nend",
    ] {
        for terminal in ["begin\n1\nend with inner()", "\n1\nwith\ninner()\nend"] {
            let source = format!(
                "fn sample() -> Int\n  handle (handle {terminal}) with outer({context})\nend\n\nfn   independent( )->Int\nhandle (handle begin\n3 # independent body\nend with other_inner()) with other_outer()\nend\n"
            );
            for text in [source.as_str(), source.trim_end_matches('\n')] {
                assert_block_migration_preserves_comment_subjects(text, text);
            }
        }
    }
}
