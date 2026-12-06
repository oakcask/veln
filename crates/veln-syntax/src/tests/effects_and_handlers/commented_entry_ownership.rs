use super::commented_block_migration::assert_block_migration_preserves_comment_subjects;

fn assert_whole_file_retained(expression: &str) {
    let source =
        format!("fn sample() -> Int\n  {expression}\nend\n\nfn   unrelated( )->Int\n  1+2\nend\n");
    for text in [source.as_str(), source.trim_end_matches('\n')] {
        assert_block_migration_preserves_comment_subjects(text, text);
    }
}

#[test]
fn formatter_retains_terminal_begin_entry_internal_comment_owners() {
    for (inner, outer) in [
        ("inner()", "outer( # outer arguments\n)"),
        ("inner # inner application\n()", "outer()"),
        ("inner(\n# inner arguments\n)", "outer()"),
        ("inner()", "outer(\n# outer arguments\n)"),
    ] {
        let short = format!("handle begin\n101 # body\nend with {inner}");
        assert_whole_file_retained(&format!("handle ({short}) with {outer}"));
        // A terminated outer list must reject the entire direct chain, not
        // migrate its otherwise eligible short suffix.
        let suffix = format!("handle ({short}) with middle()");
        assert_whole_file_retained(&format!("handle ({suffix}) with\n{outer},\nlast()\nend"));
        // Unlike a short application, a terminated entry cannot put a
        // newline between its name and its argument list.
        if !inner.contains("# inner application") {
            let list = format!("handle begin\n101 # body\nend with\n{inner},\nbridge()\nend");
            assert_whole_file_retained(&format!("handle ({list}) with {outer}"));
            assert_whole_file_retained(&format!("handle ({list}) with\n{outer},\nlast()\nend"));
        }
    }
}

#[test]
fn formatter_retains_existing_block_entry_internal_comment_owners() {
    for (inner, outer) in [
        ("inner()", "outer( # outer arguments\n)"),
        ("inner(\n# inner arguments\n)", "outer()"),
        ("inner()", "outer(\n# outer arguments\n)"),
    ] {
        let block = format!("handle\n101 # body\nwith\n{inner},\nbridge()\nend");
        assert_whole_file_retained(&format!("handle ({block}) with {outer}"));
        assert_whole_file_retained(&format!(
            "handle (handle ({block}) with middle()) with\n{outer},\nlast()\nend"
        ));
    }
}

#[test]
fn formatter_retains_entry_close_with_both_leading_and_trailing_comments() {
    for terminal in [
        "handle begin\n101 # body\nend with inner()",
        "handle\n101 # body\nwith\ninner()\nend",
    ] {
        assert_whole_file_retained(&format!(
            "handle ({terminal}) with outer(\n# before close\n) # after close\n"
        ));
    }
}

#[test]
fn formatter_retains_checked_entry_internal_owners() {
    for source in [
        include_str!(
            "../../../../../examples/specification/fmt/multiple-handler-expressions/retained_entry_open.veln"
        ),
        include_str!(
            "../../../../../examples/specification/fmt/multiple-handler-expressions/retained_entry_application.veln"
        ),
        include_str!(
            "../../../../../examples/specification/fmt/multiple-handler-expressions/retained_entry_inner_close.veln"
        ),
        include_str!(
            "../../../../../examples/specification/fmt/multiple-handler-expressions/retained_entry_outer_close.veln"
        ),
        include_str!(
            "../../../../../examples/specification/fmt/multiple-handler-expressions/retained_entry_context.veln"
        ),
    ] {
        assert_block_migration_preserves_comment_subjects(source, source);
    }
}

#[test]
fn formatter_retains_unrendered_context_comment_owners() {
    for context in [
        "\n# before argument\n1",
        "wrap( # nested opening\n)",
        "wrap(\n# nested closing\n)",
        "(\nbegin # grouped context header\n2\nend)",
        "(\nbegin\n2\n# grouped context end\nend\n)",
    ] {
        for terminal in [
            "handle begin\n101 # body\nend with inner()",
            "handle\n101 # body\nwith\ninner()\nend",
        ] {
            assert_whole_file_retained(&format!("handle ({terminal}) with outer({context})"));
        }
    }
}
