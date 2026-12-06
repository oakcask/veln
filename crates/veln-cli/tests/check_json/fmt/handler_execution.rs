use super::*;

#[test]
fn fmt_migrates_nested_short_handlers_before_jvm_execution() {
    if !jdk_is_available() {
        return;
    }

    let project = TestProject::new("fmt-short-handler-migration");
    project.write(
        "veln.toml",
        "[package]\nname = \"fmt-short-handler-migration\"\n",
    );
    project.write(
        "main.veln",
        concat!(
            "effect Ask\n",
            "  value() -> Int\n",
            "end\n",
            "\n",
            "handler ask(value: Int) for Ask\n",
            "  value() => value\n",
            "end\n",
            "\n",
            "fn context(label: String, value: Int) -> Int effects [stdio]\n",
            "  stdio::println(label)\n",
            "  value\n",
            "end\n",
            "\n",
            "fn inner_context(label: String, offset: Int) -> Int effects [Ask, stdio]\n",
            "  stdio::println(label)\n",
            "  perform Ask::value() + offset\n",
            "end\n",
            "\n",
            "fn body() -> Int effects [Ask, stdio]\n",
            "  stdio::println(\"body\")\n",
            "  perform Ask::value()\n",
            "end\n",
            "\n",
            "pub fn main() -> () effects [stdio]\n",
            "  let result = handle (\n",
            "    handle body() with\n",
            "      ask(inner_context(\"middle context\", 1)),\n",
            "      ask(inner_context(\"inner context\", 1))\n",
            "    end\n",
            "  ) with ask(context(\"outer context\", 1))\n",
            "  stdio::println(int_to_string(result))\n",
            "end\n",
        ),
    );

    let expected = concat!(
        "effect Ask\n",
        "\tvalue() -> Int\n",
        "end\n",
        "\n",
        "handler ask(value: Int) for Ask\n",
        "\tvalue() => value\n",
        "end\n",
        "\n",
        "fn context(label: String, value: Int) -> Int effects [stdio]\n",
        "\tstdio::println(label)\n",
        "\tvalue\n",
        "end\n",
        "\n",
        "fn inner_context(label: String, offset: Int) -> Int effects [Ask, stdio]\n",
        "\tstdio::println(label)\n",
        "\tperform Ask::value() + offset\n",
        "end\n",
        "\n",
        "fn body() -> Int effects [Ask, stdio]\n",
        "\tstdio::println(\"body\")\n",
        "\tperform Ask::value()\n",
        "end\n",
        "\n",
        "pub fn main() -> () effects [stdio]\n",
        "\tlet result = handle body() with\n",
        "\t\task(context(\"outer context\", 1)),\n",
        "\t\task(inner_context(\"middle context\", 1)),\n",
        "\t\task(inner_context(\"inner context\", 1))\n",
        "\tend\n",
        "\tstdio::println(int_to_string(result))\n",
        "end\n",
    );

    let nested_output = project.run(&["main", "main.veln"]);

    assert!(nested_output.status.success(), "{}", stderr(&nested_output));
    assert_eq!(
        stdout(&nested_output),
        "outer context\nmiddle context\ninner context\nbody\n3\n"
    );
    assert_eq!(stderr(&nested_output), "");

    project.assert_fmt_idempotent(&["main.veln"], &[("main.veln", expected)]);

    let migrated_output = project.run(&["main", "main.veln"]);

    assert!(
        migrated_output.status.success(),
        "{}",
        stderr(&migrated_output)
    );
    assert_eq!(
        stdout(&migrated_output),
        "outer context\nmiddle context\ninner context\nbody\n3\n"
    );
    assert_eq!(stderr(&migrated_output), "");
}

