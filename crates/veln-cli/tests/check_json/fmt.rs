use super::support::*;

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
    let chains = [
        concat!(
            "  let result = handle (handle (body(fail) # body\n",
            "  ) with\n",
            "    ask(inner_context(\"middle context\", 1)), # middle entry\n",
            "    ask(inner_context(\"inner context\", 1)) # inner entry\n",
            "  end) with ask(context(\"outer context\", 1)) # outer entry\n",
        ),
        concat!(
            "  let result = handle (handle body(fail) # body\n",
            "    with ask(inner_context(\"inner context\", 1)) # inner entry\n",
            "  ) with\n",
            "    ask(context(\"outer context\", 1)), # outer entry\n",
            "    ask(inner_context(\"middle context\", 1)) # middle entry\n",
            "  end\n",
        ),
    ];
    for chain in chains {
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
            "fn exercise(choice: Bool) -> Result<Int, String> effects [stdio]\n",
            "  handle (handle (if choice\n",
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
        "fn exercise(choice: Bool) -> Result<Int, String> effects [stdio]\n",
        "\thandle\n",
        "\t\tif choice\n",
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
        "branch outer context\n",
        "branch inner context\n",
        "7\n",
        "success cleanup\n",
        "2\n",
        "2\n",
        "outer context\n",
        "inner context\n",
        "failure cleanup\n",
        "2\n",
        "if failure\n",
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
fn fmt_migrates_block_handler_chains_without_changing_cleanup_timing() {
    if !jdk_is_available() {
        return;
    }

    let project = TestProject::new("fmt-block-handler-migration");
    project.write(
        "veln.toml",
        "[package]\nname = \"fmt-block-handler-migration\"\n",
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
            "fn migrated_begin() -> Int effects [stdio]\n",
            "  let result = handle (handle begin\n",
            "    defer\n",
            "      stdio::println(\"begin cleanup\")\n",
            "      ()\n",
            "    end\n",
            "    stdio::println(\"begin body\")\n",
            "    perform Ask::value()\n",
            "  end with ask(context(\"begin inner context\", 2))) with ask(context(\"begin outer context\", 1))\n",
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
            "    stdio::println(\"block body\")\n",
            "    perform Ask::value()\n",
            "  with\n",
            "    ask(context(\"block inner context\", 4))\n",
            "  end) with ask(context(\"block outer context\", 3))\n",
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
            "      let ignored: () = Err(\"migration failure\")?\n",
            "      stdio::println(\"unexpected sentinel\")\n",
            "      Ok(())\n",
            "    end with ask(22)) with ask(11)\n",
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
        "fn migrated_begin() -> Int effects [stdio]\n",
        "\tlet result = handle\n",
        "\t\tdefer\n",
        "\t\t\tstdio::println(\"begin cleanup\")\n",
        "\t\t\t()\n",
        "\t\tend\n",
        "\t\tstdio::println(\"begin body\")\n",
        "\t\tperform Ask::value()\n",
        "\twith\n",
        "\t\task(context(\"begin outer context\", 1)),\n",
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
        "\t\tstdio::println(\"block body\")\n",
        "\t\tperform Ask::value()\n",
        "\twith\n",
        "\t\task(context(\"block outer context\", 3)),\n",
        "\t\task(context(\"block inner context\", 4))\n",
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
        "\t\t\tlet ignored: () = Err(\"migration failure\")?\n",
        "\t\t\tstdio::println(\"unexpected sentinel\")\n",
        "\t\t\tOk(())\n",
        "\t\twith\n",
        "\t\t\task(11),\n",
        "\t\t\task(22)\n",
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
        "body cleanup\n",
        "22\n",
        "worker cleanup\n",
        "33\n",
        "caller error\n",
        "migration failure\n",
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
    assert_eq!(stdout(&migrated_output), expected_output);
    assert_eq!(stderr(&migrated_output), "");
    assert_eq!(nested_output.status.code(), migrated_output.status.code());
    assert_eq!(nested_output.stdout, migrated_output.stdout);
    assert_eq!(nested_output.stderr, migrated_output.stderr);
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
