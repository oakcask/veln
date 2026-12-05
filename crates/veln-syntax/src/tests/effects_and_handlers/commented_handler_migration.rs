use super::*;

#[test]
fn formatter_migrates_short_handler_chains_with_subject_comments() {
    let cases = [
        (
            concat!(
                "fn commented_chain() -> Int\n",
                "  handle (handle value() # body\n",
                "    with inner() # inner entry\n",
                "  ) with outer() # outer entry\n",
                "end\n",
            ),
            concat!(
                "fn commented_chain() -> Int\n",
                "\thandle (value()  # body\n",
                "\t) with\n",
                "\t\touter(),  # outer entry\n",
                "\t\tinner()  # inner entry\n",
                "\tend\n",
                "end\n",
            ),
        ),
        (
            concat!(
                "fn grouped_body_entry_comments() -> Int\n",
                "  handle (handle (value()) with inner() # inner entry\n",
                "  ) with outer() # outer entry\n",
                "end\n",
            ),
            concat!(
                "fn grouped_body_entry_comments() -> Int\n",
                "\thandle value() with\n",
                "\t\touter(),  # outer entry\n",
                "\t\tinner()  # inner entry\n",
                "\tend\n",
                "end\n",
            ),
        ),
        (
            concat!(
                "fn grouped_body_comment() -> Int\n",
                "  handle (handle (value() # body\n",
                "  ) with inner() # inner entry\n",
                "  ) with outer() # outer entry\n",
                "end\n",
            ),
            concat!(
                "fn grouped_body_comment() -> Int\n",
                "\thandle (value()  # body\n",
                "\t) with\n",
                "\t\touter(),  # outer entry\n",
                "\t\tinner()  # inner entry\n",
                "\tend\n",
                "end\n",
            ),
        ),
        (
            concat!(
                "fn begin_entry_comment() -> Int\n",
                "  handle (handle value() with inner(begin\n",
                "    1\n",
                "  end) # inner entry\n",
                "  ) with outer() # outer entry\n",
                "end\n",
            ),
            concat!(
                "fn begin_entry_comment() -> Int\n",
                "\thandle value() with\n",
                "\t\touter(),  # outer entry\n",
                "\t\tinner(begin\n",
                "\t\t\t1\n",
                "\t\tend)  # inner entry\n",
                "\tend\n",
                "end\n",
            ),
        ),
    ];

    for (source_text, expected) in cases {
        assert_commented_format_round_trip(source_text, expected);
    }
}

#[test]
fn formatter_migrates_commented_short_chain_with_multiline_ordinary_body() {
    let cases = [
        (
            concat!(
                "fn sample() -> Int\n",
                "  handle handle wrap(begin\n",
                "    1\n",
                "  end) with inner() with outer() # outer\n",
                "end\n",
            ),
            concat!(
                "fn sample() -> Int\n",
                "\thandle wrap(begin\n",
                "\t\t1\n",
                "\tend) with\n",
                "\t\touter(),  # outer\n",
                "\t\tinner()\n",
                "\tend\n",
                "end\n",
            ),
        ),
        (
            concat!(
                "fn body_comment() -> Int\n",
                "  handle (handle wrap(begin\n",
                "    3\n",
                "  end) # body\n",
                "    with inner()) with outer()\n",
                "end\n",
            ),
            concat!(
                "fn body_comment() -> Int\n",
                "\thandle (wrap(begin\n",
                "\t\t\t3\n",
                "\t\tend)  # body\n",
                "\t) with\n",
                "\t\touter(),\n",
                "\t\tinner()\n",
                "\tend\n",
                "end\n",
            ),
        ),
    ];

    for (source, expected) in cases {
        assert_commented_format_round_trip(source, expected);
    }
}

#[test]
fn formatter_retains_commented_short_chain_with_terminal_begin() {
    let source = concat!(
        "fn terminal_begin() -> Int\n",
        "  handle (handle begin\n",
        "    let result = value()\n",
        "    result # terminal body\n",
        "  end with inner()) with outer() # outer entry\n",
        "end\n",
    );

    let expected = concat!(
        "fn terminal_begin() -> Int\n",
        "\thandle handle begin\n",
        "\t\tlet result = value()\n",
        "\t\tresult  # terminal body\n",
        "\tend with inner() with outer()  # outer entry\n",
        "end\n",
    );

    assert_commented_format_round_trip(source, expected);
}

