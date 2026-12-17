use std::ffi::OsStr;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::{ExitCode, ExitStatus};

use veln_diagnostics::JsonValue;
use veln_test::{TestFailure, contract_failure_from_trace, result_failure_from_trace};

use crate::java::JvmRunResult;

mod human;

pub(super) use human::RunHumanTraceFiles;

pub(super) struct RunJsonTraceFiles {
    contract_error: PathBuf,
    result_error: PathBuf,
    transport_error: PathBuf,
    cleanup_error: PathBuf,
    runtime_error: PathBuf,
}

impl RunJsonTraceFiles {
    pub(super) fn new(build_dir: &Path) -> Self {
        Self {
            contract_error: build_dir.join("contract-errors.tsv"),
            result_error: build_dir.join("result-errors.tsv"),
            transport_error: build_dir.join("transport-errors.tsv"),
            cleanup_error: build_dir.join("cleanup-errors.tsv"),
            runtime_error: build_dir.join("runtime-errors.tsv"),
        }
    }

    pub(super) fn event_env(&self) -> [(&'static str, &OsStr); 5] {
        [
            ("VELN_CONTRACT_ERRORS", self.contract_error.as_os_str()),
            ("VELN_RESULT_ERRORS", self.result_error.as_os_str()),
            ("VELN_TRANSPORT_ERRORS", self.transport_error.as_os_str()),
            ("VELN_CLEANUP_ERRORS", self.cleanup_error.as_os_str()),
            ("VELN_RUNTIME_ERRORS", self.runtime_error.as_os_str()),
        ]
    }

    pub(super) fn report(&self, result: JvmRunResult) -> RunJsonReport {
        let traces = RunJsonTraces {
            contract_error: read_trace(&self.contract_error),
            result_error: read_trace(&self.result_error),
            transport_error: read_trace(&self.transport_error),
            cleanup_error: read_trace(&self.cleanup_error),
            runtime_error: read_trace(&self.runtime_error),
        };
        RunJsonReport::from_run_result(result, &traces)
    }
}

fn read_trace(path: &Path) -> String {
    fs::read_to_string(path).unwrap_or_default()
}

struct RunJsonTraces {
    contract_error: String,
    result_error: String,
    transport_error: String,
    cleanup_error: String,
    runtime_error: String,
}

pub(super) fn cleanup_related_failures(trace: &str) -> Vec<String> {
    trace
        .lines()
        .filter_map(|line| line.strip_prefix("cleanup\t"))
        .filter_map(trace_string)
        .collect()
}

pub(super) fn runtime_failure_from_trace(trace: &str) -> Option<String> {
    trace
        .lines()
        .rev()
        .find_map(|line| line.strip_prefix("runtime\t"))
        .and_then(trace_string)
}

pub(super) fn runtime_error_message(
    runtime_trace: &str,
    stderr: &str,
    status: ExitStatus,
) -> String {
    runtime_failure_from_trace(runtime_trace)
        .or_else(|| {
            stderr
                .lines()
                .find(|line| !line.trim().is_empty())
                .map(str::to_string)
        })
        .unwrap_or_else(|| format!("run process exited with status {status}"))
}

pub(super) struct RunJsonReport {
    status: &'static str,
    exit_code: i32,
    stdout: String,
    stderr: String,
    error: Option<RunJsonError>,
}

impl RunJsonReport {
    fn from_run_result(result: JvmRunResult, traces: &RunJsonTraces) -> Self {
        let output = match result {
            JvmRunResult::Ran(output) => output,
            JvmRunResult::ToolError(message) => return Self::tool_error(message),
        };
        let stdout = String::from_utf8_lossy(&output.stdout).into_owned();
        let stderr = String::from_utf8_lossy(&output.stderr).into_owned();
        let related = cleanup_related_failures(&traces.cleanup_error);
        let exit_code = output.status.code().unwrap_or(1);
        if output.status.success() {
            Self::passed(exit_code, stdout, stderr)
        } else if let Some(failure) = contract_failure_from_trace(&traces.contract_error) {
            Self::failed(exit_code, stdout, stderr, failure, related)
        } else if let Some(failure) = result_failure_from_trace(&traces.result_error) {
            Self::failed(exit_code, stdout, stderr, failure, related)
        } else if let Some(failure) = transport_failure_from_trace(&traces.transport_error) {
            Self::runtime_transport_error(exit_code, stdout, stderr, failure, related)
        } else if let Some(failure) = operator_failure_from_trace(&traces.runtime_error) {
            Self::runtime_operator_error(exit_code, stdout, stderr, failure, related)
        } else {
            let message = runtime_error_message(&traces.runtime_error, &stderr, output.status);
            Self::runtime_error(exit_code, stdout, stderr, message, related)
        }
    }

