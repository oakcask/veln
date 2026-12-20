use std::path::Path;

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

const DIVISIONS_PER_LONG_METHOD: usize = 4_800;

fn quotient_name(index: usize) -> String {
    if index == 4 {
        // The adapter filename still fits on filesystems with a 255-byte
        // component limit. A body filename must not extend that name.
        format!("q{}", "x".repeat(229))
    } else {
        format!("q{index}")
    }
}

fn long_quotient_methods(count: usize) -> String {
    use std::fmt::Write;

    let mut source = String::new();
    let body = "  let _ = 7 / d\n".repeat(DIVISIONS_PER_LONG_METHOD);
    for index in 0..count {
        let callsite = if index == 1 { " callsite" } else { "" };
        let result = if index == 0 { "one" } else { "1" };
        writeln!(
            source,
            "fn {}(d: Int) -> Int{callsite}\n{body}  {result}\nend",
            quotient_name(index)
        )
        .unwrap();
    }
    source
}

fn append_split_dispatch_probes(source: &mut String) -> Vec<String> {
    use std::fmt::Write;

    // A wide test dispatch and a short branch whose budget relies on
    // narrow string loads. Separate owners must not widen those loads.
    let mut test_entries = Vec::new();
    for index in 0..241 {
        let name = format!("probe{index}");
        writeln!(source, "fn {name}() -> ()\n  ()\nend").unwrap();
        test_entries.push(name);
    }
    source.push_str("fn near_branch_limit(n: Int) -> ()\n");
    for name in test_entries.iter().take(60) {
        writeln!(source, "  {name}()").unwrap();
    }
    // The branch has no divisions to shorten and only fits while its
    // string loads stay narrow.
    source.push_str("  let _ = 7 / (n + 1)\n  if n == 0\n");
    source.push_str(&"    \"x\"\n".repeat(9_000));
    source.push_str("    ()\n  end\nend\n");
    test_entries.push("verify".to_string());
    test_entries
}

fn append_long_quotient_entry_points(source: &mut String, count: usize) {
    use std::fmt::Write;

    let last = quotient_name(count - 1);
    let total = std::iter::once("invoke(q0, d)".to_string())
        .chain((1..count).map(|index| format!("{}(d)", quotient_name(index))))
        .collect::<Vec<_>>()
        .join(" + ");
    write!(
        source,
        concat!(
            "let one: Int = 1\n",
            "fn invoke(q: fn(Int) -> Int, d: Int) -> Int\n  q(d)\nend\n",
            "fn valid_depth(n: Int) -> Bool\n  n >= 0\nend\n",
            "fn recurse(n: Int, d: Int) -> Int\n  if n == 0\n    {last}(d)\n  else\n    1 + recurse(n - 1, d)\n  end\nend\n",
            "pub fn main(n: Int, d: Int) -> () effects [stdio]\n",
            "require valid_depth(n)\n  if n > 0\n    stdio::println(int_to_string(recurse(n, d)))\n",
            "  else\n    near_branch_limit(n)\n    stdio::println(int_to_string({total}))\n  end\nend\n",
            "pub fn verify() -> () effects [stdio]\n  main(0, 1)\nend\n",
        ),
        last = last,
        total = total,
    )
    .unwrap();
}

fn assert_long_quotient_run(
    name: &str,
    program: &JvmProgram,
    options: &[&str],
    args: &[&str],
    (status, stdout, stderr): (i32, &str, &str),
) {
    let output =
        run_jvm_program_with_java_args_when_java_is_available(name, program, options, args)
            .expect("the Java 25 test runtime should be available");
    assert_long_quotient_result(name, &output, (status, stdout, stderr));
}

fn assert_long_quotient_result(
    name: &str,
    output: &std::process::Output,
    (status, stdout, stderr): (i32, &str, &str),
) {
    let actual_stderr = String::from_utf8_lossy(&output.stderr);
    assert_eq!(
        output.status.code(),
        Some(status),
        "{name}: {actual_stderr}"
    );
    assert_eq!(actual_stderr, stderr, "{name}");
    assert_eq!(String::from_utf8_lossy(&output.stdout), stdout, "{name}");
}