#[test]
fn formatter_retains_short_chain_and_preserves_multiline_handler_argument_comment() {
    let source = concat!(
        "fn sample() -> Int\n",
        "handle handle if true\n",
        "1\n",
        "else\n",
        "2\n",
        "end with inner() with outer(begin\n",
        "1\n",
        "end # argument\n",
        ")\n",
        "end\n",
    );

    let expected = concat!(
        "fn sample() -> Int\n",
        "\thandle handle if true\n",
        "\t\t1\n",
        "\telse\n",
        "\t\t2\n",
        "\tend with inner() with outer(begin\n",
        "\t\t1\n",
        "\tend)  # argument\n",
        "end\n",
    );

    assert_commented_format_round_trip(source, expected);
}

#[test]
fn formatter_retains_short_handler_chain_with_leading_body_comment() {
    let source = concat!(
        "fn start() -> Int\n",
        "  handle (handle (\n",
        "    # body before only token\n",
        "    1\n",
        "  ) with inner()) with outer()\n",
        "end\n",
    );

    assert_commented_format_round_trip(source, source);
}

#[test]
fn formatter_migrates_commented_mixed_handler_chain_as_a_whole() {
    let source = concat!(
        "fn start() -> Int\n",
        "  handle (handle (handle 1 with innermost()) with middle() # middle handler\n",
        "  ) with\n",
        "    outermost()\n",
        "  end\n",
        "end\n",
    );

    let expected = concat!(
        "fn start() -> Int\n",
        "\thandle 1 with\n",
        "\t\toutermost(),\n",
        "\t\tmiddle(),  # middle handler\n",
        "\t\tinnermost()\n",
        "\tend\n",
        "end\n",
    );

    assert_commented_format_round_trip(source, expected);
}

#[test]
fn formatter_migrates_commented_mixed_chains_in_both_directions() {
    let cases = [
        (
            concat!(
                "fn short_over_list() -> Int\n",
                "  handle (handle (value() # body\n",
                "  ) with\n",
                "    middle(), # middle entry\n",
                "    inner() # inner entry\n",
                "  end) with outer() # outer entry\n",
                "end\n",
            ),
            concat!(
                "fn short_over_list() -> Int\n",
                "\thandle (value()  # body\n",
                "\t) with\n",
                "\t\touter(),  # outer entry\n",
                "\t\tmiddle(),  # middle entry\n",
                "\t\tinner()  # inner entry\n",
                "\tend\n",
                "end\n",
            ),
        ),
        (
            concat!(
                "fn list_over_short() -> Int\n",
                "  handle (handle value() # body\n",
                "    with inner() # inner entry\n",
                "  ) with\n",
                "    outer(), # outer entry\n",
                "    middle(), # middle entry\n",
                "  end\n",
                "end\n",
            ),
            concat!(
                "fn list_over_short() -> Int\n",
                "\thandle (value()  # body\n",
                "\t) with\n",
                "\t\touter(),  # outer entry\n",
                "\t\tmiddle(),  # middle entry\n",
                "\t\tinner()  # inner entry\n",
                "\tend\n",
                "end\n",
            ),
        ),
        (
            concat!(
                "fn multiline_body() -> Int\n",
                "handle (handle wrap(begin\n",
                "3\n",
                "end) # body\n",
                "with\n",
                "inner()\n",
                "end) with outer() # outer entry\n",
                "end\n",
            ),
            concat!(
                "fn multiline_body() -> Int\n",
                "\thandle (wrap(begin\n",
                "\t\t\t3\n",
                "\t\tend)  # body\n",
                "\t) with\n",
                "\t\touter(),  # outer entry\n",
                "\t\tinner()\n",
                "\tend\n",
                "end\n",
            ),
        ),
        (
            concat!(
                "fn multiline_without_body_comment() -> Int\n",
                "  handle (handle wrap(begin\n",
                "    3\n",
                "  end) with inner() # inner entry\n",
                "  ) with\n",
                "    outer()\n",
                "  end\n",
                "end\n",
            ),
            concat!(
                "fn multiline_without_body_comment() -> Int\n",
                "\thandle wrap(begin\n",
                "\t\t3\n",
                "\tend) with\n",
                "\t\touter(),\n",
                "\t\tinner()  # inner entry\n",
                "\tend\n",
                "end\n",
            ),
        ),
    ];
    for (source, expected) in cases {
        assert_commented_format_round_trip(source, expected);
    }
}

