use super::support::*;

#[path = "fmt/comment_ownership.rs"]
mod comment_ownership;
#[path = "fmt/handler_execution.rs"]
mod handler_execution;
#[path = "fmt/terminal_handler_execution.rs"]
mod terminal_handler_execution;

#[test]
fn fmt_formats_supported_golden_and_is_idempotent() {
    let project = TestProject::new("fmt-golden");
    project.write(
        "main.veln",
        concat!(
            "mod app\n",
            "use stdio\n",
            "pub   fn   main ( name : String ) -> Result < () , AppError > effects [ stdio ]\n",
            " require name != \"\"\n",
            " let payload : { message : String, values : Vec<Int> } = { message : name , values : [ 1 , 2 , add ( 3 , 4 ) ] }\n",
            " stdio::println ( payload )\n",
            " _result satisfy candidate => candidate != \"\"\n",
            "end\n",
            "fn helper(value)\n",
            "value\n",
            "end\n",
        ),
    );

    let output = project.fmt(&["main.veln"]);

    assert!(output.status.success(), "{}", stderr(&output));
    assert_eq!(stdout(&output), "");
    assert_eq!(
        project.read("main.veln"),
        concat!(
            "mod app\n",
            "use stdio\n",
            "\n",
            "pub fn main(name: String) -> Result<(), AppError> effects [stdio]\n",
            "\trequire name != \"\"\n",
            "\tlet payload: { message : String, values : Vec<Int> } = { message: name, values: [1, 2, add(3, 4)] }\n",
            "\tstdio::println(payload)\n",
            "\t_result satisfy candidate => candidate != \"\"\n",
            "end\n",
            "\n",
            "fn helper(value)\n",
            "\tvalue\n",
            "end\n",
        )
    );

    let second_output = project.fmt(&["main.veln"]);

    assert!(second_output.status.success(), "{}", stderr(&second_output));
    assert_eq!(
        project.read("main.veln"),
        concat!(
            "mod app\n",
            "use stdio\n",
            "\n",
            "pub fn main(name: String) -> Result<(), AppError> effects [stdio]\n",
            "\trequire name != \"\"\n",
            "\tlet payload: { message : String, values : Vec<Int> } = { message: name, values: [1, 2, add(3, 4)] }\n",
            "\tstdio::println(payload)\n",
            "\t_result satisfy candidate => candidate != \"\"\n",
            "end\n",
            "\n",
            "fn helper(value)\n",
            "\tvalue\n",
            "end\n",
        )
    );
}

