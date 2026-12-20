use super::*;
use veln_ast::BinaryOp;

#[test]
fn residual_immediate_zero_division_preserves_ranges_and_cleanup() {
    let mut ir = lower_to_ir(concat!(
        "pub fn main(x: Int) -> Int effects [stdio]\n",
        "  defer stdio::println(\"cleanup\")\n",
        "  stdio::println(\"before\")\n",
        "  let value = x / (2 - 1)\n",
        "  stdio::println(\"after\")\n",
        "  value\n",
        "end\n",
    ));
    let IrStmtKind::Let { value, .. } = &mut ir.functions[0].body[2].kind else {
        panic!("fixture should bind the quotient");
    };
    inject_immediate_zero_divisor(value, BinaryOp::Divide);
    veln_ir::verify(&ir).expect("the residual divide should be valid typed IR");

    let program = generate_classfiles_with_entry_arg_types(&ir, "main", &[EntryArgType::Int]);
    let trace_root = temp_dir("residual-immediate-zero-trace");
    let trace_path = trace_root.join("runtime-errors.tsv");
    let output = run_jvm_program_with_env_when_java_is_available(
        "residual-immediate-zero-division",
        &program,
        &[("VELN_RUNTIME_ERRORS", trace_path.to_str().unwrap())],
        &["7"],
    )
    .expect("the Java 25 test runtime should be available");
    let trace = fs::read_to_string(trace_path);
    let _ = fs::remove_dir_all(trace_root);

    let stderr = String::from_utf8_lossy(&output.stderr);
    assert_eq!(output.status.code(), Some(1), "{stderr}");
    assert_eq!(String::from_utf8_lossy(&output.stdout), "before\ncleanup\n");
    assert_eq!(
        stderr.lines().collect::<Vec<_>>(),
        [
            "main.veln:4:19: error[runtime.division_by_zero]: division divisor is zero",
            "  note: main.veln:4:15: Operator `/` is here.",
        ]
    );
    // The CLI projection regression consumes the same complete operator record.
    assert_eq!(
        trace
            .expect("the JVM should write a runtime trace")
            .lines()
            .collect::<Vec<_>>(),
        include_str!("../../test-support/residual-immediate-zero-division.tsv")
            .lines()
            .collect::<Vec<_>>()
    );
}