#[test]
fn formatter_retains_commented_mixed_chain_with_disappearing_token_owners() {
    let cases = [
        // The directly nested short suffix must not migrate on its own.
        concat!(
            "fn with_comment() -> Int\n",
            "  handle (handle (handle value() with inner()) with middle()) with # with owner\n",
            "    outer()\n",
            "  end\n",
            "end\n",
        ),
        concat!(
            "fn end_comment() -> Int\n",
            "  handle (handle (handle value() with inner()) with\n",
            "    middle()\n",
            "  end # inner closing\n",
            "  ) with outer()\n",
            "end\n",
        ),
        concat!(
            "fn opening_comment() -> Int\n",
            "  handle ( # opening delimiter\n",
            "    handle value() with\n",
            "      inner()\n",
            "    end) with outer()\n",
            "end\n",
        ),
        concat!(
            "fn closing_comment() -> Int\n",
            "  handle (handle (value()) # closing delimiter\n",
            "    with inner()) with\n",
            "    outer()\n",
            "  end\n",
            "end\n",
        ),
        concat!(
            "fn leading_body_comment() -> Int\n",
            "  handle (handle (\n",
            "    # before body\n",
            "    value()\n",
            "  ) with inner()) with\n",
            "    outer()\n",
            "  end\n",
            "end\n",
        ),
        concat!(
            "fn leading_entry_comment() -> Int\n",
            "  handle (handle value() with\n",
            "    # before entry\n",
            "    inner()\n",
            "  end) with outer()\n",
            "end\n",
        ),
        concat!(
            "fn commented_context_boundary() -> Int\n",
            "  handle (handle value() with\n",
            "    inner()\n",
            "  end) with outer(begin\n",
            "    value()\n",
            "  end # retain context\n",
            "  )\n",
            "end\n",
        ),
    ];
    for source in cases {
        assert_commented_format_round_trip(source, source);
    }
}

#[test]
fn formatter_keeps_neighbor_comments_outside_migrated_mixed_chain() {
    let source = concat!(
        "fn neighbors() -> Int\n",
        "  wrap(handle (handle value() with inner() # entry\n",
        "  ) with\n",
        "    outer()\n",
        "  end, other() # sibling argument\n",
        "  ) # enclosing call\n",
        "  next() # next statement\n",
        "end\n",
    );
    let expected = concat!(
        "fn neighbors() -> Int\n",
        "\twrap(handle value() with\n",
        "\t\touter(),\n",
        "\t\tinner()  # entry\n",
        "\tend, other()  # sibling argument\n",
        "\t)  # enclosing call\n",
        "\tnext()  # next statement\n",
        "end\n",
    );
    assert_commented_format_round_trip(source, expected);
}

#[test]
fn formatter_migrates_commented_mixed_chain_inside_independent_handler_body() {
    // A handled block is not a directly nested chain. Its statement and defer
    // expressions remain independent candidates even though the outer form
    // and the inner entries carry comments.
    let source = concat!(
        "fn independent() -> Int\n",
        "  handle\n",
        "    defer\n",
        "      handle (handle release() with\n",
        "        inner() # cleanup entry\n",
        "      end) with middle()\n",
        "    end\n",
        "    let result = handle (handle value() with\n",
        "      inner() # result entry\n",
        "    end) with middle()\n",
        "    result\n",
        "  with\n",
        "    outer() # outer block entry\n",
        "  end\n",
        "end\n",
    );
    let expected = concat!(
        "fn independent() -> Int\n",
        "\thandle\n",
        "\t\tdefer\n",
        "\t\t\thandle release() with\n",
        "\t\t\t\tmiddle(),\n",
        "\t\t\t\tinner()  # cleanup entry\n",
        "\t\t\tend\n",
        "\t\tend\n",
        "\t\tlet result = handle value() with\n",
        "\t\t\tmiddle(),\n",
        "\t\t\tinner()  # result entry\n",
        "\t\tend\n",
        "\t\tresult\n",
        "\twith\n",
        "\t\touter()  # outer block entry\n",
        "\tend\n",
        "end\n",
    );
    assert_commented_format_round_trip(source, expected);
}
