use super::*;

#[test]
fn bytecode_backend_result_propagation_unwinds_registered_function_cleanups_only() {
    let ir = lower_deferred_cleanup_foundation_to_ir(concat!(
        "fn fail() -> Result<Int, String>\n",
        "  Err(\"function failure\")\n",
        "end\n",
        "fn worker() -> Result<(), String> effects [stdio]\n",
        "  let captured = \"captured before propagation\"\n",
        "  defer\n",
        "    stdio::println(captured)\n",
        "  end\n",
        "  let captured = \"shadowed before propagation\"\n",
        "  let value = fail()?\n",
        "  defer\n",
        "    stdio::println(\"registered too late\")\n",
        "  end\n",
        "  Ok(())\n",
        "end\n",
        "pub fn main() -> () effects [stdio]\n",
        "  match worker()\n",
        "    Ok(_) => stdio::println(\"unexpected success\")\n",
        "    Err(_) => stdio::println(\"caller observed error\")\n",
        "  end\n",
        "end\n",
    ));
    let program = generate_classfiles_with_entry(&ir, "main");
    let Some(output) = run_jvm_program_when_java_is_available(
        "deferred-cleanup-function-propagation",
        &program,
        &[],
    ) else {
        return;
    };

    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    assert_eq!(
        String::from_utf8_lossy(&output.stdout),
        "captured before propagation\ncaller observed error\n"
    );
}

#[test]
fn result_propagation_keeps_running_cleanups_after_cleanup_failure() {
    let ir = lower_deferred_cleanup_foundation_to_ir(concat!(
        "fn fail() -> Result<Int, String>\n",
        "  Err(\"body failure\")\n",
        "end\n",
        "pub fn main() -> Result<(), String> effects [stdio]\n",
        "  defer\n",
        "    stdio::println(\"remaining cleanup\")\n",
        "  end\n",
        "  defer\n",
        "    stdio::println(\"failing cleanup\")\n",
        "    let invalid_count = 64\n",
        "    let ignored = 1 << invalid_count\n",
        "    ()\n",
        "  end\n",
        "  let ignored = fail()?\n",
        "  Ok(())\n",
        "end\n",
    ));
    let program = generate_classfiles_with_entry(&ir, "main");
    let Some(output) = run_jvm_program_when_java_is_available(
        "deferred-cleanup-result-propagation-cleanup-failure",
        &program,
        &[],
    ) else {
        return;
    };

    assert_eq!(output.status.code(), Some(1));
    assert_eq!(
        String::from_utf8_lossy(&output.stdout),
        "failing cleanup\nremaining cleanup\n"
    );
    assert!(
        String::from_utf8_lossy(&output.stderr)
            .starts_with("invalid shift count 64 for operator `<<`")
    );
}

#[test]
fn function_return_runs_cleanup_before_ensure_contract() {
    let ir = lower_deferred_cleanup_foundation_to_ir(concat!(
        "fn worker() -> output: Int effects [stdio]\n",
        "ensure output > 0\n",
        "  defer\n",
        "    stdio::println(\"cleanup before ensure\")\n",
        "  end\n",
        "  0\n",
        "end\n",
        "pub fn main() -> () effects [stdio]\n",
        "  let ignored = worker()\n",
        "  ()\n",
        "end\n",
    ));
    let program = generate_classfiles_with_entry(&ir, "main");
    let Some(output) = run_jvm_program_when_java_is_available(
        "deferred-cleanup-return-before-ensure",
        &program,
        &[],
    ) else {
        return;
    };

    assert_eq!(output.status.code(), Some(1));
    assert_eq!(
        String::from_utf8_lossy(&output.stdout),
        "cleanup before ensure\n"
    );
    assert!(
        String::from_utf8_lossy(&output.stderr)
            .contains("contract failure: ensure `output > 0` in `worker` blame implementation")
    );
}

