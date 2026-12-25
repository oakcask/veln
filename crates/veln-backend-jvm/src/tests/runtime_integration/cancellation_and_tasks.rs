use super::*;

#[test]
fn jvm_runtime_preserves_cancellation_entering_host_connect_when_java_is_available() {
    if jdk_is_unavailable() {
        return;
    }
    let ir = lower_to_ir("pub fn main() -> ()\n  ()\nend\n");
    let program = generate_classfiles_with_entry(&ir, "main");
    let output = run_java_runtime_harness(
        "runtime-connect-cancellation",
        "ConnectCancellationHarness.java",
        include_str!("../../../test-support/ConnectCancellationHarness.java"),
        &program,
    );
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    assert_eq!(
        String::from_utf8_lossy(&output.stdout),
        "connect cancellation remained primary\n"
    );
}

#[test]
fn jvm_runtime_does_not_classify_runtime_failure_text_as_cancellation_when_java_is_available() {
    if jdk_is_unavailable() {
        return;
    }
    let ir = lower_to_ir("pub fn main() -> ()\n  ()\nend\n");
    let program = generate_classfiles_with_entry(&ir, "main");
    let output = run_java_runtime_harness(
        "runtime-cancellation-identity",
        "CancellationIdentityHarness.java",
        include_str!("../../../test-support/CancellationIdentityHarness.java"),
        &program,
    );
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    assert_eq!(
        String::from_utf8_lossy(&output.stdout),
        "runtime failure identity remained primary\n"
    );
}

#[test]
fn jvm_runtime_cancellable_wait_preserves_host_interruption_when_java_is_available() {
    if jdk_is_unavailable() {
        return;
    }
    let ir = lower_to_ir("pub fn main() -> ()\n  ()\nend\n");
    let program = generate_classfiles_with_entry(&ir, "main");
    let output = run_java_runtime_harness(
        "runtime-cancellable-wait-interruption",
        "CancellableWaitInterruptionHarness.java",
        include_str!("../../../test-support/CancellableWaitInterruptionHarness.java"),
        &program,
    );
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    assert_eq!(
        String::from_utf8_lossy(&output.stdout),
        "cancellable wait preserved host interruption state\n"
    );
}

#[test]
fn jvm_runtime_concurrent_cancellation_preserves_cleanup_before_join_when_java_is_available() {
    if jdk_is_unavailable() {
        return;
    }
    let ir = lower_to_ir(include_str!("../../../test-support/join_blocking.veln"));
    let program = generate_classfiles_with_entry(&ir, "main");
    let output = run_java_runtime_harness(
        "runtime-join-cleanup-blocking",
        "JoinBlockingHarness.java",
        include_str!("../../../test-support/JoinBlockingHarness.java"),
        &program,
    );
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    assert_eq!(
        String::from_utf8_lossy(&output.stdout),
        "concurrent cancellation preserved cleanup completion ordering\n"
    );
}

#[test]
fn jvm_runtime_join_boundaries_preserve_values_and_typed_errors_without_closing_when_java_is_available()
 {
    if jdk_is_unavailable() {
        return;
    }
    let ir = lower_with_standard_modules_to_ir(include_str!(
        "../../../test-support/join_returned_value.veln"
    ));
    let program = generate_classfiles_with_entry(&ir, "main");
    let output = run_java_runtime_harness(
        "runtime-join-returned-value",
        "JoinReturnedValueHarness.java",
        include_str!("../../../test-support/JoinReturnedValueHarness.java"),
        &program,
    );
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    assert_eq!(
        String::from_utf8_lossy(&output.stdout),
        "both join boundaries preserved returned values and typed errors without closing resources\n"
    );
}

#[test]
fn jvm_runtime_cleanup_diagnostics_aggregate_nested_failures_linearly_when_java_is_available() {
    if jdk_is_unavailable() {
        return;
    }
    let ir = lower_to_ir("pub fn main() -> ()\n  ()\nend\n");
    let program = generate_classfiles_with_entry(&ir, "main");
    let output = run_java_runtime_harness(
        "runtime-cleanup-diagnostic-growth",
        "CleanupDiagnosticGrowthHarness.java",
        include_str!("../../../test-support/CleanupDiagnosticGrowthHarness.java"),
        &program,
    );
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    assert_eq!(
        String::from_utf8_lossy(&output.stdout),
        "cleanup diagnostics aggregate nested failures linearly\n"
    );
}

#[test]
fn jvm_runtime_reports_receiver_list_timeout_result_outcomes_when_java_is_available() {
    if jdk_is_unavailable() {
        return;
    }

    let ir = lower_to_ir("pub fn main() -> ()\n  ()\nend\n");
    let program = generate_classfiles_with_entry(&ir, "main");
    let output = run_java_runtime_harness(
        "runtime-channel-select-many-timeout-result",
        "RuntimeChannelSelectManyTimeoutResultHarness.java",
        RUNTIME_CHANNEL_SELECT_MANY_TIMEOUT_RESULT_HARNESS,
        &program,
    );

    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    assert_eq!(
        String::from_utf8_lossy(&output.stdout),
        concat!(
            "Ok(Some({index=1, value=21}))\n",
            "Ok(None)\n",
            "Err(interrupted)\n",
            "Err(cancelled)\n",
            "Err(cancelled)\n",
        )
    );
}

#[test]
fn jvm_runtime_cancellation_capability_publication_and_validation_when_java_is_available() {
    if jdk_is_unavailable() {
        return;
    }
    let ir = lower_to_ir("pub fn main() -> ()\n  ()\nend\n");
    let program = generate_classfiles_with_entry(&ir, "main");
    let output = run_java_runtime_harness(
        "runtime-cancellation-capability",
        "CancellationCapabilityHarness.java",
        include_str!("../../../test-support/CancellationCapabilityHarness.java"),
        &program,
    );
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    assert_eq!(
        String::from_utf8_lossy(&output.stdout),
        "cancellation publication and host validation preserved\n"
    );
}
