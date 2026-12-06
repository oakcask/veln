use super::commented_block_migration::assert_block_migration_preserves_comment_subjects;

#[test]
fn formatter_migrates_terminal_match_comments_with_their_subjects() {
    let source = include_str!(
        "../../../../../examples/specification/fmt/multiple-handler-expressions/migrated_commented_matches.veln"
    );
    let expected = include_str!(
        "../../../../../examples/specification/fmt/multiple-handler-expressions/case-text/migrated-commented-matches.txt"
    );
    assert_block_migration_preserves_comment_subjects(source, expected);
    let unindented = source
        .lines()
        .map(str::trim_start)
        .collect::<Vec<_>>()
        .join("\n");
    assert_block_migration_preserves_comment_subjects(&unindented, expected);
}

#[test]
fn formatter_retains_terminal_match_disappearing_comment_owners() {
    let terminal = "match 1\n0 => 10\n_ => 20 # arm value\nend";
    for expression in [
        format!("handle ( # outer grouping\nhandle (handle ({terminal}) with inner()) with middle()) with outer()"),
        format!("handle ((handle ({terminal}) with inner()) # closing grouping\n) with outer()"),
        format!("handle (handle (({terminal}) # body grouping\n) with inner()) with outer()"),
        format!("handle (handle ({terminal}) with # inner with\ninner()\nend) with outer()"),
        format!("handle (handle ({terminal}) with\ninner()\nend # removed inner end\n) with outer()"),
        format!("handle (handle ({terminal}) with inner()) with\nouter()\n# removed outer end\nend"),
        format!("handle (handle ({terminal}) with inner()) with # outer with\nouter()\nend"),
        format!("[handle (handle ({terminal}) with inner()) with outer(), # enclosing separator\n]"),
        // Separator-only comments also prevent migration for short-only chains.
        "[handle (handle (match 1\n_ => 20\nend) with inner()) with outer(), # only separator\n]".to_string(),
        format!("handle (handle ({terminal}) with inner()) with outer( # argument delimiter\n)"),
        "handle (handle (match 1\n_ => wrap(begin\n1\nend, begin # later internal header\n2\nend)\nend) with inner()) with outer()".to_string(),
    ] {
        let source = format!(
            "fn sample() -> Int\n  {expression}\nend\n\nfn   unrelated( )->Int\n  1+2\nend\n"
        );
        for text in [source.as_str(), source.trim_end_matches('\n')] {
            assert_block_migration_preserves_comment_subjects(text, text);
        }
    }
}

#[test]
fn formatter_retains_checked_terminal_match_boundary() {
    let source = include_str!(
        "../../../../../examples/specification/fmt/multiple-handler-expressions/retained_terminal_match_owners.veln"
    );
    assert_block_migration_preserves_comment_subjects(source, source);
}

#[test]
fn formatter_keeps_terminal_match_sibling_comments_outside_entries() {
    let chain = "handle (handle (match 1\n_ => 20 # arm\nend) with inner()) with outer()";
    let migrated = "handle\n\t\tmatch 1\n\t\t\t_ => 20  # arm\n\t\tend\n\twith\n\t\touter(),\n\t\tinner()\n\tend";
    for (prefix, sibling, close) in [
        ("wrap(", "2", ")"),
        ("[", "2", "]"),
        ("{ first: ", "later: 2", "}"),
        ("{ \"first\": ", "\"later\": 2", "}"),
    ] {
        let source =
            format!("fn sample() -> Int\n{prefix}{chain}, {sibling} # sibling\n{close}\nend\n");
        let expected = format!(
            "fn sample() -> Int\n\t{prefix}{migrated}, {sibling}  # sibling\n\t{close}\nend\n"
        );
        assert_block_migration_preserves_comment_subjects(&source, &expected);
    }
}

