use super::*;

#[test]
fn fmt_migrates_match_terminal_handlers_without_changing_observable_behavior() {
    if !jdk_is_available() {
        return;
    }

    let project = TestProject::new("fmt-match-handler-migration");
    project.write(
        "veln.toml",
        "[package]\nname = \"fmt-match-handler-migration\"\n",
    );
    project.write(
        "main.veln",
        concat!(
            "effect Ask\n",
            "  value() -> Int\n",
            "end\n\n",
            "handler ask(value: Int) for Ask\n",
            "  value() => value\n",
            "end\n\n",
            "fn context(label: String, value: Int) -> Int effects [stdio]\n",
            "  stdio::println(label)\n",
            "  value\n",
            "end\n\n",
            "fn choose() -> Int\n",
            "  0\n",
            "end\n\n",
            "fn exercise() -> Int effects [stdio]\n",
            "  let result = handle (handle (match choose()\n",
            "    0 => begin\n",
            "      defer\n",
            "        stdio::println(\"match cleanup\")\n",
            "        stdio::println(int_to_string(perform Ask::value()))\n",
            "      end\n",
            "      let arm = handle (handle perform Ask::value() with ask(context(\"arm inner context\", 7))) with ask(context(\"arm outer context\", 6))\n",
            "      stdio::println(int_to_string(arm))\n",
            "      perform Ask::value()\n",
            "    end\n",
            "    _ => 99\n",
            "  end) with\n",
            "    ask(context(\"inner context\", 2))\n",
            "  end) with ask(context(\"outer context\", 1))\n",
            "  stdio::println(\"after match\")\n",
            "  result\n",
            "end\n\n",
            "pub fn main() -> () effects [stdio]\n",
            "  stdio::println(int_to_string(exercise()))\n",
            "end\n",
        ),
    );

    let expected = concat!(
        "effect Ask\n",
        "\tvalue() -> Int\n",
        "end\n\n",
        "handler ask(value: Int) for Ask\n",
        "\tvalue() => value\n",
        "end\n\n",
        "fn context(label: String, value: Int) -> Int effects [stdio]\n",
        "\tstdio::println(label)\n",
        "\tvalue\n",
        "end\n\n",
        "fn choose() -> Int\n",
        "\t0\n",
        "end\n\n",
        "fn exercise() -> Int effects [stdio]\n",
        "\tlet result = handle\n",
        "\t\tmatch choose()\n",
        "\t\t\t0 => begin\n",
        "\t\t\t\tdefer\n",
        "\t\t\t\t\tstdio::println(\"match cleanup\")\n",
        "\t\t\t\t\tstdio::println(int_to_string(perform Ask::value()))\n",
        "\t\t\t\tend\n",
        "\t\t\t\tlet arm = handle perform Ask::value() with\n",
        "\t\t\t\t\task(context(\"arm outer context\", 6)),\n",
        "\t\t\t\t\task(context(\"arm inner context\", 7))\n",
        "\t\t\t\tend\n",
        "\t\t\t\tstdio::println(int_to_string(arm))\n",
        "\t\t\t\tperform Ask::value()\n",
        "\t\t\tend\n",
        "\t\t\t_ => 99\n",
        "\t\tend\n",
        "\twith\n",
        "\t\task(context(\"outer context\", 1)),\n",
        "\t\task(context(\"inner context\", 2))\n",
        "\tend\n",
        "\tstdio::println(\"after match\")\n",
        "\tresult\n",
        "end\n\n",
        "pub fn main() -> () effects [stdio]\n",
        "\tstdio::println(int_to_string(exercise()))\n",
        "end\n",
    );
    let expected_output = concat!(
        "outer context\n",
        "inner context\n",
        "arm outer context\n",
        "arm inner context\n",
        "7\n",
        "match cleanup\n",
        "2\n",
        "after match\n",
        "2\n",
    );

    let nested_output = project.run(&["main", "main.veln"]);
    assert!(nested_output.status.success(), "{}", stderr(&nested_output));
    assert_eq!(stdout(&nested_output), expected_output);
    assert_eq!(stderr(&nested_output), "");

    project.assert_fmt_idempotent(&["main.veln"], &[("main.veln", expected)]);

    let migrated_output = project.run(&["main", "main.veln"]);
    assert!(
        migrated_output.status.success(),
        "{}",
        stderr(&migrated_output)
    );
    assert_eq!(migrated_output.status.code(), nested_output.status.code());
    assert_eq!(migrated_output.stdout, nested_output.stdout);
    assert_eq!(migrated_output.stderr, nested_output.stderr);
}

