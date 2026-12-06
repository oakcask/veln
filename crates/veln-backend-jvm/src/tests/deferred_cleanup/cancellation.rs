use super::*;

#[test]
fn task_join_reports_cancellation_only_after_registered_cleanup_finishes() {
    let ir = lower_deferred_cleanup_foundation_to_ir(concat!(
        "fn worker(context: { ready : Sender<String>, body_gate : Receiver<String>, cleanup_started : Sender<String>, cleanup_gate : Receiver<String>, cleanup_finished : Sender<String> }) -> () effects [concurrency, stdio]\n",
        "  defer\n",
        "    let _ = channel::send(context.cleanup_started, \"started\")\n",
        "    let _ = channel::recv(context.cleanup_gate)\n",
        "    let _ = channel::send(context.cleanup_finished, \"cleanup finished\")\n",
        "  end\n",
        "  let _ = channel::send(context.ready, \"ready\")\n",
        "  let _ = channel::recv(context.body_gate)\n",
        "  stdio::println(\"unexpected continuation\")\n",
        "end\n",
        "pub fn main() -> () effects [concurrency, stdio]\n",
        "  let ready = channel::bounded<String>(1)\n",
        "  let body_gate = channel::bounded<String>(0)\n",
        "  let cleanup_started = channel::bounded<String>(1)\n",
        "  let cleanup_gate = channel::bounded<String>(0)\n",
        "  let cleanup_finished = channel::bounded<String>(1)\n",
        "  let worker = task::spawn_with<(), { ready : Sender<String>, body_gate : Receiver<String>, cleanup_started : Sender<String>, cleanup_gate : Receiver<String>, cleanup_finished : Sender<String> }>(worker, { ready: ready.tx, body_gate: body_gate.rx, cleanup_started: cleanup_started.tx, cleanup_gate: cleanup_gate.rx, cleanup_finished: cleanup_finished.tx })\n",
        "  let _ = channel::recv(ready.rx)\n",
        "  task::cancel(worker)\n",
        "  let _ = channel::recv(cleanup_started.rx)\n",
        "  let _ = channel::send(cleanup_gate.tx, \"release\")\n",
        "  match channel::recv(cleanup_finished.rx)\n",
        "    Some(message) => stdio::println(message)\n",
        "    None => stdio::println(\"cleanup did not finish\")\n",
        "  end\n",
        "  match task::join(worker)\n",
        "    Ok(_) => stdio::println(\"unexpected success\")\n",
        "    Err(error) => if task::join_error_is_cancelled(error)\n",
        "      stdio::println(\"cancelled\")\n",
        "    else\n",
        "      stdio::println(\"unexpected task error\")\n",
        "    end\n",
        "  end\n",
        "end\n",
    ));
    let program = generate_classfiles_with_entry(&ir, "main");
    let Some(output) =
        run_jvm_program_when_java_is_available("deferred-cleanup-task-cancellation", &program, &[])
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
        "cleanup finished\ncancelled\n"
    );
}

#[test]
fn task_cancellation_interrupts_pure_tail_recursive_computation_before_join() {
    let ir = lower_deferred_cleanup_foundation_to_ir(concat!(
        "fn spin(value: Int) -> ()\n",
        "  spin(value + 1)\n",
        "end\n",
        "fn worker(ready: Sender<String>) -> () effects [concurrency, stdio]\n",
        "  defer stdio::println(\"cleanup finished\")\n",
        "  let _ = channel::send(ready, \"ready\")\n",
        "  spin(0)\n",
        "end\n",
        "pub fn main() -> () effects [concurrency, stdio]\n",
        "  let ready = channel::bounded<String>(1)\n",
        "  let worker = task::spawn_with<(), Sender<String>>(worker, ready.tx)\n",
        "  let _ = channel::recv(ready.rx)\n",
        "  task::cancel(worker)\n",
        "  match task::join(worker)\n",
        "    Ok(_) => stdio::println(\"unexpected success\")\n",
        "    Err(_) => stdio::println(\"cancelled\")\n",
        "  end\n",
        "end\n",
    ));
    let program = generate_classfiles_with_entry(&ir, "main");
    let Some(output) = run_jvm_program_when_java_is_available(
        "deferred-cleanup-tail-recursion-cancellation",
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
        "cleanup finished\ncancelled\n"
    );
}

