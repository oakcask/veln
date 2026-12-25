use super::*;

#[derive(Clone, Copy, Debug)]
enum BuiltinDiagnostic<'a> {
    OuterArity(i64),
    InnerArity(&'a str, usize, usize),
    SurfaceArity(&'a str, usize, usize),
    SendItemMismatch,
    Unresolved,
}

use BuiltinDiagnostic::*;

type BuiltinExpectation<'a> = (&'a [&'a str], &'a str, Option<BuiltinDiagnostic<'a>>);
const BUILTIN_EFFECT_CASES: &[(&str, &str, BuiltinExpectation<'_>)] = &[
    (
        "missing println argument",
        "begin\n stdio::println()\n worker\nend, stream, None",
        (&[][..], "", Some(InnerArity("stdio::println()", 1, 0))),
    ),
    (
        "missing println argument beside an independent evaluation",
        "begin\n stdio::println()\n worker\nend, begin\n time::monotonic_ms()\n stream\nend, None",
        (
            &["time"][..],
            " effects [time]",
            Some(InnerArity("stdio::println()", 1, 0)),
        ),
    ),
    (
        "accepted println argument",
        "begin\n stdio::println(\"probe\")\n worker\nend, stream, None",
        (
            &["concurrency", "std::net::IO", "stdio"][..],
            " effects [net::IO, concurrency, stdio]",
            None,
        ),
    ),
    (
        "accepted println under an unresolved call",
        "begin\n missing(begin\n stdio::println(\"probe\")\n 1\nend)\n worker\nend, stream, None",
        (&["stdio"][..], " effects [stdio]", Some(Unresolved)),
    ),
    (
        "missing println argument under an unresolved call",
        "begin\n missing(begin\n stdio::println()\n 1\nend)\n worker\nend, stream, None",
        (&[][..], "", Some(Unresolved)),
    ),
    (
        "accepted println under an unresolved explicit call",
        "begin\n missing<Int>(begin\n stdio::println(\"probe\")\n 1\nend)\n worker\nend, stream, None",
        (&["stdio"][..], " effects [stdio]", Some(Unresolved)),
    ),
    (
        "missing println argument under an unresolved explicit call",
        "begin\n missing<Int>(begin\n stdio::println()\n 1\nend)\n worker\nend, stream, None",
        (&[][..], "", Some(Unresolved)),
    ),
    (
        "rejected builtin arity in a three-argument adapter",
        "begin\n time::monotonic_ms(1)\n worker\nend, stream, None",
        (&[][..], "", Some(InnerArity("time::monotonic_ms(1)", 0, 1))),
    ),
    (
        "rejected builtin arity in a short adapter",
        "worker, time::monotonic_ms(1)",
        (&[][..], "", Some(OuterArity(2))),
    ),
    (
        "admitted builtin and adapter",
        "begin\n time::monotonic_ms()\n worker\nend, stream, None",
        (
            &["concurrency", "std::net::IO", "time"][..],
            " effects [net::IO, concurrency, time]",
            None,
        ),
    ),
    (
        "admitted builtin in a short adapter",
        "worker, time::monotonic_ms()",
        (&["time"][..], " effects [time]", Some(OuterArity(2))),
    ),
    (
        "admitted evaluation under a rejected builtin",
        "begin\n time::monotonic_ms(begin\n stdio::println(\"probe\")\n 1\nend)\n worker\nend, stream, None",
        (
            &["stdio"][..],
            " effects [stdio]",
            Some(InnerArity(
                "time::monotonic_ms(begin\n stdio::println(\"probe\")\n 1\nend)",
                0,
                1,
            )),
        ),
    ),
    (
        "rejected send item without another concurrency effect",
        "begin\n channel::send(tx, \"wrong\")\n worker\nend, stream, None",
        (&[][..], "", Some(SendItemMismatch)),
    ),
    (
        "rejected explicitly typed builtin arity",
        "begin\n channel::bounded<Int>()\n worker\nend, stream, None",
        (
            &[][..],
            "",
            Some(InnerArity("channel::bounded<Int>()", 1, 0)),
        ),
    ),
    (
        "admitted explicitly typed builtin in a short adapter",
        "worker, channel::bounded<Int>(1)",
        (
            &["concurrency"][..],
            " effects [concurrency]",
            Some(OuterArity(2)),
        ),
    ),
    (
        "admitted builtin under a wrong-arity generic invocation",
        "begin\n identity(time::monotonic_ms(), 0)\n worker\nend, stream, None",
        (
            &["time"][..],
            " effects [time]",
            Some(SurfaceArity("identity(time::monotonic_ms(), 0)", 1, 2)),
        ),
    ),
    (
        "rejected compatibility prelude builtin",
        "begin\n prelude_builtin::stream_adapter_drain_actions()\n worker\nend, stream, None",
        (
            &[][..],
            "",
            Some(InnerArity(
                "prelude_builtin::stream_adapter_drain_actions()",
                2,
                0,
            )),
        ),
    ),
    (
        "admitted compatibility prelude builtin in a short adapter",
        "worker, prelude_builtin::stream_adapter_drain_actions(stream, on_input)",
        (
            &["concurrency", "net"][..],
            " effects [net, concurrency]",
            Some(OuterArity(2)),
        ),
    ),
];

#[test]
fn http2_join_adapter_charges_only_admitted_builtin_invocations() {
    assert_source_cases(
        BUILTIN_EFFECT_CASES,
        |args, (effects, clause, rejection)| {
            const INPUTS: &str = "worker: Task<Int>, stream: NetStream, tx: Sender<Int>, on_input: fn(StreamInput) -> List<StreamAdapterAction>";
            let call = adapter_call(args);
            let source = |clause: &str| {
                format!(
                    "fn direct({INPUTS}) -> ()\n {call}\n ()\nend\n\
                 pub fn wrapper({INPUTS}) -> (){clause}\n direct(worker, stream, tx, on_input)\nend\nfn identity<T>(item: T) -> T\n item\nend\n"
                )
            };
            let module = adapter_caller(veln_stdlib::PACKAGE_NAME, &source(""));
            assert_wrapper_effect_requirements(&module, effects, rejection);

            // Give the wrapper exactly the admitted row so an unrelated missing
            // effect cannot stop the original invocation diagnostic before Core.
            let complete_source = source(clause);
            let complete = if clause.is_empty() {
                module
            } else {
                adapter_caller(veln_stdlib::PACKAGE_NAME, &complete_source)
            };
            assert_completed_wrapper(
                &complete,
                args,
                &format!("use net\n{complete_source}"),
                rejection,
            );
        },
    );
}

fn assert_completed_wrapper(
    module: &SurfaceModule,
    args: &str,
    source: &str,
    rejection: Option<BuiltinDiagnostic<'_>>,
) {
    let surface = analyze_surface_module(module);
    let checked = lower_checked_surface_module(module);
    let stages = [&surface[..], &checked.diagnostics[..]];
    match rejection {
        Some(Unresolved) => {
            for diagnostics in stages {
                assert_unresolved_worker_operand(module, diagnostics);
            }
            assert!(checked.core.is_none());
        }
        Some(OuterArity(count)) => {
            let expr = adapter_call_expr(module, 0);
            for diagnostics in stages {
                assert_rejected_arity_diagnostics(args, diagnostics, expr, count, &[]);
            }
            assert!(checked.core.is_none());
        }
        Some(InnerArity(operand, expected, actual) | SurfaceArity(operand, expected, actual)) => {
            let message = format!("expects {expected} argument(s), but got {actual}");
            let id = "core.call_arity_mismatch";
            if matches!(rejection, Some(SurfaceArity(..))) {
                assert_builtin_operand_diagnostic(&surface, source, operand, id, &message);
            } else {
                assert!(surface.is_empty(), "{surface:#?}");
            }
            assert_builtin_operand_diagnostic(&checked.diagnostics, source, operand, id, &message);
        }
        Some(SendItemMismatch) => {
            for diagnostics in stages {
                assert_builtin_operand_diagnostic(
                    diagnostics,
                    source,
                    "\"wrong\"",
                    "type.mismatch",
                    "expected `Int`",
                );
            }
        }
        None => {
            for diagnostics in stages {
                assert!(diagnostics.is_empty(), "{diagnostics:#?}");
            }
        }
    }
    assert_eq!(checked.ir.is_some(), rejection.is_none());
}

fn assert_wrapper_effect_requirements(
    module: &SurfaceModule,
    expected_effects: &[&str],
    rejection: Option<BuiltinDiagnostic<'_>>,
) {
    let environment = TypeEnvironment::from_module(module);
    let mut effects = environment
        .function_for(&module.functions[0])
        .unwrap()
        .effects
        .clone();
    effects.sort_unstable();
    assert_eq!(effects, expected_effects);

    let surface = analyze_surface_module(module);
    let checked = lower_checked_surface_module(module);
    for diagnostics in [&surface, &checked.diagnostics] {
        if let Some(BuiltinDiagnostic::OuterArity(count)) = rejection {
            assert_rejected_arity_diagnostics(
                "wrapper without a clause",
                diagnostics,
                adapter_call_expr(module, 0),
                count,
                expected_effects,
            );
            continue;
        }
        let missing = diagnostics
            .iter()
            .filter(|d| d.id == "effect.missing_public")
            .collect::<Vec<_>>();
        assert_eq!(missing.len(), expected_effects.len(), "{diagnostics:#?}");
        for label in expected_effects {
            assert!(
                missing
                    .iter()
                    .any(|d| d.message.contains(&format!("`{label}`"))),
                "missing `{label}` in {diagnostics:#?}"
            );
        }
        if matches!(rejection, Some(BuiltinDiagnostic::Unresolved)) {
            assert_eq!(
                diagnostics.len(),
                expected_effects.len() + 1,
                "{diagnostics:#?}"
            );
            assert_unresolved_worker_operand(module, &diagnostics[..1]);
        }
    }
}

fn assert_builtin_operand_diagnostic(
    diagnostics: &[Diagnostic],
    source: &str,
    operand: &str,
    id: &str,
    message: &str,
) {
    let [diagnostic] = diagnostics else {
        panic!("expected only {id}, got {diagnostics:#?}");
    };
    assert_eq!(diagnostic.id, id);
    assert!(diagnostic.message.contains(message), "{diagnostic:?}");
    let span = diagnostic
        .span
        .as_ref()
        .expect("located builtin diagnostic");
    let start = source.find(operand).expect("diagnosed builtin operand");
    assert_eq!(span.file.as_str(), "caller.veln");
    assert_eq!(
        (span.start.offset, span.end.offset),
        (start, start + operand.len()),
        "{diagnostic:?}"
    );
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
