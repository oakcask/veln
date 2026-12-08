use super::binding_effects::binding_call_instances;
use super::*;

const FIXED: &str = "fn noisy<T>(items: Dict<String, Int>, value: T) -> T effects [stdio]\n stdio::println(\"body\")\n value\nend\n";

fn assert_dictionary_instance(source: &str, params: Vec<Type>, result: Type) {
    let (module, diagnostics) = analyze(source);
    assert_eq!(diagnostics.len(), 1, "{source}\n{diagnostics:#?}");
    assert_eq!(diagnostics[0].id, "effect.missing_public");
    assert_eq!(
        diagnostics[0].related[0]
            .as_object()
            .unwrap()
            .iter()
            .find(|(key, _)| key == "message")
            .unwrap()
            .1
            .as_text()
            .unwrap(),
        "Call to `wrapper` requires this effect."
    );
    assert_eq!(
        TypeEnvironment::from_module(&module)
            .function("wrapper")
            .unwrap()
            .effects,
        ["stdio"]
    );
    let instances = binding_call_instances(&module);
    assert_eq!(instances.len(), 1, "{source}\n{instances:#?}");
    assert_eq!(instances[0].0, "noisy");
    assert_eq!(instances[0].1.as_slice(), params.as_slice(), "{source}");
    assert_eq!(instances[0].2, result, "{source}");
    assert_lowered_dictionary_instance(source, &params, &result);
}

// Verify lowering separately from source-level acceptance and effect diagnostics.
fn assert_lowered_dictionary_instance(source: &str, params: &[Type], result: &Type) {
    let (module, diagnostics) = analyze(&source.replace(
        "pub fn entry() -> ()",
        "pub fn entry() -> () effects [stdio]",
    ));
    assert!(diagnostics.is_empty(), "{source}\n{diagnostics:#?}");
    // The accepted owner and concrete instance must also survive lowering.
    let lowered = lower_checked_surface_module(&module);
    assert!(
        lowered.diagnostics.is_empty(),
        "{source}\n{:#?}",
        lowered.diagnostics
    );
    let core = lowered.core.unwrap();
    let ir = lowered.ir.unwrap();
    let core = core.functions.iter().find(|f| f.name == "wrapper").unwrap();
    let ir = ir.functions.iter().find(|f| f.name == "wrapper").unwrap();
    let expr = core
        .body
        .iter()
        .find_map(|stmt| match &stmt.kind {
            CoreStmtKind::Let { name, expr, .. } if name == "result" => Some(expr),
            _ => None,
        })
        .unwrap();
    let value = ir
        .body
        .iter()
        .find_map(|stmt| match &stmt.kind {
            veln_ir::IrStmtKind::Let { name, value, .. } if name == "result" => Some(value),
            _ => None,
        })
        .unwrap();
    assert_dictionary_call_signature(expr, value, params, result);
}

fn assert_dictionary_call_signature(
    expr: &veln_core::CoreExpr,
    value: &veln_ir::IrExpr,
    params: &[Type],
    result: &Type,
) {
    let CoreExprKind::Call {
        target: CoreCallTarget::Function(owner),
        args,
    } = &expr.kind
    else {
        panic!("{expr:#?}")
    };
    let veln_ir::IrExprKind::Call {
        target: veln_ir::IrCallTarget::Function(ir_owner),
        args: ir_args,
    } = &value.kind
    else {
        panic!("{value:#?}")
    };
    assert_eq!(owner, "noisy");
    assert_eq!(ir_owner, owner);
    let expected_params = params
        .iter()
        .map(crate::type_lowering::core_type)
        .collect::<Vec<_>>();
    assert_eq!(
        args.iter().map(|a| a.ty.clone()).collect::<Vec<_>>(),
        expected_params
    );
    assert_eq!(
        ir_args.iter().map(|a| a.ty.clone()).collect::<Vec<_>>(),
        expected_params
    );
    assert_eq!(expr.ty, crate::type_lowering::core_type(result));
    assert_eq!(value.ty, expr.ty);
}

#[test]
fn generic_local_scheme_aliases_dictionary_context_keeps_invocation_effects() {
    let dict = Type::dict(Type::string(), Type::int());
    for callee in ["noisy", "call", "next", "noisy<Int>", "next<Int>"] {
        for (bindings, argument) in [
            ("let xs = {}", "xs"),
            ("let xs = {}\n let fixed: Dict<String, Int> = xs", "xs"),
            (
                "let xs = {}\n let ys = xs\n let fixed: Dict<String, Int> = ys",
                "xs",
            ),
            ("let xs = {}\n let ys = xs\n consume(ys)", "xs"),
            ("let xs: Dict<String, Int> = {}", "xs"),
            ("", "{}"),
        ] {
            assert_dictionary_instance(
                &format!(
                    "{FIXED}fn consume(items: Dict<String, Int>) -> ()\n ()\nend\nfn wrapper() -> ()\n let call = noisy\n let next = call\n {bindings}\n let result = {callee}({argument}, 42)\n ()\nend\npub fn entry() -> ()\n wrapper()\nend\n"
                ),
                vec![dict.clone(), Type::int()],
                Type::int(),
            );
        }
    }
}

