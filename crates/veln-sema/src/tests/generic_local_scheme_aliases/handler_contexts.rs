use super::*;

const HANDLER: &str =
    "effect Ask\n ask() -> Int\nend\nhandler answer(values: Vec<Int>) for Ask\n ask() => 42\nend\n";
const NOISY: &str =
    "fn noisy<T>(callback: fn(T) -> T, value: Vec<T>) -> Vec<T> effects [stdio]\n value\nend\n";

// A handler's construction parameter context selects the same ordinary instance in body
// checking, the expression collector, and the separately visited lexical region.
#[test]
fn generic_local_scheme_aliases_keep_handler_parameter_context() {
    for call in [
        "call(id, [])",
        "noisy(identity, [])",
        "call<Int>(id, [])",
        "call(selected, [])",
    ] {
        for argument in [call.to_string(), format!("begin\n {call}\n end")] {
            for declared in ["", "stdio"] {
                let effects = if declared.is_empty() {
                    String::new()
                } else {
                    format!(" effects [{declared}]")
                };
                let source = format!(
                    "{HANDLER}{IDENTITY}{NOISY}fn wrapper() -> Int\n let id = identity\n let call = noisy\n let selected: fn(Int) -> Int = id\n handle perform Ask::ask() with answer({argument})\nend\npub fn entry() -> Int{effects}\n wrapper()\nend\n"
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
                assert_eq!(wrapper_effects(&module), ["stdio"], "{source}");
                if declared.is_empty() {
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
                    assert_handler_argument_lowering(
                        lowered.core.as_ref().unwrap(),
                        lowered.ir.as_ref().unwrap(),
                    );
                }
            }
        }
    }
}

fn assert_handler_argument_lowering(core: &veln_core::CheckedProgram, ir: &veln_ir::TypedProgram) {
    let (core, ir) = handler_argument_expressions(core, ir);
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

// Locate the handler construction argument, transparently unwrapping its lexical region.
fn handler_argument_expressions<'a>(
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
    let CoreExprKind::Handle { entries, .. } = &expr.kind else {
        panic!()
    };
    let veln_ir::IrExprKind::Handle {
        entries: ir_entries,
        ..
    } = &value.kind
    else {
        panic!()
    };
    let mut core = &entries[0].context_args[0];
    let mut ir = &ir_entries[0].context_args[0];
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
fn generic_local_scheme_aliases_handler_context_completes_siblings_and_pending_locals() {
    for initializer in ["[]", "empty()"] {
        for argument in ["call(id, ys)", "begin\n let n = call(id, ys)\n n\n end"] {
            let source = format!(
                "effect Ask\n ask() -> Int\nend\nhandler answer(fixed: Vec<Int>, values: Vec<Int>) for Ask\n ask() => 42\nend\n{IDENTITY}{NOISY}fn empty<T>() -> Vec<T>\n []\nend\nfn wrapper() -> Int\n let id = identity\n let call = noisy\n let xs = {initializer}\n let ys = xs\n let result = handle perform Ask::ask() with answer(xs, {argument})\n let later = call(id, ys)\n result\nend\npub fn entry() -> Int\n wrapper()\nend\n"
            );
            let (module, diagnostics) = analyze(&source);
            assert_eq!(wrapper_effects(&module), ["stdio"], "{source}");
            assert_eq!(diagnostics.len(), 1, "{source}\n{diagnostics:#?}");
            assert_eq!(diagnostics[0].id, "effect.missing_public");
            let checked = facts(&module, "wrapper");
            assert_eq!(
                checked.generic.len(),
                if initializer == "[]" { 2 } else { 3 }
            );
            assert!(
                checked
                    .generic
                    .values()
                    .all(|i| i.result == Type::vec(Type::int()))
            );
        }
    }
}

#[test]
fn generic_local_scheme_aliases_handler_checked_argument_query_uses_declared_context() {
    // identity's argument query must check the handle, including its construction
    // arguments; the handle's Int result must not replace their Vec<Int> context.
    for argument in ["call(id, xs)", "begin\n call(id, xs)\n end"] {
        let source = format!(
            "{HANDLER}{IDENTITY}{NOISY}fn wrapper() -> Int\n let id = identity\n let call = noisy\n let xs = []\n let n = id(handle perform Ask::ask() with answer({argument}))\n let later = call(id, xs)\n n\nend\npub fn entry() -> Int\n wrapper()\nend\n"
        );
        let (module, diagnostics) = analyze(&source);
        assert_eq!(wrapper_effects(&module), ["stdio"], "{source}");
        assert_eq!(diagnostics.len(), 1, "{source}\n{diagnostics:#?}");
        assert_eq!(diagnostics[0].id, "effect.missing_public");
        let checked = facts(&module, "wrapper");
        assert_eq!(checked.generic.len(), 3);
        assert!(
            checked
                .generic
                .values()
                .any(|i| i.target_name == "identity" && i.result == Type::int())
        );
        assert!(
            checked
                .generic
                .values()
                .filter(|i| i.target_name == "noisy")
                .all(|i| i.result == Type::vec(Type::int()))
        );
    }
}

#[test]
fn generic_local_scheme_aliases_handler_context_uses_import_owner_and_visibility() {
    for public in [true, false] {
        for argument in ["call(id, [])", "begin\n call(id, [])\n end"] {
            let visibility = if public { "pub " } else { "" };
            let module = merged_modules_with_identities(vec![
                (
                    "api",
                    SourceFile::new(
                        "api.veln",
                        format!(
                            "pub effect Ask\n ask() -> Int\nend\n{visibility}handler answer(values: Vec<Int>) for Ask\n ask() => 42\nend\n"
                        ),
                    ),
                ),
                (
                    "app",
                    SourceFile::new(
                        "app.veln",
                        format!(
                            "use api as selected\neffect Other\n other() -> Int\nend\nhandler answer(values: Vec<String>) for Other\n other() => 0\nend\n{IDENTITY}{NOISY}fn wrapper() -> Int\n let id = identity\n let call = noisy\n handle perform selected::Ask::ask() with selected::answer({argument})\nend\n"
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
                assert_eq!(wrapper.effects, ["stdio"]);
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
fn generic_local_scheme_aliases_rejected_handler_arguments_do_not_complete_locals() {
    for arguments in [
        "call(xs, id, perform Supply::supply())",
        "call(xs, id, perform Supply::supply()), 1",
        "call(xs, id, perform Supply::supply()), true",
        "call(xs, id, perform Supply::supply()), \"bad\"",
        "begin\n call(xs, id, perform Supply::supply())\n end, \"bad\"",
    ] {
        let source = format!(
            "effect Ask\n ask() -> Int\nend\nhandler answer(value: Vec<Int>, flag: Bool) for Ask\n ask() => 42\nend\neffect Supply\n supply() -> Int\nend\n{IDENTITY}fn noisy<T>(xs: Vec<Int>, callback: fn(T) -> T, n: Int) -> Vec<Int> effects [time]\n []\nend\nfn wrapper() -> ()\n let call = noisy\n let id = identity\n let xs = []\n let ys = xs\n handle perform Ask::ask() with answer({arguments})\n let fixed: Vec<String> = ys\n let good = id(xs)\n let other = id(42)\n ()\nend\npub fn entry() -> () effects [Supply]\n wrapper()\nend\n"
        );
        let (module, diagnostics) = analyze(&source);
        assert!(!diagnostics.is_empty(), "{source}");
        assert!(
            !diagnostics.iter().any(|d| d.id == "effect.missing_public"),
            "{source}\n{diagnostics:#?}"
        );
        assert_eq!(wrapper_effects(&module), ["Supply"], "{source}");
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
                .any(|i| i.result == Type::vec(Type::string()))
        );
        assert!(checked.generic.values().any(|i| i.result == Type::int()));
    }
}

#[test]
fn generic_local_scheme_aliases_handler_context_rejects_callback_selection() {
    for argument in ["call(bad, [])", "begin\n call(bad, [])\n end"] {
        let source = format!(
            "{HANDLER}fn effectful<T>(value: T) -> T effects [time]\n value\nend\n{NOISY}fn wrapper() -> Int\n let bad = effectful\n let call = noisy\n handle perform Ask::ask() with answer({argument})\nend\npub fn entry() -> Int\n wrapper()\nend\n"
        );
        let (module, diagnostics) = analyze(&source);
        assert!(!diagnostics.is_empty(), "{source}");
        assert_eq!(wrapper_effects(&module), Vec::<String>::new(), "{source}");
        let checked = facts(&module, "wrapper");
        assert!(checked.generic.is_empty());
        assert!(checked.generic_values.is_empty());
    }
}

#[test]
fn generic_local_scheme_aliases_handler_argument_effects_obey_handler_order() {
    for argument in [
        "call(id, perform Supply::supply())",
        "begin\n call(id, perform Supply::supply())\n end",
    ] {
        for outer in [false, true] {
            let first = if outer { "supply(),\n " } else { "" };
            let source = format!(
                "{HANDLER}{IDENTITY}{NOISY}effect Supply\n supply() -> Vec<Int>\nend\nhandler supply() for Supply\n supply() => []\nend\nfn wrapper() -> Int\n let id = identity\n let call = noisy\n handle perform Ask::ask() with\n {first}answer({argument}),\n supply()\n end\nend\n"
            );
            let (module, diagnostics) = analyze(&source);
            assert!(diagnostics.is_empty(), "{source}\n{diagnostics:#?}");
            assert_eq!(
                wrapper_effects(&module),
                if outer {
                    vec!["stdio"]
                } else {
                    vec!["Supply", "stdio"]
                },
                "{source}"
            );
        }
    }
    let source = format!(
        "{IDENTITY}effect Ask\n ask() -> Vec<Int>\nend\nhandler answer(values: Vec<Int>) for Ask\n ask() => []\nend\nfn wrapper() -> Vec<Int>\n let id = identity\n handle perform Ask::ask() with answer(id(perform Ask::ask()))\nend\n"
    );
    let (module, diagnostics) = analyze(&source);
    assert!(diagnostics.is_empty(), "{diagnostics:#?}");
    assert_eq!(wrapper_effects(&module), ["Ask"]);
}

#[test]
fn generic_local_scheme_aliases_handler_context_has_bounded_work() {
    for block in [false, true] {
        let measurements = [16, 32, 64].map(|count| {
            let argument = if block { "begin\n call(id, [])\n end" } else { "call(id, [])" };
            let body = format!(" handle perform Ask::ask() with answer({argument})\n").repeat(count);
            let source = SourceFile::new("main.veln", format!(
                "{HANDLER}{IDENTITY}{NOISY}fn wrapper() -> ()\n let id = identity\n let call = noisy\n{body} ()\nend\n"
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
            assert_eq!(wrapper_effects(&module), ["stdio"]);
            let work = clones + crate::aggregate_type_join::take_work();
            eprintln!("handler context block={block} count={count}: parse={parse_time:?}, lower={lower_time:?}, analyze={analyze_time:?}, work={work}");
            work
        });
        for pair in measurements.windows(2) {
            assert!(pair[1] <= pair[0] * 3, "block={block}: {measurements:?}");
        }
    }
}

#[test]
fn generic_local_scheme_aliases_rejected_handler_context_rolls_back_known_completion() {
    for arguments in [
        "xs, call(id, xs), \"bad\"",
        "xs, begin\n call(id, xs)\n end, \"bad\"",
        "xs, call(id, xs)",
        "xs, call(id, xs), true, 1",
    ] {
        let source = format!(
            "effect Ask\n ask() -> Int\nend\nhandler answer(fixed: Vec<Int>, value: Vec<Int>, flag: Bool) for Ask\n ask() => 42\nend\n{IDENTITY}{NOISY}fn wrapper() -> ()\n let id = identity\n let call = noisy\n let xs = []\n let ys = xs\n handle perform Ask::ask() with answer({arguments})\n let fixed: Vec<String> = ys\n let good = id(xs)\n let other = id(42)\n ()\nend\n"
        );
        let (module, diagnostics) = analyze(&source);
        assert!(!diagnostics.is_empty(), "{source}");
        assert_eq!(
            wrapper_effects(&module),
            Vec::<String>::new(),
            "{source}\n{diagnostics:#?}"
        );
        let checked = facts(&module, "wrapper");
        assert_eq!(checked.generic.len(), 2, "{source}");
        assert!(checked.generic_values.is_empty());
        assert!(
            checked
                .generic
                .values()
                .any(|i| i.target_name == "identity" && i.result == Type::vec(Type::string()))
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
fn generic_local_scheme_aliases_handler_argument_scope_does_not_leak() {
    let source = format!(
        "{HANDLER}{IDENTITY}{NOISY}fn wrapper() -> Int\n let id = identity\n let call = noisy\n let xs = []\n let ys = xs\n handle perform Ask::ask() with answer(begin\n let inside = []\n call(id, inside)\n end)\n let inside = []\n let local_fixed: Vec<String> = inside\n let fixed: Vec<String> = ys\n let good = id(xs)\n 42\nend\n"
    );
    let (module, diagnostics) = analyze(&source);
    assert!(diagnostics.is_empty(), "{diagnostics:#?}");
    assert_eq!(wrapper_effects(&module), ["stdio"]);
    let checked = facts(&module, "wrapper");
    assert!(
        checked
            .generic
            .values()
            .any(|i| i.target_name == "identity" && i.result == Type::vec(Type::string()))
    );
    assert!(
        checked
            .generic
            .values()
            .any(|i| i.target_name == "noisy" && i.result == Type::vec(Type::int()))
    );
}

#[test]
fn generic_local_scheme_aliases_handler_completion_reaches_later_entries_and_body() {
    for body in ["call(id, ys)", "begin\n let n = call(id, ys)\n n\n end"] {
        let source = format!(
            "{HANDLER}{IDENTITY}{NOISY}effect Other\n other() -> ()\nend\nhandler other(values: Vec<Int>) for Other\n other() => ()\nend\nfn wrapper() -> Vec<Int>\n let id = identity\n let call = noisy\n let xs = []\n let ys = xs\n handle {body} with\n answer(xs),\n other(call(id, ys))\n end\nend\npub fn entry() -> Vec<Int>\n wrapper()\nend\n"
        );
        let (module, diagnostics) = analyze(&source);
        assert_eq!(wrapper_effects(&module), ["stdio"], "{source}");
        assert_eq!(diagnostics.len(), 1, "{source}\n{diagnostics:#?}");
        assert_eq!(diagnostics[0].id, "effect.missing_public");
        let checked = facts(&module, "wrapper");
        assert_eq!(checked.generic.len(), 2);
        assert!(
            checked
                .generic
                .values()
                .all(|i| i.result == Type::vec(Type::int()))
        );
    }
}
