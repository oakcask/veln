use super::*;

fn lower_with_host_effects(text: String) -> TypedProgram {
    let source = SourceFile::new("main.veln", text);
    let parsed = parse(&source);
    assert!(parsed.diagnostics.is_empty(), "{:#?}", parsed.diagnostics);
    let mut module = lower_surface_ast_with_module_identity(
        &parsed.tree,
        "main".to_string(),
        source.span(TextRange::at(0)),
    );
    let host = SourceFile::new(
        "host_effects.veln",
        include_str!("../../../veln-stdlib/veln/host_effects.veln"),
    );
    let parsed = parse(&host);
    assert!(parsed.diagnostics.is_empty(), "{:#?}", parsed.diagnostics);
    let host_module = veln_ast::lower_surface_ast_with_package_module_identity(
        &parsed.tree,
        "std".to_string(),
        "host_effects".to_string(),
        host.span(TextRange::at(0)),
    );
    module.effects.extend(host_module.effects);
    let lowered = lower_checked_surface_module(&module);
    assert!(
        lowered.diagnostics.is_empty(),
        "{:#?}",
        lowered
            .diagnostics
            .iter()
            .map(|diagnostic| (&diagnostic.message, &diagnostic.span))
            .collect::<Vec<_>>()
    );
    lowered.ir.expect("clock fixture should lower")
}

pub(super) fn lower_with_clock(text: &str) -> TypedProgram {
    lower_with_host_effects(format!(
        "{}\n{text}",
        include_str!("../../test-support/clock.veln")
    ))
}

pub(super) fn lower_with_network_facade(text: &str) -> TypedProgram {
    lower_network_facade_entry_to_ir(text, "main")
}

fn lower_multiple_handler_cleanup_entry(entry: &str) -> TypedProgram {
    let analysis = analyze_project(
        Project {
            root: std::path::PathBuf::new(),
            files: vec![
                SourceFile::new(
                    "main_test.veln",
                    include_str!(
                        "../../../../examples/specification/test/multiple-handler-cleanup-failure-precedence/main_test.veln"
                    ),
                ),
                SourceFile::new(
                    "fixture_effects.veln",
                    include_str!(
                        "../../../../examples/specification/test/multiple-handler-cleanup-failure-precedence/fixture_effects.veln"
                    ),
                ),
            ],
            manifest: None,
        },
        DoctestMode::Exclude,
    );
    let diagnostics = analysis.checked_diagnostics();
    assert!(diagnostics.is_empty(), "{diagnostics:#?}");
    let lowered = analysis
        .lower_reachable_entry(entry, FunctionKind::Function)
        .lowered;
    assert!(lowered.diagnostics.is_empty(), "{:#?}", lowered.diagnostics);
    lowered.ir.expect("cleanup fixture entry should lower")
}

fn run_multiple_handler_cleanup_entry(entry: &str) -> Option<std::process::Output> {
    let ir = lower_multiple_handler_cleanup_entry(entry);
    let program = generate_classfiles_with_entry(&ir, entry);
    run_jvm_program_when_java_is_available(entry, &program, &[])
}

fn lower_multiple_handler_child_cancellation_entry(entry: &str) -> TypedProgram {
    let analysis = analyze_project(
        Project {
            root: std::path::PathBuf::new(),
            files: vec![
                SourceFile::new(
                    "main_test.veln",
                    include_str!(
                        "../../../../examples/specification/test/multiple-handler-child-cancellation-restoration/main_test.veln"
                    ),
                ),
                SourceFile::new(
                    "fixture_effects.veln",
                    include_str!(
                        "../../../../examples/specification/test/multiple-handler-child-cancellation-restoration/fixture_effects.veln"
                    ),
                ),
            ],
            manifest: None,
        },
        DoctestMode::Exclude,
    );
    let diagnostics = analysis.checked_diagnostics();
    assert!(diagnostics.is_empty(), "{diagnostics:#?}");
    let lowered = analysis
        .lower_reachable_entry(entry, FunctionKind::Function)
        .lowered;
    assert!(lowered.diagnostics.is_empty(), "{:#?}", lowered.diagnostics);
    lowered
        .ir
        .expect("child cancellation fixture entry should lower")
}

