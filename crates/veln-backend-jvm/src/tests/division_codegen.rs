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
            "branch-2400",
            division_in_branch(2400),
            &["0"][..],
            "after\n",
        ),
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

// HotSpot 25 interpreter regression on Linux x86-64. At this witness depth,
// arithmetic fits, but a cold stack walk and resource lookup at the leaf do not.
#[cfg(all(target_os = "linux", target_arch = "x86_64"))]
#[test]
fn first_zero_at_interpreter_stack_depth_preserves_arithmetic_failure() {
    for (name, prefix, signature, division, recursive_args, expected) in [
        (
            "folded",
            "",
            "n: Int",
            "7 / (1 - 1)",
            "n - 1",
            "main.veln:3:9: error[runtime.division_by_zero]: division divisor is zero\n  note: main.veln:3:5: Operator `/` is here.\n",
        ),
        (
            "binding",
            "",
            "n: Int, d: Int",
            "7 / d",
            "n - 1, d",
            "main.veln:3:9: error[runtime.division_by_zero]: division divisor is zero\n  note: main.veln:3:5: Operator `/` is here.\n",
        ),
        (
            "contract",
            "fn quotient(d: Int) -> Int\nrequire 7 / d > 0\n  1\nend\n",
            "n: Int, d: Int",
            "quotient(d)",
            "n - 1, d",
            "java.lang.ArithmeticException: / by zero\n",
        ),
    ] {
        let has_divisor_arg = name != "folded";
        let entry_args = if has_divisor_arg { "n, d" } else { "n" };
        let source = format!(
            "{prefix}fn recurse({signature}) -> Int\n  if n == 0\n    {division}\n  else\n    1 + recurse({recursive_args})\n  end\nend\n\
             pub fn main({signature}) -> () effects [stdio]\n  defer stdio::println(\"cleanup\")\n  stdio::println(\"before\")\n  let _ = recurse({entry_args})\n  stdio::println(\"after\")\nend\n"
        );
        let ir = lower_to_ir(&source);
        let types = if has_divisor_arg {
            &[EntryArgType::Int; 2][..]
        } else {
            &[EntryArgType::Int][..]
        };
        let program = generate_classfiles_with_entry_arg_types(&ir, "main", types);
        for depth in ["0", "1050"] {
            // Each run starts a new JVM; the first zero cannot benefit from
            // warmed diagnostic helpers or metadata.
            for d in if has_divisor_arg {
                &["1", "0"][..]
            } else {
                &["0"][..]
            } {
                let run = format!("division-stack-{name}-{depth}-{d}");
                let args = [depth, *d];
                let output = run_jvm_program_with_java_args_when_java_is_available(
                    &run,
                    &program,
                    &["-Xint", "-Xss256k"],
                    &args[..types.len()],
                )
                .expect("the Java 25 test runtime should be available");
                let stderr = String::from_utf8_lossy(&output.stderr);
                let stdout = String::from_utf8_lossy(&output.stdout);
                let first_lines: Vec<_> = stderr.lines().take(4).collect();
                if *d == "1" {
                    assert!(output.status.success(), "{run}: {first_lines:?}");
                    assert_eq!(stderr, "", "{run}");
                    assert_eq!(stdout, "before\nafter\ncleanup\n", "{run}");
                } else {
                    assert_eq!(output.status.code(), Some(1), "{run}: {first_lines:?}");
                    assert_eq!(stdout, "before\ncleanup\n", "{run}");
                    let matched = if name == "contract" {
                        stderr.starts_with(expected)
                    } else {
                        stderr == expected
                    };
                    assert!(matched, "{run}: expected {expected:?}, got {first_lines:?}");
                }
            }
        }
    }
}

