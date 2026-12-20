use super::*;

#[test]
fn bytecode_backend_emits_classfiles_without_java_sources() {
    let ir = lower_to_ir("pub fn main() -> ()\n  ()\nend\n");

    let program = generate_classfiles_with_entry(&ir, "main");

    assert!(program.class("VelnEntry.class").is_some());
    assert!(program.class("VelnProgram.class").is_some());
    assert!(program.class("VelnRuntime.class").is_some());
    assert!(
        program
            .classes
            .iter()
            .all(|class| class.path.ends_with(".class"))
    );
}

#[test]
fn bytecode_backend_sanitizes_custom_program_class_name() {
    let ir = lower_to_ir("pub fn main() -> String\n  \"ok\"\nend\n");
    let program = generate_classfiles_with_entry_arg_types_options(
        &ir,
        "main",
        &[],
        &JvmBackendOptions {
            program_class: "9 bad-name".to_string(),
        },
    );

    assert!(program.class("_9_bad_name.class").is_some());
    assert!(program.class("_9_bad_name$fn_main.class").is_some());
    assert!(program.class("VelnEntry.class").is_some());
}

#[test]
fn bytecode_backend_classfiles_run_when_java_is_available() {
    let ir = lower_to_ir("pub fn main() -> () effects [stdio]\n  stdio::println(\"ok\")\nend\n");
    let program = generate_classfiles_with_entry(&ir, "main");

    let Some(output) = run_jvm_program_when_java_is_available("bytecode-run", &program, &[]) else {
        return;
    };

    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    assert_eq!(String::from_utf8_lossy(&output.stdout), "ok\n");
}

const VARIADIC_ENTRY: &str = "pub fn main(flag: Bool, values: ...String) -> () effects [stdio]";

#[test]
fn variadic_entry_preserves_the_jvm_method_code_boundary() {
    let ir = lower_to_ir(&format!(
        "{VARIADIC_ENTRY}\n  stdio::print(\"after\")\nend\n"
    ));
    assert_variadic_entry_code_boundary("variadic-entry-code-boundary", &ir, false);
}

#[test]
fn split_variadic_entry_preserves_the_jvm_method_code_boundary() {
    use std::fmt::Write;

    // Expand typed divisions below: the split is a codegen boundary, not a
    // source-analysis boundary. Each helper fits, but one shared class does not.
    let mut source = String::new();
    for index in 0..5 {
        writeln!(
            source,
            "fn h{index}(d: Int) -> ()\n  let _ = 7 / d\n  let _ = 7 / d\n  ()\nend"
        )
        .unwrap();
    }
    writeln!(source, "{VARIADIC_ENTRY}").unwrap();
    for index in 0..5 {
        writeln!(source, "  h{index}(1)").unwrap();
    }
    source.push_str("  stdio::print(\"after\")\nend\n");
    let mut ir = lower_to_ir(&source);
    for helper in ir
        .functions
        .iter_mut()
        .filter(|function| function.name.starts_with('h'))
    {
        pad_divisions(helper, 4_800);
    }
    assert_variadic_entry_code_boundary("split-variadic-entry-code-boundary", &ir, true);
}

fn assert_variadic_entry_code_boundary(name: &str, ir: &TypedProgram, split: bool) {
    // The argument conversions and reporting handlers exactly fill the
    // JVM code budget for this shape. The next element must still fail.
    let generate = |count| {
        try_generate_classfiles_with_entry_arg_types(
            ir,
            "main",
            &[
                EntryArgType::Bool,
                EntryArgType::VariadicList {
                    element: EntryArgScalar::String,
                    count,
                },
            ],
        )
    };
    let exact_fit = 7_278;
    let program = generate(exact_fit).unwrap_or_else(|error| panic!("{name}: {error}"));
    assert_eq!(
        program_is_split(&program),
        split,
        "{name}: expected split layout = {split}",
    );
    assert_eq!(
        generate(exact_fit + 1)
            .expect_err("one more element exceeds the method limit")
            .to_string(),
        "JVM method code exceeds 65535 bytes",
        "{name}",
    );

    let mut args = vec!["true"];
    args.resize(exact_fit + 1, "x");
    let output = run_jvm_program_with_java_args_when_java_is_available(
        name,
        &program,
        &["-Xverify:all"],
        &args,
    )
    .expect("the Java 25 test runtime should be available");
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(output.status.success(), "{name}: {stderr}");
    assert_eq!(stderr, "", "{name}");
    assert_eq!(String::from_utf8_lossy(&output.stdout), "after", "{name}");
}