fn run_multiple_handler_child_cancellation_entry(entry: &str) -> Option<std::process::Output> {
    let ir = lower_multiple_handler_child_cancellation_entry(entry);
    let program = generate_classfiles_with_entry(&ir, entry);
    run_jvm_program_when_java_is_available(entry, &program, &[])
}

fn assert_ordered_fragments(text: &str, fragments: &[&str]) {
    let mut remaining = text;
    for fragment in fragments {
        let index = remaining
            .find(fragment)
            .unwrap_or_else(|| panic!("missing ordered fragment {fragment:?} in {text:?}"));
        remaining = &remaining[index + fragment.len()..];
    }
}

fn assert_successful_body_cleanup_projection(
    flat_success: &std::process::Output,
    nested_success: &std::process::Output,
) {
    assert_eq!(flat_success.status.code(), Some(1));
    assert_eq!(nested_success.status.code(), Some(1));
    assert_eq!(flat_success.stdout, nested_success.stdout);
    assert_eq!(flat_success.stderr, nested_success.stderr);
    assert_eq!(
        String::from_utf8_lossy(&flat_success.stdout),
        concat!(
            "inner\n",
            "inner-1 cleanup\ninner-1 cleanup\ninner-1 cleanup\n",
            "middle-2 cleanup\nmiddle-1 cleanup\n",
            "middle-2 cleanup\nmiddle-1 cleanup\n",
            "middle-2 cleanup\nmiddle-1 cleanup\n",
            "outer-3 cleanup\nouter-2 cleanup\nouter-1 cleanup\n",
            "outer-3 cleanup\nouter-2 cleanup\nouter-1 cleanup\n",
            "outer-3 cleanup\nouter-2 cleanup\nouter-1 cleanup\n",
            "ambient\n",
        )
    );
    let success_stderr = String::from_utf8_lossy(&flat_success.stderr);
    assert!(success_stderr.starts_with(
        "network system cleanup could not confirm closure of 1 resource(s) with 0 producer(s) still active\n"
    ));
    assert_eq!(
        success_stderr.matches("related cleanup failure:").count(),
        2
    );
    assert_ordered_fragments(
        &success_stderr,
        &[
            "related cleanup failure: network system cleanup could not confirm closure of 2 resource(s) with 0 producer(s) still active",
            "related cleanup failure: network system cleanup could not confirm closure of 3 resource(s) with 0 producer(s) still active",
        ],
    );
}

fn assert_contract_body_cleanup_projection(
    flat_contract: &std::process::Output,
    nested_contract: &std::process::Output,
) {
    assert_eq!(flat_contract.status.code(), Some(1));
    assert_eq!(nested_contract.status.code(), Some(1));
    assert_eq!(flat_contract.stdout, nested_contract.stdout);
    assert_eq!(flat_contract.stderr, nested_contract.stderr);
    assert_eq!(
        String::from_utf8_lossy(&flat_contract.stdout),
        concat!(
            "inner-1 cleanup\ninner-1 cleanup\ninner-1 cleanup\n",
            "middle-2 cleanup\nmiddle-1 cleanup\n",
            "middle-2 cleanup\nmiddle-1 cleanup\n",
            "middle-2 cleanup\nmiddle-1 cleanup\n",
            "outer-3 cleanup\nouter-2 cleanup\nouter-1 cleanup\n",
            "outer-3 cleanup\nouter-2 cleanup\nouter-1 cleanup\n",
            "outer-3 cleanup\nouter-2 cleanup\nouter-1 cleanup\n",
            "ambient\n",
        )
    );
    let contract_stderr = String::from_utf8_lossy(&flat_contract.stderr);
    assert!(
        contract_stderr
            .starts_with("contract failure: require `false` in `contract_body` blame caller")
    );
    assert_eq!(
        contract_stderr.matches("related cleanup failure:").count(),
        3
    );
    assert_ordered_fragments(
        &contract_stderr,
        &[
            "related cleanup failure: network system cleanup could not confirm closure of 1 resource(s) with 0 producer(s) still active",
            "related cleanup failure: network system cleanup could not confirm closure of 2 resource(s) with 0 producer(s) still active",
            "related cleanup failure: network system cleanup could not confirm closure of 3 resource(s) with 0 producer(s) still active",
        ],
    );
}

