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
        "pub fn main(divisor: Int) -> () effects [stdio]\n  if divisor > 0\n{divisions}    stdio::print(\"branch\")\n  end\n  stdio::print(\"after\")\nend\n"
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
        ("branch-500", division_in_branch(500), &["0"][..], "after"),
        ("branch-780", division_in_branch(780), &["0"][..], "after"),
        ("branch-2400", division_in_branch(2400), &["0"][..], "after"),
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

#[test]
fn located_division_preserves_long_custom_program_class_names() {
    let source = "pub fn main(d: Int) -> Int\n  7 / d\nend\n";
    let ir = lower_to_ir(source);
    // The required entry adapter already uses 254 bytes of a 255-byte
    // filename component. Location reporting must not narrow this budget.
    let program = try_generate_classfiles_with_entry_arg_types_options(
        &ir,
        "main",
        &[EntryArgType::Int],
        &JvmBackendOptions {
            program_class: "P".repeat(240),
        },
    )
    .expect("the custom program class should be generated");
    assert_long_quotient_run(
        "long-custom-class-nonzero",
        &program,
        &["-Xverify:all"],
        &["1"],
        (0, "", ""),
    );
    assert_zero_division_site("long-custom-class-zero", &program, source, "d", "0");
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
            "require valid_depth(n)\n  if n > 0\n    stdio::print(int_to_string(recurse(n, d)))\n",
            "  else\n    near_branch_limit(n)\n    stdio::print(int_to_string({total}))\n  end\nend\n",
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
    // Java supplies the diagnostic line separators. Keep exact text and
    // ordering, without requiring any particular host newline convention.
    assert_eq!(actual_stderr.replace("\r\n", "\n"), stderr, "{name}");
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
        ("1085", "1086")
    } else {
        ("1050", "1051")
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
        let total = count.to_string();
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
    assert_zero_division_site(name, &program, source, divisor, "0");
}