#[test]
fn bytecode_backend_reports_entry_result_failures_when_java_is_available() {
    let cases = [
        (
            "result",
            "pub fn main() -> Result<(), String>\n  Err(\"entry failed\")\nend\n",
            "Err(entry failed)",
        ),
        (
            "encode-invalid",
            concat!(
                "pub fn main() -> EncodeStep<String>\n",
                "  let error: EncodeError = EncodeError(\"codec.out_of_range\", \"entry.value\", \"too large\")\n",
                "  EncodeStep::Invalid(error)\n",
                "end\n",
            ),
            "codec.out_of_range",
        ),
        (
            "decode-invalid",
            concat!(
                "pub fn main() -> DecodeStep<Int>\n",
                "  match byte_offset(9)\n",
                "    Ok(offset) => invalid_decode(offset)\n",
                "    Err(_) => incomplete_decode()\n",
                "  end\n",
                "end\n",
                "fn invalid_decode(offset: ByteOffset) -> DecodeStep<Int>\n",
                "  let error: DecodeError = WithReason(\"codec.length_mismatch\", offset, \"entry.value\", \"wrong length\")\n",
                "  DecodeStep::Invalid(error)\n",
                "end\n",
                "fn incomplete_decode() -> DecodeStep<Int>\n",
                "  let readiness: DecodeReadiness = NeedEnd\n",
                "  DecodeStep::NeedMore(readiness)\n",
                "end\n",
            ),
            "codec.length_mismatch",
        ),
        (
            "decode-need-more",
            concat!(
                "pub fn main() -> DecodeStep<Int>\n",
                "  let readiness: DecodeReadiness = NeedEnd\n",
                "  DecodeStep::NeedMore(readiness)\n",
                "end\n",
            ),
            "NeedMore(NeedEnd)",
        ),
    ];

    for (name, source, expected_error) in cases {
        let ir = lower_to_ir(source);
        let program = generate_classfiles_with_entry(&ir, "main");
        let Some(output) = run_jvm_program_when_java_is_available(name, &program, &[]) else {
            return;
        };

        assert_eq!(output.status.code(), Some(1), "{name}");
        assert_eq!(String::from_utf8_lossy(&output.stdout), "", "{name}");
        assert!(
            String::from_utf8_lossy(&output.stderr).contains(expected_error),
            "{name}: {}",
            String::from_utf8_lossy(&output.stderr)
        );
    }
}

#[test]
fn bytecode_backend_runs_lexical_handlers_when_java_is_available() {
    let ir = lower_to_ir(
        "effect Pick\n\
           next(value: Int) -> Int\n\
         end\n\
         fn provide(base: Int, value: Int) -> Int\n\
           base + value\n\
         end\n\
         handler picker(base: Int) for Pick\n\
           next(step) => provide(base, step)\n\
         end\n\
         pub fn main() -> () effects [stdio]\n\
           let total = handle perform Pick::next(1) + perform Pick::next(2) with picker(40)\n\
           stdio::println(int_to_string(total))\n\
         end\n",
    );
    let program = generate_classfiles_with_entry(&ir, "main");

    let Some(output) =
        run_jvm_program_when_java_is_available("bytecode-lexical-handler", &program, &[])
    else {
        return;
    };

    assert!(
        output.status.success(),
        "stdout={} stderr={}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
    assert_eq!(String::from_utf8_lossy(&output.stdout), "83\n");
}

#[test]
fn bytecode_backend_dispatches_reusable_test_entries_when_java_is_available() {
    let ir = lower_to_ir(
        "test alpha() -> Result<(), String> effects [stdio]\n\
           stdio::println(\"alpha\")\n\
           Ok(())\n\
         end\n\
         test beta() -> Result<(), String> effects [stdio]\n\
           stdio::println(\"beta\")\n\
           Ok(())\n\
         end\n",
    );
    let program =
        generate_classfiles_with_test_entries(&ir, &["alpha".to_string(), "beta".to_string()]);

    let Some(alpha) =
        run_jvm_program_when_java_is_available("bytecode-test-alpha", &program, &["alpha"])
    else {
        return;
    };
    let beta = run_jvm_program_when_java_is_available("bytecode-test-beta", &program, &["beta"])
        .expect("the same Java runtime should remain available");
    let all =
        run_jvm_program_when_java_is_available("bytecode-test-all", &program, &["alpha", "beta"])
            .expect("the same Java runtime should remain available");

    assert!(
        alpha.status.success(),
        "alpha stdout={} stderr={}",
        String::from_utf8_lossy(&alpha.stdout),
        String::from_utf8_lossy(&alpha.stderr)
    );
    assert!(
        beta.status.success(),
        "beta stdout={} stderr={}",
        String::from_utf8_lossy(&beta.stdout),
        String::from_utf8_lossy(&beta.stderr)
    );
    assert!(
        all.status.success(),
        "all stdout={} stderr={}",
        String::from_utf8_lossy(&all.stdout),
        String::from_utf8_lossy(&all.stderr)
    );
    assert_eq!(String::from_utf8_lossy(&alpha.stdout), "alpha\n");
    assert_eq!(String::from_utf8_lossy(&beta.stdout), "beta\n");
    assert_eq!(String::from_utf8_lossy(&all.stdout), "alpha\nbeta\n");
}
