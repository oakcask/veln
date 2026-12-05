use super::*;

#[test]
fn fmt_formats_comment_bearing_files() {
    let project = TestProject::new("fmt-comments");
    let text = concat!(
        "# keep leading comment\n",
        "fn   main ( ) -> ()\n",
        "  () # keep trailing comment\n",
        "# keep closing comment\n",
        "end # keep end comment\n",
    );
    project.write("main.veln", text);

    let output = project.fmt(&["main.veln"]);

    assert!(output.status.success(), "{}", stderr(&output));
    assert_eq!(
        project.read("main.veln"),
        concat!(
            "# keep leading comment\n",
            "fn main() -> ()\n",
            "\t()  # keep trailing comment\n",
            "\t# keep closing comment\n",
            "end  # keep end comment\n",
        )
    );
}

#[test]
fn fmt_rejects_legacy_slash_comment_source() {
    let project = TestProject::new("fmt-slash-comments");
    project.write(
        "main.veln",
        concat!(
            "// keep leading comment\n",
            "fn main() -> ()\n",
            "  ()\n",
            "end\n",
        ),
    );

    let output = project.fmt(&["main.veln"]);

    assert_eq!(output.status.code(), Some(1), "{}", stderr(&output));
    assert_eq!(
        project.read("main.veln"),
        concat!(
            "// keep leading comment\n",
            "fn main() -> ()\n",
            "  ()\n",
            "end\n",
        )
    );
    assert_contains_all(
        stderr(&output),
        &[
            "main.veln:1:1: error[parse.expected_item]: expected a function, test, type, effect, handler, schema, or module value declaration",
        ],
    );
}

#[test]
fn fmt_formats_files_with_attached_standalone_comments() {
    let project = TestProject::new("fmt-attached-comments");
    project.write(
        "main.veln",
        concat!(
            "# module docs\n",
            "mod   app\n",
            "## public docs\n",
            "pub  fn   main ( value : Unit ) -> Unit effects [stdio]\n",
            "# return docs\n",
            "()\n",
            "end\n",
        ),
    );

    let expected = concat!(
        "# module docs\n",
        "mod app\n",
        "\n",
        "## public docs\n",
        "pub fn main(value: ()) -> () effects [stdio]\n",
        "\t# return docs\n",
        "\t()\n",
        "end\n",
    );
    project.assert_fmt_idempotent(&["main.veln"], &[("main.veln", expected)]);
}

#[test]
fn fmt_attaches_comments_to_imports_contracts_and_end_lines() {
    let project = TestProject::new("fmt-comment-targets");
    project.write(
        "main.veln",
        concat!(
            "mod   app\n",
            "# import docs\n",
            "use   platform.io\n",
            "# function docs\n",
            "fn   main ( ready : Bool ) -> Unit\n",
            "# require docs\n",
            "require ready\n",
            "# body docs\n",
            "()\n",
            "# end docs\n",
            "end\n",
        ),
    );

    let expected = concat!(
        "mod app\n",
        "# import docs\n",
        "use platform.io\n",
        "\n",
        "# function docs\n",
        "fn main(ready: Bool) -> ()\n",
        "\t# require docs\n",
        "\trequire ready\n",
        "\t# body docs\n",
        "\t()\n",
        "\t# end docs\n",
        "end\n",
    );
    project.assert_fmt_idempotent(&["main.veln"], &[("main.veln", expected)]);
}

#[test]
fn fmt_formats_comments_inside_cleanup_regions_idempotently() {
    let project = TestProject::new("fmt-cleanup-comments");
    project.write(
        "main.veln",
        concat!(
            "fn   main ( value : Int ) -> Int\n",
            "begin # region\n",
            "# capture docs\n",
            "let captured=value # captured\n",
            "# defer docs\n",
            "defer # cleanup\n",
            "# cleanup body docs\n",
            "()\n",
            "# cleanup end docs\n",
            "end # cleanup end\n",
            "# result docs\n",
            "captured\n",
            "# region end docs\n",
            "end # region end\n",
            "end\n",
        ),
    );

    let expected = concat!(
        "fn main(value: Int) -> Int\n",
        "\tbegin  # region\n",
        "\t\t# capture docs\n",
        "\t\tlet captured = value  # captured\n",
        "\t\t# defer docs\n",
        "\t\tdefer  # cleanup\n",
        "\t\t\t# cleanup body docs\n",
        "\t\t\t()\n",
        "\t\t\t# cleanup end docs\n",
        "\t\tend  # cleanup end\n",
        "\t\t# result docs\n",
        "\t\tcaptured\n",
        "\t\t# region end docs\n",
        "\tend  # region end\n",
        "end\n",
    );
    project.assert_fmt_idempotent(&["main.veln"], &[("main.veln", expected)]);
}

#[test]
fn fmt_formats_comments_inside_handler_cleanup_regions_idempotently() {
    let project = TestProject::new("fmt-handler-cleanup-comments");
    project.write(
        "main.veln",
        concat!(
            "effect Resource\n",
            "close()->()\n",
            "end\n",
            "handler cleanup() for Resource\n",
            "close()=>begin\n",
            "# keep cleanup body docs\n",
            "()\n",
            "end\n",
            "end\n",
        ),
    );

    let expected = concat!(
        "effect Resource\n",
        "\tclose() -> ()\n",
        "end\n",
        "\n",
        "handler cleanup() for Resource\n",
        "\tclose() => begin\n",
        "\t\t# keep cleanup body docs\n",
        "\t\t()\n",
        "\tend\n",
        "end\n",
    );
    project.assert_fmt_idempotent(&["main.veln"], &[("main.veln", expected)]);
}

#[test]
fn fmt_preserves_multiple_handler_boundary_comments_idempotently() {
    let project = TestProject::new("fmt-multiple-handler-boundary-comments");
    project.write(
        "main.veln",
        concat!(
            "fn example() -> Int\n",
            "  handle\n",
            "    1\n",
            "  # before with\n",
            "  with\n",
            "    outer(),\n",
            "  # before end\n",
            "  end\n",
            "end\n",
        ),
    );

    let expected = concat!(
        "fn example() -> Int\n",
        "\thandle\n",
        "\t\t1\n",
        "\t\t# before with\n",
        "\twith\n",
        "\t\touter()\n",
        "\t\t# before end\n",
        "\tend\n",
        "end\n",
    );
    project.assert_fmt_idempotent(&["main.veln"], &[("main.veln", expected)]);
}

#[test]
fn fmt_formats_commented_cleanup_regions_embedded_in_expressions() {
    let project = TestProject::new("fmt-embedded-cleanup-comments");
    project.write(
        "main.veln",
        concat!(
            "fn embedded() -> ()\n",
            "let called=consume(begin\n",
            "# call body docs\n",
            "1\n",
            "end,2)\n",
            "let listed=[0,begin\n",
            "# list body docs\n",
            "2\n",
            "end,3]\n",
            "()\n",
            "end\n",
        ),
    );

    let expected = concat!(
        "fn embedded() -> ()\n",
        "\tlet called = consume(begin\n",
        "\t\t# call body docs\n",
        "\t\t1\n",
        "\tend, 2)\n",
        "\tlet listed = [0, begin\n",
        "\t\t# list body docs\n",
        "\t\t2\n",
        "\tend, 3]\n",
        "\t()\n",
        "end\n",
    );
    project.assert_fmt_idempotent(&["main.veln"], &[("main.veln", expected)]);
}
