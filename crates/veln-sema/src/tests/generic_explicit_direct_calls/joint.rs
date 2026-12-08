use super::*;

const APPLY: &str = "pub fn apply<T, U, effect E>(f: fn(T) -> U effects [...E], x: T) -> U effects [...E]\n f(x)\nend\n";
const CALLBACKS: &str = "fn text(x: Int) -> String\n int_to_string(x)\nend\nfn count(x: String) -> Int effects [stdio]\n stdio::println(x)\n 7\nend\n";

#[test]
fn joint_explicit_calls_substitute_types_rows_and_rigid_tails_independently() {
    for calls in [
        " let a: String = apply<Int, String>(text, 42)\n let b: Int = apply<String, Int>(count, \"ok\")\n",
        " let b: Int = apply<String, Int>(count, \"ok\")\n let a: String = apply<Int, String>(text, 42)\n",
    ] {
        let (module, diagnostics) = analyze(&format!(
            "{APPLY}{CALLBACKS}fn caller() -> () effects [stdio]\n{calls} ()\nend\n\
             fn forward<T, U, effect R>(f: fn(T) -> U effects [...R], x: T) -> U effects [...R]\n apply<T, U>(f, x)\nend\n\
             fn empty<T, effect E>(value: T) -> T effects [...E]\n value\nend\n\
             pub fn pure() -> Int\n empty<Int>(42)\nend\n"
        ));
        assert!(diagnostics.is_empty(), "{diagnostics:#?}");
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
        assert_core_callback_instances(caller);
        let forward = core.functions.iter().find(|f| f.name == "forward").unwrap();
        assert_rigid_forwarding_row(forward);
        let typed = ir.functions.iter().find(|f| f.name == "caller").unwrap();
        assert_ir_callback_rows(typed);
        assert_apply_declaration_stays_generic(&module);
    }
}

fn assert_core_callback_instances(caller: &veln_core::CoreFunction) {
    for stmt in caller.body.iter().take(2) {
        let CoreStmtKind::Let { expr, .. } = &stmt.kind else {
            panic!("{stmt:?}")
        };
        let CoreExprKind::Call { args, .. } = &expr.kind else {
            panic!("{expr:?}")
        };
        let CoreType::Function {
            params,
            return_type,
            effects,
            ..
        } = &args[0].ty
        else {
            panic!("{:?}", args[0])
        };
        if expr.ty == CoreType::string() {
            assert_eq!(params, &[CoreType::int()]);
            assert_eq!(return_type.as_ref(), &CoreType::string());
            assert!(effects.is_empty());
        } else {
            assert_eq!(expr.ty, CoreType::int());
            assert_eq!(params, &[CoreType::string()]);
            assert_eq!(return_type.as_ref(), &CoreType::int());
            assert_eq!(effects, &["stdio"]);
        }
    }
}

fn assert_rigid_forwarding_row(forward: &veln_core::CoreFunction) {
    assert_eq!(forward.effects, ["...R"]);
    let CoreStmtKind::Return { expr } = &forward.body[0].kind else {
        panic!("{:?}", forward.body)
    };
    let CoreExprKind::Call { args, .. } = &expr.kind else {
        panic!("{expr:?}")
    };
    let CoreType::Function { effects, .. } = &args[0].ty else {
        panic!("{:?}", args[0])
    };
    assert_eq!(effects, &["...R"]);
}

fn assert_ir_callback_rows(typed: &veln_ir::IrFunction) {
    for stmt in typed.body.iter().take(2) {
        let veln_ir::IrStmtKind::Let { value, .. } = &stmt.kind else {
            panic!("{stmt:?}")
        };
        let veln_ir::IrExprKind::Call { args, .. } = &value.kind else {
            panic!("{value:?}")
        };
        let CoreType::Function {
            effects,
            return_type,
            ..
        } = &args[0].ty
        else {
            panic!("{:?}", args[0])
        };
        assert_eq!(return_type.as_ref(), &value.ty);
        let expected = if value.ty == CoreType::int() {
            vec!["stdio".to_string()]
        } else {
            vec![]
        };
        assert_eq!(effects, &expected);
    }
}

fn assert_apply_declaration_stays_generic(module: &SurfaceModule) {
    let env = TypeEnvironment::from_module(module);
    let signature = env.function("apply").unwrap();
    assert_eq!(signature.effects, ["...E"]);
    assert_eq!(signature.return_type.render(), "U");
}

