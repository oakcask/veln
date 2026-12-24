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
    let result = CoreType::result(CoreType::int(), CoreType::named("JoinError", Vec::new()));
    for (case, definitions) in [
        (
            "typed handle",
            format!("fn direct({PARAMS})\n let joined = {CALL}\n joined\nend\n"),
        ),
        (
            "explicit spawn item",
            private_spawn_caller("task::spawn<Int>(work)"),
        ),
        (
            "inferred spawn item",
            private_spawn_caller("task::spawn(work)"),
        ),
    ] {
        let module = adapter_caller(veln_stdlib::PACKAGE_NAME, &definitions);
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
        assert_eq!(effects, ["concurrency", "std::net::IO"], "{case}");
        let CoreStmtKind::Let { expr, .. } = &direct.body[0].kind else {
            panic!("{case}: expected call without a result annotation");
        };
        assert_eq!(expr.ty, result, "{case}");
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
}

fn private_spawn_caller(handle: &str) -> String {
    format!(
        "fn work() -> Int\n 1\nend\n\
         fn direct(stream: NetStream)\n\
          let joined = prelude_builtin::http2_join_with_network_cleanup({handle}, stream, None)\n\
          joined\nend\n"
    )
}

#[test]
fn http2_join_adapter_rejects_an_ill_typed_inferred_spawn() {
    let module = adapter_caller(
        veln_stdlib::PACKAGE_NAME,
        &private_spawn_caller("task::spawn(1)"),
    );
    let diagnostics = analyze_surface_module(&module);
    assert!(
        diagnostics.iter().any(|d| d.id == "type.mismatch"),
        "{diagnostics:#?}"
    );
    assert!(lower_checked_surface_module(&module).core.is_none());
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
        let call = format!("prelude_builtin::http2_join_with_network_cleanup({args})");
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
