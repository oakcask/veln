use super::*;

fn module(text: &str) -> SurfaceModule {
    let parsed = parse(&SourceFile::new("main.veln", text));
    assert!(parsed.diagnostics.is_empty(), "{:#?}", parsed.diagnostics);
    lower_surface_ast(&parsed.tree)
}

const CALLBACKS: &str = "fn mapped(value: Int) -> Float\n 1.5\nend\nfn kept(value: Int) -> Bool\n true\nend\nfn tried(value: Int) -> Result<Float, String>\n Ok(1.5)\nend\nfn tried_with(context: Int, value: Int) -> Result<Float, String>\n Ok(1.5)\nend\nfn folded(acc: Float, value: Int) -> Float\n acc\nend\nfn dict_mapped(key: String, value: Int) -> Float\n 1.5\nend\nfn dict_mapped_with(context: Int, key: String, value: Int) -> Float\n 1.5\nend\nfn dict_kept(key: String, value: Int) -> Bool\n true\nend\nfn dict_kept_with(context: Int, key: String, value: Int) -> Bool\n true\nend\nfn dict_folded(acc: Float, key: String, value: Int) -> Float\n acc\nend\nfn dict_folded_with(context: Int, acc: Float, key: String, value: Int) -> Float\n acc\nend\nfn dict_tried(key: String, value: Int) -> Result<Float, String>\n Ok(1.5)\nend\nfn dict_tried_with(context: Int, key: String, value: Int) -> Result<Float, String>\n Ok(1.5)\nend\n";

#[test]
fn remaining_collection_instances_retain_all_callback_and_container_types() {
    let vec_float = CoreType::vec(CoreType::float());
    let list_float = CoreType::named("List", vec![CoreType::float()]);
    let dict_float = CoreType::dict(CoreType::string(), CoreType::float());
    let cases = [
        ("vec_filter([1], kept)", CoreType::vec(CoreType::int())),
        (
            "vec_try_map([], tried)",
            CoreType::result(vec_float.clone(), CoreType::string()),
        ),
        (
            "vec_try_map_with(7, [], tried_with)",
            CoreType::result(vec_float, CoreType::string()),
        ),
        ("list_fold(Nil, 1.5, folded)", CoreType::float()),
        ("list_map(Nil, mapped)", list_float.clone()),
        (
            "list_filter(Cons(1, Nil), kept)",
            CoreType::named("List", vec![CoreType::int()]),
        ),
        (
            "list_try_map(Nil, tried)",
            CoreType::result(list_float, CoreType::string()),
        ),
        (
            "dict_get({\"key\": 1}, \"key\")",
            CoreType::option(CoreType::int()),
        ),
        (
            "dict_insert({}, \"key\", 1)",
            CoreType::dict(CoreType::string(), CoreType::int()),
        ),
        (
            "dict_remove({\"key\": 1}, \"key\")",
            CoreType::dict(CoreType::string(), CoreType::int()),
        ),
        ("dict_map({}, dict_mapped)", dict_float.clone()),
        ("dict_map_with(7, {}, dict_mapped_with)", dict_float.clone()),
        (
            "dict_filter({}, dict_kept)",
            CoreType::dict(CoreType::string(), CoreType::int()),
        ),
        (
            "dict_filter_with(7, {}, dict_kept_with)",
            CoreType::dict(CoreType::string(), CoreType::int()),
        ),
        ("dict_fold({}, 1.5, dict_folded)", CoreType::float()),
        (
            "dict_fold_with(7, {}, 1.5, dict_folded_with)",
            CoreType::float(),
        ),
        (
            "dict_try_map({}, dict_tried)",
            CoreType::result(dict_float.clone(), CoreType::string()),
        ),
        (
            "dict_try_map_with(7, {}, dict_tried_with)",
            CoreType::result(dict_float, CoreType::string()),
        ),
    ];
    for prefix in ["", "prelude::", "prelude_builtin::"] {
        let mut body = String::new();
        for (index, (call, _)) in cases.iter().enumerate() {
            body.push_str(&format!(" let value{index} = {prefix}{call}\n"));
        }
        let module = module(&format!("{CALLBACKS}fn caller() -> ()\n{body} ()\nend\n"));
        let checked = crate::analysis::check_function_body_with_facts(
            module.functions.last().unwrap(),
            &crate::types::TypeEnvironment::from_module(&module),
            &mut crate::analysis::VariantDiagnosticInterner::default(),
        );
        assert!(
            checked.diagnostics.is_empty(),
            "{prefix}: {:#?}",
            checked.diagnostics
        );
        assert_eq!(checked.checked_call_types.generic.len(), cases.len());
        assert!(checked.checked_call_types.generic.values().all(|instance| {
            !instance.result.contains_unknown()
                && instance
                    .params
                    .iter()
                    .all(|param| !param.contains_unknown())
        }));
        let lowered = lower_checked_surface_module(&module);
        assert!(lowered.diagnostics.is_empty(), "{:#?}", lowered.diagnostics);
        let core = lowered.core.unwrap();
        let ir = lowered.ir.unwrap();
        for (index, (call, expected)) in cases.iter().enumerate() {
            let CoreStmtKind::Let { expr, .. } = &core.functions.last().unwrap().body[index].kind
            else {
                panic!()
            };
            let IrStmtKind::Let { value, .. } = &ir.functions.last().unwrap().body[index].kind
            else {
                panic!()
            };
            assert_eq!(&expr.ty, expected, "{prefix}{call}");
            assert_eq!(&value.ty, expected, "{prefix}{call}");
            let CoreExprKind::Call { args, .. } = &expr.kind else {
                panic!()
            };
            assert!(
                args.iter().all(|arg| !arg.ty.contains_unknown()),
                "{prefix}{call}"
            );
        }
    }
}