#[test]
fn fmt_migrates_commented_mixed_handlers_without_changing_observable_behavior() {
    if !jdk_is_available() {
        return;
    }

    // This is a formatter/JVM equivalence contract, not a stdlib API test.
    // Contexts observe earlier providers; body and caller cleanup observe
    // different scopes on both normal completion and propagated failure.
    let common = concat!(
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
        "fn inner_context(label: String, offset: Int) -> Int effects [Ask, stdio]\n",
        "\tstdio::println(label)\n",
        "\tperform Ask::value() + offset\n",
        "end\n\n",
        "fn body(fail: Bool) -> Result<Int, String> effects [Ask, stdio]\n",
        "\tdefer\n",
        "\t\tstdio::println(\"body cleanup\")\n",
        "\t\tstdio::println(int_to_string(perform Ask::value()))\n",
        "\tend\n",
        "\tstdio::println(\"body\")\n",
        "\tif fail\n",
        "\t\tbegin\n",
        "\t\t\tlet ignored: () = Err(\"migration failure\")?\n",
        "\t\t\tOk(0)\n",
        "\t\tend\n",
        "\telse\n",
        "\t\tOk(perform Ask::value())\n",
        "\tend\n",
        "end\n\n",
    );
    let scenario_header = concat!(
        "fn scenario(fail: Bool) -> Result<Int, String> effects [Ask, stdio]\n",
        "\tdefer\n",
        "\t\tstdio::println(\"caller cleanup\")\n",
        "\t\tstdio::println(int_to_string(perform Ask::value()))\n",
        "\tend\n",
    );
    let entry = concat!(
        "fn report(fail: Bool) -> () effects [stdio]\n",
        "\tmatch handle scenario(fail) with ask(9)\n",
        "\t\tOk(value) => stdio::println(int_to_string(value))\n",
        "\t\tErr(message) => stdio::println(message)\n",
        "\tend\n",
        "end\n\n",
        "pub fn main() -> () effects [stdio]\n",
        "\treport(false)\n",
        "\treport(true)\n",
        "end\n",
    );
    let expected_chain = concat!(
        "\tlet result = handle (body(fail)  # body\n",
        "\t) with\n",
        "\t\task(context(\"outer context\", 1)),  # outer entry\n",
        "\t\task(inner_context(\"middle context\", 1)),  # middle entry\n",
        "\t\task(inner_context(\"inner context\", 1))  # inner entry\n",
        "\tend\n",
    );
    let expected_output = concat!(
        "outer context\n",
        "middle context\n",
        "inner context\n",
        "body\n",
        "body cleanup\n",
        "3\n",
        "caller cleanup\n",
        "9\n",
        "3\n",
        "outer context\n",
        "middle context\n",
        "inner context\n",
        "body\n",
        "body cleanup\n",
        "3\n",
        "caller cleanup\n",
        "9\n",
        "migration failure\n",
    );
    let cases = [
        (
            concat!(
                "  let result = handle (handle (body(fail) # body\n",
                "  ) with\n",
                "    ask(inner_context(\"middle context\", 1)), # middle entry\n",
                "    ask(inner_context(\"inner context\", 1)) # inner entry\n",
                "  end) with ask(context(\"outer context\", 1)) # outer entry\n",
            ),
            expected_chain,
            expected_output,
        ),
        (
            concat!(
                "  let result = handle (handle body(fail) # body\n",
                "    with ask(inner_context(\"inner context\", 1)) # inner entry\n",
                "  ) with\n",
                "    ask(context(\"outer context\", 1)), # outer entry\n",
                "    ask(inner_context(\"middle context\", 1)) # middle entry\n",
                "  end\n",
            ),
            expected_chain,
            expected_output,
        ),
        // A single-expression begin still migrates to an explicit block.
        // The same trace checks context providers and restoration on failure.
        (
            concat!(
                "  let result = handle (handle begin\n",
                "    body(fail) # body\n",
                "  end with\n",
                "    ask(inner_context(\"middle context\", 1)), # middle entry\n",
                "    ask(inner_context(\"inner context\", 1)) # inner entry\n",
                "  end) with ask(context(\"outer context\", 1)) # outer entry\n",
            ),
            concat!(
                "\tlet result = handle\n",
                "\t\tbody(fail)  # body\n",
                "\twith\n",
                "\t\task(context(\"outer context\", 1)),  # outer entry\n",
                "\t\task(inner_context(\"middle context\", 1)),  # middle entry\n",
                "\t\task(inner_context(\"inner context\", 1))  # inner entry\n",
                "\tend\n",
            ),
            expected_output,
        ),
        // Single-short migration uses the same execution oracle. Its context
        // sees the caller's provider, while body cleanup sees the new provider.
        (
            concat!(
                "  let result = handle (body(fail) # body\n",
                "  ) with ask(inner_context(\"single context\", 1)) # single entry\n",
            ),
            concat!(
                "\tlet result = handle (body(fail)  # body\n",
                "\t) with\n",
                "\t\task(inner_context(\"single context\", 1))  # single entry\n",
                "\tend\n",
            ),
            concat!(
                "single context\n",
                "body\n",
                "body cleanup\n",
                "10\n",
                "caller cleanup\n",
                "9\n",
                "10\n",
                "single context\n",
                "body\n",
                "body cleanup\n",
                "10\n",
                "caller cleanup\n",
                "9\n",
                "migration failure\n",
            ),
        ),
    ];
    for (chain, expected_chain, expected_output) in cases {
        let project = TestProject::new("fmt-commented-mixed-handler-migration");
        project.write(
            "veln.toml",
            "[package]\nname = \"fmt-commented-mixed-handler-migration\"\n",
        );
        let scenario_tail = "\tOk(result?)\nend\n\n";
        project.write(
            "main.veln",
            &format!("{common}{scenario_header}{chain}{scenario_tail}{entry}"),
        );
        let nested_output = project.run(&["main", "main.veln"]);
        assert!(nested_output.status.success(), "{}", stderr(&nested_output));
        assert_eq!(stdout(&nested_output), expected_output);
        assert_eq!(stderr(&nested_output), "");

        let expected = format!("{common}{scenario_header}{expected_chain}{scenario_tail}{entry}");
        project.assert_fmt_idempotent(&["main.veln"], &[("main.veln", &expected)]);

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

#[test]
fn fmt_migrates_block_handler_chains_without_changing_cleanup_timing() {
    // Formatter/compiler/backend contract: migration must preserve dispatch,
    // context evaluation and cleanup traces on normal and propagated failure paths.
    if !jdk_is_available() {
        return;
    }

    let project = TestProject::new("fmt-block-handler-migration");
    project.write(
        "veln.toml",
        "[package]\nname = \"fmt-block-handler-migration\"\n",
    );
    let source = concat!(
        "effect Ask\n",
        "  value() -> Int\n",
        "end\n",
        "\n",
        "handler ask(value: Int) for Ask\n",
        "  value() => value\n",
        "end\n",
        "\n",
        "fn context(label: String, value: Int) -> Int effects [stdio]\n",
        "  stdio::println(label)\n",
        "  value\n",
        "end\n",
        "\n",
        "fn migrated_begin() -> Int effects [stdio]\n",
        "  let result = handle (handle begin\n",
        "    defer\n",
        "      stdio::println(\"begin cleanup\")\n",
        "      ()\n",
        "    end\n",
        "    # before begin body\n",
        "    stdio::println(\"begin body\") # begin body effect\n",
        "    let value = perform Ask::value()\n",
        "    value # begin result\n",
        "  end with ask(context(\"begin inner context\", 2))) with ask(context(\"begin outer context\", 1)) # begin outer entry\n",
        "  stdio::println(\"begin after\")\n",
        "  result\n",
        "end\n",
        "\n",
        "fn migrated_existing_block() -> Int effects [stdio]\n",
        "  let result = handle (handle\n",
        "    defer\n",
        "      stdio::println(\"block cleanup\")\n",
        "      ()\n",
        "    end\n",
        "    # before block body\n",
        "    stdio::println(\"block body\") # body effect\n",
        "    perform Ask::value() # block result\n",
        "    # before block with\n",
        "  with\n",
        "    ask(context(\"block inner context\", 4)), # inner provider\n",
        "    # before block end\n",
        "  end) with ask(context(\"block outer context\", 3)) # outer provider\n",
        "  stdio::println(\"block after\")\n",
        "  result\n",
        "end\n",
        "\n",
        "fn migrated_failure() -> Result<(), String> effects [Ask, stdio]\n",
        "  begin\n",
        "    defer\n",
        "      stdio::println(\"worker cleanup\")\n",
        "      stdio::println(int_to_string(perform Ask::value()))\n",
        "    end\n",
        "    handle (handle begin\n",
        "      defer\n",
        "        stdio::println(\"body cleanup\")\n",
        "        stdio::println(int_to_string(perform Ask::value()))\n",
        "      end\n",
        "      let ignored: () = Err(\"migration failure\")? # failure propagation\n",
        "      stdio::println(\"unexpected sentinel\")\n",
        "      Ok(())\n",
        "    end with\n",
        "      ask(context(\"failure inner context\", 22)) # failure inner provider\n",
        "    end) with\n",
        "      ask(context(\"failure outer context\", 11)) # failure outer provider\n",
        "    end\n",
        "  end\n",
        "end\n",
        "\n",
        "pub fn main() -> () effects [stdio]\n",
        "  stdio::println(int_to_string(migrated_begin()))\n",
        "  stdio::println(int_to_string(migrated_existing_block()))\n",
        "  match handle migrated_failure() with ask(33)\n",
        "    Ok(_) => stdio::println(\"unexpected success\")\n",
        "    Err(message) => begin\n",
        "      stdio::println(\"caller error\")\n",
        "      stdio::println(message)\n",
        "    end\n",
        "  end\n",
        "end\n",
    );

    let expected = concat!(
        "effect Ask\n",
        "\tvalue() -> Int\n",
        "end\n",
        "\n",
        "handler ask(value: Int) for Ask\n",
        "\tvalue() => value\n",
        "end\n",
        "\n",
        "fn context(label: String, value: Int) -> Int effects [stdio]\n",
        "\tstdio::println(label)\n",
        "\tvalue\n",
        "end\n",
        "\n",
        "fn migrated_begin() -> Int effects [stdio]\n",
        "\tlet result = handle\n",
        "\t\tdefer\n",
        "\t\t\tstdio::println(\"begin cleanup\")\n",
        "\t\t\t()\n",
        "\t\tend\n",
        "\t\t# before begin body\n",
        "\t\tstdio::println(\"begin body\")  # begin body effect\n",
        "\t\tlet value = perform Ask::value()\n",
        "\t\tvalue  # begin result\n",
        "\twith\n",
        "\t\task(context(\"begin outer context\", 1)),  # begin outer entry\n",
        "\t\task(context(\"begin inner context\", 2))\n",
        "\tend\n",
        "\tstdio::println(\"begin after\")\n",
        "\tresult\n",
        "end\n",
        "\n",
        "fn migrated_existing_block() -> Int effects [stdio]\n",
        "\tlet result = handle\n",
        "\t\tdefer\n",
        "\t\t\tstdio::println(\"block cleanup\")\n",
        "\t\t\t()\n",
        "\t\tend\n",
        "\t\t# before block body\n",
        "\t\tstdio::println(\"block body\")  # body effect\n",
        "\t\tperform Ask::value()  # block result\n",
        "\t\t# before block with\n",
        "\twith\n",
        "\t\task(context(\"block outer context\", 3)),  # outer provider\n",
        "\t\task(context(\"block inner context\", 4))  # inner provider\n",
        "\t\t# before block end\n",
        "\tend\n",
        "\tstdio::println(\"block after\")\n",
        "\tresult\n",
        "end\n",
        "\n",
        "fn migrated_failure() -> Result<(), String> effects [Ask, stdio]\n",
        "\tbegin\n",
        "\t\tdefer\n",
        "\t\t\tstdio::println(\"worker cleanup\")\n",
        "\t\t\tstdio::println(int_to_string(perform Ask::value()))\n",
        "\t\tend\n",
        "\t\thandle\n",
        "\t\t\tdefer\n",
        "\t\t\t\tstdio::println(\"body cleanup\")\n",
        "\t\t\t\tstdio::println(int_to_string(perform Ask::value()))\n",
        "\t\t\tend\n",
        "\t\t\tlet ignored: () = Err(\"migration failure\")?  # failure propagation\n",
        "\t\t\tstdio::println(\"unexpected sentinel\")\n",
        "\t\t\tOk(())\n",
        "\t\twith\n",
        "\t\t\task(context(\"failure outer context\", 11)),  # failure outer provider\n",
        "\t\t\task(context(\"failure inner context\", 22))  # failure inner provider\n",
        "\t\tend\n",
        "\tend\n",
        "end\n",
        "\n",
        "pub fn main() -> () effects [stdio]\n",
        "\tstdio::println(int_to_string(migrated_begin()))\n",
        "\tstdio::println(int_to_string(migrated_existing_block()))\n",
        "\tmatch handle migrated_failure() with ask(33)\n",
        "\t\tOk(_) => stdio::println(\"unexpected success\")\n",
        "\t\tErr(message) => begin\n",
        "\t\t\tstdio::println(\"caller error\")\n",
        "\t\t\tstdio::println(message)\n",
        "\t\tend\n",
        "\tend\n",
        "end\n",
    );
    let expected_output = concat!(
        "begin outer context\n",
        "begin inner context\n",
        "begin body\n",
        "begin cleanup\n",
        "begin after\n",
        "2\n",
        "block outer context\n",
        "block inner context\n",
        "block body\n",
        "block cleanup\n",
        "block after\n",
        "4\n",
        "failure outer context\n",
        "failure inner context\n",
        "body cleanup\n",
        "22\n",
        "worker cleanup\n",
        "33\n",
        "caller error\n",
        "migration failure\n",
    );

    // Keep the existing-block failure evidence as well as exercising failure
    // out of the migrated begin's own defer scope. Both have the same oracle.
    let existing_block_failure = source
        .replace("    handle (handle begin\n", "    handle (handle\n")
        .replace("    end with\n", "    with\n");
    for source in [source, existing_block_failure.as_str()] {
        project.write("main.veln", source);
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
        assert_eq!(stdout(&migrated_output), expected_output);
        assert_eq!(stderr(&migrated_output), "");
        assert_eq!(nested_output.status.code(), migrated_output.status.code());
        assert_eq!(nested_output.stdout, migrated_output.stdout);
        assert_eq!(nested_output.stderr, migrated_output.stderr);
    }
}
