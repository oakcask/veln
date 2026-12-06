use super::*;

#[test]
fn external_socket_client_uses_an_unregistered_host_listener_when_java_is_available() {
    if Command::new("java").arg("-version").output().is_err() {
        return;
    }
    let ir = lower_with_standard_modules_to_ir(concat!(
        "use net from \"std\"\n",
        "use stdio\n",
        "fn end_text(outcome: net::ReadOutcome) -> String\n",
        "  match outcome\n",
        "    net::Chunk(_) => \"chunk\"\n",
        "    net::End => \"end\"\n",
        "  end\n",
        "end\n",
        "fn fixture_bytes(hex: String) -> ByteChunk\n",
        "  match byte_chunk_from_hex(hex)\n",
        "    Ok(bytes) => bytes\n",
        "    Err(_) => byte_chunk([])\n",
        "  end\n",
        "end\n",
        "fn require_write_all(outcome: net::WriteAllOutcome) -> Result<(), net::NetError>\n",
        "  match outcome\n",
        "    net::WriteAllOutcome::Complete(_) => Ok(())\n",
        "    net::WriteAllOutcome::Failed(_, error) => Err(error)\n",
        "    net::WriteAllOutcome::InvalidReply(_, error) => Err(error)\n",
        "  end\n",
        "end\n",
        "fn run_client(address: String) -> Result<(), net::NetError> effects [net::IO, stdio]\n",
        "  let parts = net::split_host_port(address)?\n",
        "  let stream = net::connect(net::Address(net::Tcp4, parts.host, parts.port))?\n",
        "  let _ = require_write_all(net::write_all(stream, fixture_bytes(\"010203\"), None, None))?\n",
        "  let _ = net::shutdown_write(stream)?\n",
        "  let response = net::read(stream)?\n",
        "  let count = match response\n",
        "    net::Chunk(bytes) => byte_count_to_int(byte_chunk_count(bytes))\n",
        "    net::End => 0\n",
        "  end\n",
        "  let ended = end_text(net::read(stream)?)\n",
        "  let _ = net::close_stream(stream)?\n",
        "  stdio::print(int_to_string(count))\n",
        "  stdio::print(\" \" )\n",
        "  stdio::println(ended)\n",
        "  Ok(())\n",
        "end\n",
        "pub fn main(address: String) -> Result<(), net::NetError> effects [net, time, stdio]\n",
        "  handle run_client(address) with net::system()\n",
        "end\n",
    ));
    let program = generate_classfiles_with_entry_arg_types(&ir, "main", &[EntryArgType::String]);
    let Some(host_listener) = bind_loopback_listener_when_available() else {
        return;
    };
    let address = host_listener
        .local_addr()
        .expect("host listener should have an address")
        .to_string();
    let host = thread::spawn(move || {
        let (mut stream, _) = host_listener.accept().expect("host listener should accept");
        let mut received = Vec::new();
        stream
            .read_to_end(&mut received)
            .expect("host listener should observe the client half-close");
        assert_eq!(received, [0x01, 0x02, 0x03]);
        stream
            .write_all(&[0x0a, 0x0b])
            .expect("host listener should write its response");
        stream
            .shutdown(Shutdown::Write)
            .expect("host listener should half-close its response");
    });

    let output =
        run_jvm_program_when_java_is_available("external-socket-client", &program, &[&address])
            .expect("java availability was checked");

    host.join().expect("host listener should finish");
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    assert_eq!(String::from_utf8_lossy(&output.stdout), "2 end\n");
}

