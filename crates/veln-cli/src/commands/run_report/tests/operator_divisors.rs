use super::*;

#[test]
fn operator_failure_trace_projects_remainder_divisor_details() {
    let trace = format!(
        "operator\t{}\t{}\t{}\t0\t{}\t2\t9\t30\t2\t16\t37\t2\t5\t26\t2\t16\t37\n",
        trace_hex("runtime.remainder_by_zero"),
        trace_hex("remainder divisor is zero"),
        trace_hex("%"),
        trace_hex("main.veln"),
    );
    let failure = operator_failure_from_trace(&trace).expect("operator failure trace should parse");

    assert_eq!(failure.id, "runtime.remainder_by_zero");
    assert_eq!(failure.actual, 0);
    let details = failure.details().to_json();
    assert!(details.contains("\"divisor\":0"));
    assert!(details.contains("\"divisor_span\""));
    assert!(details.contains("\"operation_span\""));
    assert!(!details.contains("\"actual_count\""));
}

#[cfg(any(unix, windows))]
#[test]
fn run_report_projects_residual_immediate_zero_division_trace() {
    #[cfg(unix)]
    use std::os::unix::process::ExitStatusExt;
    #[cfg(windows)]
    use std::os::windows::process::ExitStatusExt;
    use veln_diagnostics::parse_json_value;

    // The JVM execution regression checks the complete emitted record
    // against this fixture after injecting an immediate zero into typed IR.
    let traces = RunJsonTraces {
        contract_error: String::new(),
        result_error: String::new(),
        transport_error: String::new(),
        cleanup_error: String::new(),
        runtime_error: include_str!(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../veln-backend-jvm/test-support/residual-immediate-zero-division.tsv"
        ))
        .to_owned(),
    };
    let result = JvmRunResult::Ran(std::process::Output {
        #[cfg(unix)]
        status: ExitStatus::from_raw(1 << 8),
        #[cfg(windows)]
        status: ExitStatus::from_raw(1),
        stdout: b"before\ncleanup\n".to_vec(),
        stderr: b"main.veln:4:19: error[runtime.division_by_zero]: division divisor is zero\n  note: main.veln:4:15: Operator `/` is here.\n".to_vec(),
    });
    let report = RunJsonReport::from_run_result(result, &traces).to_json();
    let actual = parse_json_value(&report).expect("run report should be valid JSON");
    let expected = parse_json_value(
        r#"{
            "schema_version": "veln-run-json/v0",
            "command": "run",
            "status": "failed",
            "exit_code": 1,
            "stdout": "before\ncleanup\n",
            "stderr": "main.veln:4:19: error[runtime.division_by_zero]: division divisor is zero\n  note: main.veln:4:15: Operator `/` is here.\n",
            "error": {
                "kind": "runtime",
                "message": "division divisor is zero",
                "details": {
                    "phase": "runtime",
                    "id": "runtime.division_by_zero",
                    "operator": "/",
                    "divisor": 0,
                    "divisor_span": {"file": "main.veln", "start": {"line": 4, "column": 19, "offset": 122}, "end": {"line": 4, "column": 26, "offset": 129}},
                    "operation_span": {"file": "main.veln", "start": {"line": 4, "column": 15, "offset": 118}, "end": {"line": 4, "column": 26, "offset": 129}}
                },
                "related": [{"kind": "operation", "message": "Operator `/` is here.", "span": {"file": "main.veln", "start": {"line": 4, "column": 15, "offset": 118}, "end": {"line": 4, "column": 26, "offset": 129}}}]
            }
        }"#,
    )
    .expect("expected report should be valid JSON");
    assert_eq!(actual, expected);
}
