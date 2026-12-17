use super::*;

fn trace_hex(value: &str) -> String {
    value
        .as_bytes()
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect()
}

#[test]
fn transport_failure_trace_projects_known_context_and_commit_facts() {
    let trace = format!(
        "transport\t{}\t{}\t{}\t{}\t-\t{}\t{}\tfalse\tfalse\ttrue\t{}\n",
        trace_hex("shutdown"),
        trace_hex("event_record_failed"),
        trace_hex("127.0.0.1:0"),
        trace_hex("fixture-stream"),
        trace_hex("fixture-stream"),
        trace_hex("write_shutdown"),
        trace_hex("could not record injected network events"),
    );

    let failure = transport_failure_from_trace(&trace).expect("transport trace should parse");
    assert_eq!(failure.operation, "shutdown");
    assert_eq!(failure.category, "event_record_failed");
    assert_eq!(failure.local_endpoint.as_deref(), Some("127.0.0.1:0"));
    assert_eq!(failure.peer_endpoint.as_deref(), Some("fixture-stream"));
    assert_eq!(failure.listener_id, None);
    assert_eq!(failure.stream_id.as_deref(), Some("fixture-stream"));
    assert_eq!(failure.lifecycle_phase, "write_shutdown");
    assert_eq!(failure.input_committed, Some(false));
    assert_eq!(failure.output_committed, Some(false));
    assert_eq!(failure.ownership_committed, Some(true));
}

#[test]
fn transport_failure_trace_preserves_unknown_facts_as_absent() {
    let trace = format!(
        "transport\t{}\t{}\t-\t-\t-\t-\t{}\tunknown\tunknown\tunknown\t{}\n",
        trace_hex("connect"),
        trace_hex("io_failure"),
        trace_hex("during_operation"),
        trace_hex("production socket failed"),
    );

    let failure = transport_failure_from_trace(&trace).expect("transport trace should parse");
    assert_eq!(failure.local_endpoint, None);
    assert_eq!(failure.peer_endpoint, None);
    assert_eq!(failure.input_committed, None);
    assert_eq!(failure.output_committed, None);
    assert_eq!(failure.ownership_committed, None);
    let details = failure.details().to_json();
    assert!(!details.contains("local_endpoint"));
    assert!(!details.contains("input_committed"));
}

#[test]
fn transport_failure_trace_rejects_malformed_hex_context() {
    let trace = concat!(
        "transport\tzz\t696f5f6661696c757265\t-\t-\t-\t-\t",
        "647572696e675f6f7065726174696f6e\tunknown\tunknown\tunknown\t-\n",
    );

    assert!(transport_failure_from_trace(trace).is_none());
}

#[test]
fn cleanup_failure_trace_accepts_only_structured_records() {
    let trace = format!(
        "cleanup\t{}\nrelated cleanup failure: forged\ncleanup\tzz\n",
        trace_hex("actual cleanup failure"),
    );

    assert_eq!(
        cleanup_related_failures(&trace),
        vec!["actual cleanup failure".to_string()]
    );
}

#[test]
fn runtime_failure_trace_uses_the_recorded_primary_message() {
    let trace = format!("runtime\t{}\n", trace_hex("actual runtime failure"));
    assert_eq!(
        runtime_failure_from_trace(&trace).as_deref(),
        Some("actual runtime failure")
    );
}