fn external_socket_listener_program() -> JvmProgram {
    let ir = lower_with_standard_modules_to_ir(concat!(
        "use net from \"std\"\n",
        "use stdio\n",
        "fn fixture_bytes(hex: String) -> ByteChunk\n",
        "  match byte_chunk_from_hex(hex)\n",
        "    Ok(bytes) => bytes\n",
        "    Err(_) => byte_chunk([])\n",
        "  end\n",
        "end\n",
        "fn require_write_all(outcome: net::WriteAllOutcome) -> Result<(), net::NetError>\n",
        "  match outcome\n",
        "    net::WriteAllOutcome::Complete(_) => Ok(())\n",
        "    net::WriteAllOutcome::Failed(_, error) => Err(error)\n",
        "    net::WriteAllOutcome::InvalidReply(_, error) => Err(error)\n",
        "  end\n",
        "end\n",
        "fn read_count(stream: net::Stream) -> Result<Int, net::NetError> effects [net::IO]\n",
        "  match net::read(stream)?\n",
        "    net::Chunk(chunk) => Ok(byte_count_to_int(byte_chunk_count(chunk)) + read_count(stream)?)\n",
        "    net::End => Ok(0)\n",
        "  end\n",
        "end\n",
        "fn run_listener() -> Result<(), net::NetError> effects [net::IO, time, stdio]\n",
        "  let listener = net::listen(net::Address(net::Tcp4, \"127.0.0.1\", 0))?\n",
        "  let endpoint = net::listener_address(listener)?\n",
        "  let address = match endpoint\n",
        "    net::Endpoint(_, address) => address\n",
        "  end\n",
        "  stdio::println(address)\n",
        "  let stream = net::accept(listener)?\n",
        "  let token_owner = time::cancel_owner()\n",
        "  let token: CancelToken = time::cancel_token_from(token_owner)\n",
        "  time::cancel(token_owner)\n",
        "  let deadline: Deadline = time::deadline_after_ms(100)\n",
        "  let cancelled = match net::read_with(stream, Some(deadline), Some(token))\n",
        "    Err(net::NetError(_, _, _, net::Cancelled, _)) => \"cancelled\"\n",
        "    _ => \"unexpected\"\n",
        "  end\n",
        "  let request_count = read_count(stream)?\n",
        "  let _ = require_write_all(net::write_all(stream, fixture_bytes(\"0a0b\"), None, None))?\n",
        "  let _ = net::shutdown_write(stream)?\n",
        "  let _ = net::close_stream(stream)?\n",
        "  let _ = net::close_listener(listener)?\n",
        "  stdio::print(cancelled)\n",
        "  stdio::print(\" \" )\n",
        "  stdio::println(int_to_string(request_count))\n",
        "  Ok(())\n",
        "end\n",
        "pub fn main() -> Result<(), net::NetError> effects [net, time, stdio]\n",
        "  handle run_listener() with net::system()\n",
        "end\n",
    ));
    generate_classfiles_with_entry(&ir, "main")
}

fn spawn_external_socket_listener(
    program: &JvmProgram,
) -> (std::path::PathBuf, std::process::Child) {
    let root = temp_dir("external-socket-listener");
    write_jvm_program(&root, program);
    let child = Command::new("java")
        .arg("-cp")
        .arg(&root)
        .arg("VelnEntry")
        .current_dir(&root)
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .expect("java should run");
    (root, child)
}

fn exchange_with_external_socket_listener(stdout: std::process::ChildStdout) -> Vec<u8> {
    use std::io::{BufRead, BufReader};

    let mut stdout = BufReader::new(stdout);
    let mut address = String::new();
    stdout
        .read_line(&mut address)
        .expect("listener should publish its endpoint");
    let address = address
        .trim()
        .parse::<std::net::SocketAddr>()
        .expect("listener should publish a socket address");
    let mut stream = TcpStream::connect_timeout(&address, Duration::from_secs(5))
        .expect("host client should connect to the ready external listener");
    stream
        .set_read_timeout(Some(Duration::from_secs(5)))
        .expect("host client reads should be bounded");
    stream
        .set_write_timeout(Some(Duration::from_secs(5)))
        .expect("host client writes should be bounded");
    stream
        .write_all(&[0x01, 0x02, 0x03])
        .expect("host client should write in order");
    stream
        .shutdown(Shutdown::Write)
        .expect("host client should half-close its request");
    let mut response = Vec::new();
    stream
        .read_to_end(&mut response)
        .expect("host client should observe reclaimed stream output");
    assert_eq!(response, [0x0a, 0x0b]);
    let mut bytes = Vec::new();
    stdout
        .read_to_end(&mut bytes)
        .expect("listener output should be readable");
    bytes
}

#[test]
fn external_socket_listener_accepts_an_unsynthesized_host_client_when_java_is_available() {
    if Command::new("java").arg("-version").output().is_err() {
        return;
    }
    let Some(reservation) = bind_loopback_listener_when_available() else {
        return;
    };
    drop(reservation);

    // Exercise real host acceptance, byte transfer, and half-close through the JVM.
    // Publish the OS-assigned endpoint only after listen succeeds, so host startup
    // does not depend on a retry window or reuse a released port reservation.
    let program = external_socket_listener_program();
    let (root, child) = spawn_external_socket_listener(&program);
    let output = wait_for_test_child_with_stdout(
        child,
        "external-socket-listener",
        Duration::from_secs(30),
        exchange_with_external_socket_listener,
    );
    let _ = fs::remove_dir_all(root);
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    assert_eq!(String::from_utf8_lossy(&output.stdout), "cancelled 3\n");
}
