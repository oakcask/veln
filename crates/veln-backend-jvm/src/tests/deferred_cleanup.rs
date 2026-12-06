use super::*;

#[test]
fn normal_completion_runs_registered_cleanup_once_in_reverse_order_with_snapshots() {
    let ir = lower_deferred_cleanup_foundation_to_ir(concat!(
        "pub fn main() -> () effects [stdio]\n",
        "  let captured = \"first\"\n",
        "  defer\n",
        "    stdio::println(captured)\n",
        "  end\n",
        "  let captured = \"shadowed\"\n",
        "  defer\n",
        "    stdio::println(\"second\")\n",
        "  end\n",
        "  defer\n",
        "    stdio::println(\"third\")\n",
        "  end\n",
        "  stdio::println(\"body\")\n",
        "end\n",
    ));
    let program = generate_classfiles_with_entry(&ir, "main");
    let Some(output) =
        run_jvm_program_when_java_is_available("deferred-cleanup-normal-order", &program, &[])
    else {
        return;
    };

    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    assert_eq!(
        String::from_utf8_lossy(&output.stdout),
        "body\nthird\nsecond\nfirst\n"
    );
}

#[test]
fn cleanup_failure_keeps_running_remaining_cleanups_and_preserves_first_failure() {
    let ir = lower_deferred_cleanup_foundation_to_ir(concat!(
        "pub fn main() -> () effects [stdio]\n",
        "  defer\n",
        "    stdio::println(\"remaining cleanup\")\n",
        "  end\n",
        "  defer\n",
        "    stdio::println(\"first cleanup\")\n",
        "    let invalid_count = 64\n",
        "    let ignored = 1 << invalid_count\n",
        "    ()\n",
        "  end\n",
        "  stdio::println(\"body\")\n",
        "end\n",
    ));
    let program = generate_classfiles_with_entry(&ir, "main");
    let Some(output) = run_jvm_program_when_java_is_available(
        "deferred-cleanup-first-cleanup-failure",
        &program,
        &[],
    ) else {
        return;
    };

    assert_eq!(output.status.code(), Some(1));
    assert_eq!(
        String::from_utf8_lossy(&output.stdout),
        "body\nfirst cleanup\nremaining cleanup\n"
    );
    assert!(
        String::from_utf8_lossy(&output.stderr)
            .starts_with("invalid shift count 64 for operator `<<`")
    );
}

#[test]
fn existing_runtime_failure_stays_primary_with_ordered_cleanup_failures() {
    let ir = lower_deferred_cleanup_foundation_to_ir(concat!(
        "pub fn main() -> () effects [stdio]\n",
        "  defer\n",
        "    stdio::println(\"second cleanup\")\n",
        "    let invalid_count = 65\n",
        "    let ignored = 1 << invalid_count\n",
        "    ()\n",
        "  end\n",
        "  defer\n",
        "    stdio::println(\"first cleanup\")\n",
        "    let invalid_count = 64\n",
        "    let ignored = 1 << invalid_count\n",
        "    ()\n",
        "  end\n",
        "  let invalid_count = 66\n",
        "  let ignored = 1 << invalid_count\n",
        "  ()\n",
        "end\n",
    ));
    let program = generate_classfiles_with_entry(&ir, "main");
    let Some(output) = run_jvm_program_when_java_is_available(
        "deferred-cleanup-existing-runtime-failure",
        &program,
        &[],
    ) else {
        return;
    };

    assert_eq!(output.status.code(), Some(1));
    assert_eq!(
        String::from_utf8_lossy(&output.stdout),
        "first cleanup\nsecond cleanup\n"
    );
    assert_eq!(
        String::from_utf8_lossy(&output.stderr),
        concat!(
            "invalid shift count 66 for operator `<<`; expected a value between 0 and 63\n",
            "related cleanup failure: invalid shift count 64 for operator `<<`; expected a value between 0 and 63\n",
            "related cleanup failure: invalid shift count 65 for operator `<<`; expected a value between 0 and 63\n",
        )
    );
}

