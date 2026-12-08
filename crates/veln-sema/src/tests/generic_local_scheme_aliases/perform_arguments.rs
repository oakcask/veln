use super::*;

const SUPPLY: &str = "effect Supply\n supply() -> Int\nend\n";

// The body checker and public effect boundary must agree, independently of
// whether an earlier lexical monotype needs sibling-argument completion.
#[test]
fn generic_local_scheme_aliases_keep_perform_argument_effects() {
    for (binders, call) in [
        ("<T>", "noisy(xs, perform Supply::supply())"),
        ("<T>", "f(xs, perform Supply::supply())"),
        ("<T>", "noisy<Int>(xs, perform Supply::supply())"),
        ("<T>", "f<Int>(xs, perform Supply::supply())"),
        ("", "noisy(xs, perform Supply::supply())"),
        ("", "f(xs, perform Supply::supply())"),
    ] {
        for annotation in ["", ": Vec<Int>"] {
            for declared in ["Supply", "Supply, stdio"] {
                let value = if binders.is_empty() { "Int" } else { "T" };
                let source = format!(
                    "{SUPPLY}fn noisy{binders}(xs: Vec<Int>, n: {value}) -> {value} effects [stdio]\n n\nend\nfn wrapper() -> ()\n let f = noisy\n let xs{annotation} = []\n let n = {call}\n ()\nend\npub fn entry() -> () effects [{declared}]\n wrapper()\nend\n"
                );
                let (module, diagnostics) = analyze(&source);
                let checked = facts(&module, "wrapper");
                assert_eq!(
                    checked.generic.len(),
                    usize::from(!binders.is_empty() && !call.starts_with("noisy<Int>")),
                    "{source}"
                );
                if call.starts_with("noisy<Int>") {
                    let environment = TypeEnvironment::from_module(&module);
                    let caller = module
                        .functions
                        .iter()
                        .find(|f| f.name.as_deref() == Some("wrapper"))
                        .unwrap();
                    let veln_ast::BodyLineKind::Let { expr, .. } = &caller.body[2].kind else {
                        panic!()
                    };
                    let veln_ast::ExprKind::Call { callee, .. } = &expr.kind else {
                        panic!()
                    };
                    let instance = crate::call_resolution::generic::type_signature(
                        callee,
                        caller,
                        &environment,
                    )
                    .unwrap();
                    assert_eq!(instance.params, [Type::vec(Type::int()), Type::int()]);
                    assert_eq!(instance.return_type, Type::int());
                    assert_eq!(
                        instance.origin.node_id,
                        environment.function("noisy").unwrap().node_id
                    );
                }
                for instance in checked.generic.values() {
                    assert_eq!(instance.target_name, "noisy");
                    assert_eq!(instance.params, [Type::vec(Type::int()), Type::int()]);
                    assert_eq!(instance.result, Type::int());
                }
                assert_eq!(wrapper_effects(&module), ["Supply", "stdio"], "{source}");
                if declared == "Supply" {
                    assert_eq!(diagnostics.len(), 1, "{source}\n{diagnostics:#?}");
                    assert_eq!(diagnostics[0].id, "effect.missing_public");
                    assert!(!diagnostics[0].related.is_empty());
                } else {
                    assert!(diagnostics.is_empty(), "{source}\n{diagnostics:#?}");
                    if !binders.is_empty() {
                        assert_perform_call_lowering(&module);
                    }
                }
            }
        }
    }
}

fn assert_perform_call_lowering(module: &SurfaceModule) {
    let lowered = lower_checked_surface_module(module);
    assert!(lowered.diagnostics.is_empty(), "{:#?}", lowered.diagnostics);
    let core = lowered.core.unwrap();
    let ir = lowered.ir.unwrap();
    let caller = core.functions.iter().find(|f| f.name == "wrapper").unwrap();
    let typed = ir.functions.iter().find(|f| f.name == "wrapper").unwrap();
    let CoreStmtKind::Let { expr, .. } = &caller.body[2].kind else {
        panic!()
    };
    let veln_ir::IrStmtKind::Let { value, .. } = &typed.body[2].kind else {
        panic!()
    };
    assert_eq!(expr.ty, CoreType::int());
    assert_eq!(value.ty, CoreType::int());
    assert!(
        matches!(&expr.kind, CoreExprKind::Call { target: CoreCallTarget::Function(name), args } if name == "noisy" && args.len() == 2)
    );
    assert!(
        matches!(&value.kind, veln_ir::IrExprKind::Call { target: veln_ir::IrCallTarget::Function(name), args } if name == "noisy" && args.len() == 2)
    );
}