#[cfg(all(target_os = "linux", target_arch = "x86_64"))]
#[test]
fn deep_division_in_a_worker_returns_join_error_without_stack_exhaustion() {
    let ir = lower_to_ir(concat!(
        "fn recurse(n: Int, d: Int) -> Int\n",
        "  if n == 0\n    7 / d\n  else\n    1 + recurse(n - 1, d)\n  end\nend\n",
        "fn worker(input: { depth: Int, divisor: Int }) -> Int\n",
        "  recurse(input.depth, input.divisor)\nend\n",
        "pub fn main(n: Int, d: Int) -> () effects [concurrency, stdio]\n",
        "  let task = task::spawn_with(worker, { depth: n, divisor: d })\n",
        "  match task::join(task)\n",
        "    Ok(_) => stdio::println(\"joined\")\n",
        "    Err(_) => stdio::println(\"join error\")\n",
        "  end\n  stdio::println(\"after\")\nend\n",
    ));
    let program = generate_classfiles_with_entry_arg_types(
        &ir,
        "main",
        &[EntryArgType::Int, EntryArgType::Int],
    );
    for (divisor, expected) in [("1", ["joined", "after"]), ("0", ["join error", "after"])] {
        let output = run_jvm_program_with_java_args_when_java_is_available(
            "division-stack-task",
            &program,
            &[
                "-Xint",
                "-Xss256k",
                // An Err alone also matches a worker that exhausted its stack.
                "-Xlog:exceptions=info:stdout:tags",
            ],
            &["1050", divisor],
        )
        .expect("the Java 25 test runtime should be available");
        let stderr = String::from_utf8_lossy(&output.stderr);
        let stdout = String::from_utf8_lossy(&output.stdout);
        assert!(output.status.success(), "divisor {divisor}: {stderr}");
        assert_eq!(stderr, "", "divisor {divisor}");
        assert!(!stdout.contains("StackOverflowError"), "divisor {divisor}");
        assert_eq!(
            stdout.contains("/ by zero"),
            divisor == "0",
            "divisor {divisor}"
        );
        assert_eq!(
            stdout
                .lines()
                .filter(|line| !line.starts_with('['))
                .collect::<Vec<_>>(),
            expected,
            "divisor {divisor}"
        );
    }
}

#[cfg(all(target_os = "linux", target_arch = "x86_64"))]
#[test]
fn long_method_keeps_its_first_division_located_on_a_small_stack() {
    // A site operand at every division would exceed the JVM method size
    // limit. The first call also reaches any generated helper cold.
    let divisions = "  let _ = 7 / d\n".repeat(4800);
    let ir = lower_to_ir(&format!(
        concat!(
            "fn quotient(d: Int) -> Int\n",
            "{}  1\nend\n",
            "fn recurse(n: Int, d: Int) -> Int\n",
            "  if n == 0\n    quotient(d)\n  else\n    1 + recurse(n - 1, d)\n  end\nend\n",
            "pub fn main(n: Int, d: Int) -> Int\n  recurse(n, d)\nend\n",
        ),
        divisions
    ));
    let program = generate_classfiles_with_entry_arg_types(
        &ir,
        "main",
        &[EntryArgType::Int, EntryArgType::Int],
    );
    for (divisor, status, stderr) in [
        ("1", 0, ""),
        (
            "0",
            1,
            "main.veln:2:15: error[runtime.division_by_zero]: division divisor is zero\n  note: main.veln:2:11: Operator `/` is here.\n",
        ),
    ] {
        let output = run_jvm_program_with_java_args_when_java_is_available(
            "division-stack-long-method",
            &program,
            &[
                "-Xverify:all",
                "-Xint",
                "-Xss256k",
                "-XX:-StackTraceInThrowable",
            ],
            &["1050", divisor],
        )
        .expect("the Java 25 test runtime should be available");
        let actual = String::from_utf8_lossy(&output.stderr);
        assert_eq!(
            output.status.code(),
            Some(status),
            "divisor {divisor}: {actual}"
        );
        assert_eq!(actual, stderr, "divisor {divisor}");
    }
}
