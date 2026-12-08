use super::*;

const CONSUME: &str = "effect Consume\n take(value: Vec<Int>) -> ()\nend\n";
const NOISY: &str =
    "fn noisy<T>(callback: fn(T) -> T, value: Vec<T>) -> Vec<T> effects [stdio]\n value\nend\n";

// An operation's parameter context selects the same ordinary instance in body
// checking, the expression collector, and the separately visited lexical region.
#[test]
fn generic_local_scheme_aliases_keep_operation_parameter_context() {
    for call in [
        "call(id, [])",
        "noisy(identity, [])",
        "call<Int>(id, [])",
        "call(selected, [])",
    ] {
        for argument in [call.to_string(), format!("begin\n {call}\n end")] {
            for declared in ["Consume", "Consume, stdio"] {
                let source = format!(
                    "{CONSUME}{IDENTITY}{NOISY}fn wrapper() -> ()\n let id = identity\n let call = noisy\n let selected: fn(Int) -> Int = id\n perform Consume::take({argument})\nend\npub fn entry() -> () effects [{declared}]\n wrapper()\nend\n"
                );
                let (module, diagnostics) = analyze(&source);
                let checked = facts(&module, "wrapper");
                let instance = checked
                    .generic
                    .values()
                    .find(|i| i.target_name == "noisy")
                    .unwrap();
                assert_eq!(
                    instance.params,
                    [
                        Type::function(vec![Type::int()], Type::int(), vec![]),
                        Type::vec(Type::int())
                    ],
                    "{source}"
                );
                assert_eq!(instance.result, Type::vec(Type::int()), "{source}");
                assert_eq!(wrapper_effects(&module), ["Consume", "stdio"], "{source}");
                if declared == "Consume" {
                    assert_eq!(diagnostics.len(), 1, "{source}\n{diagnostics:#?}");
                    assert_eq!(diagnostics[0].id, "effect.missing_public");
                    assert!(diagnostics[0].message.contains("`stdio`"));
                    assert_eq!(diagnostics[0].related.len(), 1);
                } else {
                    assert!(diagnostics.is_empty(), "{source}\n{diagnostics:#?}");
                    let lowered = lower_checked_surface_module(&module);
                    assert!(
                        lowered.diagnostics.is_empty(),
                        "{source}\n{:#?}",
                        lowered.diagnostics
                    );
                    assert_operation_argument_lowering(
                        lowered.core.as_ref().unwrap(),
                        lowered.ir.as_ref().unwrap(),
                    );
                }
            }
        }
    }
}

#[test]
fn generic_local_scheme_aliases_operation_handler_does_not_handle_argument_effects() {
    for argument in ["call(id, [])", "begin\n call(id, [])\n end"] {
        let source = format!(
            "{CONSUME}{IDENTITY}{NOISY}fn wrapper() -> ()\n let id = identity\n let call = noisy\n perform Consume::take({argument})\nend\nhandler discard() for Consume\n take(value) => ()\nend\npub fn entry() -> ()\n handle wrapper() with discard()\nend\n"
        );
        let (module, diagnostics) = analyze(&source);
        assert_eq!(wrapper_effects(&module), ["Consume", "stdio"], "{source}");
        assert_eq!(diagnostics.len(), 1, "{source}\n{diagnostics:#?}");
        assert_eq!(diagnostics[0].id, "effect.missing_public");
        assert!(diagnostics[0].message.contains("`stdio`"));
        assert_eq!(diagnostics[0].related.len(), 1);
    }
}

#[test]
fn generic_local_scheme_aliases_operation_context_uses_import_owner_and_visibility() {
    for public in [true, false] {
        for argument in ["call(id, [])", "begin\n call(id, [])\n end"] {
            let visibility = if public { "pub " } else { "" };
            let module = merged_modules_with_identities(vec![
                (
                    "api",
                    SourceFile::new("api.veln", format!("{visibility}{CONSUME}")),
                ),
                (
                    "app",
                    SourceFile::new(
                        "app.veln",
                        format!(
                            "use api as selected\neffect Consume\n take(value: Vec<String>) -> ()\nend\n{IDENTITY}{NOISY}fn wrapper() -> ()\n let id = identity\n let call = noisy\n perform selected::Consume::take({argument})\nend\n"
                        ),
                    ),
                ),
            ]);
            let diagnostics = analyze_surface_module(&module);
            let environment = TypeEnvironment::from_module(&module);
            let wrapper = environment
                .function_path_in_owner(&["wrapper".into()], Some("app"), None)
                .unwrap();
            let checked = facts(&module, "wrapper");
            if public {
                assert!(diagnostics.is_empty(), "{diagnostics:#?}");
                assert_eq!(wrapper.effects, ["api::Consume", "stdio"]);
                assert_eq!(checked.generic.len(), 1);
                assert_eq!(
                    checked.generic.values().next().unwrap().result,
                    Type::vec(Type::int())
                );
                assert_eq!(checked.generic_values.len(), 1);
            } else {
                assert!(!diagnostics.is_empty());
                assert!(!wrapper.effects.iter().any(|effect| effect == "stdio"));
                assert!(checked.generic.is_empty());
                assert!(checked.generic_values.is_empty());
            }
        }
    }
}