    pub(super) fn passed(exit_code: i32, stdout: String, stderr: String) -> Self {
        Self {
            status: "passed",
            exit_code,
            stdout,
            stderr,
            error: None,
        }
    }

    pub(super) fn failed(
        exit_code: i32,
        stdout: String,
        stderr: String,
        failure: TestFailure,
        related: Vec<String>,
    ) -> Self {
        Self {
            status: "failed",
            exit_code,
            stdout,
            stderr,
            error: Some(RunJsonError::from_test_failure(failure, related)),
        }
    }

    pub(super) fn runtime_error(
        exit_code: i32,
        stdout: String,
        stderr: String,
        message: String,
        related: Vec<String>,
    ) -> Self {
        let details = invalid_shift_runtime_details(&message)
            .unwrap_or_else(|| JsonValue::object([("phase", JsonValue::string("runtime"))]));
        Self {
            status: "failed",
            exit_code,
            stdout,
            stderr,
            error: Some(RunJsonError::runtime(message, details, related)),
        }
    }

    pub(super) fn runtime_transport_error(
        exit_code: i32,
        stdout: String,
        _stderr: String,
        failure: TransportFailureTrace,
        related: Vec<String>,
    ) -> Self {
        let message = format!(
            "transport {} failed: {}",
            failure.operation.replace('_', " "),
            failure.category
        );
        Self {
            status: "failed",
            exit_code,
            stdout,
            stderr: format!("{message}\n"),
            error: Some(RunJsonError::runtime(message, failure.details(), related)),
        }
    }

    fn runtime_operator_error(
        exit_code: i32,
        stdout: String,
        stderr: String,
        failure: OperatorFailureTrace,
        cleanup_related: Vec<String>,
    ) -> Self {
        let mut related = vec![JsonValue::object([
            ("kind", JsonValue::string("operation")),
            ("message", JsonValue::string(failure.operation_message())),
            ("span", failure.operation_span()),
        ])];
        related.extend(cleanup_related.into_iter().map(cleanup_related_json));
        Self {
            status: "failed",
            exit_code,
            stdout,
            stderr,
            error: Some(RunJsonError {
                kind: "runtime".to_string(),
                message: failure.message.clone(),
                details: failure.details(),
                related,
            }),
        }
    }

    pub(super) fn tool_error(message: String) -> Self {
        Self {
            status: "error",
            exit_code: 1,
            stdout: String::new(),
            stderr: String::new(),
            error: Some(RunJsonError::runner(message)),
        }
    }

    pub(super) fn exit_code(&self) -> ExitCode {
        if self.status == "passed" {
            ExitCode::SUCCESS
        } else {
            ExitCode::from(1)
        }
    }