#[test]
fn multiple_handler_cleanup_failures_match_nested_oracles() {
    let Some(flat_success) = run_multiple_handler_cleanup_entry("run_flat_success") else {
        return;
    };
    let nested_success = run_multiple_handler_cleanup_entry("run_nested_success")
        .expect("Java availability was established");
    let flat_contract = run_multiple_handler_cleanup_entry("run_flat_contract")
        .expect("Java availability was established");
    let nested_contract = run_multiple_handler_cleanup_entry("run_nested_contract")
        .expect("Java availability was established");

    assert_successful_body_cleanup_projection(&flat_success, &nested_success);
    assert_contract_body_cleanup_projection(&flat_contract, &nested_contract);
}

#[test]
fn multiple_handler_child_cancellation_matches_nested_oracle() {
    let Some(flat) = run_multiple_handler_child_cancellation_entry("run_flat") else {
        return;
    };
    let nested = run_multiple_handler_child_cancellation_entry("run_nested")
        .expect("Java availability was established");

    assert!(
        flat.status.success(),
        "{}",
        String::from_utf8_lossy(&flat.stderr)
    );
    assert!(
        nested.status.success(),
        "{}",
        String::from_utf8_lossy(&nested.stderr)
    );
    assert_eq!(flat.stdout, nested.stdout);
    assert_eq!(flat.stderr, nested.stderr);
    assert_eq!(
        String::from_utf8_lossy(&flat.stdout),
        concat!(
            "outer context\n",
            "ambient\n",
            "inner context\n",
            "outer\n",
            "child inherited outer outer frame\n",
            "child inherited inner inner frame\n",
            "child inherited selected inner\n",
            "child local cleanup child local\n",
            "child outer cleanup outer outer frame\n",
            "child outer cleanup inner inner frame\n",
            "child outer cleanup selected inner\n",
            "join cancelled\n",
            "parent inner\n",
            "after ambient\n",
        )
    );
    assert!(flat.stderr.is_empty());
}

#[test]
fn child_task_inherits_shadowed_outer_handler_frame_in_order() {
    if Command::new("java").arg("-version").output().is_err()
        || Command::new("javac").arg("-version").output().is_err()
    {
        return;
    }
    let ir = lower_to_ir("pub fn main() -> ()\n  ()\nend\n");
    let program = generate_classfiles_with_entry(&ir, "main");
    let root = temp_dir("child-handler-inheritance");
    write_jvm_program(&root, &program);
    fs::write(
        root.join("ChildHandlerInheritanceHarness.java"),
        include_str!("../../test-support/ChildHandlerInheritanceHarness.java"),
    )
    .expect("child handler inheritance harness should be written");
    let compiled = Command::new("javac")
        .arg("ChildHandlerInheritanceHarness.java")
        .current_dir(&root)
        .output()
        .expect("javac should run");
    assert!(
        compiled.status.success(),
        "{}",
        String::from_utf8_lossy(&compiled.stderr)
    );
    let output = Command::new("java")
        .args(["-cp", ".", "ChildHandlerInheritanceHarness"])
        .current_dir(&root)
        .output()
        .expect("child handler inheritance harness should run");
    let _ = fs::remove_dir_all(root);
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
}

