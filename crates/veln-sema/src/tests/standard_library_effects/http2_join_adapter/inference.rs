use super::*;

#[test]
fn http2_join_adapter_infers_private_result_and_effects_in_core() {
    for (case, setup, params, call, argument_effects) in [
        ("typed handle", "", PARAMS, CALL.to_owned(), &[][..]),
        (
            "explicit spawn item",
            "fn work() -> Int\n 1\nend\n",
            "stream: NetStream",
            adapter_call("task::spawn<Int>(work), stream, None"),
            &[],
        ),
        (
            "implicit spawn item",
            "fn work() -> Int\n 1\nend\n",
            "stream: NetStream",
            adapter_call("task::spawn(work), stream, None"),
            &[],
        ),
        (
            "implicit spawn_with item",
            "fn work(n: Int) -> Int\n n\nend\n",
            "stream: NetStream",
            adapter_call("task::spawn_with(work, 1), stream, None"),
            &[],
        ),
        (
            "spawn item through a worker block",
            "fn work() -> Int\n 1\nend\n",
            "stream: NetStream",
            adapter_call("begin\n let worker = task::spawn(work)\n worker\nend, stream, None"),
            &[],
        ),
        (
            "stdio in worker block",
            "",
            PARAMS,
            adapter_call("begin\n stdio::println(\"evaluated\")\n worker\nend, stream, None"),
            &["stdio"],
        ),
        (
            "stdio in stream block",
            "",
            PARAMS,
            adapter_call("worker, begin\n stdio::println(\"evaluated\")\n stream\nend, None"),
            &["stdio"],
        ),
        (
            "stdio in contextual listener block",
            "",
            PARAMS,
            adapter_call("worker, stream, begin\n stdio::println(\"evaluated\")\n None\nend"),
            &["stdio"],
        ),
        (
            "effectful spawn in stream block",
            "fn work() -> Int effects [stdio]\n stdio::println(\"job\")\n 1\nend\n",
            PARAMS,
            adapter_call(
                "worker, begin\n let launched: Task<Int> = task::spawn(work)\n stream\nend, listener",
            ),
            &["stdio", "concurrency"],
        ),
        (
            "effectful spawn_with in listener block",
            "fn work(n: Int) -> Int effects [stdio]\n stdio::println(\"job\")\n n\nend\n",
            PARAMS,
            adapter_call(
                "worker, stream, begin\n let launched: Task<Int> = task::spawn_with(work, 1)\n listener\nend",
            ),
            &["stdio", "concurrency"],
        ),
        (
            "effectful job expression in stream block",
            "fn work() -> Int effects [stdio]\n stdio::println(\"job\")\n 1\nend\n",
            PARAMS,
            adapter_call(
                "worker, begin\n let launched: Task<Int> = task::spawn(begin\n work\n end)\n stream\nend, listener",
            ),
            &["stdio", "concurrency"],
        ),
        (
            "time in worker block",
            "",
            PARAMS,
            adapter_call("begin\n time::monotonic_ms()\n worker\nend, stream, None"),
            &["time"],
        ),
        (
            "cancel in worker block",
            "",
            PARAMS,
            adapter_call("begin\n task::cancel(worker)\n worker\nend, stream, None"),
            &["concurrency"],
        ),
    ] {
        let definitions =
            format!("{setup}fn direct({params})\n let joined = {call}\n joined\nend\n");
        let effects_clause = if argument_effects.is_empty() {
            String::new()
        } else {
            format!(" effects [{}]", argument_effects.join(", "))
        };
        let arguments = if params == PARAMS {
            "worker, stream, listener"
        } else {
            "stream"
        };
        let public_direct =
            format!("{setup}pub fn direct({params}) -> {RESULT}{effects_clause}\n {call}\nend\n");
        let public_wrapper = format!(
            "{definitions}pub fn wrapper({params}) -> {RESULT}{effects_clause}\n direct({arguments})\nend\n"
        );
        assert_public_caller_requires_adapter_effects(case, &public_direct, argument_effects);
        assert_public_caller_requires_adapter_effects(case, &public_wrapper, argument_effects);
        assert_private_adapter_signature(case, &definitions, argument_effects);
    }
}

