use super::*;

#[test]
fn formats_cleanup_regions_stably() {
    let source = SourceFile::new("cleanup.veln", SOURCE);
    let first = format_tree(&parse(&source).tree);
    let expected = "fn demo() -> Int\n\tlet first = acquire()\n\tdefer\n\t\trelease(first)\n\tend\n\tlet result = begin\n\t\tlet second = acquire()\n\t\tdefer\n\t\t\trelease(second)\n\t\tend\n\t\tsecond\n\tend\n\tresult\nend\n";
    assert_eq!(first, expected);

    let second_source = SourceFile::new("cleanup.veln", first.clone());
    let second_output = parse(&second_source);
    assert!(
        second_output.diagnostics.is_empty(),
        "{:#?}",
        second_output.diagnostics
    );
    assert_eq!(format_tree(&second_output.tree), first);
}

#[test]
fn formats_body_lines_consistently_across_function_and_cleanup_bodies() {
    let body = concat!(
        "# binding\n",
        "let { value: local }: Box<Int> = acquire( 1 ) # binding tail\n",
        "defer # defer header\n",
        "  # deferred binding\n",
        "  let saved:Int=local # saved\n",
        "  release( saved ) # release\n",
        "  # before defer end\n",
        "end # defer end\n",
        "let result = begin # begin header\n",
        "  let nested:Int=local # nested\n",
        "  nested\n",
        "end # begin end\n",
        "consume( result ) # expression\n",
    );
    let expected_body = concat!(
        "# binding\n",
        "let { value: local }: Box<Int> = acquire(1)  # binding tail\n",
        "defer  # defer header\n",
        "\t# deferred binding\n",
        "\tlet saved: Int = local  # saved\n",
        "\trelease(saved)  # release\n",
        "\t# before defer end\n",
        "end  # defer end\n",
        "let result = begin  # begin header\n",
        "\tlet nested: Int = local  # nested\n",
        "\tnested\n",
        "end  # begin end\n",
        "consume(result)  # expression\n",
    );
    let contexts = [
        ("", "", "", "", 1),
        ("  begin\n", "  end\n", "\tbegin\n", "\tend\n", 2),
        ("  defer\n", "  end\n", "\tdefer\n", "\tend\n", 2),
        (
            "  handle\n",
            "  with\n    outer()\n  end\n",
            "\thandle\n",
            "\twith\n\t\touter()\n\tend\n",
            2,
        ),
    ];
    let migrations = [
        (
            "  handle handle begin\n",
            "  end with inner() with outer()\n",
            "\thandle\n",
            "\twith\n\t\touter(),\n\t\tinner()\n\tend\n",
            2,
        ),
        (
            "  handle handle\n",
            "  with\n    inner()\n  end with outer()\n",
            "\thandle\n",
            "\twith\n\t\touter(),\n\t\tinner()\n\tend\n",
            2,
        ),
    ];
    for with_comments in [false, true] {
        // Block-chain migration is deliberately limited to comment-free input.
        for (prefix, suffix, expected_prefix, expected_suffix, indent) in contexts
            .iter()
            .chain(migrations.iter().filter(|_| !with_comments))
        {
            let input = format!(
                "fn sample()\n{prefix}{}{suffix}end\n",
                prepare_body_lines(body, "  ", with_comments)
            );
            let expected = format!(
                "fn sample()\n{expected_prefix}{}{expected_suffix}end\n",
                prepare_body_lines(expected_body, &"\t".repeat(*indent), with_comments),
            );
            let parsed = parse(&SourceFile::new("body.veln", input));
            assert!(parsed.diagnostics.is_empty(), "{:#?}", parsed.diagnostics);
            let formatted = format_tree(&parsed.tree);
            assert_eq!(formatted, expected);
            let reparsed = parse(&SourceFile::new("formatted.veln", formatted.clone()));
            assert!(
                reparsed.diagnostics.is_empty(),
                "{:#?}",
                reparsed.diagnostics
            );
            assert_eq!(format_tree(&reparsed.tree), formatted);
        }
    }
}