#[test]
fn task_cancellation_interrupts_cancellable_host_time_wait_before_join() {
    let ir = lower_deferred_cleanup_foundation_to_ir(concat!(
        "fn worker(ready: Sender<String>) -> () effects [concurrency, stdio, time]\n",
        "  defer\n",
        "    stdio::println(\"cleanup finished\")\n",
        "  end\n",
        "  let _ = channel::send(ready, \"ready\")\n",
        "  let deadline = time::deadline_after_ms(60000)\n",
        "  let token_owner = time::cancel_owner()\n",
        "  let token = time::cancel_token_from(token_owner)\n",
        "  let _ = time::wait_until_cancellable(deadline, token)\n",
        "  stdio::println(\"unexpected continuation\")\n",
        "end\n",
        "pub fn main() -> () effects [concurrency, stdio, time]\n",
        "  let ready = channel::bounded<String>(1)\n",
        "  let worker = task::spawn_with<(), Sender<String>>(worker, ready.tx)\n",
        "  let _ = channel::recv(ready.rx)\n",
        "  task::cancel(worker)\n",
        "  match task::join(worker)\n",
        "    Ok(_) => stdio::println(\"unexpected success\")\n",
        "    Err(error) => if task::join_error_is_cancelled(error)\n",
        "      stdio::println(\"cancelled\")\n",
        "    else\n",
        "      stdio::println(\"unexpected failure\")\n",
        "    end\n",
        "  end\n",
        "end\n",
    ));
    let program = generate_classfiles_with_entry(&ir, "main");
    let Some(output) = run_jvm_program_when_java_is_available(
        "deferred-cleanup-time-wait-cancellation",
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
        "cleanup finished\ncancelled\n"
    );
}

#[test]
fn task_cancellation_unblocks_host_accept_before_join() {
    let ir = lower_with_standard_modules_to_ir(concat!(
        "use net from \"std\"\n",
        "fn worker(context: { ready : Sender<String>, listener : net::Listener }) -> () effects [concurrency, net::IO, stdio]\n",
        "  defer\n",
        "    stdio::println(\"cleanup finished\")\n",
        "  end\n",
        "  let _ = channel::send(context.ready, \"ready\")\n",
        "  let _ = net::accept(context.listener)\n",
        "  stdio::println(\"unexpected continuation\")\n",
        "end\n",
        "fn run_accept_cancellation() -> Result<(), net::NetError> effects [concurrency, net::IO, stdio]\n",
        "  let listener = net::listen(net::Address(net::Tcp4, \"127.0.0.1\", 0))?\n",
        "  let ready = channel::bounded<String>(1)\n",
        "  let worker = task::spawn_with(worker, { ready: ready.tx, listener: listener })\n",
        "  let _ = channel::recv(ready.rx)\n",
        "  task::cancel(worker)\n",
        "  let _ = match task::join(worker)\n",
        "    Ok(_) => stdio::println(\"unexpected success\")\n",
        "    Err(_) => stdio::println(\"cancelled\")\n",
        "  end\n",
        "  let endpoint = net::listener_address(listener)?\n",
        "  let address = match endpoint net::Endpoint(_, value) => net::split_host_port(value)? end\n",
        "  let client = net::connect(net::Address(net::Tcp4, address.host, address.port))?\n",
        "  let server = net::accept(listener)?\n",
        "  let _ = net::close_stream(client)?\n",
        "  let _ = net::close_stream(server)?\n",
        "  let _ = net::close_listener(listener)?\n",
        "  stdio::println(\"listener reused\")\n",
        "  Ok(())\n",
        "end\n",
        "pub fn main() -> Result<(), net::NetError> effects [concurrency, net, time, stdio]\n",
        "  handle run_accept_cancellation() with net::system()\n",
        "end\n",
    ));
    let program = generate_classfiles_with_entry(&ir, "main");
    let Some(output) = run_jvm_program_when_java_is_available(
        "deferred-cleanup-host-accept-cancellation",
        &program,
        &[],
    ) else {
        return;
    };

    let stderr = String::from_utf8_lossy(&output.stderr);
    if stderr.contains("Operation not permitted") {
        return;
    }
    assert!(output.status.success(), "{stderr}");
    assert_eq!(
        String::from_utf8_lossy(&output.stdout),
        "cleanup finished\ncancelled\nlistener reused\n"
    );
}