fn wrapper_effects(module: &SurfaceModule) -> Vec<String> {
    let mut effects = TypeEnvironment::from_module(module)
        .function("wrapper")
        .unwrap()
        .effects
        .clone();
    effects.sort();
    effects
}

#[test]
fn generic_local_scheme_aliases_resolve_perform_inside_arguments() {
    for (params, args, types) in [
        (
            "xs: Vec<Int>, n: T",
            "xs, perform Supply::supply()",
            [Type::vec(Type::int()), Type::int()],
        ),
        (
            "n: T, xs: Vec<Int>",
            "perform Supply::supply(), xs",
            [Type::int(), Type::vec(Type::int())],
        ),
        (
            "xs: Vec<Int>, n: T",
            "xs, begin\n perform Supply::supply()\n end",
            [Type::vec(Type::int()), Type::int()],
        ),
        (
            "xs: Vec<Int>, n: Vec<T>",
            "xs, [perform Supply::supply()]",
            [Type::vec(Type::int()), Type::vec(Type::int())],
        ),
    ] {
        let source = format!(
            "{SUPPLY}fn noisy<T>({params}) -> () effects [stdio]\n ()\nend\nfn wrapper() -> ()\n let f = noisy\n let xs = []\n let n = f({args})\n ()\nend\npub fn entry() -> ()\n wrapper()\nend\n"
        );
        let (module, diagnostics) = analyze(&source);
        assert_eq!(diagnostics.len(), 2, "{source}\n{diagnostics:#?}");
        assert!(diagnostics.iter().all(|d| d.id == "effect.missing_public"));
        assert_eq!(wrapper_effects(&module), ["Supply", "stdio"], "{source}");
        let checked = facts(&module, "wrapper");
        assert_eq!(checked.generic.len(), 1, "{source}");
        let instance = checked.generic.values().next().unwrap();
        assert_eq!(instance.target_name, "noisy");
        assert_eq!(instance.params, types, "{source}");
        assert_eq!(instance.result, Type::unit());
    }
}

#[test]
fn generic_local_scheme_aliases_check_operation_arguments_before_keeping_effects() {
    for (operation_args, valid) in [
        ("42", true),
        ("", false),
        ("42, 43", false),
        ("\"bad\"", false),
        ("missing", false),
    ] {
        let source = format!(
            "effect Supply\n supply(n: Int) -> Int\nend\nfn noisy<T>(xs: Vec<Int>, n: T) -> T effects [stdio]\n n\nend\nfn wrapper() -> ()\n let f = noisy\n let xs = []\n let n = f(xs, perform Supply::supply({operation_args}))\n ()\nend\npub fn entry() -> () effects [Supply, stdio]\n wrapper()\nend\n"
        );
        let (module, diagnostics) = analyze(&source);
        if valid {
            assert!(diagnostics.is_empty(), "{source}\n{diagnostics:#?}");
            assert_eq!(wrapper_effects(&module), ["Supply", "stdio"]);
        } else {
            assert!(!diagnostics.is_empty(), "{source}");
            assert!(
                !wrapper_effects(&module).iter().any(|e| e == "stdio"),
                "{source}"
            );
            assert!(facts(&module, "wrapper").generic.is_empty(), "{source}");
        }
    }
}