#[test]
fn wall_clock_values_are_normalized_and_may_move_backwards() {
    let ir = lower_with_clock(
        r#"
fn emit(value: WallTime) -> () effects [stdio]
    stdio::println(int_to_string(value.unix_seconds))
    stdio::println(int_to_string(value.nanosecond))
end
fn observe_backwards_clock() -> String effects [time]
    let first = time::wall_time()
    let second = time::wall_time()
    if first.unix_seconds == 2 and first.nanosecond == 0 and second.unix_seconds == 1 and second.nanosecond == 0
        "backwards"
    else
        "unexpected"
    end
end
pub fn main() -> () effects [time, concurrency, stdio]
    emit(handle time::wall_time() with wall_clock(0, 0))
    emit(handle time::wall_time() with wall_clock(0, -1))
    emit(handle time::wall_time() with wall_clock(0, 1000000000))
    let state = channel::bounded<Int>(1)
    let _ = channel::send(state.tx, 2)
    stdio::println(handle observe_backwards_clock() with backwards_wall_clock(state))
end
"#,
    );
    let program = generate_classfiles_with_entry(&ir, "main");
    let paths = program
        .classes
        .iter()
        .map(|class| class.path.as_str())
        .collect::<Vec<_>>();
    assert_eq!(
        paths.len(),
        paths
            .iter()
            .copied()
            .collect::<std::collections::BTreeSet<_>>()
            .len(),
        "duplicate JVM class paths: {paths:#?}"
    );
    let Some(output) = run_jvm_program_when_java_is_available("wall-clock-values", &program, &[])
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
        "0\n0\n-1\n999999999\n1\n0\nbackwards\n"
    );
}

#[test]
fn unhandled_wall_clock_reads_the_real_host_clock() {
    let ir = lower_with_clock(
        r#"
pub fn main() -> () effects [time, stdio]
    let value = time::wall_time()
    stdio::println(if value.nanosecond >= 0 and value.nanosecond < 1000000000
        "host wall clock normalized"
    else
        "invalid host wall clock"
    end)
end
"#,
    );
    let program = generate_classfiles_with_entry(&ir, "main");
    let Some(output) = run_jvm_program_when_java_is_available("host-wall-clock", &program, &[])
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
        "host wall clock normalized\n"
    );
}

#[test]
fn injected_clock_restores_host_default_after_exception() {
    if Command::new("java").arg("-version").output().is_err()
        || Command::new("javac").arg("-version").output().is_err()
    {
        return;
    }
    let ir = lower_with_clock(
        r#"
fn fail() -> () effects [time]
    handle time::timeout_ms(0) with failing_clock("sleep", "injected clock failure")
end
pub fn main() -> () effects [time]
    handle fail() with fixed_clock(11)
end
"#,
    );
    let program = generate_classfiles_with_entry(&ir, "main");
    let root = temp_dir("clock-exception-restoration");
    write_jvm_program(&root, &program);
    fs::write(
        root.join("ClockExceptionHarness.java"),
        include_str!("../../test-support/ClockExceptionHarness.java"),
    )
    .expect("exception catcher should be written");
    let compiled = Command::new("javac")
        .arg("ClockExceptionHarness.java")
        .current_dir(&root)
        .output()
        .expect("javac should run");
    assert!(
        compiled.status.success(),
        "{}",
        String::from_utf8_lossy(&compiled.stderr)
    );
    let output = Command::new("java")
        .args(["-cp", ".", "ClockExceptionHarness"])
        .current_dir(&root)
        .output()
        .expect("exception catcher should run");
    let _ = fs::remove_dir_all(root);
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    assert_eq!(
        String::from_utf8_lossy(&output.stdout),
        "exceptional clock scopes restored\n"
    );
}