#[test]
fn fmt_migrates_if_terminal_handlers_without_changing_observable_behavior() {
    if !jdk_is_available() {
        return;
    }

    let project = TestProject::new("fmt-if-handler-migration");
    project.write(
        "veln.toml",
        "[package]\nname = \"fmt-if-handler-migration\"\n",
    );
    let source = concat!(
        "effect Ask\n",
        "  value() -> Int\n",
        "end\n\n",
        "handler ask(value: Int) for Ask\n",
        "  value() => value\n",
        "end\n\n",
        "fn context(label: String, value: Int) -> Int effects [stdio]\n",
        "  stdio::println(label)\n",
        "  value\n",
        "end\n\n",
        "fn exercise(choice: Bool) -> Result<Int, String> effects [stdio]\n",
        "  handle (handle (if begin\n",
        "    stdio::println(\"condition\")\n",
        "    stdio::println(int_to_string(perform Ask::value()))\n",
        "    choice\n",
        "  end\n",
        "    begin\n",
        "      defer\n",
        "        stdio::println(\"success cleanup\")\n",
        "        stdio::println(int_to_string(perform Ask::value()))\n",
        "      end\n",
        "      let branch = handle (handle perform Ask::value() with ask(context(\"branch inner context\", 7))) with ask(context(\"branch outer context\", 6))\n",
        "      stdio::println(int_to_string(branch))\n",
        "      Ok(perform Ask::value())\n",
        "    end\n",
        "  else\n",
        "    begin\n",
        "      defer\n",
        "        stdio::println(\"failure cleanup\")\n",
        "        stdio::println(int_to_string(perform Ask::value()))\n",
        "      end\n",
        "      Err(\"if failure\")\n",
        "    end\n",
        "  end) with\n",
        "    ask(context(\"inner context\", 2))\n",
        "  end) with ask(context(\"outer context\", 1))\n",
        "end\n\n",
        "fn print_result(result: Result<Int, String>) -> () effects [stdio]\n",
        "  match result\n",
        "    Ok(value) => stdio::println(int_to_string(value))\n",
        "    Err(message) => stdio::println(message)\n",
        "  end\n",
        "end\n\n",
        "pub fn main() -> () effects [stdio]\n",
        "  print_result(exercise(true))\n",
        "  print_result(exercise(false))\n",
        "end\n",
    );

    let expected = concat!(
        "effect Ask\n",
        "\tvalue() -> Int\n",
        "end\n\n",
        "handler ask(value: Int) for Ask\n",
        "\tvalue() => value\n",
        "end\n\n",
        "fn context(label: String, value: Int) -> Int effects [stdio]\n",
        "\tstdio::println(label)\n",
        "\tvalue\n",
        "end\n\n",
        "fn exercise(choice: Bool) -> Result<Int, String> effects [stdio]\n",
        "\thandle\n",
        "\t\tif begin\n",
        "\t\t\tstdio::println(\"condition\")\n",
        "\t\t\tstdio::println(int_to_string(perform Ask::value()))\n",
        "\t\t\tchoice\n",
        "\t\tend\n",
        "\t\t\tbegin\n",
        "\t\t\t\tdefer\n",
        "\t\t\t\t\tstdio::println(\"success cleanup\")\n",
        "\t\t\t\t\tstdio::println(int_to_string(perform Ask::value()))\n",
        "\t\t\t\tend\n",
        "\t\t\t\tlet branch = handle perform Ask::value() with\n",
        "\t\t\t\t\task(context(\"branch outer context\", 6)),\n",
        "\t\t\t\t\task(context(\"branch inner context\", 7))\n",
        "\t\t\t\tend\n",
        "\t\t\t\tstdio::println(int_to_string(branch))\n",
        "\t\t\t\tOk(perform Ask::value())\n",
        "\t\t\tend\n",
        "\t\telse\n",
        "\t\t\tbegin\n",
        "\t\t\t\tdefer\n",
        "\t\t\t\t\tstdio::println(\"failure cleanup\")\n",
        "\t\t\t\t\tstdio::println(int_to_string(perform Ask::value()))\n",
        "\t\t\t\tend\n",
        "\t\t\t\tErr(\"if failure\")\n",
        "\t\t\tend\n",
        "\t\tend\n",
        "\twith\n",
        "\t\task(context(\"outer context\", 1)),\n",
        "\t\task(context(\"inner context\", 2))\n",
        "\tend\n",
        "end\n\n",
        "fn print_result(result: Result<Int, String>) -> () effects [stdio]\n",
        "\tmatch result\n",
        "\t\tOk(value) => stdio::println(int_to_string(value))\n",
        "\t\tErr(message) => stdio::println(message)\n",
        "\tend\n",
        "end\n\n",
        "pub fn main() -> () effects [stdio]\n",
        "\tprint_result(exercise(true))\n",
        "\tprint_result(exercise(false))\n",
        "end\n",
    );
    let expected_output = concat!(
        "outer context\n",
        "inner context\n",
        "condition\n",
        "2\n",
        "branch outer context\n",
        "branch inner context\n",
        "7\n",
        "success cleanup\n",
        "2\n",
        "2\n",
        "outer context\n",
        "inner context\n",
        "condition\n",
        "2\n",
        "failure cleanup\n",
        "2\n",
        "if failure\n",
    );

    // Formatter/JVM equivalence, not a stdlib API contract: the commented
    // path must preserve condition/context evaluation and cleanup dispatch on
    // both result paths, just like the existing comment-free migration.
    for commented in [false, true] {
        let (source, expected) = if commented {
            (
                source
                    .replace("if begin\n", "if begin # condition scope\n")
                    .replace(
                        "    choice\n  end\n",
                        "    choice\n  end # condition result\n",
                    )
                    .replace("  else\n", "  else # failure boundary\n")
                    .replace(
                        "      Ok(perform Ask::value())\n",
                        "      Ok(perform Ask::value()) # success result\n",
                    )
                    .replace("  end) with\n", "  end # terminal conditional\n  ) with\n")
                    .replace(
                        "    ask(context(\"inner context\", 2))\n",
                        "    ask(context(\"inner context\", 2)) # inner entry\n",
                    )
                    .replace(
                        "with ask(context(\"outer context\", 1))\n",
                        "with ask(context(\"outer context\", 1)) # outer entry\n",
                    ),
                expected
                    .replace("if begin\n", "if begin  # condition scope\n")
                    .replace(
                        "\t\t\tchoice\n\t\tend\n",
                        "\t\t\tchoice\n\t\tend  # condition result\n",
                    )
                    .replace("\t\telse\n", "\t\telse  # failure boundary\n")
                    .replace(
                        "\t\t\t\tOk(perform Ask::value())\n",
                        "\t\t\t\tOk(perform Ask::value())  # success result\n",
                    )
                    .replace(
                        "\t\tend\n\twith\n",
                        "\t\tend  # terminal conditional\n\twith\n",
                    )
                    .replace(
                        "ask(context(\"inner context\", 2))\n",
                        "ask(context(\"inner context\", 2))  # inner entry\n",
                    )
                    .replace(
                        "ask(context(\"outer context\", 1)),\n",
                        "ask(context(\"outer context\", 1)),  # outer entry\n",
                    ),
            )
        } else {
            (source.to_string(), expected.to_string())
        };
        project.write("main.veln", &source);
        let nested_output = project.run(&["main", "main.veln"]);
        assert!(nested_output.status.success(), "{}", stderr(&nested_output));
        assert_eq!(stdout(&nested_output), expected_output);
        assert_eq!(stderr(&nested_output), "");

        project.assert_fmt_idempotent(&["main.veln"], &[("main.veln", expected.as_str())]);

        let migrated_output = project.run(&["main", "main.veln"]);
        assert!(
            migrated_output.status.success(),
            "{}",
            stderr(&migrated_output)
        );
        assert_eq!(migrated_output.status.code(), nested_output.status.code());
        assert_eq!(migrated_output.stdout, nested_output.stdout);
        assert_eq!(migrated_output.stderr, nested_output.stderr);
    }
}