#[test]
fn existing_contract_failure_stays_primary_with_cleanup_failure_related() {
    let ir = lower_deferred_cleanup_foundation_to_ir(concat!(
        "fn reject(value: Bool) -> ()\n",
        "require value\n",
        "  ()\n",
        "end\n",
        "pub fn main() -> () effects [stdio]\n",
        "  defer\n",
        "    stdio::println(\"cleanup\")\n",
        "    let invalid_count = 64\n",
        "    let ignored = 1 << invalid_count\n",
        "    ()\n",
        "  end\n",
        "  reject(false)\n",
        "end\n",
    ));
    let program = generate_classfiles_with_entry(&ir, "main");
    let Some(output) = run_jvm_program_when_java_is_available(
        "deferred-cleanup-existing-contract-failure-related",
        &program,
        &[],
    ) else {
        return;
    };

    assert_eq!(output.status.code(), Some(1));
    assert_eq!(String::from_utf8_lossy(&output.stdout), "cleanup\n");
    let stderr = String::from_utf8_lossy(&output.stderr);
    let primary = stderr
        .find("contract failure: require `value` in `reject` blame caller")
        .expect("contract failure should remain visible");
    let related = stderr
        .find("related cleanup failure: invalid shift count 64 for operator `<<`; expected a value between 0 and 63")
        .expect("cleanup failure should be related");
    assert!(primary < related, "{stderr}");
}

#[test]
fn nested_cleanup_failures_are_reported_once_with_linear_growth() {
    let ir = lower_deferred_cleanup_foundation_to_ir(concat!(
        "fn fail_at(count: Int) -> ()\n",
        "  let ignored = 1 << count\n",
        "  ()\n",
        "end\n",
        "fn fail_nested(depth: Int) -> ()\n",
        "  defer\n",
        "    if depth > 0\n",
        "      fail_nested(depth - 1)\n",
        "    else\n",
        "      fail_at(64)\n",
        "    end\n",
        "  end\n",
        "  fail_at(65 + depth)\n",
        "end\n",
        "pub fn main() -> ()\n",
        "  fail_nested(24)\n",
        "end\n",
    ));
    let program = generate_classfiles_with_entry(&ir, "main");
    let Some(output) = run_jvm_program_when_java_is_available(
        "deferred-cleanup-nested-failure-linear-growth",
        &program,
        &[],
    ) else {
        return;
    };

    assert_eq!(output.status.code(), Some(1));
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert_eq!(stderr.lines().count(), 26, "{stderr}");
    for count in (64..=89).rev() {
        let message = format!("invalid shift count {count} for operator `<<`");
        assert_eq!(stderr.matches(&message).count(), 1, "{stderr}");
    }
}

#[test]
fn begin_cleanup_finishes_before_its_value_is_transferred() {
    let ir = lower_deferred_cleanup_foundation_to_ir(concat!(
        "pub fn main() -> () effects [stdio]\n",
        "  let value = begin\n",
        "    defer\n",
        "      stdio::println(\"cleanup\")\n",
        "    end\n",
        "    \"value\"\n",
        "  end\n",
        "  stdio::println(value)\n",
        "end\n",
    ));
    let program = generate_classfiles_with_entry(&ir, "main");
    let Some(output) =
        run_jvm_program_when_java_is_available("deferred-cleanup-begin-value", &program, &[])
    else {
        return;
    };

    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    assert_eq!(String::from_utf8_lossy(&output.stdout), "cleanup\nvalue\n");
}

#[test]
fn acquisition_failure_before_registration_does_not_run_cleanup() {
    let ir = lower_deferred_cleanup_foundation_to_ir(concat!(
        "fn acquire() -> Result<Int, String>\n",
        "  Err(\"not acquired\")\n",
        "end\n",
        "pub fn main() -> Result<(), String> effects [stdio]\n",
        "  let resource = acquire()?\n",
        "  defer\n",
        "    stdio::println(int_to_string(resource))\n",
        "  end\n",
        "  Ok(())\n",
        "end\n",
    ));
    let program = generate_classfiles_with_entry(&ir, "main");
    let Some(output) = run_jvm_program_when_java_is_available(
        "deferred-cleanup-acquisition-failure",
        &program,
        &[],
    ) else {
        return;
    };

    assert_eq!(output.status.code(), Some(1));
    assert_eq!(String::from_utf8_lossy(&output.stdout), "");
    assert!(String::from_utf8_lossy(&output.stderr).contains("not acquired"));
}

mod cancellation;
mod codegen_limits;
mod paired_forms;
mod unwinding;
