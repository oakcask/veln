use super::*;

const APPLY: &str = "pub fn apply<T, U, effect E>(f: fn(T) -> U effects [...E], x: T) -> U effects [...E]\n f(x)\nend\n";
const CALLBACKS: &str = "fn text(x: Int) -> String\n int_to_string(x)\nend\nfn count(x: String) -> Int effects [stdio]\n stdio::println(x)\n 7\nend\n";

#[test]
fn joint_local_aliases_keep_independent_type_row_instances_and_lowered_owners() {
    for calls in [
        " let a: String = f<Int, String>(text, 42)\n let b: Int = g<String, Int>(count, \"ok\")\n",
        " let b: Int = g<String, Int>(count, \"ok\")\n let a: String = f<Int, String>(text, 42)\n",
    ] {
        let (module, diagnostics) = analyze(&format!(
            "{APPLY}{CALLBACKS}fn caller() -> () effects [stdio]\n let f = ((apply))\n let g = ((f))\n{calls} ()\nend\n"
        ));
        assert!(diagnostics.is_empty(), "{diagnostics:#?}");
        let checked = facts(&module, "caller");
        assert_eq!(checked.generic.len(), 2);
        assert!(checked.generic_values.is_empty());
        let mut results = checked
            .generic
            .values()
            .map(|instance| {
                assert_eq!(instance.target_name, "apply");
                let Type::Function {
                    params,
                    return_type,
                    effects,
                    ..
                } = &instance.params[0]
                else {
                    panic!("unexpected instance type")
                };
                assert_eq!(params, &[instance.params[1].clone()]);
                assert_eq!(return_type.as_ref(), &instance.result);
                if instance.result == Type::int() {
                    assert_eq!(effects, &["stdio"]);
                } else {
                    assert!(effects.is_empty());
                }
                instance.result.render()
            })
            .collect::<Vec<_>>();
        results.sort();
        assert_eq!(results, ["Int", "String"]);
        let env = TypeEnvironment::from_module(&module);
        let signature = env.function("apply").unwrap();
        assert_eq!(signature.effects, ["...E"]);
        assert_eq!(signature.params[1].render(), "T");
        assert_eq!(signature.return_type.render(), "U");
        let lowered = lower_checked_surface_module(&module);
        assert!(lowered.diagnostics.is_empty(), "{:#?}", lowered.diagnostics);
        let core = lowered.core.unwrap();
        let ir = lowered.ir.unwrap();
        assert_eq!(
            core.functions.iter().filter(|f| f.name == "apply").count(),
            1
        );
        assert_eq!(ir.functions.iter().filter(|f| f.name == "apply").count(), 1);
        let caller = core.functions.iter().find(|f| f.name == "caller").unwrap();
        let typed = ir.functions.iter().find(|f| f.name == "caller").unwrap();
        for (stmt, typed) in caller
            .body
            .iter()
            .skip(2)
            .take(2)
            .zip(typed.body.iter().skip(2))
        {
            let CoreStmtKind::Let { expr, .. } = &stmt.kind else {
                panic!("{stmt:?}")
            };
            let CoreExprKind::Call { target, args, .. } = &expr.kind else {
                panic!("{expr:?}")
            };
            assert_eq!(core_owner(target), "apply");
            let veln_ir::IrStmtKind::Let { value, .. } = &typed.kind else {
                panic!("{typed:?}")
            };
            let veln_ir::IrExprKind::Call {
                target: owner,
                args: typed_args,
                ..
            } = &value.kind
            else {
                panic!("{value:?}")
            };
            assert_eq!(ir_owner(owner), core_owner(target));
            assert_eq!(expr.ty, value.ty);
            assert_eq!(args[0].ty, typed_args[0].ty);
            let CoreType::Function {
                effects,
                return_type,
                ..
            } = &args[0].ty
            else {
                panic!("{args:?}")
            };
            assert_eq!(return_type.as_ref(), &expr.ty);
            assert_eq!(
                effects,
                &if expr.ty == CoreType::int() {
                    vec!["stdio".to_string()]
                } else {
                    vec![]
                }
            );
        }
    }
}