fn assert_cold_split_division(program: &JvmProgram, source: &str, last: usize) {
    let name = quotient_name(last);
    let method = source.find(&format!("fn {name}(")).expect("later method");
    let operation = "7 / d";
    let start = method + source[method..].find(operation).expect("later division");
    let location = DivisionLocation::new(source, start, operation, "d");
    let located_failure = location.human();
    // The later method is called for the first time at depth in a fresh
    // JVM. The divisor and note must not depend on throwable stack traces.
    let mut options = vec!["-Xverify:all", "-XX:-StackTraceInThrowable"];
    let (depth, result) = if cfg!(all(target_os = "linux", target_arch = "x86_64")) {
        options.extend(["-Xint", "-Xss256k"]);
        ("1085", "1086\n")
    } else {
        ("1050", "1051\n")
    };
    let trace_root = temp_dir("division-many-methods-trace");
    let trace_path = trace_root.join("runtime-errors.tsv");
    for (name, args, expected) in [
        ("late-nonzero", [depth, "1"], (0, result, "")),
        ("late-zero", [depth, "0"], (1, "", located_failure.as_str())),
    ] {
        let name = format!("division-many-methods-{name}");
        let output = run_jvm_program_with_env_and_java_args_when_java_is_available(
            &name,
            program,
            &[("VELN_RUNTIME_ERRORS", trace_path.to_str().unwrap())],
            &options,
            &args,
        )
        .expect("the Java 25 test runtime should be available");
        assert_long_quotient_result(&name, &output, expected);
    }
    location.assert_trace(&trace_path);
    let _ = fs::remove_dir_all(trace_root);
}

struct DivisionLocation {
    line: usize,
    operation_start: usize,
    operation_column: usize,
    divisor_start: usize,
    divisor_column: usize,
    end: usize,
    end_column: usize,
}

impl DivisionLocation {
    fn new(source: &str, start: usize, operation: &str, divisor: &str) -> Self {
        let prefix = &source[..start];
        let column = start - prefix.rfind('\n').expect("division follows a newline");
        let divisor_offset = operation.len() - divisor.len();
        Self {
            line: prefix.lines().count(),
            operation_start: start,
            operation_column: column,
            divisor_start: start + divisor_offset,
            divisor_column: column + divisor_offset,
            end: start + operation.len(),
            end_column: column + operation.len(),
        }
    }

    fn human(&self) -> String {
        let Self {
            line,
            divisor_column,
            operation_column,
            ..
        } = self;
        format!(
            "main.veln:{line}:{divisor_column}: error[runtime.division_by_zero]: division divisor is zero\n  note: main.veln:{line}:{operation_column}: Operator `/` is here.\n"
        )
    }

    fn assert_trace(&self, trace_path: &Path) {
        let trace = fs::read_to_string(trace_path).expect("division runtime trace");
        // The one operator record contains the exact divisor and operation
        // ranges. Test the emitted trace rather than inspecting the site table.
        let Self {
            line,
            operation_start,
            operation_column,
            divisor_start,
            divisor_column,
            end,
            end_column,
        } = self;
        let ranges = format!(
            "\t{line}\t{divisor_column}\t{divisor_start}\t{line}\t{end_column}\t{end}\t{line}\t{operation_column}\t{operation_start}\t{line}\t{end_column}\t{end}"
        );
        assert_eq!(trace.lines().count(), 1, "{trace}");
        assert!(
            trace.trim_end().ends_with(&ranges),
            "expected ranges {ranges:?}, got {trace:?}"
        );
    }
}

#[test]
fn division_fallback_fits_across_many_long_methods() {
    for (count, split) in [(4, false), (5, true)] {
        let mut source = long_quotient_methods(count);
        let test_entries = append_split_dispatch_probes(&mut source);
        append_long_quotient_entry_points(&mut source, count);
        let mut ir = lower_to_ir(&source);
        // Hold the branch and dispatch payload fixed. Only the five-method
        // row exhausts the pool when the branch uses narrow loads.
        move_before_first_quotient(&mut ir, "near_branch_limit");
        // The recursion belongs to the first group in the split row. Its
        // leaf calls a quotient in a later group that user code has not run.
        move_before_first_quotient(&mut ir, "recurse");
        let name = format!("division-many-methods-{count}");
        let program =
            try_generate_classfiles_with_entry_arg_types(&ir, "main", &[EntryArgType::Int; 2])
                .unwrap_or_else(|error| panic!("{name}: {error}"));
        let total = format!("{count}\n");
        assert_long_quotient_run(
            &format!("{name}-all-nonzero"),
            &program,
            &["-Xverify:all"],
            &["0", "1"],
            (0, &total, ""),
        );
        if split {
            assert_cold_split_division(&program, &source, count - 1);
            // Reusable test dispatch must work on the split layout too.
            let program = generate_classfiles_with_test_entries(&ir, &test_entries);
            assert_long_quotient_run(
                "division-many-methods-test-entry",
                &program,
                &["-Xverify:all"],
                &["probe0", "verify"],
                (0, &total, ""),
            );
        }
    }
}

fn move_before_first_quotient(ir: &mut TypedProgram, name: &str) {
    let index = ir
        .functions
        .iter()
        .position(|function| function.name == name)
        .unwrap_or_else(|| panic!("{name} should lower"));
    let function = ir.functions.remove(index);
    let position = ir
        .functions
        .iter()
        .position(|function| function.name == "q0")
        .expect("quotient should lower");
    ir.functions.insert(position, function);
}