#[test]
fn joint_explicit_returned_callbacks_and_return_only_rows_complete_before_use() {
    let (_, diagnostics) = analyze(&format!(
        "{APPLY}{CALLBACKS}\
         fn keep<T, U, effect E>(f: fn(T) -> U effects [...E]) -> fn(T) -> U effects [...E]\n f\nend\n\
         fn make<T, effect E>() -> fn(Int) -> String effects [...E]\n text\nend\n\
         fn same<T>(x: T) -> T\n x\nend\n\
         fn hidden()\n keep<String, Int>(count)\nend\n\
         pub fn caller() -> () effects [stdio]\n let a = keep<Int, String>(text)\n let s: String = a(42)\n let b = hidden()\n let n: Int = b(\"ok\")\n let cb: fn(Int) -> String = make<Int>()\n let v = apply<Int, String>(cb, 1)\n ()\nend\n"
    ));
    assert!(diagnostics.is_empty(), "{diagnostics:#?}");
}

#[test]
fn joint_explicit_rejections_preserve_argument_effects_and_independent_instances() {
    for bad in [
        "apply<Int>(text, 1)",
        "apply<Int, String>(count, 1)",
        "apply<Int, String>(text, \"bad\")",
        "apply<Int, String>(text)",
        "apply<Int, String>(text, 1, 2)",
        "apply<Int, Missing>(text, 1)",
    ] {
        let (_, diagnostics) = analyze(&format!(
            "{APPLY}{CALLBACKS}pub fn caller() -> ()\n let bad = {bad}\n let good: String = apply<Int, String>(text, 42)\n ()\nend\n"
        ));
        assert!(!diagnostics.is_empty(), "{bad}");
        assert!(
            diagnostics.iter().all(|d| d.id != "effect.missing_public"),
            "{bad}: {diagnostics:#?}"
        );
    }
    let (_, diagnostics) = analyze(&format!(
        "{APPLY}{CALLBACKS}fn argument() -> Bool effects [fs]\n true\nend\n\
         pub fn caller() -> ()\n let bad = apply<String, Int>(count, argument())\n let good: String = apply<Int, String>(text, 42)\n ()\nend\n"
    ));
    let missing = diagnostics
        .iter()
        .filter(|d| d.id == "effect.missing_public")
        .collect::<Vec<_>>();
    assert_eq!(missing.len(), 1, "{diagnostics:#?}");
    assert!(missing[0].message.contains("`fs`"), "{diagnostics:#?}");
}

#[test]
fn joint_explicit_upper_conflicts_do_not_publish_rows_or_local_completion() {
    for args in [
        "noisy, pure_consumer, xs, [1]",
        "noisy, pure_consumer, xs, [\"bad\"]",
    ] {
        let (_, diagnostics) = analyze(&format!(
            "fn noisy(x: Int) -> Int effects [stdio]\n x\nend\n\
             fn pure_consumer(f: fn(Int) -> Int) -> ()\n ()\nend\n\
             fn constrained<T, effect E>(f: fn(T) -> T effects [...E], consume: fn(fn(T) -> T effects [...E]) -> (), xs: Vec<T>, ys: Vec<T>) -> () effects [...E]\n consume(f)\nend\n\
             pub fn caller() -> ()\n let xs = []\n let bad = constrained<Int>({args})\n let fixed: Vec<String> = xs\n ()\nend\n"
        ));
        assert!(!diagnostics.is_empty());
        assert!(
            diagnostics
                .iter()
                .all(|d| d.id == "type.mismatch" && d.span.as_ref().unwrap().start.line == 12),
            "{diagnostics:#?}"
        );
    }
}

#[test]
fn joint_explicit_missing_effects_reach_private_and_public_boundaries() {
    for clause in ["", " effects [stdio]"] {
        let (_, diagnostics) = analyze(&format!(
            "{APPLY}{CALLBACKS}fn hidden()\n apply<String, Int>(count, \"ok\")\nend\npub fn caller() -> Int{clause}\n hidden()\nend\n"
        ));
        if clause.is_empty() {
            assert_eq!(diagnostics.len(), 1, "{diagnostics:#?}");
            assert_eq!(diagnostics[0].id, "effect.missing_public");
        } else {
            assert!(diagnostics.is_empty(), "{diagnostics:#?}");
        }
    }
}