fn assert_zero_division_site(
    name: &str,
    program: &JvmProgram,
    source: &str,
    divisor: &str,
    arg: &str,
) {
    let operation = format!("7 / {divisor}");
    let start = source.find(&operation).expect("division in test source");
    let location = DivisionLocation::new(source, start, &operation, divisor);
    let trace_root = temp_dir(name);
    let trace_path = trace_root.join("runtime-errors.tsv");
    let output = run_jvm_program_with_env_and_java_args_when_java_is_available(
        name,
        program,
        &[("VELN_RUNTIME_ERRORS", trace_path.to_str().unwrap())],
        &["-Xverify:all"],
        &[arg],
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
    for (limit, body) in [
        ("branch", near_short_branch_limit()),
        ("code", near_method_code_limit()),
    ] {
        let name = format!("division-{limit}-before-site");
        let source = format!(
            "{prefix}fn witness(d: Int) -> ()\n{body}end\npub fn main(d: Int) -> Int\n  let _ = a0(d)\n  witness(d)\n  7 / d\nend\n"
        );
        assert_layout_division(&name, &source, "d");
    }
}

fn near_short_branch_limit() -> String {
    format!(
        "  if d >= 0\n{}    ()\n  end\n",
        "    \"x\"\n".repeat(9_000)
    )
}

fn near_method_code_limit() -> String {
    "  \"x\"\n".repeat(17_000) + "  ()\n"
}

#[test]
fn division_layout_preserves_shared_narrow_loads_at_short_branch_limit() {
    assert_layout_reuses_shared_load("branch", &near_short_branch_limit());
}

#[test]
fn division_layout_preserves_shared_narrow_loads_at_method_code_limit() {
    assert_layout_reuses_shared_load("code", &near_method_code_limit());
}

fn assert_layout_reuses_shared_load(limit: &str, body: &str) {
    use std::fmt::Write;

    let divisions = "  let _ = 7 / d\n".repeat(DIVISIONS_PER_LONG_METHOD);
    for count in [4, 5] {
        // The fifth division-heavy body exhausts the shared pool.
        // Keep the seed before that load and the witness after it.
        // Without the seed, the witness's own prefix makes "x" wide.
        let mut source = String::from("fn seed() -> ()\n  \"x\"\n  ()\nend\n");
        for index in 0..count {
            writeln!(
                source,
                "fn heavy{index}(d: Int) -> ()\n{divisions}  ()\nend"
            )
            .unwrap();
        }
        source.push_str("fn witness(d: Int) -> ()\n");
        append_literal_prefix(&mut source, "uniq", 130);
        writeln!(
            source,
            "{body}end\npub fn main(d: Int) -> () effects [stdio]\n  seed()"
        )
        .unwrap();
        for index in 0..count {
            writeln!(source, "  heavy{index}(d)").unwrap();
        }
        source.push_str("  witness(d)\n  stdio::print(\"after\")\nend\n");
        assert_successful_nonzero_execution(&format!("division-shared-{limit}-{count}"), &source);
    }
}

#[test]
fn division_layout_recovers_loads_widened_by_the_diagnostic_reference() {
    // With the old two-operand call, "divide" shares the method name's
    // UTF-8 slot and "x" is still narrow. The located call has a different
    // name and descriptor, so "x" can already be wide before splitting.
    let mut source =
        String::from("fn seed(d: Int) -> ()\n  let _ = 7 + d\n  let _ = 7 / d\n  \"divide\"\n");
    append_literal_prefix(&mut source, "seed", 113);
    source.push_str("  \"x\"\n  ()\nend\nfn witness() -> ()\n");
    append_literal_prefix(&mut source, "uniq", 130);
    source.push_str(&near_method_code_limit());
    source.push_str(
        "end\npub fn main(d: Int) -> () effects [stdio]\n  seed(d)\n  witness()\n  stdio::print(\"after\")\nend\n",
    );
    assert_successful_nonzero_execution("division-shared-diagnostic-reference", &source);
}

#[test]
fn division_layout_recovers_shared_loads_after_the_first_method_limit() {
    assert_layout_recovers_later_shared_load("both-methods-need-narrow-loads", 17_000);
}

#[test]
fn division_layout_recovers_later_shared_load_when_the_first_method_fits() {
    assert_layout_recovers_later_shared_load("first-method-fits", 15_000);
}

fn assert_layout_recovers_later_shared_load(name: &str, repeats: usize) {
    // The old divide reference made both "x" and "divide" narrow. At
    // 17,000 loads, the widened "x" exceeds the code limit before the
    // shared attempt reaches the first use of "divide". The later witness
    // needs that shared load to fit after moving to its own class.
    let mut source =
        String::from("fn seed_x(d: Int) -> Int\nrequire 7 / d > 0\n  let _ = 7 / d\n  ()\n");
    append_literal_prefix(&mut source, "prefix", 101);
    source.push_str("  \"x\"\n  1\nend\nfn witness_x() -> ()\n");
    source.push_str(&"  \"x\"\n".repeat(repeats));
    source
        .push_str("  ()\nend\nfn seed_y() -> ()\n  \"divide\"\n  ()\nend\nfn witness_y() -> ()\n");
    append_literal_prefix(&mut source, "unique", 130);
    source.push_str(&"  \"divide\"\n".repeat(17_000));
    source.push_str(concat!(
        "  ()\nend\nfn extra() -> ()\n  ()\nend\n",
        "pub fn main(d: Int) -> () effects [stdio]\n",
        "  let _ = seed_x(d)\n  witness_x()\n  seed_y()\n  witness_y()\n  extra()\n",
        "  stdio::print(\"after\")\nend\n",
    ));
    assert_successful_nonzero_execution(name, &source);
}

#[test]
fn division_sites_preserve_shared_loads_after_pool_exhaustion() {
    use std::fmt::Write;

    // High site IDs exhaust the shared pool in h32. The first uses of
    // "in-method" and "divide" then occur in the rejecting body and a
    // later body, respectively. The witness needs both loads to stay
    // narrow even when its own distinct literals are first in its pool.
    let divisions = "  7 / d\n".repeat(4_000);
    let mut source = String::new();
    for index in 0..34 {
        writeln!(source, "fn h{index}(d: Int) -> ()\n{divisions}").unwrap();
        if index == 32 {
            source.push_str("  \"in-method\"\n");
        }
        source.push_str("  ()\nend\n");
    }
    source.push_str("fn seed() -> ()\n  \"divide\"\n  ()\nend\nfn witness() -> ()\n");
    append_literal_prefix(&mut source, "unique", 130);
    source.push_str(&"  \"divide\"\n  \"in-method\"\n".repeat(8_500));
    source.push_str("  ()\nend\n");
    for index in 0..33 {
        writeln!(source, "fn z{index}() -> ()\n  ()\nend").unwrap();
    }
    source.push_str("pub fn main(d: Int) -> () effects [stdio]\n");
    for index in 0..34 {
        writeln!(source, "  h{index}(d)").unwrap();
    }
    source.push_str("  seed()\n  witness()\n");
    for index in 0..33 {
        writeln!(source, "  z{index}()").unwrap();
    }
    source.push_str("  let divisor = d - 1\n  7 / divisor\n  stdio::print(\"after\")\nend\n");

    let name = "division-shared-loads-after-pool-exhaustion";
    let ir = lower_to_ir(&source);
    let program = try_generate_classfiles_with_entry_arg_types(&ir, "main", &[EntryArgType::Int])
        .unwrap_or_else(|error| panic!("{name}: {error}"));
    assert_long_quotient_run(name, &program, &["-Xverify:all"], &["2"], (0, "after", ""));
    assert_zero_division_site(name, &program, &source, "divisor", "1");
}

fn append_literal_prefix(source: &mut String, prefix: &str, count: usize) {
    use std::fmt::Write;

    for index in 0..count {
        writeln!(source, "  \"{prefix}{index}\"").unwrap();
    }
}

fn assert_successful_nonzero_execution(name: &str, source: &str) {
    let ir = lower_to_ir(source);
    let program = try_generate_classfiles_with_entry_arg_types(&ir, "main", &[EntryArgType::Int])
        .unwrap_or_else(|error| panic!("{name}: expected nonzero execution, got {error}"));
    assert_long_quotient_run(name, &program, &["-Xverify:all"], &["1"], (0, "after", ""));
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

#[test]
fn division_layout_retry_drops_helpers_from_the_rejected_class() {
    // The first split still places the helper body, literal prefix and
    // short-branch witness together. The last of those rejects the group
    // after the first already queued helper patches. The sibling group
    // must not use any method indices or byte offsets from that class.
    use std::fmt::Write;

    let mut source = format!(
        "fn a(d: Int) -> ()\n  if d >= 0\n{}{}    ()\n  end\nend\nfn b() -> ()\n",
        "    let _ = 7 / d\n".repeat(1_000),
        "    \"x\"\n".repeat(6_500),
    );
    for index in 0..130 {
        writeln!(source, "  \"s{index}\"").unwrap();
    }
    source.push_str(&format!(
        concat!(
            "  ()\nend\nfn c(d: Int) -> ()\n  if d >= 0\n{}    ()\n  end\nend\n",
            "fn e() -> ()\n  ()\nend\nfn f() -> ()\n  ()\nend\n",
            "pub fn main(d: Int) -> ()\n  a(d)\n  b()\n  c(d)\n  e()\n  f()\n  ()\nend\n"
        ),
        "    \"y\"\n".repeat(9_000),
    ));
    assert_layout_division("division-retry-rejected-helpers", &source, "d");
}