#[test]
fn collection_rejection_keeps_only_independent_instances() {
    for bad in [
        "list_map(Cons(\"bad\", Nil), mapped)",
        "dict_filter({\"key\": 1}, dict_mapped)",
        "vec_try_map_with(\"bad\", [1], tried_with)",
    ] {
        let module = module(&format!(
            "{CALLBACKS}fn caller() -> ()\n let before = dict_insert({{}}, \"key\", 1)\n let rejected = {bad}\n let after = list_map(Nil, mapped)\n ()\nend\n"
        ));
        let checked = crate::analysis::check_function_body_with_facts(
            module.functions.last().unwrap(),
            &crate::types::TypeEnvironment::from_module(&module),
            &mut crate::analysis::VariantDiagnosticInterner::default(),
        );
        assert!(
            checked.diagnostics.iter().any(|d| d.id == "type.mismatch"),
            "{bad}: {:#?}",
            checked.diagnostics
        );
        assert_eq!(checked.checked_call_types.generic.len(), 2, "{bad}");
        assert!(lower_checked_surface_module(&module).ir.is_none());
    }
}

#[test]
fn loaded_collection_calls_retain_source_targets_and_private_worker_types() {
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
        &format!(
            "{CALLBACKS}fn main() -> ()\n let dictionary = dict_map_with(7, {{\"key\": 1}}, dict_mapped_with)\n let tried = vec_try_map_with(7, [], tried_with)\n let listed = list_map(Nil, mapped)\n ()\nend\n"
        ),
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
    for (statement, name) in
        caller
            .body
            .iter()
            .zip(["dict_map_with", "vec_try_map_with", "list_map"])
    {
        let CoreStmtKind::Let { expr, .. } = &statement.kind else {
            panic!()
        };
        let CoreExprKind::Call { target, .. } = &expr.kind else {
            panic!()
        };
        assert!(
            matches!(target, CoreCallTarget::CallbackBoundary { target: veln_core::CoreCallbackTarget::Function(target), .. } if target == &format!("__veln_std$prelude${name}"))
        );
        assert!(!expr.ty.contains_unknown());
    }
    assert!(lowered.ir.is_some());
}
