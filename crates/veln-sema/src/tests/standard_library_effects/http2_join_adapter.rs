use super::*;
use crate::tests::support::{assert_source_cases, extend_surface_module, package_module};
use crate::types::TypeEnvironment;
use veln_ast::{BodyLineKind, Expr, ExprKind};
use veln_diagnostics::{Diagnostic, JsonValue};

mod inference;
mod rejected_operands;
mod spawn_effects;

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
fn http2_join_adapter_charges_only_admitted_stdio_inside_arguments() {
    let cases = [
        (
            "missing println argument",
            "stdio::println()",
            "stream",
            (&[][..], "", false, true),
        ),
        (
            "missing println argument beside an independent evaluation",
            "stdio::println()",
            "begin\n time::monotonic_ms()\n stream\nend",
            (&["time"][..], " effects [time]", false, true),
        ),
        (
            "accepted println argument",
            "stdio::println(\"probe\")",
            "stream",
            (
                &["concurrency", "std::net::IO", "stdio"][..],
                " effects [net::IO, concurrency, stdio]",
                false,
                false,
            ),
        ),
        (
            "accepted println under an unresolved call",
            "missing(begin\n stdio::println(\"probe\")\n 1\nend)",
            "stream",
            (&["stdio"][..], " effects [stdio]", true, false),
        ),
        (
            "missing println argument under an unresolved call",
            "missing(begin\n stdio::println()\n 1\nend)",
            "stream",
            (&[][..], "", true, false),
        ),
        (
            "accepted println under an unresolved explicit call",
            "missing<Int>(begin\n stdio::println(\"probe\")\n 1\nend)",
            "stream",
            (&["stdio"][..], " effects [stdio]", true, false),
        ),
        (
            "missing println argument under an unresolved explicit call",
            "missing<Int>(begin\n stdio::println()\n 1\nend)",
            "stream",
            (&[][..], "", true, false),
        ),
    ]
    .map(|(case, worker_setup, stream, expected)| {
        (
            case,
            adapter_call(&format!(
                "begin\n {worker_setup}\n worker\nend, {stream}, None"
            )),
            expected,
        )
    });
    let cases = cases
        .each_ref()
        .map(|(case, call, expected)| (*case, call.as_str(), *expected));
    assert_source_cases(
        &cases,
        |call, (expected_effects, clause, unresolved, bad_arity)| {
            const INPUTS: &str = "worker: Task<Int>, stream: NetStream";
            let wrapper = |clause: &str| {
                adapter_caller(
                    veln_stdlib::PACKAGE_NAME,
                    &format!(
                        "fn direct({INPUTS}) -> ()\n {call}\n ()\nend\n\
                 pub fn wrapper({INPUTS}) -> (){clause}\n direct(worker, stream)\nend\n"
                    ),
                )
            };
            let module = wrapper("");
            assert_wrapper_effect_requirements(&module, expected_effects, unresolved);

            // With the inferred effects declared, only independent expression
            // errors should remain. A name error stops lowering before Core.
            let complete = if clause.is_empty() {
                module
            } else {
                wrapper(clause)
            };
            let surface = analyze_surface_module(&complete);
            let checked = lower_checked_surface_module(&complete);
            if unresolved {
                assert_unresolved_worker_operand(&complete, &surface);
                assert_unresolved_worker_operand(&complete, &checked.diagnostics);
                assert!(checked.core.is_none());
                assert!(checked.ir.is_none());
            } else {
                assert!(surface.is_empty(), "{surface:#?}");
                if bad_arity {
                    assert_println_arity(&complete, &checked.diagnostics, 0);
                    assert!(checked.ir.is_none());
                } else {
                    assert!(checked.diagnostics.is_empty(), "{:#?}", checked.diagnostics);
                    assert!(checked.ir.is_some());
                }
            }
        },
    );
}

fn assert_wrapper_effect_requirements(
    module: &SurfaceModule,
    expected_effects: &[&str],
    unresolved: bool,
) {
    let environment = TypeEnvironment::from_module(module);
    let mut effects = environment
        .function_for(&module.functions[0])
        .unwrap()
        .effects
        .clone();
    effects.sort_unstable();
    assert_eq!(effects, expected_effects);

    if unresolved || !expected_effects.is_empty() {
        let surface = analyze_surface_module(module);
        let checked = lower_checked_surface_module(module);
        for diagnostics in [&surface, &checked.diagnostics] {
            assert_eq!(
                diagnostics.len(),
                expected_effects.len() + usize::from(unresolved),
                "{diagnostics:#?}"
            );
            if unresolved {
                assert_unresolved_worker_operand(module, &diagnostics[..1]);
            }
            for label in expected_effects {
                assert!(
                    diagnostics.iter().any(|d| d.id == "effect.missing_public"
                        && d.message.contains(&format!("`{label}`"))),
                    "missing `{label}` in {diagnostics:#?}"
                );
            }
        }
    }
}