#[test]
fn task_cancellation_with_cleanup_failures_returns_cancelled_join_error() {
    let ir = lower_deferred_cleanup_foundation_to_ir(concat!(
        "fn worker(context: { ready : Sender<String>, gate : Receiver<String> }) -> () effects [concurrency, stdio]\n",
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
        "  let _ = channel::send(context.ready, \"ready\")\n",
        "  let _ = channel::recv(context.gate)\n",
        "  stdio::println(\"unexpected continuation\")\n",
        "end\n",
        "pub fn main() -> () effects [concurrency, stdio]\n",
        "  let ready = channel::bounded<String>(1)\n",
        "  let gate = channel::bounded<String>(0)\n",
        "  let worker = task::spawn_with<(), { ready : Sender<String>, gate : Receiver<String> }>(worker, { ready: ready.tx, gate: gate.rx })\n",
        "  let _ = channel::recv(ready.rx)\n",
        "  task::cancel(worker)\n",
        "  match task::join(worker)\n",
        "    Ok(_) => stdio::println(\"unexpected success\")\n",
        "    Err(error) => if task::join_error_is_cancelled(error)\n",
        "      stdio::println(\"cancelled\")\n",
        "    else\n",
        "      stdio::println(\"unexpected task error\")\n",
        "    end\n",
        "  end\n",
        "end\n",
    ));
    let program = generate_classfiles_with_entry(&ir, "main");
    let Some(output) = run_jvm_program_when_java_is_available(
        "deferred-cleanup-cancellation-failure-related",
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
        "first cleanup\nsecond cleanup\ncancelled\n"
    );
    assert_eq!(String::from_utf8_lossy(&output.stderr), "");
}

#[test]
fn cancellation_requested_during_cleanup_preserves_the_body_failure() {
    let ir = lower_deferred_cleanup_foundation_to_ir(concat!(
        "fn worker(context: { cleanup_started : Sender<String>, gate : Receiver<String> }) -> () effects [concurrency]\n",
        "  defer\n",
        "    let _ = channel::send(context.cleanup_started, \"started\")\n",
        "    let _ = channel::recv(context.gate)\n",
        "    ()\n",
        "  end\n",
        "  let invalid_count = 64\n",
        "  let ignored = 1 << invalid_count\n",
        "  ()\n",
        "end\n",
        "pub fn main() -> () effects [concurrency]\n",
        "  let cleanup_started = channel::bounded<String>(1)\n",
        "  let gate = channel::bounded<String>(0)\n",
        "  let worker = task::spawn_with<(), { cleanup_started : Sender<String>, gate : Receiver<String> }>(worker, { cleanup_started: cleanup_started.tx, gate: gate.rx })\n",
        "  let _ = channel::recv(cleanup_started.rx)\n",
        "  task::cancel(worker)\n",
        "  let _ = task::join(worker)\n",
        "  ()\n",
        "end\n",
    ));
    let program = generate_classfiles_with_entry(&ir, "main");
    let Some(output) =
        run_jvm_program_when_java_is_available("deferred-cleanup-late-cancellation", &program, &[])
    else {
        return;
    };

    assert_eq!(output.status.code(), Some(1));
    assert_eq!(
        String::from_utf8_lossy(&output.stderr),
        concat!(
            "invalid shift count 64 for operator `<<`; expected a value between 0 and 63\n",
            "related cleanup failure: task cancelled\n",
        )
    );
}