#[test]
fn formatter_validates_terminal_match_context_layout_before_writing() {
    for context in [
        "wrap(2 # argument\n)",
        "[2 # item\n]",
        "{ value: 2 # field\n}",
    ] {
        let source = format!(
            "fn sample() -> Int\n  handle (handle (match 1\n_ => 20 # body\nend) with inner()) with outer({context})\nend\n\nfn   unrelated( )->Int\n  1+2\nend\n"
        );
        assert_block_migration_preserves_comment_subjects(&source, &source);
    }
}

#[test]
fn terminal_match_preservation_does_not_cross_independent_rewrite_boundaries() {
    let terminal = "match flag\ntrue => 1 # boolean arm\nfalse => 2\nend";
    for expression in [
        format!("handle ({terminal}) with outer()"),
        format!("handle (handle ({terminal}) with\ninner()\nend) with\nouter()\nend"),
        format!("handle (handle wrap({terminal}) with inner()) with outer()"),
        format!("handle (handle (match 1\n_ => {terminal}\nend) with inner()) with outer()"),
        format!("handle (handle (match 1\n_ => 20\nend) with inner({terminal})) with outer()"),
    ] {
        for header in [
            "fn   sample( )->Int\n  ",
            "handler sample() for Ask\n  value() => ",
        ] {
            let source =
                format!("{header}{expression}\nend\n\nfn   unrelated( )->Int\n  1+2\nend\n");
            for text in [source.as_str(), source.trim_end_matches('\n')] {
                assert_block_migration_preserves_comment_subjects(text, text);
            }
        }
    }
}

#[test]
fn formatter_retains_existing_block_match_grouping_comment_owners() {
    for terminal in [
        "match true\ntrue => (1) # arm grouping\nfalse => 2\nend",
        "match (1) # scrutinee grouping\ntrue => 1\nfalse => 2\nend",
        // Non-boolean matches bypass the boolean rewrite gate, but need the
        // same ownership guarantee in the delimiter-preserving renderer.
        "match 1\n0 => (1) # literal arm grouping\n_ => 2\nend",
        "match (1) # literal scrutinee grouping\n0 => 1\n_ => 2\nend",
    ] {
        let source = format!(
            "fn sample() -> Int\n  handle\n    {terminal}\n  with\n    outer()\n  end\nend\n\nfn   unrelated( )->Int\n  1+2\nend\n"
        );
        for text in [source.as_str(), source.trim_end_matches('\n')] {
            assert_block_migration_preserves_comment_subjects(text, text);
        }
    }
}

#[test]
fn formatter_canonicalizes_safe_existing_block_match_comments() {
    let source = include_str!(
        "../../../../../examples/specification/fmt/multiple-handler-expressions/formatted_commented_block_match.veln"
    );
    let expected = include_str!(
        "../../../../../examples/specification/fmt/multiple-handler-expressions/case-text/formatted-commented-block-match.txt"
    );
    assert_block_migration_preserves_comment_subjects(source, expected);
}

#[test]
fn formatter_retains_independent_match_end_comments_in_operation_and_function_bodies() {
    let operation = include_str!(
        "../../../../../examples/specification/fmt/multiple-handler-expressions/retained_operation_match_rewrite.veln"
    );
    let function = operation.replace(
        "handler sample() for Ask\n  value() =>",
        "fn sample() -> Int\n ",
    );
    for source in [operation, function.as_str()] {
        for text in [source, source.trim_end_matches('\n')] {
            assert_block_migration_preserves_comment_subjects(text, text);
        }
    }
}

