use super::*;

#[test]
fn direct_conditional_bodies_preserve_scopes_comments_and_lossless_tokens() {
    let canonical = "fn choose(first: Bool, second: Bool)\n\tif first  # header\n\t\t# first line\n\t\tlet value = compute()\n\t\tdefer cleanup(value)  # expression cleanup\n\t\tdefer  # block cleanup\n\t\t\tcleanup(value)\n\t\tend\n\t\tbegin  # explicit inner scope\n\t\t\tdefer cleanup(value)\n\t\t\t()\n\t\tend  # inner end\n\t\tfinish(value)  # result\n\t# between branches\n\telse if second  # next header\n\t\tlet value = other()\n\t\tdefer cleanup(value)\n\t\tdefer\n\t\t\tcleanup(value)\n\t\tend\n\t\tfinish(value)\n\telse  # fallback\n\t\tlet value = fallback()\n\t\tdefer cleanup(value)\n\t\tdefer\n\t\t\tcleanup(value)\n\t\tend\n\t\tfinish(value)\n\tend  # conditional end\nend\n";
    let flat = canonical
        .lines()
        .map(str::trim_start)
        .collect::<Vec<_>>()
        .join("\n")
        + "\n";
    for input in [canonical, flat.as_str()] {
        let source = SourceFile::new("branches.veln", input);
        let parsed = parse(&source);
        assert!(parsed.diagnostics.is_empty(), "{:#?}", parsed.diagnostics);
        assert_eq!(
            parsed.tree.lossless_tokens().cloned().collect::<Vec<_>>(),
            lex(&source).tokens
        );
        let nodes = parsed
            .tree
            .descendant_nodes()
            .map(|n| n.kind)
            .collect::<Vec<_>>();
        assert_eq!(
            nodes
                .iter()
                .filter(|&&k| k == SyntaxNodeKind::BranchBody)
                .count(),
            3
        );
        assert_eq!(
            nodes
                .iter()
                .filter(|&&k| k == SyntaxNodeKind::BeginExpr)
                .count(),
            1
        );
        let formatted = format_tree(&parsed.tree);
        assert_eq!(formatted, canonical);
        let again = parse(&SourceFile::new("branches.veln", formatted.clone()));
        assert!(again.diagnostics.is_empty());
        assert_eq!(format_tree(&again.tree), formatted);
    }
}

#[test]
fn direct_conditional_nested_delimiters_and_satisfy_ignore_indentation() {
    let input = "fn choose(flag: Bool)\nif flag\nlet value = (handle compute() with fixed())\nmatch value\nSome(x) => begin\nlet y = x\ny\nend\nNone => if flag\nlet z = 1\nz\nelse\n0\nend\nend\nlet pending = _ satisfy candidate => candidate > 0\ndefer\nif flag\n()\nend\nend\npending\nelse\n()\nend\nend\n";
    let source = SourceFile::new("nested.veln", input);
    let parsed = parse(&source);
    assert!(parsed.diagnostics.is_empty(), "{:#?}", parsed.diagnostics);
    assert_eq!(
        parsed.tree.lossless_tokens().cloned().collect::<Vec<_>>(),
        lex(&source).tokens
    );
    let formatted = format_tree(&parsed.tree);
    let again = parse(&SourceFile::new("nested.veln", formatted.clone()));
    assert!(again.diagnostics.is_empty(), "{:#?}", again.diagnostics);
    assert_eq!(format_tree(&again.tree), formatted);
}

#[test]
fn direct_conditional_header_newlines_are_required_and_recovery_keeps_siblings() {
    for body in [
        "if true 1\nelse\n()\nend",
        "if true\n()\nelse ()\nend",
        "if true\n()\nelse if false 1\nelse\n()\nend",
    ] {
        let source = SourceFile::new(
            "recovery.veln",
            format!("fn broken()\n{body}\nend\nfn following()\n()\nend\n"),
        );
        let parsed = parse(&source);
        let diagnostic = parsed
            .diagnostics
            .iter()
            .find(|d| d.id == "parse.expected_newline")
            .expect("missing header newline");
        assert_eq!(diagnostic.related.len(), 1);
        assert!(parsed.tree.items.iter().any(
            |i| matches!(i, SyntaxItem::Function(f) if f.name.as_deref() == Some("following"))
        ));
        assert_eq!(
            parsed.tree.lossless_tokens().cloned().collect::<Vec<_>>(),
            lex(&source).tokens
        );
    }
}

