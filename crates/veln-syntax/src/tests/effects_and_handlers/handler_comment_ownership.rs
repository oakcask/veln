use super::*;

#[test]
fn formatter_preserves_comment_owners_across_handler_forms() {
    let source = concat!(
        "# function header\n",
        "fn commented() -> Int\n",
        "  handle (handle (value()) with inner() # inner entry\n",
        "  ) with outer() # outer entry\n",
        "  handle\n",
        "    # block body\n",
        "    value() # block value\n",
        "    # before with\n",
        "  with\n",
        "    # first entry\n",
        "    outer(begin\n",
        "      1\n",
        "    end), # entry separator\n",
        "    inner(), # final separator\n",
        "    # before end\n",
        "  end # handler end\n",
        "end\n",
    );
    let expected = concat!(
        "# function header\n",
        "fn commented() -> Int\n",
        "\thandle value() with\n",
        "\t\touter(),  # outer entry\n",
        "\t\tinner()  # inner entry\n",
        "\tend\n",
        "\thandle\n",
        "\t\t# block body\n",
        "\t\tvalue()  # block value\n",
        "\t\t# before with\n",
        "\twith\n",
        "\t\t# first entry\n",
        "\t\touter(begin\n",
        "\t\t\t1\n",
        "\t\tend),  # entry separator\n",
        "\t\tinner()  # final separator\n",
        "\t\t# before end\n",
        "\tend  # handler end\n",
        "end\n",
    );
    assert_commented_format_round_trip(source, expected);

    let pending_comment = format!("{source}# unattached final comment\n");
    assert_commented_format_round_trip(&pending_comment, &pending_comment);
}

#[test]
fn formatter_retains_short_handler_chain_with_grouping_comment() {
    let cases = [
        concat!(
            "fn opening_group_comment() -> Int\n",
            "  handle ( # grouping delimiter\n",
            "    handle value() with inner()) with outer()\n",
            "end\n",
        ),
        concat!(
            "fn closing_group_comment() -> Int\n",
            "  handle (handle (value()) # grouping delimiter\n",
            "    with inner()) with outer()\n",
            "end\n",
        ),
        concat!(
            "fn nonleading_group_comment() -> Int\n",
            "  handle (handle 1 + (2) # grouping delimiter\n",
            "    with inner()) with outer()\n",
            "end\n",
        ),
    ];

    for source_text in cases {
        assert_commented_format_round_trip(source_text, source_text);
    }
}

#[test]
fn formatter_retains_terminated_handle_with_nested_grouping_comment() {
    let source = concat!(
        "fn nested_grouping_comment() -> Int\n",
        "  handle ((value()) # grouping delimiter\n",
        "  ) with\n",
        "    outer()\n",
        "  end\n",
        "end\n",
    );

    assert_commented_format_round_trip(source, source);
}

#[test]
fn formatter_retains_terminated_handle_with_nonleading_grouping_comment() {
    let cases = [
        concat!(
            "fn nonleading_grouping_comment() -> Int\n",
            "  handle (1 + (2) # grouping delimiter\n",
            "  ) with\n",
            "    outer()\n",
            "  end\n",
            "end\n",
        ),
        concat!(
            "fn interior_grouping_comment() -> Int\n",
            "  handle ((1) # grouping delimiter\n",
            "    + 2) with\n",
            "    outer()\n",
            "  end\n",
            "end\n",
        ),
        concat!(
            "fn call_argument_grouping_comment() -> Int\n",
            "  handle value((1) # grouping delimiter\n",
            "  ) with\n",
            "    outer()\n",
            "  end\n",
            "end\n",
        ),
        concat!(
            "fn opening_grouping_comment() -> Int\n",
            "  handle ( # grouping delimiter\n",
            "    1 + 2) with\n",
            "    outer()\n",
            "  end\n",
            "end\n",
        ),
        concat!(
            "fn grouping_comment_with_other_body_comment() -> Int\n",
            "  handle (1 # left operand\n",
            "    * (2 + 3) # grouped operand\n",
            "  ) with\n",
            "    outer()\n",
            "  end\n",
            "end\n",
        ),
    ];

    for source in cases {
        assert_commented_format_round_trip(source, source);
    }
}

