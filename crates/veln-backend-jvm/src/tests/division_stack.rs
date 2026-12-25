use super::*;
use veln_ast::BinaryOp;

// HotSpot 25 interpreter regression on Linux x86-64. At this witness depth,
// arithmetic fits, but a cold stack walk and resource lookup at the leaf do not.
#[test]
fn first_zero_at_interpreter_stack_depth_preserves_arithmetic_failure() {
    for (name, prefix, signature, division, recursive_args, expected) in [
        (
            "immediate",
            "",
            "n: Int",
            "n / (2 - 1)",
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
        let has_divisor_arg = name != "immediate";
        let entry_args = if has_divisor_arg { "n, d" } else { "n" };
        let source = format!(
            "{prefix}fn recurse({signature}) -> Int\n  if n == 0\n    {division}\n  else\n    1 + recurse({recursive_args})\n  end\nend\n\
             pub fn main({signature}) -> () effects [stdio]\n  defer stdio::println(\"cleanup\")\n  stdio::println(\"before\")\n  let _ = recurse({entry_args})\n  stdio::println(\"after\")\nend\n"
        );
        let mut ir = lower_to_ir(&source);
        if !has_divisor_arg {
            inject_first_branch_zero_divisor(&mut ir);
        }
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

fn inject_first_branch_zero_divisor(ir: &mut TypedProgram) {
    let IrStmtKind::Return { value } = &mut ir.functions[0].body[0].kind else {
        panic!("fixture should return the recursive conditional");
    };
    let IrExprKind::Match { arms, .. } = &mut value.kind else {
        panic!("fixture conditional should lower to a match");
    };
    let IrExprKind::CleanupRegion { region } = &mut arms[0].value.kind else {
        panic!("fixture branch should lower to a cleanup region");
    };
    let IrStmtKind::Return { value } = &mut region[0].kind else {
        panic!("fixture branch should return the quotient");
    };
    inject_immediate_zero_divisor(value, BinaryOp::Divide);
}

#[test]
fn deep_division_in_a_worker_propagates_without_stack_exhaustion() {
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
    for (divisor, expected) in [("1", vec!["joined", "after"]), ("0", vec![])] {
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
        assert_eq!(
            output.status.success(),
            divisor == "1",
            "divisor {divisor}: {stderr}"
        );
        if divisor == "1" {
            assert_eq!(stderr, "", "divisor {divisor}");
        } else {
            assert!(
                stderr.contains("error[runtime.division_by_zero]"),
                "{stderr}"
            );
        }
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
