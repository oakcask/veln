use super::*;
use crate::tests::support::{assert_source_cases, extend_surface_module, package_module};
use crate::types::TypeEnvironment;
use veln_ast::{BodyLineKind, Expr, ExprKind};
use veln_diagnostics::JsonValue;

const PARAMS: &str = "worker: Task<Int>, stream: NetStream, listener: Option<NetListener>";
const CALL: &str = "prelude_builtin::http2_join_with_network_cleanup(worker, stream, listener)";
const RESULT: &str = "Result<Int, JoinError>";
const EFFECTS: &str = "effects [net::IO, concurrency]";

fn adapter_caller(package: &str, definitions: &str) -> SurfaceModule {
    let mut module = package_module(
        "net.veln",
        "pub effect IO\n close_stream(stream: NetStream) -> ()\nend\n",
        veln_stdlib::PACKAGE_NAME,
        "std::net",
    );
    let import = if package == veln_stdlib::PACKAGE_NAME {
        "use net"
    } else {
        "use net from \"std\""
    };
    let mut caller = package_module(
        "caller.veln",
        &format!("{import}\n{definitions}"),
        package,
        "caller",
    );
    caller.uses[0].name = "std::net".to_string();
    extend_surface_module(&mut module, caller);
    module
}

#[test]
fn http2_join_adapter_checks_direct_calls() {
    for (case, package, result, effects, expected) in [
        ("complete", "std", RESULT, EFFECTS, None),
        (
            "not a Result",
            "std",
            "String",
            EFFECTS,
            Some(("type.mismatch", RESULT)),
        ),
        (
            "wrong error",
            "std",
            "Result<Int, String>",
            EFFECTS,
            Some(("type.mismatch", RESULT)),
        ),
        (
            "wrong item",
            "std",
            "Result<String, JoinError>",
            EFFECTS,
            Some(("type.mismatch", RESULT)),
        ),
        (
            "missing network effect",
            "std",
            RESULT,
            "effects [concurrency]",
            Some(("effect.missing_public", "`std::net::IO`")),
        ),
        (
            "missing concurrency effect",
            "std",
            RESULT,
            "effects [net::IO]",
            Some(("effect.missing_public", "`concurrency`")),
        ),
        (
            "outside std",
            "app",
            RESULT,
            EFFECTS,
            Some(("name.unresolved", "http2_join_with_network_cleanup")),
        ),
    ] {
        let module = adapter_caller(
            package,
            &format!("pub fn direct({PARAMS}) -> {result} {effects}\n {CALL}\nend\n"),
        );
        let diagnostics = analyze_surface_module(&module);
        let actual = diagnostics
            .iter()
            .map(|diagnostic| (diagnostic.id.as_str(), diagnostic.message.as_str()))
            .collect::<Vec<_>>();
        match (expected, actual.as_slice()) {
            (None, []) => {}
            (Some((id, text)), [(actual_id, message)])
                if id == *actual_id && message.contains(text) => {}
            _ => panic!("{case}: expected {expected:?}, got {actual:?}"),
        }
    }
}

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
fn http2_join_adapter_preserves_selected_spawn_effects_across_private_calls() {
    const GENERIC_JOB: &str =
        "fn empty<T>() -> Option<T> effects [stdio]\n stdio::println(\"job\")\n None\nend\n";
    const PICK_JOB: &str = "fn pick(received: Option<fn() -> Int effects [stdio]>, fallback: fn() -> Int effects [stdio]) -> fn() -> Int effects [stdio] effects [time]\n time::monotonic_ms()\n match received\n Some(job) => job\n None => fallback\n end\nend\n";
    const RECEIVER: &str =
        ", rx: Receiver<fn() -> Int effects [stdio]>, fallback: fn() -> Int effects [stdio]";
    let mut cases = Vec::new();
    for (case, setup, inputs, forwarded, spawn, declared, missing, evaluation_effects) in [
        (
            "received job",
            "",
            RECEIVER,
            ", rx, fallback",
            "let launched: Task<Int> = task::spawn(match channel::recv(rx)\n Some(job) => job\n None => fallback\nend)",
            "net::IO, concurrency",
            "stdio",
            &[][..],
        ),
        (
            "generic job selected by a local Task annotation",
            GENERIC_JOB,
            "",
            "",
            "let launched: Task<Option<Int>> = task::spawn(empty)",
            "stdio, concurrency",
            "std::net::IO",
            &[],
        ),
        (
            "generic job selected by explicit spawn arguments",
            GENERIC_JOB,
            "",
            "",
            "let launched = task::spawn<Option<Int>>(empty)",
            "stdio, concurrency",
            "std::net::IO",
            &[],
        ),
        (
            "job-producing call evaluates independently of the job",
            PICK_JOB,
            RECEIVER,
            ", rx, fallback",
            "let launched: Task<Int> = task::spawn(pick(channel::recv(rx), fallback))",
            "net::IO, concurrency, stdio",
            "time",
            &["time"],
        ),
    ] {
        let params = format!("{PARAMS}{inputs}");
        let call = adapter_call(&format!("worker, begin\n {spawn}\n stream\nend, listener"));
        let body = format!("\n let joined = {call}\n joined\nend\n");
        let complete_effects = ["net::IO", "concurrency", "stdio"]
            .into_iter()
            .chain(evaluation_effects.iter().copied())
            .collect::<Vec<_>>()
            .join(", ");
        for (path, public) in [("public direct", true), ("private wrapper", false)] {
            for (effects, required) in
                [(declared, Some(missing)), (complete_effects.as_str(), None)]
            {
                let program = if public {
                    format!("{setup}pub fn direct({params}) -> {RESULT} effects [{effects}]{body}")
                } else {
                    format!(
                        "{setup}fn direct({params}) -> {RESULT}{body}\n\
                         pub fn wrapper({params}) -> {RESULT} effects [{effects}]\n direct(worker, stream, listener{forwarded})\nend\n"
                    )
                };
                cases.push((
                    format!("{case}: {path}"),
                    program,
                    (required, evaluation_effects),
                ));
            }
        }
    }
    let cases = cases
        .iter()
        .map(|(name, source, expected)| (name.as_str(), source.as_str(), *expected))
        .collect::<Vec<_>>();
    assert_source_cases(&cases, |source, (missing, evaluation_effects)| {
        let module = adapter_caller(veln_stdlib::PACKAGE_NAME, source);
        if let Some(missing) = missing {
            let lowered = lower_checked_surface_module(&module);
            assert!(lowered.core.is_none(), "expected absent `{missing}`");
            assert!(
                matches!(lowered.diagnostics.as_slice(), [d]
                    if d.id == "effect.missing_public" && d.message.contains(&format!("`{missing}`"))),
                "expected only missing `{missing}`, got {:#?}",
                lowered.diagnostics,
            );
        } else {
            let effects = ["stdio"]
                .into_iter()
                .chain(evaluation_effects.iter().copied())
                .collect::<Vec<_>>();
            assert_adapter_core("complete effect row", &module, &effects);
        }
    });
}