#[test]
fn joint_local_aliases_preserve_rigid_rows_empty_rows_and_unused_binders() {
    for row in ["E", "R"] {
        let (module, diagnostics) = analyze(&format!(
            "{APPLY}{CALLBACKS}\
             fn keep<T, effect E>(x: T) -> T\n x\nend\n\
             fn empty<T, effect E>() -> fn(Int) -> String effects [...E]\n text\nend\n\
             fn forward<T, U, effect {row}>(f: fn(T) -> U effects [...{row}], x: T) -> U effects [...{row}]\n let call = apply\n call<T, U>(f, x)\nend\n\
             fn rigid<effect {row}>(f: fn() -> () effects [...{row}]) -> fn() -> () effects [...{row}]\n let k = keep\n k<fn() -> () effects [...{row}]>(f)\nend\n\
             pub fn pure() -> ()\n let k = keep\n let a: Int = k<Int>(42)\n let make = empty\n let cb: fn(Int) -> String = make<Int>()\n ()\nend\n"
        ));
        assert!(diagnostics.is_empty(), "{diagnostics:#?}");
        let forward = facts(&module, "forward");
        let instance = forward.generic.values().next().unwrap();
        let Type::Function { effects, .. } = &instance.params[0] else {
            panic!("unexpected instance type")
        };
        assert_eq!(effects, &[format!("...{row}")]);
        let rigid = facts(&module, "rigid");
        let instance = rigid.generic.values().next().unwrap();
        let Type::Function { effects, .. } = &instance.result else {
            panic!("unexpected instance type")
        };
        assert_eq!(effects, &[format!("...{row}")]);
        assert!(lower_checked_surface_module(&module).diagnostics.is_empty());
    }
}

#[test]
fn joint_local_aliases_infer_private_results_and_effects_but_creation_is_pure() {
    let (module, diagnostics) = analyze(&format!(
        "{APPLY}{CALLBACKS}fn noisy<T, effect E>(x: T) -> T effects [stdio]\n stdio::println(\"body\")\n x\nend\npub fn unused() -> ()\n let call = noisy\n let again = ((call))\n ()\nend\n\
         fn wrapper()\n let call = apply\n let again = call\n again<String, Int>(count, \"ok\")\nend\n\
         pub fn caller() -> Int\n wrapper()\nend\n"
    ));
    assert_eq!(diagnostics.len(), 1, "{diagnostics:#?}");
    assert_eq!(diagnostics[0].id, "effect.missing_public");
    let env = TypeEnvironment::from_module(&module);
    assert_eq!(env.function("wrapper").unwrap().return_type, Type::int());
    assert_eq!(env.function("wrapper").unwrap().effects, ["stdio"]);
    assert!(env.function("unused").unwrap().effects.is_empty());
}

#[test]
fn joint_local_aliases_reject_bad_instances_and_keep_argument_effects() {
    for bad in [
        "call<Int>(text, 1)",
        "call<Int, String, Bool>(text, 1)",
        "call<Int, String>(count, 1)",
        "call<Int, String>(text, \"bad\")",
        "call<Int, String>(text)",
        "call<Int, String>(text, 1, 2)",
        "call<Int, Missing>(text, 1)",
        "call<String, Int>(count, absent)",
    ] {
        let (module, diagnostics) = analyze(&format!(
            "{APPLY}{CALLBACKS}pub fn caller() -> ()\n let call = apply\n let bad = {bad}\n let good: String = call<Int, String>(text, 42)\n ()\nend\n"
        ));
        assert!(!diagnostics.is_empty(), "{bad}");
        assert!(
            diagnostics.iter().all(|d| d.id != "effect.missing_public"),
            "{bad}: {diagnostics:#?}"
        );
        let checked = facts(&module, "caller");
        assert_eq!(checked.generic.len(), 1, "{bad}");
        assert_eq!(
            checked.generic.values().next().unwrap().result,
            Type::string()
        );
    }
    let (_, diagnostics) = analyze(&format!(
        "{APPLY}{CALLBACKS}fn argument() -> Bool effects [fs]\n true\nend\n\
         pub fn caller() -> ()\n let call = apply\n let bad = call<String, Int>(count, argument())\n let good: String = call<Int, String>(text, 42)\n ()\nend\n"
    ));
    let missing = diagnostics
        .iter()
        .filter(|d| d.id == "effect.missing_public")
        .collect::<Vec<_>>();
    assert_eq!(missing.len(), 1, "{diagnostics:#?}");
    assert!(missing[0].message.contains("`fs`"));
}