#[test]
fn fmt_formats_focused_supported_forms_across_multiple_files() {
    let project = TestProject::new("fmt-focused-golden");
    project.write(
        "main.veln",
        concat!(
            "fn parse ( raw : String ) -> Result < Int , AppError >\n",
            " Ok ( 1 )\n",
            "end\n",
            "pub fn main ( raw : String ) -> Result < { value : Int, tags : Vec<String> } , AppError >\n",
            " ensure output.value >= 0 and not ( output.value == - 1 )\n",
            " let parsed : Int = parse ( raw ) ?\n",
            " { value : parsed + 1 * ( 2 + 3 ) , tags : [ choose ( raw , \"fallback\" ) , \"done\" ] }\n",
            "end\n",
        ),
    );
    project.write(
        "helpers.veln",
        concat!(
            "fn choose ( value : String , fallback : String ) -> String\n",
            " if_missing ( { primary : value, nested : { fallback : fallback } } )\n",
            "end\n",
        ),
    );

    let output = project.fmt(&["main.veln", "helpers.veln"]);

    assert!(output.status.success(), "{}", stderr(&output));
    assert_eq!(stdout(&output), "");
    assert_eq!(
        project.read("main.veln"),
        concat!(
            "fn parse(raw: String) -> Result<Int, AppError>\n",
            "\tOk(1)\n",
            "end\n",
            "\n",
            "pub fn main(raw: String) -> Result<{ value : Int, tags : Vec<String> }, AppError>\n",
            "\tensure output.value >= 0 and not(output.value == - 1)\n",
            "\tlet parsed: Int = parse(raw)?\n",
            "\t{ value: parsed + 1 * (2 + 3), tags: [choose(raw, \"fallback\"), \"done\"] }\n",
            "end\n",
        )
    );
    assert_eq!(
        project.read("helpers.veln"),
        concat!(
            "fn choose(value: String, fallback: String) -> String\n",
            "\tif_missing({ primary: value, nested: { fallback: fallback } })\n",
            "end\n",
        )
    );

    let second_output = project.fmt(&["main.veln", "helpers.veln"]);

    assert!(second_output.status.success(), "{}", stderr(&second_output));
    assert_eq!(
        project.read("main.veln"),
        concat!(
            "fn parse(raw: String) -> Result<Int, AppError>\n",
            "\tOk(1)\n",
            "end\n",
            "\n",
            "pub fn main(raw: String) -> Result<{ value : Int, tags : Vec<String> }, AppError>\n",
            "\tensure output.value >= 0 and not(output.value == - 1)\n",
            "\tlet parsed: Int = parse(raw)?\n",
            "\t{ value: parsed + 1 * (2 + 3), tags: [choose(raw, \"fallback\"), \"done\"] }\n",
            "end\n",
        )
    );
    assert_eq!(
        project.read("helpers.veln"),
        concat!(
            "fn choose(value: String, fallback: String) -> String\n",
            "\tif_missing({ primary: value, nested: { fallback: fallback } })\n",
            "end\n",
        )
    );
}

#[test]
fn fmt_canonicalizes_binary_schema_compatibility_primitives() {
    let project = TestProject::new("fmt-schema-primitives");
    project.write(
        "main.veln",
        concat!(
            "schema Wire\n",
            "  format binary\n",
            "  count: UInt8\n",
            "  flags: UInt16le\n",
            "  padding: ReservedBits( 16 , 43981 )\n",
            "  values: Repeat( count , UInt24be )\n",
            "  payload: Dispatch( count, 1 => UInt8, 2 => ReservedBits(16, 43981), 3 => UInt8 )\n",
            "  wrapped: List<UInt8>\n",
            "end\n",
            "\n",
            "schema Neutral\n",
            "  value: UInt8\n",
            "end\n",
        ),
    );

    let expected = concat!(
        "schema Wire\n",
        "\tformat binary\n",
        "\n",
        "\tcount: uint8\n",
        "\tflags: uint16le\n",
        "\tpadding: uint16be reserves 43981\n",
        "\tvalues: [uint24be; count]\n",
        "\tpayload: Dispatch(count, 1 => uint8, 2 => uint16be reserves 43981, 3 => uint8)\n",
        "\twrapped: List<UInt8>\n",
        "end\n",
        "\n",
        "schema Neutral\n",
        "\n",
        "\tvalue: UInt8\n",
        "end\n",
    );

    project.assert_fmt_idempotent(&["main.veln"], &[("main.veln", expected)]);
}