#[test]
fn generic_local_scheme_aliases_rejected_operation_context_does_not_complete_locals() {
    for arguments in [
        "call(xs, id, perform Supply::supply())",
        "call(xs, id, perform Supply::supply()), 1",
        "call(xs, id, perform Supply::supply()), true",
        "call(xs, id, perform Supply::supply()), \"bad\"",
        "begin\n call(xs, id, perform Supply::supply())\n end, \"bad\"",
    ] {
        // The first parameter could complete xs to Vec<Int>, but the callback
        // stays unresolved: the callee result does not constrain its binder.
        // Supply is independently evaluated; rejected callee time is not.
        let source = format!(
            "effect Consume\n take(value: Vec<Int>, flag: Bool) -> ()\nend\neffect Supply\n supply() -> Int\nend\n{IDENTITY}fn noisy<T>(xs: Vec<Int>, callback: fn(T) -> T, n: Int) -> Vec<Int> effects [time]\n []\nend\nfn wrapper() -> ()\n let call = noisy\n let id = identity\n let xs = []\n let ys = xs\n perform Consume::take({arguments})\n let fixed: Vec<String> = ys\n let good = id(xs)\n let other = id(42)\n ()\nend\npub fn entry() -> () effects [Consume, Supply]\n wrapper()\nend\n"
        );
        let (module, diagnostics) = analyze(&source);
        assert!(!diagnostics.is_empty(), "{source}");
        assert!(
            !diagnostics.iter().any(|d| d.id == "effect.missing_public"),
            "{source}\n{diagnostics:#?}"
        );
        assert_eq!(wrapper_effects(&module), ["Consume", "Supply"], "{source}");
        let checked = facts(&module, "wrapper");
        assert_eq!(checked.generic.len(), 2, "{source}");
        assert!(
            checked
                .generic
                .values()
                .all(|i| i.target_name == "identity")
        );
        assert!(checked.generic_values.is_empty());
        assert!(
            checked
                .generic
                .values()
                .filter(|i| i.target_name == "identity")
                .any(|i| i.result == Type::vec(Type::string())),
            "{source}\n{diagnostics:#?}"
        );
        assert!(
            checked
                .generic
                .values()
                .any(|i| i.target_name == "identity" && i.result == Type::int())
        );
    }
}

#[test]
fn generic_local_scheme_aliases_operation_context_rejects_callback_selection() {
    for argument in ["call(bad, [])", "begin\n call(bad, [])\n end"] {
        let source = format!(
            "{CONSUME}fn effectful<T>(value: T) -> T effects [time]\n value\nend\n{NOISY}fn wrapper() -> ()\n let bad = effectful\n let call = noisy\n perform Consume::take({argument})\nend\npub fn entry() -> () effects [Consume]\n wrapper()\nend\n"
        );
        let (module, diagnostics) = analyze(&source);
        assert!(!diagnostics.is_empty(), "{source}");
        assert_eq!(wrapper_effects(&module), ["Consume"], "{source}");
        let checked = facts(&module, "wrapper");
        assert!(checked.generic.is_empty());
        assert!(checked.generic_values.is_empty());
    }
}

fn assert_operation_argument_lowering(
    core: &veln_core::CheckedProgram,
    ir: &veln_ir::TypedProgram,
) {
    let (core, ir) = operation_argument_expressions(core, ir);
    let CoreExprKind::Call { target, args } = &core.kind else {
        panic!()
    };
    let veln_ir::IrExprKind::Call {
        target: ir_target,
        args: ir_args,
    } = &ir.kind
    else {
        panic!()
    };
    assert!(
        matches!(target, CoreCallTarget::Function(name) | CoreCallTarget::CallbackBoundary {target: veln_core::CoreCallbackTarget::Function(name), ..} if name == "noisy"),
        "{target:#?} {ir_target:#?}"
    );
    assert!(
        matches!(ir_target, veln_ir::IrCallTarget::Function(name) | veln_ir::IrCallTarget::CallbackBoundary {target: veln_ir::IrCallbackTarget::Function(name), ..} if name == "noisy"),
        "{target:#?} {ir_target:#?}"
    );
    assert_eq!(core.ty, CoreType::vec(CoreType::int()));
    assert_eq!(ir.ty, core.ty);
    assert_eq!(args[1].ty, core.ty);
    assert_eq!(ir_args[1].ty, core.ty);
    assert_eq!(
        args[0].ty,
        CoreType::Function {
            params: vec![CoreType::int()],
            variadic: None,
            return_type: Box::new(CoreType::int()),
            effects: vec![]
        }
    );
    assert_eq!(ir_args[0].ty, args[0].ty);
}