#[test]
fn formatter_migrates_safe_terminal_match_comments_in_operation_bodies() {
    let source = concat!(
        "handler sample() for Ask\n",
        "  value() => handle (handle (match true\n",
        "    true => 1 # arm value\n",
        "    false => 2\n",
        "  end) with\n",
        "    middle(), # middle entry\n",
        "    inner() # inner entry\n",
        "  end) with outer() # outer entry\n",
        "end\n",
    );
    let expected = concat!(
        "handler sample() for Ask\n",
        "\tvalue() => handle\n",
        "\t\tmatch true\n",
        "\t\t\ttrue => 1  # arm value\n",
        "\t\t\tfalse => 2\n",
        "\t\tend\n",
        "\twith\n",
        "\t\touter(),  # outer entry\n",
        "\t\tmiddle(),  # middle entry\n",
        "\t\tinner()  # inner entry\n",
        "\tend\n",
        "end\n",
    );
    assert_block_migration_preserves_comment_subjects(source, expected);
}

#[test]
fn formatter_retains_terminal_match_context_closing_end_owners() {
    // The entry renderer collects begin continuations before rendering its
    // arguments. Completed-argument owners must not reauthorize a closing end
    // taken by that prepass, even under calls or retained handler contexts.
    for (context, valid_in_list) in [
        ("begin\n11\nend # context closing end\n", true),
        ("wrap(begin\n11\nend # context closing end\n)", false),
        ("[begin\n11\nend # context closing end\n]", false),
        (
            "handle 11 with\nnested(begin\n12\nend # context closing end\n)\nend",
            true,
        ),
    ] {
        for mixed in [false, true] {
            for inner_context in [false, true] {
                // Call/list child newlines are not accepted inside a list
                // entry; use those contexts in the enclosing short form only.
                if mixed && inner_context && !valid_in_list {
                    continue;
                }
                let terminal = "match true\ntrue => 1 # arm value\nfalse => 2\nend";
                let (inner, outer) = if inner_context {
                    (format!("inner({context})"), "outer()".to_string())
                } else {
                    ("inner()".to_string(), format!("outer({context})"))
                };
                let chain = if mixed {
                    format!(
                        "handle (handle ({terminal}) with\nmiddle(),\n{inner}\nend) with {outer}"
                    )
                } else {
                    format!("handle (handle ({terminal}) with {inner}) with {outer}")
                };
                let source = format!(
                    "fn sample() -> Int\n  {chain}\nend\n\nfn   unrelated( )->Int\n  1+2\nend\n"
                );
                for text in [source.as_str(), source.trim_end_matches('\n')] {
                    assert_block_migration_preserves_comment_subjects(text, text);
                }
            }
        }
    }
}

#[test]
fn formatter_retains_checked_terminal_match_context_end_boundaries() {
    for source in [
        include_str!(
            "../../../../../examples/specification/fmt/multiple-handler-expressions/retained_match_short_context_end.veln"
        ),
        include_str!(
            "../../../../../examples/specification/fmt/multiple-handler-expressions/retained_match_short_context_end_no_final_newline.veln"
        ),
        include_str!(
            "../../../../../examples/specification/fmt/multiple-handler-expressions/retained_match_mixed_context_end.veln"
        ),
        include_str!(
            "../../../../../examples/specification/fmt/multiple-handler-expressions/retained_match_mixed_context_end_no_final_newline.veln"
        ),
    ] {
        assert_block_migration_preserves_comment_subjects(source, source);
    }
}

#[test]
fn formatter_migrates_terminal_match_with_shielded_context_begin_end() {
    let source = "fn sample() -> Int\nhandle (handle (match true\ntrue => 1 # arm\nfalse => 2\nend) with inner()) with outer(handle\nbegin\n11\nend # shielded end\nwith\nnested()\nend)\nend\n";
    let expected = "fn sample() -> Int\n\thandle\n\t\tmatch true\n\t\t\ttrue => 1  # arm\n\t\t\tfalse => 2\n\t\tend\n\twith\n\t\touter(handle\n\t\t\tbegin\n\t\t\t\t11\n\t\t\tend  # shielded end\n\t\twith\n\t\t\tnested()\n\t\tend),\n\t\tinner()\n\tend\nend\n";
    assert_block_migration_preserves_comment_subjects(source, expected);
}