#[test]
fn fmt_formats_match_expressions_with_tab_relative_indentation() {
    let project = TestProject::new("fmt-match-indent");
    project.write(
        "main.veln",
        concat!(
            "fn describe ( value : Option<Int> ) -> String\n",
            " match value\n",
            " Some(count) => \"some\"\n",
            " None => \"none\"\n",
            " end\n",
            "end\n",
            "fn nested ( value : Option<Int> ) -> { labels : Vec<String>, primary : String }\n",
            " { labels : [ wrap ( match value\n",
            " Some(count) => \"some\"\n",
            " None => \"none\"\n",
            " end ) ], primary : match value\n",
            " Some(count) => \"some\"\n",
            " None => \"none\"\n",
            " end }\n",
            "end\n",
        ),
    );

    let output = project.fmt(&["main.veln"]);

    assert!(output.status.success(), "{}", stderr(&output));
    assert_eq!(
        project.read("main.veln"),
        concat!(
            "fn describe(value: Option<Int>) -> String\n",
            "\tmatch value\n",
            "\t\tSome(count) => \"some\"\n",
            "\t\tNone => \"none\"\n",
            "\tend\n",
            "end\n",
            "\n",
            "fn nested(value: Option<Int>) -> { labels : Vec<String>, primary : String }\n",
            "\t{ labels: [wrap(match value\n",
            "\t\tSome(count) => \"some\"\n",
            "\t\tNone => \"none\"\n",
            "\tend)], primary: match value\n",
            "\t\tSome(count) => \"some\"\n",
            "\t\tNone => \"none\"\n",
            "\tend }\n",
            "end\n",
        )
    );

    let second_output = project.fmt(&["main.veln"]);

    assert!(second_output.status.success(), "{}", stderr(&second_output));
    assert_eq!(
        project.read("main.veln"),
        concat!(
            "fn describe(value: Option<Int>) -> String\n",
            "\tmatch value\n",
            "\t\tSome(count) => \"some\"\n",
            "\t\tNone => \"none\"\n",
            "\tend\n",
            "end\n",
            "\n",
            "fn nested(value: Option<Int>) -> { labels : Vec<String>, primary : String }\n",
            "\t{ labels: [wrap(match value\n",
            "\t\tSome(count) => \"some\"\n",
            "\t\tNone => \"none\"\n",
            "\tend)], primary: match value\n",
            "\t\tSome(count) => \"some\"\n",
            "\t\tNone => \"none\"\n",
            "\tend }\n",
            "end\n",
        )
    );
}

#[test]
fn fmt_rewrites_literal_equality_match_chains() {
    let project = TestProject::new("fmt-literal-match-chain");
    project.write(
        "main.veln",
        concat!(
            "fn display(value: String) -> String\n",
            " match value == \"\\n\"\n",
            " true => \"<lf>\"\n",
            " false => match value == \"hpack-byte-00\"\n",
            " true => \"<nul>\"\n",
            " false => value\n",
            " end\n",
            " end\n",
            "end\n",
            "fn provenance(fact: String) -> String\n",
            " match fact == \"content_length_invalid\" or fact == \"content_length_mismatch\"\n",
            " true => \"rfc9113_content_length\"\n",
            " false => \"rfc9113_request_pseudo_headers\"\n",
            " end\n",
            "end\n",
        ),
    );

    let output = project.fmt(&["main.veln"]);

    assert!(output.status.success(), "{}", stderr(&output));
    assert_eq!(
        project.read("main.veln"),
        concat!(
            "fn display(value: String) -> String\n",
            "\tmatch value\n",
            "\t\t\"\\n\" => \"<lf>\"\n",
            "\t\t\"hpack-byte-00\" => \"<nul>\"\n",
            "\t\t_ => value\n",
            "\tend\n",
            "end\n",
            "\n",
            "fn provenance(fact: String) -> String\n",
            "\tmatch fact\n",
            "\t\t\"content_length_invalid\" => \"rfc9113_content_length\"\n",
            "\t\t\"content_length_mismatch\" => \"rfc9113_content_length\"\n",
            "\t\t_ => \"rfc9113_request_pseudo_headers\"\n",
            "\tend\n",
            "end\n",
        )
    );

    let second_output = project.fmt(&["main.veln"]);

    assert!(second_output.status.success(), "{}", stderr(&second_output));
    assert_eq!(
        project.read("main.veln"),
        concat!(
            "fn display(value: String) -> String\n",
            "\tmatch value\n",
            "\t\t\"\\n\" => \"<lf>\"\n",
            "\t\t\"hpack-byte-00\" => \"<nul>\"\n",
            "\t\t_ => value\n",
            "\tend\n",
            "end\n",
            "\n",
            "fn provenance(fact: String) -> String\n",
            "\tmatch fact\n",
            "\t\t\"content_length_invalid\" => \"rfc9113_content_length\"\n",
            "\t\t\"content_length_mismatch\" => \"rfc9113_content_length\"\n",
            "\t\t_ => \"rfc9113_request_pseudo_headers\"\n",
            "\tend\n",
            "end\n",
        )
    );
}