#[test]
fn http2_join_adapter_uses_the_declared_operation_result() {
    const SUPPLY: &str = "pub effect Supply\n worker() -> Task<Int>\nend\n";
    for (case, prefix, worker) in [
        ("direct perform worker", "", "perform Supply::worker()"),
        (
            "previously bound perform worker",
            "let worker = perform Supply::worker()\n",
            "worker",
        ),
    ] {
        let call = adapter_call(&format!("{worker}, stream, None"));
        let public = adapter_caller(
            veln_stdlib::PACKAGE_NAME,
            &format!(
                "{SUPPLY}pub fn direct(stream: NetStream) -> {RESULT} effects [Supply, net::IO, concurrency]\n {prefix} let joined = {call}\n joined\nend\n"
            ),
        );
        assert_adapter_core(case, &public, &["std::caller::Supply"]);
    }
    let wrapped = adapter_call("begin\n perform Supply::worker()\nend, stream, None");
    let private =
        format!("{SUPPLY}fn direct(stream: NetStream)\n let joined = {wrapped}\n joined\nend\n");
    assert_private_adapter_signature("private perform worker", &private, &["std::caller::Supply"]);

    let job_setup = "pub effect Supply\n job() -> fn() -> Int effects [stdio]\nend\n";
    let spawn = adapter_call(
        "worker, begin\n let launched: Task<Int> = task::spawn(perform Supply::job())\n stream\nend, listener",
    );
    for (case, declaration) in [
        (
            "public perform job",
            format!(
                "pub fn direct({PARAMS}) -> {RESULT} effects [Supply, stdio, net::IO, concurrency]"
            ),
        ),
        ("private perform job", format!("fn direct({PARAMS})")),
    ] {
        let module = adapter_caller(
            veln_stdlib::PACKAGE_NAME,
            &format!("{job_setup}{declaration}\n let joined = {spawn}\n joined\nend\n"),
        );
        assert_adapter_core(case, &module, &["std::caller::Supply", "stdio"]);
    }
}

#[test]
fn http2_argument_inference_does_not_extend_private_selection_outside_the_adapter() {
    let source = SourceFile::new(
        "main.veln",
        "fn run(left: Receiver<Int>, right: Receiver<Int>)\n channel::select(left, right)\nend\n\
         pub fn main(left: Receiver<Int>, right: Receiver<Int>) -> () effects [concurrency]\n let _ = run(left, right)\nend\n",
    );
    let parsed = parse(&source);
    assert!(parsed.diagnostics.is_empty(), "{:?}", parsed.diagnostics);
    let module = lower_surface_ast(&parsed.tree);
    assert!(analyze_surface_module(&module).is_empty());
    let lowered = lower_checked_surface_module(&module);
    assert!(lowered.ir.is_none());
    assert!(
        lowered
            .diagnostics
            .iter()
            .any(|d| d.id == "core.type_incomplete"),
        "{:?}",
        lowered.diagnostics,
    );
}

fn assert_public_caller_requires_adapter_effects(
    case: &str,
    definitions: &str,
    argument_effects: &[&str],
) {
    let module = adapter_caller(veln_stdlib::PACKAGE_NAME, definitions);
    let diagnostics = analyze_surface_module(&module);
    let missing = ["std::net::IO", "concurrency"]
        .into_iter()
        .filter(|label| !argument_effects.contains(label))
        .collect::<Vec<_>>();
    assert_eq!(diagnostics.len(), missing.len(), "{case}: {diagnostics:#?}");
    for label in missing {
        assert!(
            diagnostics.iter().any(|diagnostic| {
                diagnostic.id == "effect.missing_public"
                    && diagnostic.message.contains(&format!("`{label}`"))
            }),
            "{case}: expected missing `{label}`; got {diagnostics:#?}"
        );
    }
}