#[test]
fn injected_clock_restores_nested_and_propagating_scopes() {
    let ir = lower_with_clock(
        r#"
fn fail() -> Result<Int, String> effects [time]
    let observed = time::monotonic_ms()
    let error: Result<(), String> = Err("expected")
    let _ = handle error? with fixed_clock(55)
    Ok(observed)
end
fn nested() -> () effects [time, stdio]
    stdio::println(int_to_string(time::monotonic_ms()))
    let inner = handle time::monotonic_ms() with fixed_clock(22)
    stdio::println(int_to_string(inner))
    let failed = handle fail() with fixed_clock(33)
    match failed
        Err(message) => stdio::println(message)
        Ok(_) => stdio::println("unexpected success")
    end
    stdio::println(int_to_string(time::monotonic_ms()))
end
pub fn main() -> () effects [time, stdio]
    handle nested() with fixed_clock(11)
    let fresh = handle time::monotonic_ms() with fixed_clock(44)
    stdio::println(int_to_string(fresh))
end
"#,
    );
    let program = generate_classfiles_with_entry(&ir, "main");
    let Some(output) = run_jvm_program_when_java_is_available("clock-restoration", &program, &[])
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
        "11\n22\nexpected\n11\n44\n"
    );
}

#[test]
fn injected_clock_is_inherited_by_tasks_and_isolated_between_scopes() {
    let ir = lower_with_clock(
        r#"
fn read_clock(gate: Receiver<Int>) -> Int effects [time, concurrency]
    let _ = channel::recv(gate)
    let inner = handle time::monotonic_ms() with fixed_clock(99)
    time::monotonic_ms() + inner
end
fn read_without_argument() -> Int effects [time]
    time::monotonic_ms()
end
pub fn main() -> Result<(), JoinError> effects [time, concurrency, stdio]
    let first_gate = channel::bounded<Int>(1)
    let second_gate = channel::bounded<Int>(1)
    let first = handle task::spawn_with(read_clock, first_gate.rx) with fixed_clock(11)
    let second = handle task::spawn_with(read_clock, second_gate.rx) with fixed_clock(22)
    let third = handle task::spawn(read_without_argument) with fixed_clock(33)
    let _ = channel::send(first_gate.tx, 0)
    let _ = channel::send(second_gate.tx, 0)
    stdio::println(int_to_string(task::join(first)?))
    stdio::println(int_to_string(task::join(second)?))
    stdio::println(int_to_string(task::join(third)?))
    Ok(())
end
"#,
    );
    let program = generate_classfiles_with_entry(&ir, "main");
    let Some(output) = run_jvm_program_when_java_is_available("clock-task-scopes", &program, &[])
    else {
        return;
    };
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    assert_eq!(String::from_utf8_lossy(&output.stdout), "110\n121\n33\n");
}

#[test]
fn injected_network_handles_retain_their_creating_scope() {
    let ir = lower_with_network_facade(
        r#"
fn read_count(result: Result<net::ReadOutcome, net::NetError>) -> Result<Int, String>
    match result
        Ok(net::Chunk(bytes)) => Ok(byte_count_to_int(byte_chunk_count(bytes)))
        Ok(net::End) => Ok(0)
        Err(_) => Err("retained network read failed")
    end
end
fn close_retained(stream: net::Stream) -> Result<(), String> effects [net::IO]
    match net::close_stream(stream)
        Ok(()) => Ok(())
        Err(_) => Err("retained network close failed")
    end
end
fn observe_retained_networks() -> Result<(), String> effects [net::IO, net, stdio]
    let first_chunk = byte_chunk_from_hex("01")?
    let second_chunk = byte_chunk_from_hex("0203")?
    let first = facade_expect_stream(handle net::connect(net::Address(net::Tcp4, "first", 1)) with fixed_network("first", first_chunk))?
    let second = facade_expect_stream(handle net::connect(net::Address(net::Tcp4, "second", 1)) with fixed_network("second", second_chunk))?
    stdio::println(int_to_string(read_count(handle net::read(first) with fixed_network("shadow", second_chunk))?))
    stdio::println(int_to_string(read_count(net::read(second))?))
    let first_peer = match net::peer_address(first)
        Ok(net::Endpoint(_, value)) => Ok(value)
        Err(_) => Err("retained first endpoint failed")
    end?
    let second_peer = match net::peer_address(second)
        Ok(net::Endpoint(_, value)) => Ok(value)
        Err(_) => Err("retained second endpoint failed")
    end?
    stdio::println(first_peer)
    stdio::println(second_peer)
    let _ = close_retained(first)?
    let _ = close_retained(second)?
    Ok(())
end
pub fn main() -> Result<(), String> effects [net, time, stdio]
    handle observe_retained_networks() with net::system()
end
"#,
    );
    let program = generate_classfiles_with_entry(&ir, "main");
    let Some(output) =
        run_jvm_program_when_java_is_available("network-retained-scopes", &program, &[])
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
        "1\n2\nfirst\nsecond\n"
    );
}