#[test]
fn bytecode_backend_result_propagation_unwinds_nested_regions_inside_out_in_reverse_order() {
    let ir = lower_deferred_cleanup_foundation_to_ir(concat!(
        "fn fail() -> Result<Int, String>\n",
        "  Err(\"nested failure\")\n",
        "end\n",
        "pub fn main() -> Result<(), String> effects [stdio]\n",
        "  let captured = \"outer captured\"\n",
        "  defer\n",
        "    stdio::println(captured)\n",
        "  end\n",
        "  defer\n",
        "    stdio::println(\"outer second\")\n",
        "  end\n",
        "  let captured = \"outer shadowed\"\n",
        "  let value = begin\n",
        "    let inner_captured = \"inner captured\"\n",
        "    defer\n",
        "      stdio::println(inner_captured)\n",
        "    end\n",
        "    defer\n",
        "      stdio::println(\"inner second\")\n",
        "    end\n",
        "    let inner_captured = \"inner shadowed\"\n",
        "    let ignored = fail()?\n",
        "    defer\n",
        "      stdio::println(\"registered too late\")\n",
        "    end\n",
        "    ()\n",
        "  end\n",
        "  Ok(())\n",
        "end\n",
    ));
    let program = generate_classfiles_with_entry(&ir, "main");
    let Some(output) = run_jvm_program_when_java_is_available(
        "deferred-cleanup-nested-propagation",
        &program,
        &[],
    ) else {
        return;
    };

    assert_eq!(output.status.code(), Some(1));
    assert_eq!(
        String::from_utf8_lossy(&output.stdout),
        "inner second\ninner captured\nouter second\nouter captured\n"
    );
    assert!(String::from_utf8_lossy(&output.stderr).contains("nested failure"));
}

#[test]
fn unwind_result_slot_does_not_overwrite_a_later_cleanup_capture() {
    let ir = lower_deferred_cleanup_foundation_to_ir(concat!(
        "fn succeed() -> Result<Int, String>\n",
        "  Ok(41)\n",
        "end\n",
        "fn fail() -> Result<Int, String>\n",
        "  Err(\"expected failure\")\n",
        "end\n",
        "pub fn main() -> Result<(), String> effects [stdio]\n",
        "  let value = begin\n",
        "    let succeeded = succeed()?\n",
        "    succeeded + 1\n",
        "  end\n",
        "  defer\n",
        "    stdio::println(int_to_string(value))\n",
        "  end\n",
        "  let ignored = fail()?\n",
        "  Ok(())\n",
        "end\n",
    ));
    let program = generate_classfiles_with_entry(&ir, "main");
    let Some(output) = run_jvm_program_when_java_is_available(
        "deferred-cleanup-unwind-result-slot",
        &program,
        &[],
    ) else {
        return;
    };

    assert_eq!(output.status.code(), Some(1));
    assert_eq!(String::from_utf8_lossy(&output.stdout), "42\n");
    assert!(String::from_utf8_lossy(&output.stderr).contains("expected failure"));
}

#[test]
fn result_propagation_restores_inner_handler_before_outer_cleanup() {
    let ir = lower_deferred_cleanup_foundation_to_ir(concat!(
        include_str!("../../../test-support/cleanup_probe.veln"),
        "fn fail() -> Result<(), String>\n",
        "  Err(\"expected\")\n",
        "end\n",
        "fn worker() -> Result<(), String> effects [CleanupProbe, stdio]\n",
        "  defer stdio::println(perform CleanupProbe::owner())\n",
        "  let ignored = handle fail()? with cleanup_probe(\"inner\")\n",
        "  Ok(())\n",
        "end\n",
        "pub fn main() -> () effects [stdio]\n",
        "  let result = handle worker() with cleanup_probe(\"outer\")\n",
        "  match result\n",
        "    Ok(_) => stdio::println(\"unexpected success\")\n",
        "    Err(_) => stdio::println(\"caller observed error\")\n",
        "  end\n",
        "end\n",
    ));
    let program = generate_classfiles_with_entry(&ir, "main");
    let Some(output) = run_jvm_program_when_java_is_available(
        "deferred-cleanup-handler-unwind-order",
        &program,
        &[],
    ) else {
        return;
    };

    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    assert_eq!(
        String::from_utf8_lossy(&output.stdout),
        "outer\ncaller observed error\n"
    );
}

#[test]
fn normal_completion_unwinds_cleanup_and_handler_frames_in_lexical_order() {
    let ir = lower_deferred_cleanup_foundation_to_ir(concat!(
        include_str!("../../../test-support/cleanup_probe.veln"),
        "fn worker() -> () effects [CleanupProbe, stdio]\n",
        "  defer stdio::println(perform CleanupProbe::owner())\n",
        "  handle begin\n",
        "    defer stdio::println(perform CleanupProbe::owner())\n",
        "    ()\n",
        "  end with cleanup_probe(\"inner\")\n",
        "  ()\n",
        "end\n",
        "pub fn main() -> () effects [stdio]\n",
        "  handle worker() with cleanup_probe(\"outer\")\n",
        "end\n",
    ));
    let program = generate_classfiles_with_entry(&ir, "main");
    let Some(output) = run_jvm_program_when_java_is_available(
        "deferred-cleanup-normal-handler-unwind-order",
        &program,
        &[],
    ) else {
        return;
    };

    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    assert_eq!(String::from_utf8_lossy(&output.stdout), "inner\nouter\n");
}