#[test]
fn formatter_formats_required_inner_handle_body_grouping_comment() {
    let source = concat!(
        "fn required_inner_grouping_comment() -> Int\n",
        "  [handle 1 * (2 + 3) # grouped operand\n",
        "    with\n",
        "      outer()\n",
        "    end]\n",
        "end\n",
    );
    let expected = concat!(
        "fn required_inner_grouping_comment() -> Int\n",
        "\t[handle (1 * (2 + 3)  # grouped operand\n",
        "\t) with\n",
        "\t\touter()\n",
        "\tend]\n",
        "end\n",
    );

    assert_commented_format_round_trip(source, expected);
}

#[test]
fn formatter_formats_terminated_handle_with_call_delimiter_comment() {
    let source = concat!(
        "fn call_delimiter_comment() -> Int\n",
        "  handle (value() # body\n",
        "  ) with\n",
        "    outer()\n",
        "  end\n",
        "end\n",
    );
    let expected = concat!(
        "fn call_delimiter_comment() -> Int\n",
        "\thandle (value()  # body\n",
        "\t) with\n",
        "\t\touter()\n",
        "\tend\n",
        "end\n",
    );

    assert_commented_format_round_trip(source, expected);
}

#[test]
fn formatter_formats_terminated_handle_with_required_grouping_comment() {
    let source = concat!(
        "fn required_grouping_comment() -> Int\n",
        "  handle (1 * (2 + 3) # grouped operand\n",
        "  ) with # with header\n",
        "    outer()\n",
        "  end\n",
        "end\n",
    );
    let expected = concat!(
        "fn required_grouping_comment() -> Int\n",
        "\thandle (1 * (2 + 3)  # grouped operand\n",
        "\t) with  # with header\n",
        "\t\touter()\n",
        "\tend\n",
        "end\n",
    );

    assert_commented_format_round_trip(source, expected);
}

#[test]
fn formatter_removes_uncommented_nested_handle_body_grouping() {
    let source = concat!(
        "fn nested_grouping() -> Int\n",
        "  handle ((value())) with\n",
        "    outer()\n",
        "  end\n",
        "end\n",
    );
    let expected = concat!(
        "fn nested_grouping() -> Int\n",
        "\thandle value() with\n",
        "\t\touter()\n",
        "\tend\n",
        "end\n",
    );

    assert_commented_format_round_trip(source, expected);
}

#[test]
fn formatter_preserves_following_mixed_chain_comment_ownership() {
    let source = concat!(
        "fn adjacent_mixed_chains() -> Int\n",
        "  handle (handle first() with\n",
        "    first_inner()\n",
        "  end) with first_outer()\n",
        "  handle (handle second() with # next header\n",
        "    second_inner()\n",
        "  end) with second_outer()\n",
        "end\n",
    );
    assert_commented_format_round_trip(source, source);
}

#[test]
fn formatter_preserves_nested_argument_mixed_chain_comment_ownership() {
    let source = concat!(
        "fn nested_arguments() -> Int\n",
        "  wrap(\n",
        "    handle (handle first() with\n",
        "      first_inner()\n",
        "    end) with first_outer(), handle (handle second() with # next header\n",
        "      second_inner()\n",
        "    end) with second_outer()\n",
        "  )\n",
        "end\n",
    );
    assert_commented_format_round_trip(source, source);
}