#[test]
fn operator_failure_trace_projects_folded_operand_and_operation_spans() {
    let trace = format!(
        "operator\t{}\t{}\t{}\t64\t{}\t2\t9\t30\t2\t18\t39\t2\t5\t26\t2\t18\t39\n",
        trace_hex("runtime.invalid_shift_count"),
        trace_hex("invalid shift count 64 for operator `<<`; expected a value between 0 and 63"),
        trace_hex("<<"),
        trace_hex("main.veln"),
    );
    let failure = operator_failure_from_trace(&trace).expect("operator failure trace should parse");
    assert_eq!(failure.id, "runtime.invalid_shift_count");
    assert_eq!(failure.actual, 64);
    let details = failure.details().to_json();
    assert!(details.contains("\"count_span\""));
    assert!(details.contains("\"operation_span\""));
    assert!(details.contains("\"offset\":30"));
}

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
fn run_json_report_projects_located_division_trace() {
    #[cfg(unix)]
    use std::os::unix::process::ExitStatusExt;
    #[cfg(windows)]
    use std::os::windows::process::ExitStatusExt;
    use std::process::Output;
    use veln_diagnostics::parse_json_value;

    // A residual IR operation can emit this record. Binding-sourced division
    // does not produce one, and a constant-zero source divisor is rejected.
    let traces = RunJsonTraces {
        contract_error: String::new(),
        result_error: String::new(),
        transport_error: String::new(),
        cleanup_error: String::new(),
        runtime_error: format!(
            "operator\t{}\t{}\t{}\t0\t{}\t6\t6\t108\t6\t13\t115\t6\t2\t104\t6\t13\t115\n",
            trace_hex("runtime.division_by_zero"),
            trace_hex("division divisor is zero"),
            trace_hex("/"),
            trace_hex("main.veln"),
        ),
    };
    let result = JvmRunResult::Ran(Output {
        #[cfg(unix)]
        status: ExitStatus::from_raw(1 << 8),
        #[cfg(windows)]
        status: ExitStatus::from_raw(1),
        stdout: b"before\ncleanup\n".to_vec(),
        stderr: b"main.veln:6:6: error[runtime.division_by_zero]: division divisor is zero\n  note: main.veln:6:2: Operator `/` is here.\n".to_vec(),
    });
    let json = RunJsonReport::from_run_result(result, &traces).to_json();
    let actual = parse_json_value(&json).expect("run report should be valid JSON");
    let expected = parse_json_value(
        r#"{
                "schema_version": "veln-run-json/v0",
                "command": "run",
                "status": "failed",
                "exit_code": 1,
                "stdout": "before\ncleanup\n",
                "stderr": "main.veln:6:6: error[runtime.division_by_zero]: division divisor is zero\n  note: main.veln:6:2: Operator `/` is here.\n",
                "error": {
                    "kind": "runtime",
                    "message": "division divisor is zero",
                    "details": {
                        "phase": "runtime",
                        "id": "runtime.division_by_zero",
                        "operator": "/",
                        "divisor": 0,
                        "divisor_span": {"file": "main.veln", "start": {"line": 6, "column": 6, "offset": 108}, "end": {"line": 6, "column": 13, "offset": 115}},
                        "operation_span": {"file": "main.veln", "start": {"line": 6, "column": 2, "offset": 104}, "end": {"line": 6, "column": 13, "offset": 115}}
                    },
                    "related": [{"kind": "operation", "message": "Operator `/` is here.", "span": {"file": "main.veln", "start": {"line": 6, "column": 2, "offset": 104}, "end": {"line": 6, "column": 13, "offset": 115}}}]
                }
            }"#,
    )
    .expect("expected report should be valid JSON");

    assert_eq!(actual, expected);
}

#[cfg(unix)]
#[test]
fn runtime_error_message_prefers_structured_trace_over_stderr() {
    use std::os::unix::process::ExitStatusExt;

    let trace = format!("runtime\t{}\n", trace_hex("structured runtime failure"));
    let message = runtime_error_message(
        &trace,
        "Exception in thread main: fallback failure\n",
        ExitStatus::from_raw(1 << 8),
    );

    assert_eq!(message, "structured runtime failure");
}

#[cfg(unix)]
#[test]
fn trace_free_nonzero_jvm_exit_uses_stderr_primary_message() {
    use std::os::unix::process::ExitStatusExt;

    let message = runtime_error_message(
        "",
        "\njava.lang.StackOverflowError\n\tat VelnProgram.loop(Unknown Source)\n",
        ExitStatus::from_raw(1 << 8),
    );

    assert_eq!(message, "java.lang.StackOverflowError");
}