fn assert_layout_division(name: &str, source: &str, divisor: &str) {
    let ir = lower_to_ir(source);
    let program = try_generate_classfiles_with_entry_arg_types(&ir, "main", &[EntryArgType::Int])
        .unwrap_or_else(|error| panic!("{name}: {error}"));
    assert_long_quotient_run(name, &program, &["-Xverify:all"], &["1"], (0, "", ""));

    let operation = format!("7 / {divisor}");
    let start = source.find(&operation).expect("division in test source");
    let location = DivisionLocation::new(source, start, &operation, divisor);
    let trace_root = temp_dir(name);
    let trace_path = trace_root.join("runtime-errors.tsv");
    let output = run_jvm_program_with_env_and_java_args_when_java_is_available(
        name,
        &program,
        &[("VELN_RUNTIME_ERRORS", trace_path.to_str().unwrap())],
        &["-Xverify:all"],
        &["0"],
    )
    .expect("the Java 25 test runtime should be available");
    assert_long_quotient_result(name, &output, (1, "", &location.human()));
    location.assert_trace(&trace_path);
    let _ = fs::remove_dir_all(trace_root);
}

#[test]
fn division_helpers_do_not_widen_later_loads_in_the_same_body() {
    // With three-byte loads, the branch cannot reach across these literals
    // and divisions; it fits with two-byte loads. The first "x" must remain
    // after the divisions, and both arguments must enter the branch.
    let source = format!(
        "pub fn main(divisor: Int) -> ()\n  if divisor >= 0\n{}{}    ()\n  end\nend\n",
        "    let _ = 7 / divisor\n".repeat(1_000),
        "    \"x\"\n".repeat(6_500)
    );
    assert_layout_division("division-helper-load-width", &source, "divisor");
}

fn distinct_literal_functions(functions: usize, literals: usize) -> String {
    use std::fmt::Write;

    let mut source = String::new();
    for i in 0..functions {
        writeln!(source, "fn a{i}(d: Int) -> Int").unwrap();
        for j in 0..literals {
            writeln!(source, "  \"s{i}_{j}\"").unwrap();
        }
        source.push_str("  1\nend\n");
    }
    source
}

#[test]
fn division_layout_retries_limits_reached_before_the_first_site() {
    // Each prefix body fits by itself. Only three such bodies together
    // exhaust the pool; the first division stays in the last method.
    for (name, bodies, main) in [
        ("division-pool-control", 2, "a0(d) + a1(d) + 7 / d"),
        (
            "division-pool-before-site",
            3,
            "a0(d) + a1(d) + a2(d) + 7 / d",
        ),
    ] {
        let mut source = distinct_literal_functions(bodies, 12_000);
        source.push_str(&format!("pub fn main(d: Int) -> Int\n  {main}\nend\n"));
        assert_layout_division(name, &source, "d");
    }

    // A pool well below capacity already widens "x" in the next body.
    // The same body fits when its constant loads are narrow. Neither
    // body contains a site, so the retry must consider the later entry.
    let prefix = distinct_literal_functions(1, 130);
    for (name, body) in [
        (
            "division-branch-before-site",
            format!(
                "  if d >= 0\n{}    ()\n  end\n",
                "    \"x\"\n".repeat(9_000)
            ),
        ),
        (
            "division-code-before-site",
            "  \"x\"\n".repeat(17_000) + "  ()\n",
        ),
    ] {
        let source = format!(
            "{prefix}fn witness(d: Int) -> ()\n{body}end\npub fn main(d: Int) -> Int\n  let _ = a0(d)\n  witness(d)\n  7 / d\nend\n"
        );
        assert_layout_division(name, &source, "d");
    }
}

#[test]
fn division_layout_preserves_a_caller_with_many_distinct_callees() {
    use std::fmt::Write;

    // The unsplit program fit before locating divisions. Giving every
    // function its own class overflows the pool of main (which has no
    // division) with thousands of otherwise unnecessary class constants.
    let divisions = "    let _ = 7 / d\n".repeat(2_400);
    let mut source = String::new();
    for i in 0..4 {
        writeln!(
            source,
            "fn block{i}(d: Int) -> ()\n  if d >= 0\n{divisions}    ()\n  end\nend"
        )
        .unwrap();
    }
    for i in 0..13_200 {
        writeln!(source, "fn f{i}() -> ()\n  ()\nend").unwrap();
    }
    source.push_str("pub fn main(d: Int) -> ()\n");
    for i in 0..4 {
        writeln!(source, "  block{i}(d)").unwrap();
    }
    for i in 0..13_200 {
        writeln!(source, "  f{i}()").unwrap();
    }
    source.push_str("  ()\nend\n");
    assert_layout_division("division-many-callees", &source, "d");
}