fn assert_unresolved_worker_operand(module: &SurfaceModule, diagnostics: &[Diagnostic]) {
    let ExprKind::Call { args, .. } = &adapter_call_expr(module, 0).kind else {
        panic!("expected adapter call");
    };
    let ExprKind::Begin { body, .. } = &args[0].kind else {
        panic!("expected worker argument block");
    };
    let BodyLineKind::Expr { expr } = &body[0].kind else {
        panic!("expected call expression");
    };
    let ExprKind::Call { callee, .. } = &expr.kind else {
        panic!("expected call to missing");
    };
    let [diagnostic] = diagnostics else {
        panic!("expected only unresolved name, got {diagnostics:#?}");
    };
    assert_eq!(diagnostic.id, "name.unresolved");
    assert_eq!(diagnostic.span.as_ref(), Some(&callee.span));
    assert!(diagnostic.message.contains("missing"), "{diagnostic:?}");
}

fn assert_println_arity(module: &SurfaceModule, diagnostics: &[Diagnostic], count: i64) {
    let ExprKind::Call { args, .. } = &adapter_call_expr(module, 0).kind else {
        panic!("expected adapter call");
    };
    let ExprKind::Begin { body, .. } = &args[0].kind else {
        panic!("expected worker argument block");
    };
    let BodyLineKind::Expr { expr } = &body[0].kind else {
        panic!("expected println expression");
    };
    let [diagnostic] = diagnostics else {
        panic!("expected only println arity, got {:#?}", diagnostics);
    };
    assert_eq!(diagnostic.id, "core.call_arity_mismatch");
    assert_eq!(diagnostic.span.as_ref(), Some(&expr.span));
    assert!(
        diagnostic
            .message
            .contains(&format!("expects 1 argument(s), but got {count}")),
        "{diagnostic:?}"
    );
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
    let cases = [
        (
            "short with independently effectful second operand",
            "consume_int(xs), consume_str(xs)",
            (2, &["stdio"][..]),
        ),
        (
            "long",
            "worker, stream, listener, consume_int(xs)",
            (4, &[][..]),
        ),
        (
            "received job in a supplied argument",
            "worker, begin\n let launched: Task<Int> = task::spawn(match channel::recv(rx)\n Some(job) => job\n None => fallback\nend)\n stream\nend",
            (2, &["concurrency", "stdio"][..]),
        ),
        (
            "effectful extra argument",
            "worker, stream, listener, stdio::println(\"extra\")",
            (4, &["stdio"][..]),
        ),
    ];
    assert_source_cases(&cases, |args, (count, argument_effects)| {
        let call = adapter_call(args);
        let caller = |visibility: &str| {
            adapter_caller(
                veln_stdlib::PACKAGE_NAME,
                &format!(
                    "{visibility}fn direct({params}) -> ()\n let xs = []\n {call}\n let keep: Vec<String> = xs\n ()\nend\n\
                     fn consume_int(xs: Vec<Int>) -> ()\n ()\nend\n\
                     fn consume_str(xs: Vec<String>) -> () effects [stdio]\n stdio::println(\"sibling\")\nend\n"
                ),
            )
        };
        let module = caller("pub ");
        let surface = analyze_surface_module(&module);
        let checked = lower_checked_surface_module(&module);
        assert!(checked.core.is_none());
        assert!(checked.ir.is_none());
        let expr = adapter_call_expr(&module, 1);
        for diagnostics in [&surface, &checked.diagnostics] {
            assert_rejected_arity_diagnostics(args, diagnostics, expr, count, argument_effects);
        }

        // The private signature effect walker is independent of the surface
        // check and runs even for a rejected body.
        let private = caller("");
        let environment = TypeEnvironment::from_module(&private);
        let direct = environment.function_for(&private.functions[0]).unwrap();
        assert_eq!(direct.effects, argument_effects);
    });
}

fn assert_rejected_arity_diagnostics(
    case: &str,
    diagnostics: &[Diagnostic],
    expr: &Expr,
    count: i64,
    argument_effects: &[&str],
) {
    let ids = diagnostics
        .iter()
        .map(|d| d.id.as_str())
        .collect::<Vec<_>>();
    let mut expected = vec!["core.call_arity_mismatch"];
    expected.extend(argument_effects.iter().map(|_| "effect.missing_public"));
    assert_eq!(ids, expected, "{case}: {diagnostics:#?}");
    assert_adapter_arity_diagnostic(case, &diagnostics[0], expr, count);
    for (diagnostic, effect) in diagnostics[1..].iter().zip(argument_effects) {
        assert!(
            diagnostic.message.contains(&format!("`{effect}`")),
            "{case}: {diagnostics:#?}"
        );
    }
}

fn assert_adapter_arity_diagnostic(case: &str, diagnostic: &Diagnostic, expr: &Expr, count: i64) {
    assert_eq!(
        diagnostic.message,
        format!("call expects 3 argument(s), but got {count}"),
        "{case}"
    );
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
}