#[test]
fn generic_local_scheme_aliases_rollback_calls_with_perform_arguments() {
    for call in [
        "f(xs, perform Supply::supply(), 1)",
        "f<Int>(xs, perform Supply::supply(), 1)",
    ] {
        let source = format!(
            "{SUPPLY}fn noisy<T>(xs: Vec<Int>, n: T, flag: Bool) -> T effects [time]\n n\nend\n{IDENTITY}fn wrapper() -> ()\n let f = noisy\n let id = identity\n let xs = []\n let ys = xs\n let bad = {call}\n let fixed: Vec<String> = ys\n let good = id(xs)\n let other = id(42)\n ()\nend\npub fn entry() -> () effects [Supply]\n wrapper()\nend\n"
        );
        let (module, diagnostics) = analyze(&source);
        assert_eq!(diagnostics.len(), 1, "{source}\n{diagnostics:#?}");
        assert_eq!(diagnostics[0].id, "type.mismatch");
        assert_eq!(wrapper_effects(&module), ["Supply"], "{source}");
        let checked = facts(&module, "wrapper");
        assert_eq!(checked.generic.len(), 2, "{source}");
        let mut results = checked
            .generic
            .values()
            .map(|i| {
                assert_eq!(i.target_name, "identity");
                i.result.render()
            })
            .collect::<Vec<_>>();
        results.sort();
        assert_eq!(results, ["Int", "Vec<String>"]);
    }
}

#[test]
fn generic_local_scheme_aliases_rejected_callbacks_keep_perform_not_completion() {
    let source = format!(
        "{SUPPLY}{IDENTITY}fn invoke<T>(xs: Vec<Int>, callback: fn(T) -> T, n: Int) -> Vec<T> effects [time]\n []\nend\nfn wrapper() -> ()\n let f = invoke\n let id = identity\n let xs = []\n let bad = f(xs, id, perform Supply::supply())\n let fixed: Vec<String> = xs\n let good = id(xs)\n let other = id(42)\n ()\nend\npub fn entry() -> () effects [Supply]\n wrapper()\nend\n"
    );
    let (module, diagnostics) = analyze(&source);
    assert_eq!(diagnostics.len(), 1, "{diagnostics:#?}");
    assert_eq!(diagnostics[0].id, "type.generic_ambiguity");
    assert_eq!(wrapper_effects(&module), ["Supply"]);
    let checked = facts(&module, "wrapper");
    assert!(checked.generic_values.is_empty());
    assert_eq!(checked.generic.len(), 2);
    assert!(
        checked
            .generic
            .values()
            .all(|i| i.target_name == "identity")
    );
    assert!(
        checked
            .generic
            .values()
            .any(|i| i.result == Type::vec(Type::string()))
    );
    assert!(checked.generic.values().any(|i| i.result == Type::int()));
}

#[test]
fn generic_local_scheme_aliases_resolve_imported_perform_owners_and_visibility() {
    for public in [true, false] {
        let visibility = if public { "pub " } else { "" };
        let module = merged_modules_with_identities(vec![
            (
                "api",
                SourceFile::new("api.veln", format!("{visibility}{SUPPLY}")),
            ),
            (
                "app",
                SourceFile::new(
                    "app.veln",
                    concat!(
                        "use api as selected\n",
                        "effect Supply\n supply() -> String\nend\n",
                        "fn noisy<T>(xs: Vec<Int>, n: T) -> T effects [stdio]\n n\nend\n",
                        "fn wrapper() -> ()\n let f = noisy\n let xs = []\n let n = f(xs, perform selected::Supply::supply())\n ()\nend\n",
                    ),
                ),
            ),
        ]);
        let diagnostics = analyze_surface_module(&module);
        let env = TypeEnvironment::from_module(&module);
        let effects = &env
            .function_path_in_owner(&["wrapper".into()], Some("app"), None)
            .unwrap()
            .effects;
        let checked = facts(&module, "wrapper");
        if public {
            assert!(diagnostics.is_empty(), "{diagnostics:#?}");
            assert_eq!(effects, &["stdio", "api::Supply"]);
            assert_eq!(checked.generic.len(), 1);
            let instance = checked.generic.values().next().unwrap();
            assert_eq!(
                instance.target_name,
                env.function_path_in_owner(&["noisy".into()], Some("app"), None)
                    .unwrap()
                    .target_name
            );
            assert_eq!(instance.result, Type::int());
        } else {
            assert!(!diagnostics.is_empty());
            assert!(!effects.iter().any(|e| e == "stdio"));
            assert!(checked.generic.is_empty());
        }
    }
}