#[test]
fn body_emission_keeps_multiline_sibling_and_closing_comments_in_their_region() {
    let body = concat!(
        "# before multiline binding\n",
        "let value = consume(begin # begin header\n",
        "  1 # inner value\n",
        "end, 2) # binding tail\n",
        "# before sibling\n",
        "consume( value ) # sibling tail\n",
        "# before region close\n",
    );
    let expected_body = concat!(
        "# before multiline binding\n",
        "let value = consume(begin  # begin header\n",
        "\t1  # inner value\n",
        "end, 2)  # binding tail\n",
        "# before sibling\n",
        "consume(value)  # sibling tail\n",
        "# before region close\n",
    );
    let contexts = [
        ("", "", "", "", 1),
        (
            "begin\n",
            "end # region end\n",
            "\tbegin\n",
            "\tend  # region end\n",
            2,
        ),
        (
            "defer\n",
            "end # region end\n",
            "\tdefer\n",
            "\tend  # region end\n",
            2,
        ),
        (
            "handle\n",
            "with\n outer() # entry tail\nend # region end\n",
            "\thandle\n",
            "\twith\n\t\touter()  # entry tail\n\tend  # region end\n",
            2,
        ),
    ];
    for (prefix, suffix, expected_prefix, expected_suffix, indent) in contexts {
        let input = format!("fn sample()\n{prefix}{body}{suffix}end # function end\n");
        let indented_body = expected_body
            .lines()
            .map(|line| format!("{}{line}\n", "\t".repeat(indent)))
            .collect::<String>();
        let expected = format!(
            "fn sample()\n{expected_prefix}{indented_body}{expected_suffix}end  # function end\n"
        );
        let parsed = parse(&SourceFile::new("body-comments.veln", input));
        assert!(parsed.diagnostics.is_empty(), "{:#?}", parsed.diagnostics);
        let formatted = format_tree(&parsed.tree);
        assert_eq!(formatted, expected);
        let reparsed = parse(&SourceFile::new("body-comments.veln", formatted.clone()));
        assert!(
            reparsed.diagnostics.is_empty(),
            "{:#?}",
            reparsed.diagnostics
        );
        assert_eq!(format_tree(&reparsed.tree), formatted);
    }
}

#[test]
fn cleanup_regions_keep_empty_nested_boundaries_and_comments() {
    let body = concat!(
        "defer # defer header\n",
        "begin # empty begin header\n",
        "# before empty begin end\n",
        "end # empty begin end\n",
        "# before defer end\n",
        "end # defer end\n",
        "begin # begin header\n",
        "defer # empty defer header\n",
        "# before empty defer end\n",
        "end # empty defer end\n",
        "# before begin end\n",
        "end # begin end\n",
        "consume( 1 ) # sibling\n",
    );
    let expected_body = concat!(
        "defer  # defer header\n",
        "\tbegin  # empty begin header\n",
        "\t\t# before empty begin end\n",
        "\tend  # empty begin end\n",
        "\t# before defer end\n",
        "end  # defer end\n",
        "begin  # begin header\n",
        "\tdefer  # empty defer header\n",
        "\t\t# before empty defer end\n",
        "\tend  # empty defer end\n",
        "\t# before begin end\n",
        "end  # begin end\n",
        "consume(1)  # sibling\n",
    );
    for with_comments in [true, false] {
        for migrate in [false, true] {
            if with_comments && migrate {
                continue;
            }
            let prepare = |text: &str, indent: usize| {
                text.lines()
                    .filter_map(|line| {
                        let line = if with_comments {
                            line
                        } else {
                            line.split('#').next().unwrap().trim_end()
                        };
                        (!line.is_empty()).then(|| format!("{}{line}\n", "\t".repeat(indent)))
                    })
                    .collect::<String>()
            };
            let (prefix, suffix, expected_prefix, expected_suffix, indent) = if migrate {
                (
                    "handle handle begin\n",
                    "end with inner() with outer()\n",
                    "\thandle\n",
                    "\twith\n\t\touter(),\n\t\tinner()\n\tend\n",
                    2,
                )
            } else {
                ("", "", "", "", 1)
            };
            let input = format!("fn sample()\n{prefix}{}{suffix}end\n", prepare(body, 0));
            let expected = format!(
                "fn sample()\n{expected_prefix}{}{expected_suffix}end\n",
                prepare(expected_body, indent),
            );
            let parsed = parse(&SourceFile::new("empty-cleanup.veln", input));
            assert!(parsed.diagnostics.is_empty(), "{:#?}", parsed.diagnostics);
            let formatted = format_tree(&parsed.tree);
            assert_eq!(formatted, expected);
            let reparsed = parse(&SourceFile::new("empty-cleanup.veln", formatted.clone()));
            assert!(
                reparsed.diagnostics.is_empty(),
                "{:#?}",
                reparsed.diagnostics
            );
            assert_eq!(format_tree(&reparsed.tree), formatted);
        }
    }
}