    pub(super) fn to_json(&self) -> String {
        JsonValue::object([
            ("schema_version", JsonValue::string("veln-run-json/v0")),
            ("command", JsonValue::string("run")),
            ("status", JsonValue::string(self.status)),
            ("exit_code", JsonValue::Number(self.exit_code.into())),
            ("stdout", JsonValue::string(self.stdout.clone())),
            ("stderr", JsonValue::string(self.stderr.clone())),
            (
                "error",
                self.error
                    .as_ref()
                    .map_or(JsonValue::Null, RunJsonError::to_json),
            ),
        ])
        .to_json()
    }
}

pub(super) struct TransportFailureTrace {
    operation: String,
    category: String,
    local_endpoint: Option<String>,
    peer_endpoint: Option<String>,
    listener_id: Option<String>,
    stream_id: Option<String>,
    lifecycle_phase: String,
    input_committed: Option<bool>,
    output_committed: Option<bool>,
    ownership_committed: Option<bool>,
    platform_cause: Option<String>,
}

impl TransportFailureTrace {
    fn details(&self) -> JsonValue {
        let mut entries = vec![
            ("phase".to_string(), JsonValue::string("runtime")),
            (
                "id".to_string(),
                JsonValue::string("runtime.transport_failure"),
            ),
            (
                "operation".to_string(),
                JsonValue::string(self.operation.clone()),
            ),
            (
                "category".to_string(),
                JsonValue::string(self.category.clone()),
            ),
            (
                "lifecycle_phase".to_string(),
                JsonValue::string(self.lifecycle_phase.clone()),
            ),
        ];
        push_optional_string(&mut entries, "local_endpoint", &self.local_endpoint);
        push_optional_string(&mut entries, "peer_endpoint", &self.peer_endpoint);
        push_optional_string(&mut entries, "listener_id", &self.listener_id);
        push_optional_string(&mut entries, "stream_id", &self.stream_id);
        push_optional_bool(&mut entries, "input_committed", self.input_committed);
        push_optional_bool(&mut entries, "output_committed", self.output_committed);
        push_optional_bool(
            &mut entries,
            "ownership_committed",
            self.ownership_committed,
        );
        push_optional_string(&mut entries, "platform_cause", &self.platform_cause);
        JsonValue::Object(entries)
    }
}

fn push_optional_string(entries: &mut Vec<(String, JsonValue)>, key: &str, value: &Option<String>) {
    if let Some(value) = value {
        entries.push((key.to_string(), JsonValue::string(value.clone())));
    }
}

fn push_optional_bool(entries: &mut Vec<(String, JsonValue)>, key: &str, value: Option<bool>) {
    if let Some(value) = value {
        entries.push((key.to_string(), JsonValue::Bool(value)));
    }
}

pub(super) fn transport_failure_from_trace(trace: &str) -> Option<TransportFailureTrace> {
    let fields: Vec<&str> = trace
        .lines()
        .rev()
        .find(|line| line.starts_with("transport\t"))?
        .split('\t')
        .collect();
    if fields.len() != 12 {
        return None;
    }
    Some(TransportFailureTrace {
        operation: trace_string(fields[1])?,
        category: trace_string(fields[2])?,
        local_endpoint: trace_optional_string(fields[3])?,
        peer_endpoint: trace_optional_string(fields[4])?,
        listener_id: trace_optional_string(fields[5])?,
        stream_id: trace_optional_string(fields[6])?,
        lifecycle_phase: trace_string(fields[7])?,
        input_committed: trace_optional_bool(fields[8])?,
        output_committed: trace_optional_bool(fields[9])?,
        ownership_committed: trace_optional_bool(fields[10])?,
        platform_cause: trace_optional_string(fields[11])?,
    })
}

fn trace_optional_string(value: &str) -> Option<Option<String>> {
    if value == "-" {
        Some(None)
    } else {
        trace_string(value).map(Some)
    }
}

fn trace_string(value: &str) -> Option<String> {
    if !value.len().is_multiple_of(2) {
        return None;
    }
    let bytes = (0..value.len())
        .step_by(2)
        .map(|index| u8::from_str_radix(value.get(index..index + 2)?, 16).ok())
        .collect::<Option<Vec<_>>>()?;
    String::from_utf8(bytes).ok()
}

fn trace_optional_bool(value: &str) -> Option<Option<bool>> {
    match value {
        "true" => Some(Some(true)),
        "false" => Some(Some(false)),
        "unknown" => Some(None),
        _ => None,
    }
}

struct RunJsonError {
    kind: String,
    message: String,
    details: JsonValue,
    related: Vec<JsonValue>,
}

impl RunJsonError {
    fn from_test_failure(failure: TestFailure, related: Vec<String>) -> Self {
        Self {
            kind: failure.kind,
            message: failure.message,
            details: failure.details,
            related: related.into_iter().map(cleanup_related_json).collect(),
        }
    }

    fn runtime(message: String, details: JsonValue, related: Vec<String>) -> Self {
        Self {
            kind: "runtime".to_string(),
            message,
            details,
            related: related.into_iter().map(cleanup_related_json).collect(),
        }
    }

    fn runner(message: String) -> Self {
        Self {
            kind: "runner".to_string(),
            message,
            details: JsonValue::object([("phase", JsonValue::string("tool"))]),
            related: Vec::new(),
        }
    }