#[test]
fn formatter_preserves_delimited_mixed_chain_comment_ownership() {
    let cases = [
        (
            concat!(
                "fn sample() -> Int\n",
                "wrap(handle (handle value() with\n",
                "inner()\n",
                "end # inner closing\n",
                ") with outer())\n",
                "end\n",
            ),
            None,
        ),
        (
            concat!(
                "fn call_siblings() -> Int\n",
                "wrap(handle handle first() with\n",
                "first_inner()\n",
                "end with first_outer(), later() # later argument\n",
                ")\n",
                "end\n",
            ),
            Some(concat!(
                "fn call_siblings() -> Int\n",
                "\twrap(handle first() with\n",
                "\t\tfirst_outer(),\n",
                "\t\tfirst_inner()\n",
                "\tend, later()  # later argument\n",
                "\t)\n",
                "end\n",
            )),
        ),
        (
            concat!(
                "fn enclosing_call() -> Int\n",
                "wrap(handle (handle value() with\n",
                "inner()\n",
                "end) with outer()) # call\n",
                "end\n",
            ),
            Some(concat!(
                "fn enclosing_call() -> Int\n",
                "\twrap(handle value() with\n",
                "\t\touter(),\n",
                "\t\tinner()\n",
                "\tend)  # call\n",
                "end\n",
            )),
        ),
        (
            concat!(
                "fn same_line_siblings() -> Int\n",
                "wrap(handle (handle first() with\n",
                "first_inner()\n",
                "end # first closing\n",
                ") with first_outer(), handle (handle second() with # second header\n",
                "second_inner()\n",
                "end) with second_outer())\n",
                "end\n",
            ),
            None,
        ),
        (
            concat!(
                "fn list_sibling() -> Int\n",
                "[handle (handle first() with\n",
                "first_inner()\n",
                "end) with first_outer(), later() # later item\n",
                "]\n",
                "end\n",
            ),
            Some(concat!(
                "fn list_sibling() -> Int\n",
                "\t[handle first() with\n",
                "\t\tfirst_outer(),\n",
                "\t\tfirst_inner()\n",
                "\tend, later()  # later item\n",
                "\t]\n",
                "end\n",
            )),
        ),
        (
            concat!(
                "fn record_sibling() -> Int\n",
                "{ first: handle (handle value() with\n",
                "inner()\n",
                "end) with outer(), later: later() # later field\n",
                "}\n",
                "end\n",
            ),
            Some(concat!(
                "fn record_sibling() -> Int\n",
                "\t{ first: handle value() with\n",
                "\t\touter(),\n",
                "\t\tinner()\n",
                "\tend, later: later()  # later field\n",
                "\t}\n",
                "end\n",
            )),
        ),
        (
            concat!(
                "fn dictionary_sibling() -> Int\n",
                "{ \"first\": handle (handle value() with\n",
                "inner()\n",
                "end) with outer(), \"later\": later() # later entry\n",
                "}\n",
                "end\n",
            ),
            Some(concat!(
                "fn dictionary_sibling() -> Int\n",
                "\t{ \"first\": handle value() with\n",
                "\t\touter(),\n",
                "\t\tinner()\n",
                "\tend, \"later\": later()  # later entry\n",
                "\t}\n",
                "end\n",
            )),
        ),
        (
            concat!(
                "fn spaced_separator_comment() -> Int\n",
                "wrap(handle (handle value() with\n",
                "inner()\n",
                "end) with outer() , # first argument\n",
                "later())\n",
                "end\n",
            ),
            None,
        ),
        (
            concat!(
                "fn final_argument_comment() -> Int\n",
                "wrap(handle (handle value() with\n",
                "inner()\n",
                "end) with outer(), # final argument\n",
                ")\n",
                "end\n",
            ),
            None,
        ),
        (
            concat!(
                "fn next_line_separator_comment() -> Int\n",
                "wrap(handle (handle value() with\n",
                "inner()\n",
                "end) with outer()\n",
                ", # first argument\n",
                "later())\n",
                "end\n",
            ),
            None,
        ),
        (
            concat!(
                "fn final_list_comment() -> Int\n",
                "[handle (handle value() with\n",
                "inner()\n",
                "end) with outer(), # final item\n",
                "]\n",
                "end\n",
            ),
            None,
        ),
        (
            concat!(
                "fn final_record_comment() -> Int\n",
                "{ value: handle (handle value() with\n",
                "inner()\n",
                "end) with outer(), # final field\n",
                "}.value\n",
                "end\n",
            ),
            None,
        ),
    ];

    for (source_text, expected) in cases {
        assert_commented_format_round_trip(source_text, expected.unwrap_or(source_text));
    }
}