#[test]
fn embedded_begin_expressions_preserve_blocks_and_surrounding_expression_tokens() {
    let input = concat!(
        "fn embedded()\n",
        " let called = consume(begin\n",
        "  let value = 1\n",
        "  value\n",
        " end, 2)\n",
        " let listed = [0, begin\n",
        "  let value = 1\n",
        "  value\n",
        " end, 2]\n",
        " let recorded = { value: begin\n",
        "  let value = 1\n",
        "  value\n",
        " end, other: 2 }\n",
        " let operated = 0 + begin\n",
        "  let value = 1\n",
        "  value\n",
        " end * 2\n",
        " let suffixed = begin\n",
        "  let value = resource()\n",
        "  value\n",
        " end.field?\n",
        " ()\n",
        "end\n",
    );
    let source = SourceFile::new("embedded-cleanup.veln", input);
    let output = parse(&source);
    assert!(output.diagnostics.is_empty(), "{:#?}", output.diagnostics);

    let function = first_function(&output);
    let expressions = function
        .body
        .iter()
        .take(5)
        .map(|line| match line {
            BodyLine::Let { expr, .. } => expr,
            _ => panic!("expected let binding"),
        })
        .collect::<Vec<_>>();
    assert!(matches!(
        expressions[0].kind,
        ExprKind::Call { ref args, .. }
            if args.len() == 2 && matches!(args[0].kind, ExprKind::Begin { ref body, .. } if body.len() == 2)
    ));
    assert!(matches!(
        expressions[1].kind,
        ExprKind::List(ref items)
            if items.len() == 3 && matches!(items[1].kind, ExprKind::Begin { ref body, .. } if body.len() == 2)
    ));
    assert!(matches!(
        expressions[2].kind,
        ExprKind::Record(ref fields)
            if fields.len() == 2 && matches!(fields[0].expr.kind, ExprKind::Begin { ref body, .. } if body.len() == 2)
    ));
    assert!(matches!(
        expressions[3].kind,
        ExprKind::Binary { ref right, .. }
            if matches!(right.kind, ExprKind::Binary { ref left, .. }
                if matches!(left.kind, ExprKind::Begin { ref body, .. } if body.len() == 2))
    ));
    let ExprKind::Try {
        expr: inner,
        question_span,
    } = &expressions[4].kind
    else {
        panic!("expected try expression");
    };
    assert!(matches!(
        inner.kind,
        ExprKind::FieldAccess { ref base, .. }
            if matches!(base.kind, ExprKind::Begin { ref body, .. } if body.len() == 2)
    ));
    assert_eq!(
        &input[question_span.start.offset..question_span.end.offset],
        "?"
    );

    let first = format_tree(&output.tree);
    let second_source = SourceFile::new("embedded-cleanup.veln", first.clone());
    let second_output = parse(&second_source);
    assert!(
        second_output.diagnostics.is_empty(),
        "{:#?}",
        second_output.diagnostics
    );
    assert_eq!(format_tree(&second_output.tree), first);
}

#[test]
fn keeps_cleanup_header_comments_on_the_header_line() {
    let input = concat!(
        "fn demo() -> Int\n",
        " defer # release the outer resource\n",
        "  ()\n",
        " end\n",
        " let value = begin # limit the inner resource lifetime\n",
        "  defer # release the inner resource\n",
        "   ()\n",
        "  end\n",
        "  1\n",
        " end\n",
        " value\n",
        "end\n",
    );
    let source = SourceFile::new("cleanup.veln", input);
    let output = parse(&source);
    assert!(output.diagnostics.is_empty(), "{:#?}", output.diagnostics);

    let first = format_tree(&output.tree);
    let expected = concat!(
        "fn demo() -> Int\n",
        "\tdefer  # release the outer resource\n",
        "\t\t()\n",
        "\tend\n",
        "\tlet value = begin  # limit the inner resource lifetime\n",
        "\t\tdefer  # release the inner resource\n",
        "\t\t\t()\n",
        "\t\tend\n",
        "\t\t1\n",
        "\tend\n",
        "\tvalue\n",
        "end\n",
    );
    assert_eq!(first, expected);

    let second_source = SourceFile::new("cleanup.veln", first.clone());
    assert_eq!(format_tree(&parse(&second_source).tree), first);
}