    fn to_json(&self) -> JsonValue {
        JsonValue::object([
            ("kind", JsonValue::string(self.kind.clone())),
            ("message", JsonValue::string(self.message.clone())),
            ("details", self.details.clone()),
            ("related", JsonValue::Array(self.related.clone())),
        ])
    }
}

fn cleanup_related_json(message: String) -> JsonValue {
    JsonValue::object([
        ("kind", JsonValue::string("cleanup_failure")),
        ("message", JsonValue::string(message)),
    ])
}

fn trace_position(values: &[i64]) -> JsonValue {
    JsonValue::object([
        ("line", JsonValue::Number(values[0])),
        ("column", JsonValue::Number(values[1])),
        ("offset", JsonValue::Number(values[2])),
    ])
}

struct OperatorFailureTrace {
    id: String,
    message: String,
    operator: String,
    actual: i64,
    source_file: String,
    operand: [i64; 6],
    operation: [i64; 6],
}

impl OperatorFailureTrace {
    fn span(&self, positions: &[i64; 6]) -> JsonValue {
        JsonValue::object([
            ("file", JsonValue::string(self.source_file.clone())),
            ("start", trace_position(&positions[0..3])),
            ("end", trace_position(&positions[3..6])),
        ])
    }

    fn operation_span(&self) -> JsonValue {
        self.span(&self.operation)
    }

    fn operation_message(&self) -> String {
        if self.id == "runtime.remainder_by_zero" {
            "Remainder operation is here.".to_string()
        } else {
            format!("Operator `{}` is here.", self.operator)
        }
    }

    fn details(&self) -> JsonValue {
        let mut entries = vec![
            ("phase".to_string(), JsonValue::string("runtime")),
            ("id".to_string(), JsonValue::string(self.id.clone())),
            (
                "operator".to_string(),
                JsonValue::string(self.operator.clone()),
            ),
        ];
        if matches!(
            self.id.as_str(),
            "runtime.division_by_zero" | "runtime.remainder_by_zero"
        ) {
            entries.push(("divisor".to_string(), JsonValue::Number(self.actual)));
            entries.push(("divisor_span".to_string(), self.span(&self.operand)));
        } else {
            entries.push(("actual_count".to_string(), JsonValue::Number(self.actual)));
            entries.push(("minimum_count".to_string(), JsonValue::Number(0)));
            entries.push(("maximum_count".to_string(), JsonValue::Number(63)));
            entries.push(("count_span".to_string(), self.span(&self.operand)));
        }
        entries.push(("operation_span".to_string(), self.operation_span()));
        JsonValue::Object(entries)
    }
}

fn operator_failure_from_trace(trace: &str) -> Option<OperatorFailureTrace> {
    let fields: Vec<&str> = trace
        .lines()
        .rev()
        .find(|line| line.starts_with("operator\t"))?
        .split('\t')
        .collect();
    if fields.len() != 18 {
        return None;
    }
    let values = fields[6..]
        .iter()
        .map(|field| field.parse::<i64>().ok())
        .collect::<Option<Vec<_>>>()?;
    Some(OperatorFailureTrace {
        id: trace_string(fields[1])?,
        message: trace_string(fields[2])?,
        operator: trace_string(fields[3])?,
        actual: fields[4].parse().ok()?,
        source_file: trace_string(fields[5])?,
        operand: values[0..6].try_into().ok()?,
        operation: values[6..12].try_into().ok()?,
    })
}

fn invalid_shift_runtime_details(message: &str) -> Option<JsonValue> {
    let count_text = message.strip_prefix("invalid shift count ")?;
    let (count_text, operator_text) = count_text.split_once(" for operator `")?;
    let (operator, suffix) = operator_text.split_once('`')?;
    if suffix != "; expected a value between 0 and 63" {
        return None;
    }
    let count = count_text.parse::<i64>().ok()?;
    Some(JsonValue::object([
        ("phase", JsonValue::string("runtime")),
        ("id", JsonValue::string("runtime.invalid_shift_count")),
        ("operator", JsonValue::string(operator)),
        ("actual_count", JsonValue::Number(count)),
        ("minimum_count", JsonValue::Number(0)),
        ("maximum_count", JsonValue::Number(63)),
    ]))
}

#[cfg(test)]
mod tests {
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
            trace_hex(
                "invalid shift count 64 for operator `<<`; expected a value between 0 and 63"
            ),
            trace_hex("<<"),
            trace_hex("main.veln"),
        );
        let failure =
            operator_failure_from_trace(&trace).expect("operator failure trace should parse");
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
        let failure =
            operator_failure_from_trace(&trace).expect("operator failure trace should parse");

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
}