#[test]
fn direct_conditional_headers_at_eof_report_diagnostics_and_preserve_tokens() {
    // These are actual file ends, not recovery boundaries before another token.
    for (input, missing_condition) in [
        ("fn broken()\nif true", false),
        ("fn broken()\nif", true),
        ("fn broken()\nif true\n()\nelse", false),
        ("fn broken()\nif true\n()\nelse if false", false),
    ] {
        let source = SourceFile::new("eof.veln", input);
        let parsed = parse(&source);
        for id in [
            "parse.expected_newline",
            "parse.if_branch",
            "parse.if_missing_end",
        ]
        .into_iter()
        .chain(missing_condition.then_some("parse.if_condition"))
        {
            let diagnostic = parsed
                .diagnostics
                .iter()
                .find(|d| d.id == id)
                .unwrap_or_else(|| panic!("{input:?}: missing {id}: {:#?}", parsed.diagnostics));
            let span = diagnostic.span.as_ref().expect("EOF diagnostic span");
            assert_eq!(span.start.offset, input.len(), "{input:?}: {id}");
            assert_eq!(span.end.offset, input.len(), "{input:?}: {id}");
            assert_eq!(diagnostic.related.len(), 1, "{input:?}: {id}");
            let (message, opener) = &diagnostic.related[0];
            assert!(message.contains("This conditional starts here"));
            assert_eq!(&input[opener.start.offset..opener.end.offset], "if");
            assert_eq!(opener.start.offset, input.find("if").unwrap());
        }
        assert_eq!(
            parsed
                .diagnostics
                .iter()
                .any(|d| d.id == "parse.if_condition"),
            missing_condition,
            "{input:?}: {:#?}",
            parsed.diagnostics
        );
        for diagnostic in &parsed.diagnostics {
            for span in diagnostic
                .span
                .iter()
                .chain(diagnostic.related.iter().map(|(_, span)| span))
            {
                assert!(span.start.offset <= span.end.offset, "{input:?}");
                assert!(span.end.offset <= input.len(), "{input:?}");
            }
        }
        assert_eq!(
            parsed.tree.lossless_tokens().cloned().collect::<Vec<_>>(),
            lex(&source).tokens,
            "{input:?}"
        );
    }
}

#[test]
fn direct_conditional_body_nesting_is_bounded() {
    for depth in [32, 64, 256] {
        let source = SourceFile::new(
            "nested.veln",
            format!(
                "fn nested()\n{}()\n{}end\n",
                "if true\n".repeat(depth),
                "end\n".repeat(depth)
            ),
        );
        let start = std::time::Instant::now();
        let parsed = parse(&source);
        eprintln!("conditional parse depth={depth}: {:?}", start.elapsed());
        assert_eq!(
            parsed
                .diagnostics
                .iter()
                .any(|d| d.id == "parse.cleanup_nesting_limit"),
            depth > crate::parser::MAX_CLEANUP_NESTING
        );
        assert_eq!(
            parsed.tree.lossless_tokens().count(),
            lex(&source).tokens.len()
        );
    }
}

#[test]
fn direct_conditional_recovery_preserves_enclosing_handler_and_group_boundaries() {
    for expr in [
        "handle\nif true\nlet local = 1\nwith\nfixed()\nend",
        "consume(if true\nlet local = 1\n)",
    ] {
        let source = SourceFile::new(
            "recovery.veln",
            format!("fn broken()\n{expr}\nend\nfn following()\n()\nend\n"),
        );
        let parsed = parse(&source);
        assert!(
            parsed
                .diagnostics
                .iter()
                .any(|d| d.id == "parse.if_missing_end"),
            "{:#?}",
            parsed.diagnostics
        );
        assert!(parsed.tree.items.iter().any(
            |i| matches!(i, SyntaxItem::Function(f) if f.name.as_deref() == Some("following"))
        ));
        assert_eq!(
            parsed.tree.lossless_tokens().cloned().collect::<Vec<_>>(),
            lex(&source).tokens
        );
    }
}

#[test]
fn direct_conditional_satisfy_at_eof_reports_diagnostics_and_preserves_tokens() {
    for header in [
        "if true\n",
        "if true\n()\nelse if false\n",
        "if true\n()\nelse\n",
    ] {
        for (suffix, missing) in [
            ("satisfy", Some("parse.satisfy_candidate")),
            ("satisfy candidate", Some("parse.satisfy_arrow")),
            ("satisfy candidate =>", None),
        ] {
            // No trailing newline or synthetic end: exercise the real token-slice boundary.
            let input = format!("fn broken()\n{header}let x = _ {suffix}");
            let source = SourceFile::new("eof.veln", &input);
            let parsed = parse(&source);
            for id in ["parse.if_missing_end", "parse.satisfy_predicate"]
                .into_iter()
                .chain(missing)
            {
                assert!(
                    parsed.diagnostics.iter().any(|d| d.id == id),
                    "{input:?}: missing {id}: {:#?}",
                    parsed.diagnostics
                );
            }
            for diagnostic in &parsed.diagnostics {
                for span in diagnostic
                    .span
                    .iter()
                    .chain(diagnostic.related.iter().map(|(_, span)| span))
                {
                    assert!(span.start.offset <= span.end.offset, "{input:?}");
                    assert!(span.end.offset <= input.len(), "{input:?}");
                }
            }
            assert_eq!(
                parsed.tree.lossless_tokens().cloned().collect::<Vec<_>>(),
                lex(&source).tokens,
                "{input:?}"
            );
        }
    }
}

#[test]
fn direct_conditional_incomplete_satisfy_recovers_siblings_and_following_declarations() {
    let input =
        "fn broken()\nif true\nlet x = _ satisfy\nelse\n()\nend\nend\nfn following()\n()\nend\n";
    let source = SourceFile::new("recovery.veln", input);
    let parsed = parse(&source);
    assert!(
        parsed
            .diagnostics
            .iter()
            .any(|d| d.id == "parse.satisfy_candidate")
    );
    assert!(
        parsed.tree.items.iter().any(
            |i| matches!(i, SyntaxItem::Function(f) if f.name.as_deref() == Some("following"))
        )
    );
    assert_eq!(
        parsed
            .tree
            .descendant_nodes()
            .filter(|node| node.kind == SyntaxNodeKind::BranchBody)
            .count(),
        2
    );
    assert_eq!(
        parsed.tree.lossless_tokens().cloned().collect::<Vec<_>>(),
        lex(&source).tokens
    );
}