#[test]
fn result_propagation_clears_expression_operands_before_shared_cleanup() {
    let ir = lower_deferred_cleanup_foundation_to_ir(concat!(
        "fn succeed(value: Int) -> Result<Int, String>\n",
        "  Ok(value)\n",
        "end\n",
        "fn fail() -> Result<Int, String>\n",
        "  Err(\"expected failure\")\n",
        "end\n",
        "fn worker() -> Result<(), String> effects [stdio]\n",
        "  defer\n",
        "    stdio::println(\"cleanup\")\n",
        "  end\n",
        "  let first = succeed(succeed(1)? + 2)\n",
        "  let second = succeed(3)? + fail()?\n",
        "  Ok(())\n",
        "end\n",
        "pub fn main() -> () effects [stdio]\n",
        "  match worker()\n",
        "    Ok(_) => stdio::println(\"unexpected success\")\n",
        "    Err(_) => stdio::println(\"caller observed error\")\n",
        "  end\n",
        "end\n",
    ));
    let program = generate_classfiles_with_entry(&ir, "main");
    let Some(output) = run_jvm_program_when_java_is_available(
        "deferred-cleanup-expression-operands",
        &program,
        &[],
    ) else {
        return;
    };

    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    assert_eq!(
        String::from_utf8_lossy(&output.stdout),
        "cleanup\ncaller observed error\n"
    );
}

#[test]
fn bytecode_backend_contract_failure_unwinds_nested_regions_inside_out_with_snapshots() {
    let ir = lower_deferred_cleanup_foundation_to_ir(concat!(
        "fn reject(value: Bool) -> ()\n",
        "require value\n",
        "  ()\n",
        "end\n",
        "pub fn main() -> () effects [stdio]\n",
        "  let captured = \"outer captured\"\n",
        "  defer\n",
        "    stdio::println(captured)\n",
        "  end\n",
        "  defer\n",
        "    stdio::println(\"outer second\")\n",
        "  end\n",
        "  let captured = \"outer shadowed\"\n",
        "  begin\n",
        "    let inner_captured = \"inner captured\"\n",
        "    defer\n",
        "      stdio::println(inner_captured)\n",
        "    end\n",
        "    defer\n",
        "      stdio::println(\"inner second\")\n",
        "    end\n",
        "    let inner_captured = \"inner shadowed\"\n",
        "    reject(false)\n",
        "    defer\n",
        "      stdio::println(\"registered too late\")\n",
        "    end\n",
        "    ()\n",
        "  end\n",
        "end\n",
    ));
    let program = generate_classfiles_with_entry(&ir, "main");
    let Some(output) =
        run_jvm_program_when_java_is_available("deferred-cleanup-contract-failure", &program, &[])
    else {
        return;
    };

    assert_eq!(output.status.code(), Some(1));
    assert_eq!(
        String::from_utf8_lossy(&output.stdout),
        "inner second\ninner captured\nouter second\nouter captured\n"
    );
    assert!(
        String::from_utf8_lossy(&output.stderr)
            .contains("contract failure: require `value` in `reject` blame caller")
    );
}

#[test]
fn bytecode_backend_runtime_failure_unwinds_cleanup_and_handler_frames_in_lexical_order() {
    let ir = lower_deferred_cleanup_foundation_to_ir(concat!(
        include_str!("../../../test-support/cleanup_probe.veln"),
        "fn worker() -> () effects [CleanupProbe, stdio]\n",
        "  defer stdio::println(perform CleanupProbe::owner())\n",
        "  let ignored = handle begin\n",
        "    defer stdio::println(perform CleanupProbe::owner())\n",
        "    let invalid_count = 64\n",
        "    1 << invalid_count\n",
        "  end with cleanup_probe(\"inner\")\n",
        "  ()\n",
        "end\n",
        "pub fn main() -> () effects [stdio]\n",
        "  handle worker() with cleanup_probe(\"outer\")\n",
        "end\n",
    ));
    let program = generate_classfiles_with_entry(&ir, "main");
    let Some(output) =
        run_jvm_program_when_java_is_available("deferred-cleanup-runtime-failure", &program, &[])
    else {
        return;
    };

    assert_eq!(output.status.code(), Some(1));
    assert_eq!(String::from_utf8_lossy(&output.stdout), "inner\nouter\n");
    assert!(
        String::from_utf8_lossy(&output.stderr)
            .contains("invalid shift count 64 for operator `<<`")
    );
}