#[test]
fn generic_local_scheme_aliases_dictionary_type_argument_and_empty_record_are_distinct() {
    let noisy = "fn noisy<T>(value: T) -> T effects [stdio]\n value\nend\n";
    for (bindings, call, ty) in [
        (
            "let xs = {}",
            "call<Dict<String, Int>>(xs)",
            Type::dict(Type::string(), Type::int()),
        ),
        (
            "",
            "call<Dict<String, Int>>({})",
            Type::dict(Type::string(), Type::int()),
        ),
        ("let xs = {}", "call(xs)", Type::Record(vec![])),
        ("", "call({})", Type::Record(vec![])),
    ] {
        assert_dictionary_instance(
            &format!(
                "{noisy}fn wrapper() -> ()\n let call = noisy\n {bindings}\n let result = {call}\n ()\nend\npub fn entry() -> ()\n wrapper()\nend\n"
            ),
            vec![ty.clone()],
            ty,
        );
    }
}

#[test]
fn generic_local_scheme_aliases_rejected_dictionary_calls_restore_completion() {
    for callee in ["rejected", "rejected<Int>", "reject", "reject<Int>"] {
        for argument in [
            "ys",
            "begin\n let selected: Dict<Int, Int> = ys\n ys\n end",
            "identity<Dict<Int, Int>>(ys)",
        ] {
            let source = format!(
                "{FIXED}{IDENTITY}fn rejected<T>(items: Dict<Int, Int>, value: T, flag: Bool) -> T effects [time]\n value\nend\nfn evaluated() -> Int effects [fs]\n 0\nend\nfn wrapper() -> ()\n let call = noisy\n let reject = rejected\n let xs = {{}}\n let ys = xs\n let bad = {callee}({argument}, 42, evaluated())\n let fixed: Dict<String, Int> = xs\n let result = call(ys, 42)\n ()\nend\npub fn entry() -> () effects [fs, stdio]\n wrapper()\nend\n"
            );
            let (module, diagnostics) = analyze(&source);
            assert_eq!(diagnostics.len(), 1, "{source}\n{diagnostics:#?}");
            assert_eq!(diagnostics[0].id, "type.mismatch");
            assert_eq!(
                TypeEnvironment::from_module(&module)
                    .function("wrapper")
                    .unwrap()
                    .effects,
                ["fs", "stdio"],
                "{source}"
            );
            let checked = facts(&module, "wrapper");
            assert_eq!(checked.generic.len(), 1, "{source}");
            let instance = checked.generic.values().next().unwrap();
            assert_eq!(instance.target_name, "noisy");
            assert_eq!(
                instance.params,
                [Type::dict(Type::string(), Type::int()), Type::int()]
            );
        }
    }
}

#[test]
fn generic_local_scheme_aliases_dictionary_completion_restores_lexical_groups() {
    let source = "fn xs() -> Bool\n true\nend\nfn noisy<T>(value: T) -> T effects [stdio]\n value\nend\nfn wrapper() -> ()\n let call = noisy\n begin\n let xs = {}\n let ys = xs\n let fixed: Dict<Int, String> = ys\n let result = call(xs)\n ()\n end\n begin\n let xs = {}\n let ys = xs\n let fixed: Dict<String, Int> = ys\n let result = call(xs)\n ()\n end\n let outer = call(xs)\n ()\nend\npub fn entry() -> () effects [stdio]\n wrapper()\nend\n";
    let (module, diagnostics) = analyze(source);
    assert!(diagnostics.is_empty(), "{diagnostics:#?}");
    assert_eq!(
        TypeEnvironment::from_module(&module)
            .function("wrapper")
            .unwrap()
            .effects,
        ["stdio"]
    );
    let instances = binding_call_instances(&module);
    assert_eq!(instances.len(), 3);
    assert!(
        instances
            .iter()
            .any(|i| i.0 == "noisy" && i.2.render() == "fn() -> Bool")
    );
    for dict in [
        Type::dict(Type::int(), Type::string()),
        Type::dict(Type::string(), Type::int()),
    ] {
        assert!(
            instances
                .iter()
                .any(|i| i.0 == "noisy" && i.1.as_slice() == [dict.clone()] && i.2 == dict)
        );
    }
}