#[test]
fn formatter_retains_existing_block_match_entry_and_context_owners() {
    for entry in [
        "outer(\n# context delimiter\n)",
        "outer(\n# list argument\n[11])",
        "outer(\n# nested handler argument\nhandle 11 with\nnested()\nend)",
        "outer(handle 11 with\nnested(\n# nested context delimiter\n)\nend)",
        "outer( # entry opening delimiter\n)",
        "outer(begin\n11\nend # context closing end\n)",
    ] {
        for terminal in [
            // Boolean matches exercised the newly relaxed prepass gate: these
            // inputs were retained before terminal-match migration was added.
            "match true\ntrue => 1 # arm\nfalse => 2\nend",
            // Adjacent non-boolean path: it also renders retained delimiters,
            // though it never went through the boolean rewrite retention gate.
            "match 1\n0 => 1 # arm\n_ => 2\nend",
        ] {
            for unrelated in ["", "\nfn   unrelated( )->Int\n  1+2\nend\n"] {
                let source = format!(
                    "fn sample() -> Int\n  handle\n    {terminal}\n  with\n    {entry}\n  end\nend\n{unrelated}"
                );
                for text in [source.as_str(), source.trim_end_matches('\n')] {
                    assert_block_migration_preserves_comment_subjects(text, text);
                }
            }
        }
    }
}

#[test]
fn formatter_keeps_existing_match_block_boundary_comments() {
    let source = include_str!(
        "../../../../../examples/specification/fmt/multiple-handler-expressions/formatted_commented_block_match.veln"
    )
    .replace("  handle\n", "  # handler leading\n  handle\n")
    .replace("  end\nend\n", "  end # handler closing end\nend\n");
    let expected = include_str!(
        "../../../../../examples/specification/fmt/multiple-handler-expressions/case-text/formatted-commented-block-match.txt"
    )
    .replace("\thandle\n", "\t# handler leading\n\thandle\n")
    .replace("\tend\nend\n", "\tend  # handler closing end\nend\n");
    assert_block_migration_preserves_comment_subjects(&source, &expected);
}

#[test]
fn formatter_retains_checked_existing_match_block_context_owners() {
    for source in [
        include_str!(
            "../../../../../examples/specification/fmt/multiple-handler-expressions/retained_block_match_entry_context.veln"
        ),
        include_str!(
            "../../../../../examples/specification/fmt/multiple-handler-expressions/retained_block_match_entry_context_no_final_newline.veln"
        ),
        include_str!(
            "../../../../../examples/specification/fmt/multiple-handler-expressions/retained_block_match_list_context.veln"
        ),
        include_str!(
            "../../../../../examples/specification/fmt/multiple-handler-expressions/retained_block_match_nested_context.veln"
        ),
    ] {
        assert_block_migration_preserves_comment_subjects(source, source);
    }
}

#[test]
fn formatter_retains_merged_match_block_outer_context_owners() {
    // A safe inner block is not a proof for the outer entries that merge into
    // it. In particular, entry continuations must not steal a context's end.
    for terminal in [
        "match true\ntrue => 1\nfalse => 2\nend # match end",
        // Adjacent delimiter-preserving path, independent of boolean rewrites.
        "match 1\n0 => 1\n_ => 2\nend # match end",
    ] {
        for context in [
            "begin\n11\nend # context end\n",
            "handle 11 with\nnested(begin\n12\nend # context end\n)\nend",
        ] {
            let block = format!("handle\n{terminal}\nwith\ninner()\nend");
            for chain in [
                format!("handle ({block}) with outer({context})"),
                format!("handle ({block}) with\nouter({context}),\nmiddle()\nend"),
                format!("handle (handle ({block}) with middle()) with\nouter({context})\nend"),
            ] {
                for unrelated in ["", "\nfn   unrelated( )->Int\n  1+2\nend\n"] {
                    let source = format!("fn sample() -> Int\n  {chain}\nend\n{unrelated}");
                    for text in [source.as_str(), source.trim_end_matches('\n')] {
                        assert_block_migration_preserves_comment_subjects(text, text);
                    }
                }
            }
        }
    }
}

