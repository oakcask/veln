use super::*;

fn module(text: &str) -> SurfaceModule {
    let parsed = parse(&SourceFile::new("main.veln", text));
    assert!(parsed.diagnostics.is_empty(), "{:#?}", parsed.diagnostics);
    lower_surface_ast(&parsed.tree)
}

#[test]
fn contextual_queries_retain_known_payloads_in_core_and_ir() {
    for prefix in ["", "prelude::", "prelude_builtin::"] {
        let module = module(&format!(
            "fn caller() -> ()\n let size = {prefix}vec_len([1.5])\n let empty = {prefix}vec_is_empty([1.5])\n let missing = {prefix}dict_contains({{\"key\": 1.5}}, \"other\")\n let listed = {prefix}list_is_empty(Cons(1.5, Nil))\n ()\nend\n"
        ));
        let lowered = lower_checked_surface_module(&module);
        assert!(
            lowered.diagnostics.is_empty(),
            "{prefix}: {:#?}",
            lowered.diagnostics
        );
        let core = lowered.core.unwrap();
        let ir = lowered.ir.unwrap();
        for (index, expected) in [
            CoreType::vec(CoreType::float()),
            CoreType::vec(CoreType::float()),
            CoreType::dict(CoreType::string(), CoreType::float()),
            CoreType::named("List", vec![CoreType::float()]),
        ]
        .into_iter()
        .enumerate()
        {
            let CoreStmtKind::Let { expr, .. } = &core.functions[0].body[index].kind else {
                panic!()
            };
            let CoreExprKind::Call { args, .. } = &expr.kind else {
                panic!()
            };
            assert_eq!(args[0].ty, expected, "{prefix} {index}");
            let IrStmtKind::Let { value, .. } = &ir.functions[0].body[index].kind else {
                panic!()
            };
            let IrExprKind::Call { args, .. } = &value.kind else {
                panic!()
            };
            assert_eq!(args[0].ty, expected, "{prefix} {index}");
        }
    }
}

#[test]
fn contextual_queries_wait_for_later_local_completion_without_defaulting() {
    for (annotation, expected) in [("Int", CoreType::int()), ("String", CoreType::string())] {
        let lowered = lower_checked_surface_module(&module(&format!(
            "fn caller() -> ()\n let items = []\n let size = vec_len(items)\n let completed: Vec<{annotation}> = items\n ()\nend\n"
        )));
        assert!(lowered.diagnostics.is_empty(), "{:#?}", lowered.diagnostics);
        let core = lowered.core.unwrap();
        let CoreStmtKind::Let { expr, .. } = &core.functions[0].body[1].kind else {
            panic!()
        };
        let CoreExprKind::Call { args, .. } = &expr.kind else {
            panic!()
        };
        assert_eq!(args[0].ty, CoreType::vec(expected));
        assert!(lowered.ir.is_some());
    }
    for input in ["[]", "vec_concat([], [])"] {
        let lowered = lower_checked_surface_module(&module(&format!(
            "fn caller() -> Int\n vec_len({input})\nend\n"
        )));
        assert!(!lowered.diagnostics.is_empty(), "{input}");
        assert!(lowered.ir.is_none(), "{input}");
    }
}