#[test]
fn fmt_rejects_unknown_flags_before_writing_files() {
    let project = TestProject::new("fmt-unknown-flag");
    let text = "fn   ok ( ) -> ()\n()\nend\n";
    project.write("main.veln", text);

    let output = project.fmt(&["--json", "main.veln"]);

    assert_eq!(output.status.code(), Some(2));
    assert_eq!(stdout(&output), "");
    assert!(stderr(&output).contains("--json"));
    assert!(stderr(&output).contains("Usage:"));
    assert_eq!(project.read("main.veln"), text);
}

#[test]
fn fmt_preserves_files_when_any_input_has_parse_errors() {
    let project = TestProject::new("fmt-parse-error");
    let good = concat!(
        "fn good() -> Int\n",
        "  handle (handle value() # body\n",
        "    with inner() # inner entry\n",
        "  ) with outer() # outer entry\n",
        "end\n",
    );
    project.write("a-good.veln", good);
    project.write("z-bad.veln", "fn bad() -> ()\n  @\nend\n");

    let output = project.fmt(&["a-good.veln", "z-bad.veln"]);

    assert_eq!(output.status.code(), Some(1), "{}", stderr(&output));
    assert_eq!(project.read("a-good.veln"), good);
    assert_eq!(project.read("z-bad.veln"), "fn bad() -> ()\n  @\nend\n");
    assert_contains_all(
        stderr(&output),
        &["z-bad.veln:2:3: error[parse.invalid_token]: invalid token in expression"],
    );
}

#[test]
fn fmt_preserves_mixed_files_when_a_float_literal_is_out_of_range() {
    let project = TestProject::new("fmt-float-range-error");
    let overflow = format!("1{}.0", "0".repeat(309));
    let bad = format!("fn bad() -> Float\n  {overflow}\nend\n");
    let good = "fn   ok ( ) -> ()\n()\nend\n";
    project.write("bad.veln", &bad);
    project.write("good.veln", good);

    let output = project.fmt(&["bad.veln", "good.veln"]);

    assert_eq!(output.status.code(), Some(1), "{}", stderr(&output));
    assert_eq!(project.read("bad.veln"), bad);
    assert_eq!(project.read("good.veln"), good);
    assert_contains_all(
        stderr(&output),
        &["bad.veln:2:3: error[parse.float_literal]: Float literal is too large"],
    );
}

#[test]
fn fmt_preserves_overdeep_handled_block_input() {
    let mut text = String::from("fn deep() -> ()\n");
    for _ in 0..800 {
        text.push_str(" handle\n");
    }
    text.push_str(" ()\n");
    for _ in 0..800 {
        text.push_str(" with\n  handler()\n end\n");
    }
    text.push_str("end\n");

    let project = TestProject::new("fmt-deep-handled-block");
    project.write("main.veln", &text);
    let output = project.fmt(&["main.veln"]);

    assert_eq!(output.status.code(), Some(1), "{}", stderr(&output));
    assert_eq!(project.read("main.veln"), text);
    assert!(stderr(&output).contains("parse.cleanup_nesting_limit"));
}

#[test]
fn fmt_keeps_original_bytes_when_moved_context_would_not_parse() {
    let source = include_str!(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../examples/specification/fmt/multiple-handler-expressions/retained_nested_context_comments.veln"
    ));
    let project = TestProject::new("fmt-context-newline-retention");
    project.write("main.veln", source);
    for _ in 0..2 {
        let output = project.fmt(&["main.veln"]);
        assert!(output.status.success(), "{}", stderr(&output));
        assert_eq!(stdout(&output), "");
        assert_eq!(stderr(&output), "");
        assert_eq!(project.read("main.veln"), source);
    }
}
