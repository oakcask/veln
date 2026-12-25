use super::*;

#[test]
fn http2_join_adapter_requires_the_runtime_task_identity() {
    for (case, params, setup, worker, expected) in [
        (
            "runtime task",
            PARAMS,
            "",
            "worker",
            &["concurrency", "std::net::IO"][..],
        ),
        (
            "same-name source task",
            "stream: NetStream, listener: Option<NetListener>",
            "type Task<T>\n Imposter(T)\nend\n",
            "Imposter(1)",
            &[][..],
        ),
        (
            "unrelated source type",
            "stream: NetStream, listener: Option<NetListener>",
            "type Other<T>\n Imposter(T)\nend\n",
            "Imposter(1)",
            &[][..],
        ),
    ] {
        let call = adapter_call(&format!("{worker}, stream, listener"));
        let module = adapter_caller(
            veln_stdlib::PACKAGE_NAME,
            &format!("{setup}fn direct({params}) -> {RESULT}\n {call}\nend\n"),
        );
        let environment = TypeEnvironment::from_module(&module);
        let mut effects = environment
            .function_for(&module.functions[0])
            .unwrap()
            .effects
            .clone();
        effects.sort_unstable();
        let surface = analyze_surface_module(&module);
        let checked = lower_checked_surface_module(&module);
        assert_eq!(effects, expected, "{case}: {surface:#?}");
        if expected.is_empty() {
            let ExprKind::Call { args, .. } = &adapter_call_expr(&module, 0).kind else {
                panic!("{case}: expected adapter call");
            };
            for diagnostics in [&surface, &checked.diagnostics] {
                let [diagnostic] = diagnostics.as_slice() else {
                    panic!("{case}: expected only worker mismatch, got {diagnostics:#?}");
                };
                assert_eq!(diagnostic.id, "type.mismatch", "{case}");
                assert_eq!(diagnostic.span.as_ref(), Some(&args[0].span), "{case}");
                if case == "same-name source task" {
                    assert!(
                        diagnostic.message.contains("runtime `Task<T>`"),
                        "{diagnostic:?}"
                    );
                }
            }
            assert!(checked.core.is_none(), "{case}");
            assert!(checked.ir.is_none(), "{case}");
        } else {
            assert!(surface.is_empty(), "{case}: {surface:#?}");
            assert!(
                checked.diagnostics.is_empty(),
                "{case}: {:#?}",
                checked.diagnostics
            );
            assert!(checked.ir.is_some(), "{case}");
        }
    }
}

#[test]
fn unresolved_calls_in_http2_join_operands_do_not_complete_bindings() {
    let cases = [
        (
            "no type application",
            "missing(consume_int(xs))",
            ("String", &["name.unresolved"][..]),
        ),
        (
            "written type application",
            "missing<Int>(consume_int(xs))",
            ("String", &["name.unresolved"][..]),
        ),
        (
            "retain an operand's own mismatch",
            "missing(consume_int(xs), consume_int(1))",
            ("String", &["name.unresolved", "type.mismatch"][..]),
        ),
        ("admitted call", "consume_int(xs)", ("Int", &[][..])),
    ];
    assert_source_cases(&cases, |operand_call, (item, expected)| {
        let call = adapter_call(&format!(
            "begin\n {operand_call}\n let keep: Vec<{item}> = xs\n worker\nend, stream, listener",
        ));
        let module = adapter_caller(
            veln_stdlib::PACKAGE_NAME,
            &format!(
                "fn direct({PARAMS}) -> {RESULT}\n let xs = []\n let joined = {call}\n \
                 let keep_after: Vec<{item}> = xs\n joined\nend\n\
                 fn consume_int(xs: Vec<Int>) -> ()\n ()\nend\n"
            ),
        );
        let surface = analyze_surface_module(&module);
        let checked = lower_checked_surface_module(&module);
        for diagnostics in [&surface, &checked.diagnostics] {
            let ids = diagnostics
                .iter()
                .map(|d| d.id.as_str())
                .collect::<Vec<_>>();
            assert_eq!(ids, expected, "{diagnostics:#?}");
            if let Some(diagnostic) = diagnostics.first() {
                assert!(diagnostic.message.contains("missing"), "{diagnostic:?}");
            }
        }
        assert_eq!(checked.core.is_some(), expected.is_empty());
        assert_eq!(checked.ir.is_some(), expected.is_empty());
    });
}

#[test]
fn http2_join_adapter_rechecks_builtin_operands_after_binding_rollback() {
    let cases = [
        ("operand needs no sibling completion", "1", &["time"][..]),
        ("independently rejected operand", "true", &[][..]),
    ];
    assert_source_cases(&cases, |value, effects| {
        let call = adapter_call(&format!(
            "begin\n let xs = []\n time::monotonic_ms(consume_int(xs), time::timeout_ms(begin\n \
             let values: Vec<String> = xs\n {value}\n end))\n \
             let keep: Vec<String> = xs\n worker\n end, stream, listener"
        ));
        let module = adapter_caller(
            veln_stdlib::PACKAGE_NAME,
            &format!(
                "fn direct({PARAMS}) -> ()\n {call}\n ()\nend\n\
                 fn consume_int(xs: Vec<Int>) -> ()\n ()\nend\n"
            ),
        );
        let environment = TypeEnvironment::from_module(&module);
        assert_eq!(
            environment
                .function_for(&module.functions[0])
                .unwrap()
                .effects,
            effects
        );
    });
}