// Locate the performed argument, transparently unwrapping its lexical region.
fn operation_argument_expressions<'a>(
    core: &'a veln_core::CheckedProgram,
    ir: &'a veln_ir::TypedProgram,
) -> (&'a veln_core::CoreExpr, &'a veln_ir::IrExpr) {
    let core = core.functions.iter().find(|f| f.name == "wrapper").unwrap();
    let ir = ir.functions.iter().find(|f| f.name == "wrapper").unwrap();
    let CoreStmtKind::Return { expr } = &core.body.last().unwrap().kind else {
        panic!()
    };
    let veln_ir::IrStmtKind::Return { value } = &ir.body.last().unwrap().kind else {
        panic!()
    };
    let CoreExprKind::Perform { args, .. } = &expr.kind else {
        panic!()
    };
    let veln_ir::IrExprKind::Perform { args: ir_args, .. } = &value.kind else {
        panic!()
    };
    let mut core = &args[0];
    let mut ir = &ir_args[0];
    if let CoreExprKind::CleanupRegion { region } = &core.kind {
        let CoreStmtKind::Return { expr } = &region.last().unwrap().kind else {
            panic!()
        };
        core = expr;
        let veln_ir::IrExprKind::CleanupRegion { region } = &ir.kind else {
            panic!()
        };
        let veln_ir::IrStmtKind::Return { value } = &region.last().unwrap().kind else {
            panic!()
        };
        ir = value;
    }
    (core, ir)
}

#[test]
fn generic_local_scheme_aliases_operation_context_completes_siblings_inside_regions() {
    let source = format!(
        "effect Consume\n take(fixed: Vec<Int>, value: Vec<Int>) -> ()\nend\n{IDENTITY}{NOISY}fn wrapper() -> ()\n let id = identity\n let call = noisy\n let xs = []\n let ys = xs\n perform Consume::take(xs, begin\n let n = call(id, ys)\n n\n end)\nend\npub fn entry() -> () effects [Consume]\n wrapper()\nend\n"
    );
    let (module, diagnostics) = analyze(&source);
    assert_eq!(wrapper_effects(&module), ["Consume", "stdio"]);
    assert_eq!(diagnostics.len(), 1, "{diagnostics:#?}");
    assert_eq!(diagnostics[0].id, "effect.missing_public");
    let checked = facts(&module, "wrapper");
    assert_eq!(checked.generic.len(), 1);
    assert_eq!(
        checked.generic.values().next().unwrap().result,
        Type::vec(Type::int())
    );
}

#[test]
fn generic_local_scheme_aliases_operation_context_has_bounded_work() {
    for block in [false, true] {
        let measurements = [16, 32, 64].map(|count| {
            let argument = if block { "begin\n call(id, [])\n end" } else { "call(id, [])" };
            let body = format!(" perform Consume::take({argument})\n").repeat(count);
            let source = SourceFile::new("main.veln", format!(
                "{CONSUME}{IDENTITY}{NOISY}fn wrapper() -> ()\n let id = identity\n let call = noisy\n{body}end\n"
            ));
            let start = std::time::Instant::now();
            let parsed = parse(&source);
            assert!(parsed.diagnostics.is_empty());
            let parse_time = start.elapsed();
            let start = std::time::Instant::now();
            let module = lower_surface_ast(&parsed.tree);
            let lower_time = start.elapsed();
            crate::aggregate_type_join::reset_work();
            let start = std::time::Instant::now();
            let (diagnostics, clones) = crate::semantic_model::measure_type_clone_nodes(|| analyze_surface_module(&module));
            let analyze_time = start.elapsed();
            assert!(diagnostics.is_empty(), "{diagnostics:#?}");
            assert_eq!(wrapper_effects(&module), ["Consume", "stdio"]);
            let work = clones + crate::aggregate_type_join::take_work();
            eprintln!("perform context block={block} count={count}: parse={parse_time:?}, lower={lower_time:?}, analyze={analyze_time:?}, work={work}");
            work
        });
        for pair in measurements.windows(2) {
            assert!(pair[1] <= pair[0] * 3, "block={block}: {measurements:?}");
        }
    }
}
