use super::*;
use crate::tests::support::{extend_surface_module, package_module};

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
    let module = adapter_caller(
        veln_stdlib::PACKAGE_NAME,
        &format!("fn direct({PARAMS})\n let joined = {CALL}\n joined\nend\n"),
    );
    let lowered = lower_checked_surface_module(&module);
    assert!(lowered.diagnostics.is_empty(), "{:#?}", lowered.diagnostics);
    let core = lowered.core.expect("direct caller lowers to Core");
    let direct = &core.functions[0];
    let result = CoreType::result(CoreType::int(), CoreType::named("JoinError", Vec::new()));
    assert_eq!(direct.return_type, result);
    let mut effects = direct.effects.clone();
    effects.sort();
    assert_eq!(effects, ["concurrency", "std::net::IO"]);
    let CoreStmtKind::Let { expr, .. } = &direct.body[0].kind else {
        panic!("expected call without a result annotation");
    };
    assert_eq!(expr.ty, result);
    assert!(matches!(
        &expr.kind,
        CoreExprKind::Call {
            target: CoreCallTarget::PreludeBuiltin(name), ..
        } if name == "http2_join_with_network_cleanup"
    ));
}