#[test]
fn joint_local_aliases_keep_imported_source_owner_and_visibility() {
    for (package, import) in [
        ("consumer/pkg", "use api as selected\n"),
        (
            "dependency/pkg",
            "use api as selected from \"dependency/pkg\"\n",
        ),
    ] {
        let app = format!(
            "{import}{CALLBACKS}fn apply<T, effect E>(x: T) -> T\n x\nend\nfn caller() -> () effects [stdio]\n let f = selected::apply\n let g = ((f))\n let a: String = f<Int, String>(text, 42)\n let b: Int = g<String, Int>(count, \"ok\")\n ()\nend\n"
        );
        let mut module = package_owned_module(&app, "consumer/pkg", "app");
        extend_surface_module(&mut module, package_owned_module(APPLY, package, "api"));
        let diagnostics = analyze_surface_module(&module);
        assert!(diagnostics.is_empty(), "{diagnostics:#?}");
        let checked = facts(&module, "caller");
        assert_eq!(checked.generic.len(), 2);
        assert!(
            checked
                .generic
                .values()
                .all(|i| i.target_name == format!("{package}::api::apply"))
        );
        let lowered = lower_checked_surface_module(&module);
        assert!(lowered.diagnostics.is_empty(), "{:#?}", lowered.diagnostics);
        let core = lowered.core.unwrap();
        let ir = lowered.ir.unwrap();
        let caller = core
            .functions
            .iter()
            .find(|f| f.name.ends_with("::caller"))
            .unwrap();
        let typed = ir
            .functions
            .iter()
            .find(|f| f.name.ends_with("::caller"))
            .unwrap();
        for (stmt, typed) in caller
            .body
            .iter()
            .skip(2)
            .take(2)
            .zip(typed.body.iter().skip(2))
        {
            let CoreStmtKind::Let { expr, .. } = &stmt.kind else {
                panic!("{stmt:?}")
            };
            let CoreExprKind::Call { target, .. } = &expr.kind else {
                panic!("{expr:?}")
            };
            assert_eq!(core_owner(target), format!("{package}::api::apply"));
            let veln_ir::IrStmtKind::Let { value, .. } = &typed.kind else {
                panic!("{typed:?}")
            };
            let veln_ir::IrExprKind::Call { target, .. } = &value.kind else {
                panic!("{value:?}")
            };
            assert_eq!(ir_owner(target), format!("{package}::api::apply"));
        }
    }
}

#[test]
fn joint_local_aliases_do_not_add_inference_pending_locals_or_monotype_selection() {
    for clause in ["", " effects [...E]"] {
        for bad in [
            "let bad = f(42)",
            "let bad: fn(Int) -> Int = f",
            "let bad = {callback: f}",
            "let bad = invoke(f)",
            "let bad = f<Int>",
        ] {
            let (module, diagnostics) = analyze(&format!(
                "fn joint<T, effect E>(x: T) -> T{clause}\n x\nend\nfn invoke(f: fn(Int) -> Int) -> Int\n f(1)\nend\nfn caller() -> ()\n let f = joint\n {bad}\n let good = f<String>(\"ok\")\n ()\nend\n"
            ));
            assert!(!diagnostics.is_empty(), "{clause}: {bad}");
            assert_eq!(
                facts(&module, "caller").generic.len(),
                1,
                "{clause}: {bad}: {diagnostics:#?}"
            );
            assert!(facts(&module, "caller").generic_values.is_empty());
        }
    }
    let (_, diagnostics) =
        analyze("fn grow<T, effect E>(x: T) -> ()\n let f = grow\n f<Vec<T>>([x])\nend\n");
    assert!(
        diagnostics
            .iter()
            .any(|d| d.id == "type.polymorphic_recursion"),
        "{diagnostics:#?}"
    );
}

