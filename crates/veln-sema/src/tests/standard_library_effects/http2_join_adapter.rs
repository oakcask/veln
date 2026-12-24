use super::*;
use crate::tests::support::{extend_surface_module, package_module};
use crate::types::TypeEnvironment;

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
    for (case, setup, params, call, stdio) in [
        ("typed handle", "", PARAMS, CALL.to_owned(), false),
        (
            "explicit spawn item",
            "fn work() -> Int\n 1\nend\n",
            "stream: NetStream",
            adapter_call("task::spawn<Int>(work), stream, None"),
            false,
        ),
        (
            "implicit spawn item",
            "fn work() -> Int\n 1\nend\n",
            "stream: NetStream",
            adapter_call("task::spawn(work), stream, None"),
            false,
        ),
        (
            "implicit spawn_with item",
            "fn work(n: Int) -> Int\n n\nend\n",
            "stream: NetStream",
            adapter_call("task::spawn_with(work, 1), stream, None"),
            false,
        ),
        (
            "spawn item through a worker block",
            "fn work() -> Int\n 1\nend\n",
            "stream: NetStream",
            adapter_call("begin\n let worker = task::spawn(work)\n worker\nend, stream, None"),
            false,
        ),
        (
            "stdio in worker block",
            "",
            PARAMS,
            adapter_call("begin\n stdio::println(\"evaluated\")\n worker\nend, stream, None"),
            true,
        ),
        (
            "stdio in stream block",
            "",
            PARAMS,
            adapter_call("worker, begin\n stdio::println(\"evaluated\")\n stream\nend, None"),
            true,
        ),
        (
            "stdio in contextual listener block",
            "",
            PARAMS,
            adapter_call("worker, stream, begin\n stdio::println(\"evaluated\")\n None\nend"),
            true,
        ),
    ] {
        let definitions =
            format!("{setup}fn direct({params})\n let joined = {call}\n joined\nend\n");
        assert_private_adapter_signature(case, &definitions, stdio);
        assert_public_caller_requires_adapter_effects(case, &definitions, params, stdio);
    }
}

fn assert_private_adapter_signature(case: &str, definitions: &str, stdio: bool) {
    let result = CoreType::result(CoreType::int(), CoreType::named("JoinError", Vec::new()));
    let module = adapter_caller(veln_stdlib::PACKAGE_NAME, definitions);
    let diagnostics = analyze_surface_module(&module);
    assert!(diagnostics.is_empty(), "{case}: {diagnostics:#?}");
    let lowered = lower_checked_surface_module(&module);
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
    let expected_effects = if stdio {
        &["concurrency", "std::net::IO", "stdio"][..]
    } else {
        &["concurrency", "std::net::IO"][..]
    };
    assert_eq!(effects, expected_effects, "{case}");
    assert_lowered_adapter_binding(case, &direct.body[0], &result);
}

fn assert_public_caller_requires_adapter_effects(
    case: &str,
    definitions: &str,
    params: &str,
    stdio: bool,
) {
    let arguments = if params == PARAMS {
        "worker, stream, listener"
    } else {
        "stream"
    };
    let effects_clause = if stdio { " effects [stdio]" } else { "" };
    let wrapper = adapter_caller(
        veln_stdlib::PACKAGE_NAME,
        &format!(
            "{definitions}pub fn wrapper({params}) -> {RESULT}{effects_clause}\n direct({arguments})\nend\n"
        ),
    );
    let diagnostics = analyze_surface_module(&wrapper);
    assert_eq!(diagnostics.len(), 2, "{case}: {diagnostics:#?}");
    for label in ["std::net::IO", "concurrency"] {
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
    }
}

fn adapter_call(args: &str) -> String {
    format!("prelude_builtin::http2_join_with_network_cleanup({args})")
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
    for (case, args, count, argument_effects) in [
        ("short", "worker, stream", 2, &[][..]),
        ("long", "worker, stream, listener, ()", 4, &[][..]),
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
            &format!("pub fn direct({PARAMS}) -> ()\n {call}\n ()\nend\n"),
        );
        let diagnostics = analyze_surface_module(&module);
        let arity = format!("call expects 3 argument(s), but got {count}");
        let ids = diagnostics
            .iter()
            .map(|d| d.id.as_str())
            .collect::<Vec<_>>();
        let mut expected = vec!["core.call_arity_mismatch"];
        if !argument_effects.is_empty() {
            expected.push("effect.missing_public");
        }
        assert_eq!(ids, expected, "{case}: {diagnostics:#?}");
        assert_eq!(diagnostics[0].message, arity, "{case}");
        if !argument_effects.is_empty() {
            assert!(
                diagnostics[1].message.contains("`stdio`"),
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
            &format!("fn direct({PARAMS}) -> ()\n {call}\n ()\nend\n"),
        );
        let environment = TypeEnvironment::from_module(&private);
        let direct = environment.function_for(&private.functions[0]).unwrap();
        assert_eq!(direct.effects, argument_effects, "{case}");
    }
}