#[test]
fn standard_network_facade_forwards_value_operations_and_rejects_foreign_resources() {
    let ir = lower_with_network_facade(
        r#"
pub fn main() -> Result<(), String> effects [net, time]
    verify_network_facade()
end
"#,
    );
    let program = generate_classfiles_with_entry(&ir, "main");
    let Some(output) =
        run_jvm_program_when_java_is_available("standard-network-facade", &program, &[])
    else {
        return;
    };
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    assert_eq!(String::from_utf8_lossy(&output.stdout), "");
}

#[test]
fn standard_network_write_all_preserves_the_effect_boundary() {
    let ir = lower_with_network_facade(
        r#"
pub fn main() -> Result<(), String> effects [net, time, concurrency]
    verify_write_all()
end
"#,
    );
    let program = generate_classfiles_with_entry(&ir, "main");
    let Some(output) =
        run_jvm_program_when_java_is_available("standard-network-write-all", &program, &[])
    else {
        return;
    };
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    assert_eq!(String::from_utf8_lossy(&output.stdout), "");
}

#[test]
fn standard_network_owned_resources_preserve_host_dispatch() {
    let ir = lower_with_network_facade(
        r#"
pub fn main() -> Result<(), String> effects [net, time, concurrency]
    verify_owned_network_boundary()
end
"#,
    );
    let program = generate_classfiles_with_entry(&ir, "main");
    let Some(output) =
        run_jvm_program_when_java_is_available("network-owned-boundary", &program, &[])
    else {
        return;
    };
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    assert_eq!(String::from_utf8_lossy(&output.stdout), "");
}

#[test]
fn network_cleanup_failure_continues_generated_return_unwind() {
    let ir = lower_with_network_facade(include_str!(
        "../../test-support/network_cleanup_return_unwind.veln"
    ));
    let program = generate_classfiles_with_entry(&ir, "main");
    let Some(output) =
        run_jvm_program_when_java_is_available("network-cleanup-return-unwind", &program, &[])
    else {
        return;
    };

    assert_eq!(output.status.code(), Some(1));
    assert_eq!(
        String::from_utf8_lossy(&output.stdout),
        "inner close\ninner close\ninner close\nouter deferred\nouter close\nouter close\nouter close\n"
    );
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(stderr.starts_with("network system cleanup could not confirm closure"));
    assert_eq!(
        stderr
            .matches("related cleanup failure: network system cleanup could not confirm closure")
            .count(),
        1,
        "{stderr}"
    );
    assert!(!stderr.contains("propagated body failure"), "{stderr}");
}

#[test]
fn standard_network_write_all_handles_long_one_byte_progress_in_linear_ranges() {
    let byte_count = 512;
    let input = "a".repeat(byte_count);
    let ir = lower_with_network_facade(&format!(
        r#"
pub fn main() -> Result<(), String> effects [net, time, concurrency]
    verify_write_all_one_byte_progress(byte_chunk_from_visible_ascii_string("{input}")?, {byte_count})
end
"#,
    ));
    let program = generate_classfiles_with_entry(&ir, "main");
    let Some(output) = run_jvm_program_when_java_is_available(
        "standard-network-write-all-one-byte-progress",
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
    assert_eq!(String::from_utf8_lossy(&output.stdout), "");
}