fn core_owner(target: &CoreCallTarget) -> &str {
    match target {
        CoreCallTarget::Function(name) => name,
        CoreCallTarget::CallbackBoundary {
            target: veln_core::CoreCallbackTarget::Function(name),
            ..
        } => name,
        _ => panic!("unexpected call target: {target:?}"),
    }
}

fn ir_owner(target: &veln_ir::IrCallTarget) -> &str {
    match target {
        veln_ir::IrCallTarget::Function(name) => name,
        veln_ir::IrCallTarget::CallbackBoundary {
            target: veln_ir::IrCallbackTarget::Function(name),
            ..
        } => name,
        _ => panic!("unexpected call target: {target:?}"),
    }
}

#[test]
fn joint_local_aliases_reject_upper_row_conflicts_without_local_or_effect_leaks() {
    let (module, diagnostics) = analyze(
        "fn noisy(x: Int) -> Int effects [stdio]\n x\nend\n\
         fn pure_consumer(f: fn(Int) -> Int) -> ()\n ()\nend\n\
         fn constrained<T, effect E>(f: fn(T) -> T effects [...E], consume: fn(fn(T) -> T effects [...E]) -> (), xs: Vec<T>, ys: Vec<T>) -> () effects [...E]\n consume(f)\nend\n\
         pub fn caller() -> ()\n let call = constrained\n let xs = []\n let bad = call<Int>(noisy, pure_consumer, xs, [1])\n let fixed: Vec<String> = xs\n ()\nend\n",
    );
    assert_eq!(diagnostics.len(), 1, "{diagnostics:#?}");
    assert_eq!(diagnostics[0].id, "type.mismatch");
    assert!(facts(&module, "caller").generic.is_empty());
    assert!(
        TypeEnvironment::from_module(&module)
            .function("caller")
            .unwrap()
            .effects
            .is_empty()
    );
}

#[test]
fn joint_local_aliases_obey_value_shadowing_and_import_visibility() {
    for bad in [
        "let f = selected::hidden",
        "let apply = 1\n let f = apply\n let bad = f<Int>(1)",
    ] {
        let api = "pub fn apply<T, effect E>(x: T) -> T\n x\nend\nfn hidden<T, effect E>(x: T) -> T\n x\nend\n";
        let mut module = package_owned_module(
            &format!("use api as selected\nfn caller() -> ()\n {bad}\n ()\nend\n"),
            "pkg",
            "app",
        );
        extend_surface_module(&mut module, package_owned_module(api, "pkg", "api"));
        let diagnostics = analyze_surface_module(&module);
        assert!(!diagnostics.is_empty());
        assert!(facts(&module, "caller").generic.is_empty());
    }
}

#[test]
fn joint_local_aliases_have_bounded_work_at_adjacent_sizes() {
    let measurements = [32, 64, 128].map(|count| {
        let mut source = format!("{APPLY}{CALLBACKS}fn caller() -> () effects [stdio]\n let f = apply\n let g = ((f))\n");
        for index in 0..count {
            source.push_str(&format!(" let a{index} = f<Int, String>(text, 42)\n let b{index} = g<String, Int>(count, \"ok\")\n"));
        }
        source.push_str(" ()\nend\n");
        let start = std::time::Instant::now();
        let parsed = parse(&SourceFile::new("main.veln", source));
        assert!(parsed.diagnostics.is_empty());
        let parse_time = start.elapsed();
        let start = std::time::Instant::now();
        let module = lower_surface_ast(&parsed.tree);
        let lower_time = start.elapsed();
        crate::aggregate_type_join::reset_work();
        let start = std::time::Instant::now();
        let (diagnostics, clones) = crate::semantic_model::measure_type_clone_nodes(|| analyze_surface_module(&module));
        assert!(diagnostics.is_empty(), "{diagnostics:#?}");
        let work = clones + crate::aggregate_type_join::take_work();
        eprintln!("joint alias pairs={count}: parse={parse_time:?}, lower={lower_time:?}, analyze={:?}, work={work}", start.elapsed());
        work
    });
    for pair in measurements.windows(2) {
        assert!(pair[1] <= pair[0] * 3, "{measurements:?}");
    }
}
