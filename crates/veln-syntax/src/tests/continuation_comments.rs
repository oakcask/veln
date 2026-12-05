use super::*;

#[test]
fn continuation_comments_follow_complete_calls_and_dictionaries() {
    let cases = [
        (
            concat!(
                "fn callee()\n",
                "(begin\n",
                "value\n",
                "end # callee region\n",
                ")(argument)\n",
                "next() # sibling\n",
                "end\n",
            ),
            concat!(
                "fn callee()\n",
                "\tbegin\n",
                "\t\tvalue\n",
                "\tend(argument)  # callee region\n",
                "\tnext()  # sibling\n",
                "end\n",
            ),
        ),
        (
            concat!(
                "fn dictionary()\n",
                "consume({ begin\n",
                "1\n",
                "end: 2, # key continuation\n",
                "3: begin\n",
                "4\n",
                "end }) # enclosing call\n",
                "next() # sibling\n",
                "end\n",
            ),
            concat!(
                "fn dictionary()\n",
                "\tconsume({ begin\n",
                "\t\t1\n",
                "\tend: 2, 3: begin\n",
                "\t\t4\n",
                "\tend })  # key continuation  # enclosing call\n",
                "\tnext()  # sibling\n",
                "end\n",
            ),
        ),
    ];
    for (input, expected) in cases {
        assert_continuation_comment_round_trip(input, expected);
    }
}

#[test]
fn continuation_comments_do_not_cross_explicit_cleanup_scopes() {
    let input = concat!(
        "fn scoped()\n",
        "let scoped = begin # scope header\n",
        "let inner = consume(begin\n",
        "1 # inner body\n",
        "end) # argument region\n",
        "inner # scope result\n",
        "end # scope end\n",
        "next() # sibling\n",
        "end\n",
    );
    let expected = concat!(
        "fn scoped()\n",
        "\tlet scoped = begin  # scope header\n",
        "\t\tlet inner = consume(begin\n",
        "\t\t\t1  # inner body\n",
        "\t\tend)  # argument region\n",
        "\t\tinner  # scope result\n",
        "\tend  # scope end\n",
        "\tnext()  # sibling\n",
        "end\n",
    );
    assert_continuation_comment_round_trip(input, expected);
}

#[test]
fn handler_continuation_comments_stay_inside_terminated_lists() {
    let input = concat!(
        "fn handlers()\n",
        "handle value() with outer(begin\n",
        "1\n",
        "end) # short context\n",
        "handle value() with\n",
        "outer(begin\n",
        "2\n",
        "end) # terminated context\n",
        "end # terminated handler\n",
        "next() # sibling\n",
        "end\n",
    );
    let expected = concat!(
        "fn handlers()\n",
        "\thandle value() with\n",
        "\t\touter(begin\n",
        "\t\t\t1\n",
        "\t\tend)  # short context\n",
        "\tend\n",
        "\thandle value() with\n",
        "\t\touter(begin\n",
        "\t\t\t2\n",
        "\t\tend)  # terminated context\n",
        "\tend  # terminated handler\n",
        "\tnext()  # sibling\n",
        "end\n",
    );
    assert_continuation_comment_round_trip(input, expected);
}

fn assert_continuation_comment_round_trip(input: &str, expected: &str) {
    let parsed = parse(&SourceFile::new("continuation.veln", input));
    assert!(parsed.diagnostics.is_empty(), "{:#?}", parsed.diagnostics);
    let formatted = format_tree(&parsed.tree);
    assert_eq!(formatted, expected);
    let reparsed = parse(&SourceFile::new("continuation.veln", formatted.clone()));
    assert!(
        reparsed.diagnostics.is_empty(),
        "{formatted}\n{:#?}",
        reparsed.diagnostics
    );
    assert_eq!(format_tree(&reparsed.tree), formatted);
}
