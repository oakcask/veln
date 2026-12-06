use super::commented_block_migration::assert_block_migration_preserves_comment_subjects;

#[test]
fn formatter_migrates_terminal_if_comments_with_their_subjects() {
    let source = include_str!(
        "../../../../../examples/specification/fmt/multiple-handler-expressions/migrated_commented_ifs.veln"
    );
    let expected = include_str!(
        "../../../../../examples/specification/fmt/multiple-handler-expressions/case-text/migrated-commented-ifs.txt"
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
fn formatter_retains_checked_terminal_if_comment_boundaries() {
    for source in [
        include_str!(
            "../../../../../examples/specification/fmt/multiple-handler-expressions/retained_if_grouping.veln"
        ),
        include_str!(
            "../../../../../examples/specification/fmt/multiple-handler-expressions/retained_if_grouping_no_final_newline.veln"
        ),
        include_str!(
            "../../../../../examples/specification/fmt/multiple-handler-expressions/retained_if_boundary.veln"
        ),
        include_str!(
            "../../../../../examples/specification/fmt/multiple-handler-expressions/retained_if_context.veln"
        ),
        include_str!(
            "../../../../../examples/specification/fmt/multiple-handler-expressions/retained_if_separator.veln"
        ),
        include_str!(
            "../../../../../examples/specification/fmt/multiple-handler-expressions/retained_if_context_siblings.veln"
        ),
        include_str!(
            "../../../../../examples/specification/fmt/multiple-handler-expressions/retained_if_merged_context_siblings.veln"
        ),
    ] {
        assert_block_migration_preserves_comment_subjects(source, source);
    }
}

#[test]
fn formatter_retains_terminal_if_disappearing_and_internal_owners() {
    let terminal = "if first() # condition\n1 # then\nelse\n2\nend";
    for chain in [
        format!("handle ( # opening group\n{terminal}) with outer()"),
        format!("handle (handle ({terminal}) with # inner with\ninner()\nend) with outer()"),
        format!("handle (handle ({terminal}) with\ninner()\n# removed closing boundary\nend) with outer()"),
        format!("handle (handle ({terminal}) with inner()) with\nouter()\nend # outer closing end\n"),
        format!("handle (handle ({terminal}) with inner()) with outer( # context opening\n)"),
        format!("handle (handle ({terminal}) with inner()) with outer(\n# context closing\n)"),
        "handle (if (first()) # condition grouping\n1\nelse\n2\nend) with outer()".to_string(),
        "handle (if true\n(1) # branch grouping\nelse\n2\nend) with outer()".to_string(),
        "handle (if true\nif false\n1 # independent conditional\nelse\n2\nend\nelse\n3\nend) with outer()".to_string(),
    ] {
        let source = format!("fn sample() -> Int\n  {chain}\nend\n\nfn   unrelated( )->Int\n  1+2\nend\n");
        for text in [source.as_str(), source.trim_end_matches('\n')] {
            assert_block_migration_preserves_comment_subjects(text, text);
        }
    }
}

#[test]
fn formatter_keeps_terminal_if_sibling_comments_outside_moved_entries() {
    let chain = "handle (handle (if true\n1 # result\nelse\n2\nend) with inner()) with outer()";
    let migrated = "handle\n\t\tif true\n\t\t\t1  # result\n\t\telse\n\t\t\t2\n\t\tend\n\twith\n\t\touter(),\n\t\tinner()\n\tend";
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
fn formatter_validates_terminal_if_context_layout_before_writing() {
    for context in [
        "wrap(2 # argument\n)",
        "[2 # item\n]",
        "{ value: 2 # field\n}",
    ] {
        let source = format!(
            "fn sample() -> Int\n  handle (if true\n1 # branch\nelse\n2\nend) with outer({context})\nend\n\nfn   unrelated( )->Int\n  1+2\nend\n"
        );
        for text in [source.as_str(), source.trim_end_matches('\n')] {
            assert_block_migration_preserves_comment_subjects(text, text);
        }
    }
}

#[test]
fn formatter_keeps_if_comments_at_independent_match_rewrite_boundaries() {
    for terminal in [
        "if (match true\ntrue => 1 # independent match\nfalse => 2\nend) == 1\n1\nelse\n2\nend",
        "if true\nmatch true\ntrue => 1 # independent match\nfalse => 2\nend\nelse\n2\nend",
    ] {
        let source = format!(
            "fn sample() -> Int\n  handle ({terminal}) with outer()\nend\n\nfn   unrelated( )->Int\n  1+2\nend\n"
        );
        assert_block_migration_preserves_comment_subjects(&source, &source);
    }
}

#[test]
fn formatter_migrates_terminal_if_entry_only_comments_in_operation_bodies() {
    let terminal = "if true\n1\nelse\n2\nend";
    for chain in [
        format!(
            "handle (handle ({terminal}) with inner()) with\n# outer leading\nouter(), # outer comma\nmiddle()\nend"
        ),
        format!(
            "handle (handle ({terminal}) with\ninner()\nend) with\n# outer leading\nouter(), # outer comma\nmiddle()\nend"
        ),
    ] {
        let source = format!("handler sample() for Ask\nvalue() => {chain}\nend\n");
        let expected = "handler sample() for Ask\n\tvalue() => handle\n\t\tif true\n\t\t\t1\n\t\telse\n\t\t\t2\n\t\tend\n\twith\n\t\t# outer leading\n\t\touter(),  # outer comma\n\t\tmiddle(),\n\t\tinner()\n\tend\nend\n";
        assert_block_migration_preserves_comment_subjects(&source, expected);
    }
}

#[test]
fn formatter_migrates_terminal_if_with_shielded_context_end() {
    let terminal = "if true\n1\nelse\n2\nend";
    let context = "handle\nbegin\n11\nend # shielded end\nwith\nnested()\nend";
    for (chain, remaining_entries) in [
        (format!("handle ({terminal}) with outer({context})"), ""),
        (
            format!("handle (handle\n{terminal}\nwith\ninner()\nend) with outer({context})"),
            ",\n\t\tinner()",
        ),
    ] {
        let source = format!("fn sample() -> Int\n{chain}\nend\n");
        let expected = format!(
            "fn sample() -> Int\n\thandle\n\t\tif true\n\t\t\t1\n\t\telse\n\t\t\t2\n\t\tend\n\twith\n\t\touter(handle\n\t\t\tbegin\n\t\t\t\t11\n\t\t\tend  # shielded end\n\t\twith\n\t\t\tnested()\n\t\tend){remaining_entries}\n\tend\nend\n"
        );
        assert_block_migration_preserves_comment_subjects(&source, &expected);
    }
}

#[test]
fn formatter_retains_terminal_if_children_that_would_take_another_owners_line_comment() {
    for source in [
        include_str!(
            "../../../../../examples/specification/fmt/multiple-handler-expressions/retained_if_shared_line_end.veln"
        ),
        include_str!(
            "../../../../../examples/specification/fmt/multiple-handler-expressions/retained_if_shared_line_context.veln"
        ),
    ] {
        let with_newline = format!("{}\n", source.trim_end_matches('\n'));
        for text in [with_newline.as_str(), with_newline.trim_end_matches('\n')] {
            assert_block_migration_preserves_comment_subjects(text, text);
        }
    }
}

#[test]
fn formatter_retains_shared_line_owners_in_every_terminal_if_child_and_destination() {
    // Different child positions and rendering boundaries, not just different
    // chain lengths: each source has an owner outside a cleanup emission site.
    let terminals = [
        "if begin\ntrue end # condition end\n1\nelse\n2\nend",
        "if true\nbegin\n1 end else # fallback header\n2\nend",
        "if false\n1\nelse if begin\ntrue end # else-if condition end\n2\nelse\n3\nend",
        "if false\n1\nelse if true\nbegin\n2 end else # fallback header\n3\nend",
        "if true\n1\nelse\nbegin\n2 end # branch end\nend",
        "if check(begin\ntrue end) # completed call\n1\nelse\n2\nend",
    ];
    let mut chains = terminals
        .map(|terminal| format!("handle ({terminal}) with outer()"))
        .to_vec();
    let terminal = "if true\n1\nelse\nbegin\n2 end end # conditional end\n";
    chains.extend([
        // Retain the entire direct mixed chain, not only its unsafe inner form.
        format!("handle (handle ({terminal}) with inner()) with\nouter()\nend"),
        // Already-written and merged handler blocks share the child renderer.
        format!("handle\n{terminal}with\nouter()\nend"),
        format!("handle (handle\n{terminal}with\ninner()\nend) with outer()"),
    ]);
    for chain in chains {
        let source =
            format!("fn sample() -> Int\n  {chain}\nend\n\nfn   unrelated( )->Int\n  1+2\nend\n");
        for text in [source.as_str(), source.trim_end_matches('\n')] {
            assert_block_migration_preserves_comment_subjects(text, text);
        }
    }
}

#[test]
fn formatter_checks_context_siblings_across_the_complete_terminal_if_handler() {
    let terminal = "if true\n1\nelse\n2\nend";
    let context = "begin\n3 end, begin # second context header\n4\nend";
    let rendered_context =
        "begin\n\t\t\t3\n\t\tend, begin  # second context header\n\t\t\t4\n\t\tend";
    let entry = format!("outer({context})");
    let rendered_entry = format!("outer({rendered_context})");
    // Cover each entry-collection path, including entries outside the terminal
    // conditional's subtree and entries merged into an existing sole-if block.
    for (chain, entries) in [
        (
            format!("handle ({terminal}) with {entry}"),
            rendered_entry.clone(),
        ),
        (
            format!("handle ({terminal}) with\ninner(),\n{entry}\nend"),
            format!("inner(),\n\t\t{rendered_entry}"),
        ),
        (
            format!("handle (handle ({terminal}) with inner()) with\n{entry},\nbridge()\nend"),
            format!("{rendered_entry},\n\t\tbridge(),\n\t\tinner()"),
        ),
        (
            format!("handle\n{terminal}\nwith\n{entry}\nend"),
            rendered_entry.clone(),
        ),
        (
            format!("handle (handle\n{terminal}\nwith\ninner()\nend) with {entry}"),
            format!("{rendered_entry},\n\t\tinner()"),
        ),
        (
            format!("handle (handle\n{terminal}\nwith\ninner(),\n{entry}\nend) with bridge()"),
            format!("bridge(),\n\t\tinner(),\n\t\t{rendered_entry}"),
        ),
    ] {
        let source =
            format!("fn sample() -> Int\n  {chain}\nend\n\nfn   unrelated( )->Int\n  1+2\nend\n");
        for text in [source.as_str(), source.trim_end_matches('\n')] {
            assert_block_migration_preserves_comment_subjects(text, text);
        }

        // Keep the same shared `end, begin` line, but put the preceding value
        // on its own line. No renderer can now take the second begin's owner.
        let safe = source.replace("3 end", "3\nend");
        let expected = format!(
            "fn sample() -> Int\n\thandle\n\t\tif true\n\t\t\t1\n\t\telse\n\t\t\t2\n\t\tend\n\twith\n\t\t{entries}\n\tend\nend\n\nfn unrelated() -> Int\n\t1 + 2\nend\n"
        );
        for text in [safe.as_str(), safe.trim_end_matches('\n')] {
            assert_block_migration_preserves_comment_subjects(text, &expected);
        }
    }
}

#[test]
fn formatter_migrates_noncompeting_context_siblings_with_their_subjects() {
    let source = include_str!(
        "../../../../../examples/specification/fmt/multiple-handler-expressions/migrated_if_context_siblings.veln"
    );
    let expected = include_str!(
        "../../../../../examples/specification/fmt/multiple-handler-expressions/case-text/migrated-if-context-siblings.txt"
    );
    assert_block_migration_preserves_comment_subjects(source, expected);
}

#[test]
fn formatter_retains_checked_merged_if_block_context_end_owners() {
    for source in [
        include_str!(
            "../../../../../examples/specification/fmt/multiple-handler-expressions/retained_merged_if_block_short_context_end.veln"
        ),
        include_str!(
            "../../../../../examples/specification/fmt/multiple-handler-expressions/retained_merged_if_block_short_context_end_no_final_newline.veln"
        ),
        include_str!(
            "../../../../../examples/specification/fmt/multiple-handler-expressions/retained_merged_if_block_list_context_end.veln"
        ),
        include_str!(
            "../../../../../examples/specification/fmt/multiple-handler-expressions/retained_merged_if_block_list_context_end_no_final_newline.veln"
        ),
    ] {
        assert_block_migration_preserves_comment_subjects(source, source);
    }
}

#[test]
fn formatter_excludes_context_continuations_across_all_merged_if_block_entries() {
    let terminal = "if true\n1\nelse\n2\nend";
    // Both the enclosing entry prepass and a nested entry prepass can consume
    // a closing-end owner. A terminated context shields its body, not entries.
    for context in [
        "begin\n3\nend # context closing\n",
        "handle 3 with\nnested(begin\n4\nend # context closing\n)\nend",
    ] {
        let entry = format!("outer({context})");
        let block = format!("handle\n{terminal}\nwith\ninner()\nend");
        for chain in [
            format!("handle ({block}) with {entry}"),
            format!("handle ({block}) with\nbridge(),\n{entry}\nend"),
            // The unsafe entry can already belong to the destination block.
            format!("handle (handle\n{terminal}\nwith\ninner(),\n{entry}\nend) with bridge()"),
        ] {
            let source = format!(
                "fn sample() -> Int\n  {chain}\nend\n\nfn   unrelated( )->Int\n  1+2\nend\n"
            );
            for text in [source.as_str(), source.trim_end_matches('\n')] {
                assert_block_migration_preserves_comment_subjects(text, text);
            }
        }
    }
}