#[test]
fn joint_explicit_imports_select_source_owners_not_consumer_namesakes() {
    let api = APPLY.to_owned() + "pub fn private_helper<T, effect E>(x: T) -> T\n x\nend\n";
    let app = format!(
        "use api as selected from \"dependency/pkg\"\n{CALLBACKS}\
         fn apply<T, U, effect E>(x: T) -> T\n x\nend\n\
         pub fn caller() -> () effects [stdio]\n let a: String = selected::apply<Int, String>(text, 42)\n let b: Int = api::apply<String, Int>(count, \"ok\")\n ()\nend\n"
    );
    let mut module = cross_package::owned(&app, "consumer/pkg", "app");
    extend_surface_module(
        &mut module,
        cross_package::owned(&api, "dependency/pkg", "api"),
    );
    assert!(
        analyze_surface_module(&module).is_empty(),
        "{:#?}",
        analyze_surface_module(&module)
    );
    let lowered = lower_checked_surface_module(&module);
    assert!(lowered.diagnostics.is_empty(), "{:#?}", lowered.diagnostics);
    let core = lowered.core.unwrap();
    let caller = core
        .functions
        .iter()
        .find(|f| f.name.ends_with("::caller"))
        .unwrap();
    for stmt in caller.body.iter().take(2) {
        let CoreStmtKind::Let { expr, .. } = &stmt.kind else {
            panic!("{stmt:?}")
        };
        let CoreExprKind::Call { target, .. } = &expr.kind else {
            panic!("{expr:?}")
        };
        assert!(
            format!("{target:?}").contains("dependency/pkg::api::apply"),
            "{target:?}"
        );
    }
}

#[test]
fn joint_explicit_keeps_rigid_definition_recursion_and_alias_boundaries() {
    let (_, diagnostics) = analyze(
        "fn invalid<T, effect E>(x: T) -> T\n x + 1\nend\nfn grow<T, effect E>(x: T) -> ()\n grow<Vec<T>>([x])\nend\n",
    );
    assert!(
        diagnostics.iter().any(|d| d.id == "type.mismatch"),
        "{diagnostics:#?}"
    );
    assert!(
        diagnostics
            .iter()
            .any(|d| d.id == "type.polymorphic_recursion"),
        "{diagnostics:#?}"
    );
    for binder in ["", " effects [...E]"] {
        let (_, diagnostics) = analyze(&format!(
            "fn joint<T, effect E>(x: T) -> T{binder}\n x\nend\npub fn alias = joint\nfn caller() -> ()\n let bad = alias<Int>(1)\n let good: Int = joint<Int>(1)\n ()\nend\n"
        ));
        assert!(
            diagnostics
                .iter()
                .any(|d| d.id == "type.explicit_type_arguments"),
            "{diagnostics:#?}"
        );
    }
}

#[test]
fn joint_explicit_rejected_result_does_not_publish_callee_effects() {
    let (_, diagnostics) = analyze(&format!(
        "{APPLY}{CALLBACKS}fn hidden() -> ()\n let bad: Bool = apply<String, Int>(count, \"ok\")\n ()\nend\npub fn caller() -> ()\n hidden()\nend\n"
    ));
    assert_eq!(diagnostics.len(), 1, "{diagnostics:#?}");
    assert_eq!(diagnostics[0].id, "type.mismatch");
}

#[test]
fn joint_explicit_fixed_types_do_not_rebind_nested_caller_rows() {
    for row in ["E", "R"] {
        let (_, diagnostics) = analyze(&format!(
            "fn keep<T, effect E>(x: T) -> T\n x\nend\n\
             fn caller<effect {row}>(f: fn() -> () effects [...{row}]) -> fn() -> () effects [...{row}]\n keep<fn() -> () effects [...{row}]>(f)\nend\n"
        ));
        assert!(diagnostics.is_empty(), "{diagnostics:#?}");
    }
}

#[test]
fn joint_explicit_module_aliases_preserve_visibility_and_lexical_shadowing() {
    let api = format!("{APPLY}fn hidden<T, effect E>(x: T) -> T\n x\nend\n");
    for bad in ["selected::hidden<Int>(1)", "apply<Int, String>(text, 1)"] {
        let module = merged_modules_with_identities(vec![
            ("api", SourceFile::new("api.veln", &api)),
            (
                "app",
                SourceFile::new(
                    "app.veln",
                    format!(
                        "use api as selected\n{CALLBACKS}fn caller() -> ()\n let a: String = selected::apply<Int, String>(text, 1)\n let b: String = api::apply<Int, String>(text, 2)\n let apply = 1\n let bad = {bad}\n ()\nend\n"
                    ),
                ),
            ),
        ]);
        let diagnostics = analyze_surface_module(&module);
        assert!(!diagnostics.is_empty());
        assert!(
            diagnostics.iter().all(|d| d
                .span
                .as_ref()
                .is_some_and(|span| span.file.as_str() == "app.veln" && span.start.line == 13)),
            "{diagnostics:#?}"
        );
    }
}