#[test]
fn formatter_migrates_safe_commented_match_block_chains() {
    let source = include_str!(
        "../../../../../examples/specification/fmt/multiple-handler-expressions/migrated_commented_match_blocks.veln"
    );
    let expected = include_str!(
        "../../../../../examples/specification/fmt/multiple-handler-expressions/case-text/migrated-commented-match-blocks.txt"
    );
    assert_block_migration_preserves_comment_subjects(source, expected);
    let unindented = source
        .lines()
        .map(str::trim_start)
        .collect::<Vec<_>>()
        .join("\n");
    assert_block_migration_preserves_comment_subjects(&unindented, expected);
}

#[test]
fn formatter_retains_merged_match_block_disappearing_boundary_owners() {
    let block = "handle\nmatch true\ntrue => 1\nfalse => 2\nend # match end\nwith\ninner()\nend";
    for chain in [
        format!("handle ({block}) with # outer with\nouter()\nend"),
        format!("handle ({block}) with\nouter()\nend # outer end\n"),
        format!("handle ({block}) with\nouter()\n# before outer end\nend"),
        format!("handle ( # outer grouping\n{block}) with outer()"),
        format!("handle (({block}) # closing grouping\n) with outer()"),
        format!("handle ({block}) with outer( # entry delimiter\n)"),
        format!("[handle ({block}) with outer(), # enclosing separator\n]"),
    ] {
        let source =
            format!("fn sample() -> Int\n  {chain}\nend\n\nfn   unrelated( )->Int\n  1+2\nend\n");
        for text in [source.as_str(), source.trim_end_matches('\n')] {
            assert_block_migration_preserves_comment_subjects(text, text);
        }
    }
}

#[test]
fn merged_match_block_retention_does_not_cross_independent_match_boundaries() {
    let independent = "match true\ntrue => 11\nfalse => 12\nend # independent match end\n";
    for (terminal, context) in [
        (
            format!("match {independent}\n_ => 1\nend"),
            "11".to_string(),
        ),
        (
            format!("match true\ntrue => {independent}\nfalse => 2\nend"),
            "11".to_string(),
        ),
        (
            "match true\ntrue => 1\nfalse => 2\nend".to_string(),
            independent.to_string(),
        ),
    ] {
        let source = format!(
            "fn sample() -> Int\n  handle (handle\n{terminal}\nwith\ninner()\nend) with outer({context})\nend\n\nfn   unrelated( )->Int\n  1+2\nend\n"
        );
        for text in [source.as_str(), source.trim_end_matches('\n')] {
            assert_block_migration_preserves_comment_subjects(text, text);
        }
    }
}

#[test]
fn formatter_retains_checked_merged_match_block_context_owners() {
    for source in [
        include_str!(
            "../../../../../examples/specification/fmt/multiple-handler-expressions/retained_merged_match_block_short.veln"
        ),
        include_str!(
            "../../../../../examples/specification/fmt/multiple-handler-expressions/retained_merged_match_block_short_no_final_newline.veln"
        ),
        include_str!(
            "../../../../../examples/specification/fmt/multiple-handler-expressions/retained_merged_match_block_list.veln"
        ),
        include_str!(
            "../../../../../examples/specification/fmt/multiple-handler-expressions/retained_merged_match_block_list_no_final_newline.veln"
        ),
        include_str!(
            "../../../../../examples/specification/fmt/multiple-handler-expressions/retained_merged_match_block_nested.veln"
        ),
        include_str!(
            "../../../../../examples/specification/fmt/multiple-handler-expressions/retained_merged_match_block_nested_no_final_newline.veln"
        ),
    ] {
        assert_block_migration_preserves_comment_subjects(source, source);
    }
}