#[test]
fn moves_begin_continuation_comments_after_the_enclosing_binary_expression() {
    let input = concat!(
        "fn calculate() -> Int\n",
        " let simple = begin\n",
        "  1\n",
        " end + 2 # keep the complete sum\n",
        " let nested = begin\n",
        "  3\n",
        " end + begin # keep both regions\n",
        "  4\n",
        " end\n",
        " simple + nested\n",
        "end\n",
    );
    let source = SourceFile::new("cleanup.veln", input);
    let output = parse(&source);
    assert!(output.diagnostics.is_empty(), "{:#?}", output.diagnostics);

    let first = format_tree(&output.tree);
    let expected = concat!(
        "fn calculate() -> Int\n",
        "\tlet simple = begin\n",
        "\t\t1\n",
        "\tend + 2  # keep the complete sum\n",
        "\tlet nested = begin\n",
        "\t\t3\n",
        "\tend + begin\n",
        "\t\t4\n",
        "\tend  # keep both regions\n",
        "\tsimple + nested\n",
        "end\n",
    );
    assert_eq!(first, expected);

    let second_source = SourceFile::new("cleanup.veln", first.clone());
    let second_output = parse(&second_source);
    assert!(
        second_output.diagnostics.is_empty(),
        "{:#?}",
        second_output.diagnostics
    );
    assert_eq!(format_tree(&second_output.tree), first);
}

#[test]
fn moves_begin_continuation_comments_after_every_enclosing_expression() {
    let input = concat!(
        "fn continued()\n",
        " let postfix = begin\n",
        "  value\n",
        " end.field? # keep postfix\n",
        " let called = consume(begin\n",
        "  value\n",
        " end, 2) # keep call\n",
        " let listed = [begin\n",
        "  value\n",
        " end, 2] # keep list\n",
        " let recorded = { value: begin\n",
        "  value\n",
        " end, other: 2 } # keep record\n",
        " let decoded = decode Packet from begin\n",
        "  value\n",
        " end at 0 # keep decode\n",
        " ()\n",
        "end\n",
    );
    let source = SourceFile::new("continued-cleanup.veln", input);
    let output = parse(&source);
    assert!(output.diagnostics.is_empty(), "{:#?}", output.diagnostics);

    let first = format_tree(&output.tree);
    let expected = concat!(
        "fn continued()\n",
        "\tlet postfix = begin\n",
        "\t\tvalue\n",
        "\tend.field?  # keep postfix\n",
        "\tlet called = consume(begin\n",
        "\t\tvalue\n",
        "\tend, 2)  # keep call\n",
        "\tlet listed = [begin\n",
        "\t\tvalue\n",
        "\tend, 2]  # keep list\n",
        "\tlet recorded = { value: begin\n",
        "\t\tvalue\n",
        "\tend, other: 2 }  # keep record\n",
        "\tlet decoded = decode Packet from begin\n",
        "\t\tvalue\n",
        "\tend at 0  # keep decode\n",
        "\t()\n",
        "end\n",
    );
    assert_eq!(first, expected);

    let second_source = SourceFile::new("continued-cleanup.veln", first.clone());
    let second_output = parse(&second_source);
    assert!(
        second_output.diagnostics.is_empty(),
        "{:#?}",
        second_output.diagnostics
    );
    assert_eq!(format_tree(&second_output.tree), first);
}

#[test]
fn moves_begin_continuation_comments_through_generic_and_effect_expressions() {
    let input = concat!(
        "fn continued()\n",
        " let generic = consume<Int>(begin\n",
        "  value\n",
        " end) # keep generic call\n",
        " let effectful = handle perform Audit::record(begin\n",
        "  value\n",
        " end) with audit() # keep handled effect\n",
        " ()\n",
        "end\n",
    );
    let source = SourceFile::new("continued-cleanup.veln", input);
    let output = parse(&source);
    assert!(output.diagnostics.is_empty(), "{:#?}", output.diagnostics);

    let first = format_tree(&output.tree);
    let expected = concat!(
        "fn continued()\n",
        "\tlet generic = consume<Int>(begin\n",
        "\t\tvalue\n",
        "\tend)  # keep generic call\n",
        "\tlet effectful = handle perform Audit::record(begin\n",
        "\t\tvalue\n",
        "\tend) with\n",
        "\t\taudit()  # keep handled effect\n",
        "\tend\n",
        "\t()\n",
        "end\n",
    );
    assert_eq!(first, expected);

    let second_source = SourceFile::new("continued-cleanup.veln", first.clone());
    let second_output = parse(&second_source);
    assert!(
        second_output.diagnostics.is_empty(),
        "{:#?}",
        second_output.diagnostics
    );
    assert_eq!(format_tree(&second_output.tree), first);
}

