use super::*;

fn division_in_wide_call(arity: usize) -> String {
    let params = (0..arity)
        .map(|index| format!("a{index}: Int"))
        .collect::<Vec<_>>()
        .join(", ");
    let args = vec!["x"; arity].join(", ");
    let prefix = vec!["x"; arity - 1].join(", ");
    // The contract already needs arity + 1 stack slots. The body's last
    // argument must fit without any diagnostic operands above that stack.
    format!(
        "fn pick({params}) -> Int\n  a0\nend\n\
         pub fn main(x: Int, y: Int) -> Int\n\
         require x == pick({args})\n  pick({prefix}, x / y)\nend\n"
    )
}

fn division_in_branch(count: usize) -> String {
    let divisions = "    let _ = 7 / divisor\n".repeat(count);
    format!(
        "pub fn main(divisor: Int) -> () effects [stdio]\n  if divisor > 0\n{divisions}    stdio::println(\"branch\")\n  end\n  stdio::println(\"after\")\nend\n"
    )
}

fn divisions_in_straight_line(count: usize) -> String {
    let divisions = "  let _ = 7 / divisor\n".repeat(count);
    format!("pub fn main(divisor: Int) -> ()\n{divisions}end\n")
}

#[test]
fn division_codegen_preserves_jvm_stack_and_code_limits() {
    // Each larger row used to pass before the call-site location operands
    // were introduced. Keep a passing control for each regression shape.
    for (name, source, args, expected_stdout) in [
        ("call-63", division_in_wide_call(63), &["1", "1"][..], ""),
        ("call-64", division_in_wide_call(64), &["1", "1"][..], ""),
        ("branch-500", division_in_branch(500), &["0"][..], "after\n"),
        ("branch-780", division_in_branch(780), &["0"][..], "after\n"),
        (
            "straight-1400",
            divisions_in_straight_line(1400),
            &["1"][..],
            "",
        ),
        (
            "straight-1500",
            divisions_in_straight_line(1500),
            &["1"][..],
            "",
        ),
    ] {
        let ir = lower_to_ir(&source);
        let entry_types = vec![EntryArgType::Int; args.len()];
        let program = try_generate_classfiles_with_entry_arg_types(&ir, "main", &entry_types)
            .unwrap_or_else(|error| panic!("{name}: {error}"));
        let output = run_jvm_program_with_java_args_when_java_is_available(
            name,
            &program,
            &["-Xverify:all"],
            args,
        )
        .expect("the Java 25 test runtime should be available");
        let stderr = String::from_utf8_lossy(&output.stderr);
        assert!(output.status.success(), "{name}: {stderr}");
        assert_eq!(stderr, "", "{name}");
        assert_eq!(
            String::from_utf8_lossy(&output.stdout),
            expected_stdout,
            "{name}"
        );
    }
}

#[test]
fn division_sites_match_the_executed_method_and_exclude_contract_arithmetic() {
    let ir = lower_to_ir(concat!(
        "fn quotient(divisor: Int) -> Int\n",
        "  9 / divisor\n",
        "end\n",
        "pub fn main(check: Int, divisor: Int) -> Int\n",
        "require 7 / check > 0\n",
        "  7 / divisor + quotient(check - 1)\n",
        "end\n",
    ));
    let program = generate_classfiles_with_entry_arg_types_options(
        &ir,
        "main",
        &[EntryArgType::Int, EntryArgType::Int],
        &JvmBackendOptions {
            program_class: "CheckedProgram".to_string(),
        },
    );
    for (name, args, expected, unexpected) in [
        (
            "contract",
            ["0", "0"],
            "ArithmeticException: / by zero",
            "runtime.division_by_zero",
        ),
        (
            "body",
            ["2", "0"],
            "main.veln:6:7: error[runtime.division_by_zero]",
            "ArithmeticException",
        ),
        (
            "callee",
            ["1", "1"],
            "main.veln:2:7: error[runtime.division_by_zero]",
            "ArithmeticException",
        ),
    ] {
        let output = run_jvm_program_when_java_is_available(name, &program, &args)
            .expect("the Java 25 test runtime should be available");
        let stderr = String::from_utf8_lossy(&output.stderr);
        assert_eq!(output.status.code(), Some(1), "{name}: {stderr}");
        assert!(stderr.contains(expected), "{name}: {stderr}");
        assert!(!stderr.contains(unexpected), "{name}: {stderr}");
    }
}