fn assert_private_adapter_signature(case: &str, definitions: &str, argument_effects: &[&str]) {
    let module = adapter_caller(veln_stdlib::PACKAGE_NAME, definitions);
    assert_adapter_core(case, &module, argument_effects);
}

fn assert_adapter_core(case: &str, module: &SurfaceModule, argument_effects: &[&str]) {
    let result = CoreType::result(CoreType::int(), CoreType::named("JoinError", Vec::new()));
    let diagnostics = analyze_surface_module(module);
    assert!(diagnostics.is_empty(), "{case}: {diagnostics:#?}");
    let lowered = lower_checked_surface_module(module);
    assert!(
        lowered.diagnostics.is_empty(),
        "{case}: {:#?}",
        lowered.diagnostics
    );
    let core = lowered.core.expect("direct caller lowers to Core");
    let direct = core
        .functions
        .iter()
        .find(|f| f.name.rsplit("::").next() == Some("direct"))
        .unwrap();
    assert_eq!(direct.return_type, result, "{case}");
    let mut effects = direct.effects.clone();
    effects.sort();
    let mut expected_effects = vec!["concurrency", "std::net::IO"];
    expected_effects.extend(argument_effects);
    expected_effects.sort_unstable();
    expected_effects.dedup();
    assert_eq!(effects, expected_effects, "{case}");
    let joined = &direct.body[direct.body.len() - 2];
    assert_lowered_adapter_binding(case, joined, &result);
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

fn assert_lowered_adapter_binding(case: &str, binding: &veln_core::CoreStmt, result: &CoreType) {
    let CoreStmtKind::Let { expr, .. } = &binding.kind else {
        panic!("{case}: expected call without a result annotation");
    };
    assert_eq!(&expr.ty, result, "{case}");
    assert!(
        matches!(
            &expr.kind,
            CoreExprKind::Call {
                target: CoreCallTarget::PreludeBuiltin(name), ..
            } if name == "http2_join_with_network_cleanup"
        ),
        "{case}"
    );
}

#[test]
fn http2_join_adapter_does_not_reinfer_an_independently_incomplete_worker() {
    let setup = "fn work() -> Int\n 1\nend\n";
    let module = adapter_caller(
        veln_stdlib::PACKAGE_NAME,
        &format!("{setup}fn independent()\n let worker = task::spawn(work)\n worker\nend\n"),
    );
    assert!(analyze_surface_module(&module).is_empty());
    let lowered = lower_checked_surface_module(&module);
    assert!(
        lowered
            .diagnostics
            .iter()
            .any(|d| d.id == "core.type_incomplete")
    );

    for (case, prefix, arg, suffix) in [
        (
            "independently incomplete function result",
            "",
            "independent()",
            "\nfn independent()\n let worker = task::spawn(work)\n worker\nend\n",
        ),
        (
            "independently incomplete local initializer",
            "let worker = task::spawn(work)",
            "worker",
            "",
        ),
        (
            "independently incomplete local read in worker block",
            "let worker = task::spawn(work)",
            "begin\n worker\nend",
            "",
        ),
    ] {
        let call = adapter_call(&format!("{arg}, stream, None"));
        let module = adapter_caller(
            veln_stdlib::PACKAGE_NAME,
            &format!(
                "{setup}fn direct(stream: NetStream) -> {RESULT} effects [net::IO, concurrency]\n {prefix}\n {call}\nend\n{suffix}"
            ),
        );
        let diagnostics = analyze_surface_module(&module);
        let [diagnostic] = diagnostics.as_slice() else {
            panic!("{case}: expected only the unresolved worker, got {diagnostics:#?}");
        };
        assert_eq!(
            diagnostic.id, "type.call_inference_incomplete",
            "{case}: {diagnostic:?}"
        );
        let ExprKind::Call { args, .. } =
            &adapter_call_expr(&module, usize::from(!prefix.is_empty())).kind
        else {
            panic!("{case}: expected adapter call");
        };
        assert_eq!(diagnostic.span.as_ref(), Some(&args[0].span), "{case}");
        assert_eq!(
            diagnostic.details,
            JsonValue::object([("phase", JsonValue::string("type_check"))]),
            "{case}"
        );
    }

    let call = adapter_call("task::spawn(empty), stream, None");
    let module = adapter_caller(
        veln_stdlib::PACKAGE_NAME,
        &format!(
            "fn empty<T>() -> Option<T>\n None\nend\n\
             fn direct(stream: NetStream) -> Result<Option<Int>, JoinError> effects [net::IO, concurrency]\n {call}\nend\n"
        ),
    );
    let lowered = lower_checked_surface_module(&module);
    assert!(
        lowered.core.is_none(),
        "the adapter's expected result cannot select the job"
    );
    assert!(
        lowered
            .diagnostics
            .iter()
            .any(|d| d.id == "type.call_inference_incomplete"),
        "{:#?}",
        lowered.diagnostics
    );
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

fn adapter_call(args: &str) -> String {
    format!("prelude_builtin::http2_join_with_network_cleanup({args})")
}

fn adapter_call_expr(module: &SurfaceModule, line: usize) -> &Expr {
    let direct = module
        .functions
        .iter()
        .find(|f| f.name.as_deref() == Some("direct"))
        .unwrap();
    let BodyLineKind::Expr { expr } = &direct.body[line].kind else {
        panic!("expected adapter expression at body line {line}");
    };
    expr
}

#[test]
fn http2_join_adapter_rejects_wrong_types_without_charging_invocation_effects() {
    for (case, args, mismatch, evaluation_effects) in [
        ("worker", "1, stream, listener", "Task<", &[][..]),
        ("stream", "worker, 1, listener", "NetStream", &[][..]),
        (
            "listener",
            "worker, stream, 1",
            "Option<NetListener>",
            &[][..],
        ),
        (
            "effectful worker",
            "number(), stream, listener",
            "Task<",
            &["stdio"][..],
        ),
        (
            "typed worker tail after a rejected stdio call",
            "begin\n stdio::println(1)\n worker\nend, stream, \
             begin\n stdio::println(\"listener\")\n listener\nend",
            "String",
            &["stdio"][..],
        ),
        (
            "send with the wrong item for the sender",
            "begin\n let pair = channel::bounded<Int>(1)\n channel::send(pair.tx, \"wrong\")\n worker\nend, stream, \
             begin\n stdio::println(\"listener\")\n listener\nend",
            "Int",
            &["concurrency", "stdio"][..],
        ),
        (
            "selected spawn beside a rejected listener",
            "worker, begin\n let launched: Task<Option<Int>> = task::spawn(make_none)\n stream\nend, 1",
            "Option<NetListener>",
            &["concurrency", "stdio"][..],
        ),
        (
            "contextual effectful listener beside a rejected stream",
            "worker, 1, make_none()",
            "NetStream",
            &["stdio"][..],
        ),
    ] {
        let call = adapter_call(args);
        for public in [true, false] {
            let visibility = if public { "pub " } else { "" };
            let wrapper = if public {
                String::new()
            } else {
                format!("pub fn wrapper({PARAMS}) -> ()\n direct(worker, stream, listener)\nend\n")
            };
            let module = adapter_caller(
                veln_stdlib::PACKAGE_NAME,
                &format!(
                    "{visibility}fn direct({PARAMS}) -> ()\n {call}\n ()\nend\n{wrapper}\n\
                     fn number() -> Int effects [stdio]\n stdio::println(\"argument\")\n 1\nend\n\
                     fn make_none<T>() -> Option<T> effects [stdio]\n stdio::println(\"listener\")\n None\nend\n"
                ),
            );
            let diagnostics = analyze_surface_module(&module);
            let actual = diagnostics
                .iter()
                .map(|d| d.id.as_str())
                .collect::<Vec<_>>();
            let mut expected = vec!["type.mismatch"];
            expected.extend(evaluation_effects.iter().map(|_| "effect.missing_public"));
            assert_eq!(
                actual, expected,
                "{case}, public={public}: {diagnostics:#?}"
            );
            assert!(
                diagnostics[0].message.contains(mismatch),
                "{case}: {diagnostics:#?}"
            );
            for (diagnostic, effect) in diagnostics[1..].iter().zip(evaluation_effects) {
                assert!(
                    diagnostic.message.contains(&format!("`{effect}`")),
                    "{case}: {diagnostics:#?}"
                );
            }
            if !public {
                let environment = TypeEnvironment::from_module(&module);
                let direct = environment.function_for(&module.functions[0]).unwrap();
                assert_eq!(direct.effects, evaluation_effects, "{case}");
            }
            assert!(
                lower_checked_surface_module(&module).core.is_none(),
                "{case}"
            );
        }
    }
}

#[test]
fn http2_join_adapter_written_type_arguments_do_not_charge_invocation_effects() {
    let module = adapter_caller(
        veln_stdlib::PACKAGE_NAME,
        &format!(
            "fn direct({PARAMS}) -> ()\n \
             prelude_builtin::http2_join_with_network_cleanup<Int>(worker, stream, listener)\n ()\nend\n\
             pub fn wrapper({PARAMS}) -> ()\n direct(worker, stream, listener)\nend\n"
        ),
    );
    let diagnostics = analyze_surface_module(&module);
    assert!(
        diagnostics.iter().any(|d| d.id == "name.unresolved"),
        "{diagnostics:#?}"
    );
    assert!(
        diagnostics.iter().all(|d| d.id != "effect.missing_public"),
        "{diagnostics:#?}"
    );
    let environment = TypeEnvironment::from_module(&module);
    assert!(
        environment
            .function_for(&module.functions[0])
            .unwrap()
            .effects
            .is_empty()
    );
}

#[test]
fn http2_join_adapter_rejects_wrong_arity_without_charging_invocation_effects() {
    let params = format!(
        "{PARAMS}, rx: Receiver<fn() -> Int effects [stdio]>, fallback: fn() -> Int effects [stdio]"
    );
    for (case, args, count, argument_effects) in [
        ("short", "worker, stream", 2, &[][..]),
        ("long", "worker, stream, listener, ()", 4, &[][..]),
        (
            "received job in a supplied argument",
            "worker, begin\n let launched: Task<Int> = task::spawn(match channel::recv(rx)\n Some(job) => job\n None => fallback\nend)\n stream\nend",
            2,
            &["concurrency", "stdio"][..],
        ),
        (
            "effectful extra argument",
            "worker, stream, listener, stdio::println(\"extra\")",
            4,
            &["stdio"][..],
        ),
    ] {
        let call = adapter_call(args);
        let module = adapter_caller(
            veln_stdlib::PACKAGE_NAME,
            &format!("pub fn direct({params}) -> ()\n {call}\n ()\nend\n"),
        );
        let diagnostics = analyze_surface_module(&module);
        let arity = format!("call expects 3 argument(s), but got {count}");
        let ids = diagnostics
            .iter()
            .map(|d| d.id.as_str())
            .collect::<Vec<_>>();
        let mut expected = vec!["core.call_arity_mismatch"];
        expected.extend(argument_effects.iter().map(|_| "effect.missing_public"));
        assert_eq!(ids, expected, "{case}: {diagnostics:#?}");
        let diagnostic = &diagnostics[0];
        assert_eq!(diagnostic.message, arity, "{case}");
        let expr = adapter_call_expr(&module, 0);
        assert_eq!(diagnostic.span.as_ref(), Some(&expr.span), "{case}");
        assert!(diagnostic.related.is_empty(), "{case}: {diagnostic:?}");
        assert_eq!(
            diagnostic.details,
            JsonValue::object([
                ("phase", JsonValue::string("type")),
                ("node_id", JsonValue::string(expr.node_id.display("expr"))),
                ("reason", JsonValue::string("call_arity_mismatch")),
                (
                    "facts",
                    JsonValue::object([
                        ("expected_argument_count", JsonValue::Number(3)),
                        ("actual_argument_count", JsonValue::Number(count)),
                    ]),
                ),
            ]),
            "{case}"
        );
        for (diagnostic, effect) in diagnostics[1..].iter().zip(argument_effects) {
            assert!(
                diagnostic.message.contains(&format!("`{effect}`")),
                "{case}: {diagnostics:#?}"
            );
        }
        assert!(
            lower_checked_surface_module(&module).core.is_none(),
            "{case}"
        );

        // The private signature effect walker is independent of the surface
        // check and runs even for a rejected body.
        let private = adapter_caller(
            veln_stdlib::PACKAGE_NAME,
            &format!("fn direct({params}) -> ()\n {call}\n ()\nend\n"),
        );
        let environment = TypeEnvironment::from_module(&private);
        let direct = environment.function_for(&private.functions[0]).unwrap();
        assert_eq!(direct.effects, argument_effects, "{case}");
    }
}