#[test]
fn loaded_contextual_queries_retain_standard_source_targets() {
    let _guard = super::standard_reuse::standard_reuse_test_lock_for_sibling();
    let embedded = veln_ast::decode_surface_module(
        veln_stdlib::package_bundle()
            .lowered_files
            .iter()
            .find(|file| file.path == "prelude.veln")
            .unwrap()
            .module,
    )
    .unwrap();
    let mut standard = empty_surface_module();
    standard.functions = embedded
        .functions
        .into_iter()
        .filter(|function| {
            function.name.as_deref().is_some_and(|name| {
                ["vec_", "list_", "dict_"]
                    .iter()
                    .any(|prefix| name.starts_with(prefix))
            })
        })
        .collect();
    let reusable = prepare_reusable_standard_surface_module_environment(&standard)
        .with_current_identity_for_test();
    let names = std::iter::once("std::prelude".to_owned()).collect();
    let mut app = package_module(
        "app.veln",
        "fn helper()\n let empty = list_nil()\n let populated = list_cons(1.5, empty)\n list_is_empty(populated)\nend\nfn main() -> ()\n let size = vec_len([1.5])\n let empty = vec_is_empty([1.5])\n let missing = dict_contains({\"key\": 1.5}, \"other\")\n let listed = helper()\n ()\nend\n",
        "app",
        "main",
    );
    let mut import =
        veln_ast::UseDecl::implicit_standard_prelude("main".into(), app.functions[0].span.clone());
    import.importing_package = Some("app".into());
    app.uses.push(import);
    let (diagnostics, lowered) =
        check_project_surface_module_with_standard_modules_environment(&app, &names, &reusable);
    assert!(diagnostics.is_empty(), "{diagnostics:#?}");
    let core = lowered.core.unwrap();
    let caller = core
        .functions
        .iter()
        .find(|function| function.name.ends_with("::main"))
        .unwrap();
    for ((statement, name), expected) in caller
        .body
        .iter()
        .zip(["vec_len", "vec_is_empty", "dict_contains"])
        .zip([
            CoreType::vec(CoreType::float()),
            CoreType::vec(CoreType::float()),
            CoreType::dict(CoreType::string(), CoreType::float()),
        ])
    {
        let CoreStmtKind::Let { expr, .. } = &statement.kind else {
            panic!()
        };
        let CoreExprKind::Call { target, args, .. } = &expr.kind else {
            panic!()
        };
        assert!(
            matches!(target, CoreCallTarget::Function(target) if target == &format!("__veln_std$prelude${name}"))
        );
        assert_eq!(args[0].ty, expected);
    }
    let helper = core
        .functions
        .iter()
        .find(|function| function.name.ends_with("::helper"))
        .unwrap();
    let CoreStmtKind::Let { expr, .. } = &helper.body[0].kind else {
        panic!()
    };
    assert_eq!(expr.ty, CoreType::named("List", vec![CoreType::float()]));
    assert!(
        matches!(&expr.kind, CoreExprKind::Call { target: CoreCallTarget::Function(target), .. } if target == "__veln_std$prelude$list_nil")
    );
    assert_eq!(helper.return_type, CoreType::bool());
    assert!(lowered.ir.is_some());
}

#[test]
fn empty_list_producer_uses_independent_ordinary_instances_and_pending_completion() {
    for prefix in ["", "prelude::", "prelude_builtin::"] {
        let lowered = lower_checked_surface_module(&module(&format!(
            "fn caller() -> ()\n let ints = {prefix}list_nil()\n let strings = {prefix}list_nil()\n let first = list_cons(1, ints)\n let second = list_cons(\"value\", strings)\n let empty = list_is_empty(ints)\n ()\nend\n"
        )));
        assert!(
            lowered.diagnostics.is_empty(),
            "{prefix}: {:#?}",
            lowered.diagnostics
        );
        let core = lowered.core.unwrap();
        for (index, payload) in [CoreType::int(), CoreType::string()]
            .into_iter()
            .enumerate()
        {
            let CoreStmtKind::Let { expr, ty, .. } = &core.functions[0].body[index].kind else {
                panic!()
            };
            let expected = CoreType::named("List", vec![payload]);
            assert_eq!(ty, &expected);
            assert_eq!(expr.ty, expected);
        }
        assert!(lowered.ir.is_some());
        let rejected = lower_checked_surface_module(&module(&format!(
            "fn caller() -> Bool\n list_is_empty({prefix}list_nil())\nend\n"
        )));
        assert!(
            rejected
                .diagnostics
                .iter()
                .any(|d| d.id == "type.generic_ambiguity" || d.id == "type.inference_ambiguous"),
            "{:#?}",
            rejected.diagnostics
        );
        assert!(rejected.ir.is_none());
    }
}
