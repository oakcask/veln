use super::*;

#[test]
fn jvm_runtime_preserves_network_system_commit_and_ownership_invariants_when_java_is_available() {
    if jdk_is_unavailable() {
        return;
    }
    let ir = lower_network_facade_entry_to_ir("", "write_all_selected");
    let program = generate_classfiles_with_entry(&ir, "write_all_selected");
    let output = run_java_runtime_harness_with_env(
        "runtime-network-system-lifecycle",
        "NetworkSystemLifecycleHarness.java",
        include_str!("../../../test-support/NetworkSystemLifecycleHarness.java"),
        &program,
        &[
            ("VELN_RESULT_ERRORS", "result-errors.tsv"),
            ("VELN_TRANSPORT_ERRORS", "transport-errors.tsv"),
        ],
    );
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    assert_eq!(
        String::from_utf8_lossy(&output.stdout),
        "network system lifecycle invariants held\n"
    );
}

#[test]
fn jvm_runtime_bounds_standard_input_read_ahead_when_java_is_available() {
    if jdk_is_unavailable() {
        return;
    }

    let ir = lower_to_ir("pub fn main() -> ()\n  ()\nend\n");
    let program = generate_classfiles_with_entry(&ir, "main");
    let output = run_java_runtime_harness(
        "runtime-stdin-backpressure",
        "RuntimeStdinBackpressureHarness.java",
        RUNTIME_STDIN_BACKPRESSURE_HARNESS,
        &program,
    );

    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    let reads = String::from_utf8_lossy(&output.stdout)
        .trim()
        .parse::<usize>()
        .expect("harness should print its input read count");
    assert!(reads <= 3, "stdin pump read ahead {reads} chunks");
}

#[test]
fn jvm_runtime_rechecks_partial_socket_write_deadline_and_cancellation_when_java_is_available() {
    if jdk_is_unavailable() {
        return;
    }

    let ir = lower_to_ir("pub fn main() -> ()\n  ()\nend\n");
    let program = generate_classfiles_with_entry(&ir, "main");
    let output = run_java_runtime_harness(
        "runtime-socket-partial-write",
        "RuntimeSocketPartialWriteHarness.java",
        RUNTIME_SOCKET_PARTIAL_WRITE_HARNESS,
        &program,
    );

    let stderr = String::from_utf8_lossy(&output.stderr);
    if stderr.contains("Operation not permitted") {
        return;
    }
    assert!(output.status.success(), "{stderr}");
    assert_eq!(
        String::from_utf8_lossy(&output.stdout),
        "DeadlineExpired\nCancelled\n"
    );
}

#[test]
fn jvm_runtime_preserves_path_values_across_standard_calls_when_java_is_available() {
    if jdk_is_unavailable() {
        return;
    }

    let ir = lower_to_ir("pub fn main() -> ()\n  ()\nend\n");
    let program = generate_classfiles_with_entry(&ir, "main");
    let output = run_java_runtime_harness(
        "runtime-path-values",
        "RuntimePathHarness.java",
        RUNTIME_PATH_HARNESS,
        &program,
    );

    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    assert_eq!(
        String::from_utf8_lossy(&output.stdout),
        "Ok(true)\nOk(true)\n"
    );
}
