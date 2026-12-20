use std::path::Path;

use super::*;

mod high_site_capacity;
mod joint_capacity;
mod narrow_loads;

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
    assert_zero_division_site("long-custom-class-zero", &program, source, "d", "0", "");
}

#[test]
fn located_division_preserves_long_custom_program_class_names_when_split() {
    let source = concat!(
        "fn a(d: Int) -> ()\n  let _ = 7 / d\n  let _ = 7 / d\nend\n",
        "fn b(d: Int) -> ()\n  let _ = 7 / d\n  let _ = 7 / d\nend\n",
        "fn c(d: Int) -> ()\n  let _ = 7 / d\n  let _ = 7 / d\nend\n",
        "fn e(d: Int) -> ()\n  let _ = 7 / d\n  let _ = 7 / d\nend\n",
        "fn z(n: Int) -> ()\n  let _ = 7 / n\n  let _ = 7 / n\nend\n",
        "pub fn f(n: Int) -> ()\n  a(1)\n  b(1)\n  c(1)\n  e(1)\n  z(n)\nend\n",
    );
    let mut ir = lower_to_ir(source);
    // The longest required adapter filename is already 254 bytes on its
    // own. Neither location metadata nor splitting may narrow that budget.
    let options = JvmBackendOptions {
        program_class: "P".repeat(243),
    };
    let generate = |ir: &TypedProgram| {
        try_generate_classfiles_with_entry_arg_types_options(
            ir,
            "f",
            &[EntryArgType::Int],
            &options,
        )
        .expect("the custom program class should be generated")
    };
    let unsplit_count = generate(&ir).classes.len();
    for function in ir
        .functions
        .iter_mut()
        .filter(|function| function.name != "f")
    {
        pad_divisions(function, DIVISIONS_PER_LONG_METHOD);
    }
    let program = generate(&ir);
    // Padding keeps the adapters and division table, but forces extra body
    // classes. The last quotient is the only one that reads the entry argument.
    assert!(
        program.classes.len() > unsplit_count,
        "expected split layout"
    );
    let name = "long-custom-split-class";
    assert_long_quotient_run(name, &program, &["-Xverify:all"], &["1"], (0, "", ""));
    assert_zero_division_site(name, &program, source, "n", "0", "");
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

fn long_quotient_methods(indices: std::ops::Range<usize>) -> String {
    use std::fmt::Write;

    let mut source = String::new();
    for index in indices {
        let callsite = if index == 1 { " callsite" } else { "" };
        let result = if index == 0 { "one" } else { "1" };
        writeln!(
            source,
            "fn {}(d: Int) -> Int{callsite}\n  let _ = 7 / d\n  let _ = 7 / d\n  {result}\nend",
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
        let (source, ir, _) = long_quotient_fixture(count);
        let name = format!("division-many-methods-{count}");
        let program =
            try_generate_classfiles_with_entry_arg_types(&ir, "main", &[EntryArgType::Int; 2])
                .unwrap_or_else(|error| panic!("{name}: {error}"));
        assert_eq!(
            program_is_split(&program),
            split,
            "{name}: unexpected program class layout",
        );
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
        }
    }
}

#[test]
fn reusable_test_dispatch_verifies_split_program_classes() {
    let (_, ir, test_entries) = long_quotient_fixture(5);
    let program = generate_classfiles_with_test_entries(&ir, &test_entries);
    assert!(program_is_split(&program), "expected split test program");
    assert_long_quotient_run(
        "division-many-methods-test-entry",
        &program,
        &["-Xverify:all"],
        &["probe0", "verify"],
        (0, "5", ""),
    );
}

fn long_quotient_fixture(count: usize) -> (String, TypedProgram, Vec<String>) {
    let mut source = long_quotient_methods(0..count - 1);
    let test_entries = append_split_dispatch_probes(&mut source);
    // Put the cold callee on the other side of the first split. There
    // is no need to retry groups of probes to separate the quotients.
    source.push_str(&long_quotient_methods(count - 1..count));
    append_long_quotient_entry_points(&mut source, count);
    let mut ir = lower_to_ir(&source);
    for function in ir
        .functions
        .iter_mut()
        .filter(|function| function.name.starts_with('q'))
    {
        pad_divisions(function, DIVISIONS_PER_LONG_METHOD);
    }
    // Hold the branch and dispatch payload fixed. Four quotients fit in
    // one class; five exhaust the pool even with narrow loads.
    move_before_first_quotient(&mut ir, "near_branch_limit");
    // The recursion belongs to the first group in the split row. Its
    // leaf calls a quotient in a later group that user code has not run.
    move_before_first_quotient(&mut ir, "recurse");
    (source, ir, test_entries)
}

// Reuse the second division as bytecode ballast. The first site's span
// remains distinct so a failure there cannot be attributed to the padding.
fn pad_divisions(function: &mut veln_ir::IrFunction, count: usize) {
    pad_division_statements(&mut function.body.statements, count);
}

fn pad_division_statements(statements: &mut Vec<veln_ir::IrStmt>, count: usize) {
    let padding = statements[1].clone();
    statements.splice(2..2, std::iter::repeat_n(padding, count - 2));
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
    assert_zero_division_site(name, &program, source, divisor, "0", "");
}

fn assert_zero_division_site(
    name: &str,
    program: &JvmProgram,
    source: &str,
    divisor: &str,
    arg: &str,
    expected_stdout: &str,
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
    assert_long_quotient_result(name, &output, (1, expected_stdout, &location.human()));
    location.assert_trace(&trace_path);
    let _ = fs::remove_dir_all(trace_root);
}

#[test]
fn division_layout_preserves_a_caller_with_many_distinct_callees() {
    // The unsplit program fit before locating divisions. Giving every
    // function its own class overflows the pool of the caller (which has no
    // division) with thousands of otherwise unnecessary class constants.
    let source = fan_out_source();
    let mut ir = lower_to_ir(&source);
    for function in &mut ir.functions[..4] {
        pad_branch_divisions(function, 2_400);
    }
    add_noop_callees(&mut ir, 13_200);
    let name = "division-many-callees";
    let program = try_generate_classfiles_with_entry_arg_types(&ir, "main", &[EntryArgType::Int])
        .unwrap_or_else(|error| panic!("{name}: {error}"));
    assert!(program_is_split(&program), "expected split fan-out program");
    // All nonzero calls run before the marker. Then a zero checks the exact
    // ranges using the same JVM launch and the same generated adapters.
    assert_zero_division_site(name, &program, &source, "d", "0", "fan-out complete|");
}

fn fan_out_source() -> String {
    use std::fmt::Write;

    let mut source = String::new();
    for i in 0..4 {
        writeln!(
            source,
            "fn block{i}(d: Int) -> ()\n  if d >= 0\n    let _ = 7 / d\n    let _ = 7 / d\n    ()\n  end\nend"
        )
        .unwrap();
    }
    source.push_str("fn f0() -> ()\n  ()\nend\nfn fan_out(d: Int) -> ()\n");
    for i in 0..4 {
        writeln!(source, "  block{i}(d)").unwrap();
    }
    source.push_str(concat!(
        "  f0()\n  ()\nend\n",
        "pub fn main(d: Int) -> () effects [stdio]\n",
        "  fan_out(d + 1)\n  stdio::print(\"fan-out complete|\")\n  block0(d)\nend\n",
    ));
    source
}

fn pad_branch_divisions(function: &mut veln_ir::IrFunction, count: usize) {
    let IrStmtKind::Return { value } = &mut function.body.statements[0].kind else {
        panic!("expected a returned conditional in {}", function.name);
    };
    let IrExprKind::Match { arms, .. } = &mut value.kind else {
        panic!("expected conditional arms in {}", function.name);
    };
    let IrExprKind::CleanupRegion { region } = &mut arms[0].value.kind else {
        panic!("expected a taken branch body in {}", function.name);
    };
    pad_division_statements(&mut region.statements, count);
}

fn add_noop_callees(ir: &mut TypedProgram, count: usize) {
    // The frontend only needs to lower one representative direct call. The
    // backend still sees the same number of distinct emitted function names.
    let entry = ir.functions.pop().expect("entry must lower last");
    let mut caller = ir.functions.pop().expect("fan-out caller");
    let seed = ir.functions.last().expect("direct callee").clone();
    assert_eq!(entry.name, "main");
    assert_eq!(caller.name, "fan_out");
    assert_eq!(seed.name, "f0");
    let statements = &mut caller.body.statements;
    let tail = statements.pop().expect("unit return");
    let call = statements.last().expect("direct call").clone();
    for index in 1..count {
        let name = format!("f{index}");
        let mut function = seed.clone();
        function.name = name.clone();
        ir.functions.push(function);

        let mut call = call.clone();
        let IrStmtKind::Expr { value } = &mut call.kind else {
            panic!("expected an expression statement");
        };
        let IrExprKind::Call { target, .. } = &mut value.kind else {
            panic!("expected a call expression");
        };
        *target = IrCallTarget::Function(name);
        statements.push(call);
    }
    statements.push(tail);
    ir.functions.extend([caller, entry]);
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