fn prepare_body_lines(text: &str, indentation: &str, with_comments: bool) -> String {
    text.lines()
        .filter_map(|line| {
            let line = if with_comments {
                line
            } else {
                line.split('#').next().unwrap().trim_end()
            };
            if line.is_empty() {
                None
            } else {
                Some(format!("{indentation}{line}\n"))
            }
        })
        .collect()
}

#[test]
fn conditional_delimiter_comments_stay_in_independent_branch_subjects() {
    let operand = concat!(
        "if true # condition\n",
        " begin # then scope\n",
        "  ()\n",
        " end # then end\n",
        "else if false # alternative condition\n",
        " consume(begin\n",
        "  ()\n",
        " end # embedded end\n",
        " ) # branch call\n",
        "else # fallback\n",
        " begin\n",
        "  ()\n",
        " end # fallback end\n",
        "end # conditional\n",
    );
    let canonical = concat!(
        "if true  # condition\n",
        "\tbegin  # then scope\n",
        "\t\t()\n",
        "\tend  # then end\n",
        "else if false  # alternative condition\n",
        "\tconsume(begin\n",
        "\t\t()\n",
        "\tend)  # embedded end  # branch call\n",
        "else  # fallback\n",
        "\tbegin\n",
        "\t\t()\n",
        "\tend  # fallback end\n",
        "end  # conditional\n",
    );
    for (prefix, suffix, indent) in [
        ("", "", 1),
        ("defer ", "", 1),
        ("defer\n", "end\n", 2),
        ("consume(\n", ")\n", 1),
    ] {
        let source = format!("fn demo()\n{prefix}{operand}{suffix}() # next\nend\n");
        let mut expected = conditional_context_output(canonical, prefix, suffix, indent);
        let parsed = parse(&SourceFile::new("conditional.veln", source));
        assert!(parsed.diagnostics.is_empty(), "{:#?}", parsed.diagnostics);
        let formatted = format_tree(&parsed.tree);
        // An enclosing call closes after the conditional comment on its own line.
        // Its ordinary expression formatter need not retain the opening newline.
        if prefix == "consume(\n" {
            expected = expected.replace("\tconsume(\n\tif ", "\tconsume(if ");
        }
        assert_eq!(formatted, expected, "{prefix}");
        let reparsed = parse(&SourceFile::new("conditional.veln", formatted.clone()));
        assert!(
            reparsed.diagnostics.is_empty(),
            "{formatted}: {:#?}",
            reparsed.diagnostics
        );
        assert_eq!(format_tree(&reparsed.tree), formatted);
    }
}

fn conditional_context_output(
    canonical: &str,
    prefix: &str,
    suffix: &str,
    indent: usize,
) -> String {
    let mut expected = String::from("fn demo()\n");
    if prefix.ends_with('\n') {
        expected.push_str(&format!("\t{prefix}"));
    }
    for (index, line) in canonical.lines().enumerate() {
        expected.push_str(&"\t".repeat(indent));
        if index == 0 && prefix == "defer " {
            expected.push_str(prefix);
        }
        expected.push_str(line);
        expected.push('\n');
    }
    if !suffix.is_empty() {
        expected.push_str(&format!("\t{suffix}"));
    }
    expected.push_str("\t()  # next\nend\n");
    expected
}

#[test]
fn conditional_defer_retains_layout_when_branch_comment_owners_share_a_line() {
    for depth in [1, 16, 32] {
        let mut operand = String::from("begin\n () end # inner scope\n");
        for _ in 0..depth {
            operand = format!("if true\n{operand}else\n ()\nend\n");
        }
        let source = format!("fn demo ()\n defer {operand} ()\nend");
        for ending in ["", "\n"] {
            let text = format!("{source}{ending}");
            let parsed = parse(&SourceFile::new("retained.veln", text.clone()));
            assert!(parsed.diagnostics.is_empty(), "{:#?}", parsed.diagnostics);
            assert_eq!(format_tree(&parsed.tree), text);
            let reparsed = parse(&SourceFile::new("retained.veln", text.clone()));
            assert_eq!(format_tree(&reparsed.tree), text);
        }
    }
}
