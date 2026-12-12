use super::*;

fn module(text: &str) -> SurfaceModule {
    let parsed = parse(&SourceFile::new("main.veln", text));
    assert!(parsed.diagnostics.is_empty(), "{:#?}", parsed.diagnostics);
    lower_surface_ast(&parsed.tree)
}

const CALLBACKS: &str = "fn add(acc: Int, item: Int) -> Int\n acc + item\nend\nfn text(acc: String, item: Int) -> String\n string::concat(acc, int_to_string(item))\nend\n";

#[test]
fn fold_solves_accumulator_item_and_callback_without_result_context() {
    for name in ["vec_fold", "prelude::vec_fold", "prelude_builtin::vec_fold"] {
        let module = module(&format!(
            "{CALLBACKS}fn caller() -> ()\n let sum = {name}([1, 2], 0, add)\n let digits = {name}([1, 2], \"\", text)\n let empty = {name}([], 0, add)\n ()\nend\n"
        ));
        let caller = module.functions.last().unwrap();
        let checked = crate::analysis::check_function_body_with_facts(
            caller,
            &crate::types::TypeEnvironment::from_module(&module),
            &mut crate::analysis::VariantDiagnosticInterner::default(),
        );
        assert!(checked.diagnostics.is_empty(), "{:#?}", checked.diagnostics);
        assert_eq!(checked.checked_call_types.generic.len(), 3);
        let lowered = lower_checked_surface_module(&module);
        assert!(lowered.diagnostics.is_empty(), "{:#?}", lowered.diagnostics);
        let core = lowered.core.unwrap();
        let ir = lowered.ir.unwrap();
        for (index, expected) in [CoreType::int(), CoreType::string(), CoreType::int()]
            .into_iter()
            .enumerate()
        {
            let veln_ast::BodyLineKind::Let { expr, .. } = &caller.body[index].kind else {
                panic!()
            };
            let veln_ast::ExprKind::Call { callee, .. } = &expr.kind else {
                panic!()
            };
            let instance = &checked.checked_call_types.generic[&callee.node_id];
            assert_eq!(crate::type_lowering::core_type(&instance.result), expected);
            assert!(instance.params.iter().all(|ty| !ty.contains_unknown()));
            let CoreStmtKind::Let { expr, .. } = &core.functions.last().unwrap().body[index].kind
            else {
                panic!()
            };
            let CoreExprKind::Call { args, target } = &expr.kind else {
                panic!()
            };
            assert!(
                matches!(target, CoreCallTarget::CallbackBoundary { target: veln_core::CoreCallbackTarget::PreludeBuiltin(name), .. } if name == "vec_fold")
            );
            assert_eq!(expr.ty, expected);
            assert!(args.iter().all(|arg| !arg.ty.contains_unknown()));
            let IrStmtKind::Let { value, .. } = &ir.functions.last().unwrap().body[index].kind
            else {
                panic!()
            };
            assert_eq!(value.ty, expected);
        }
    }
}

#[test]
fn fold_rejects_incompatible_callback_without_publishing_its_instance() {
    let module = module(&format!(
        "{CALLBACKS}fn caller() -> ()\n let before = vec_fold([1], 0, add)\n let bad = vec_fold([1], 0, text)\n let after = vec_fold([2], \"\", text)\n ()\nend\n"
    ));
    let caller = module.functions.last().unwrap();
    let checked = crate::analysis::check_function_body_with_facts(
        caller,
        &crate::types::TypeEnvironment::from_module(&module),
        &mut crate::analysis::VariantDiagnosticInterner::default(),
    );
    assert!(
        checked
            .diagnostics
            .iter()
            .any(|diagnostic| diagnostic.id == "type.mismatch"),
        "{:#?}",
        checked.diagnostics
    );
    assert_eq!(checked.checked_call_types.generic.len(), 2);
    let veln_ast::BodyLineKind::Let { expr, .. } = &caller.body[1].kind else {
        panic!()
    };
    let veln_ast::ExprKind::Call { callee, .. } = &expr.kind else {
        panic!()
    };
    assert!(
        !checked
            .checked_call_types
            .generic
            .contains_key(&callee.node_id)
    );
    assert!(lower_checked_surface_module(&module).ir.is_none());
}

#[test]
fn loaded_fold_retains_owner_aliases_and_complete_function_value_selection() {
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
        .filter(|function| function.name.as_deref() == Some("vec_fold"))
        .collect();
    let reusable = prepare_reusable_standard_surface_module_environment(&standard)
        .with_current_identity_for_test();
    let names = std::iter::once("std::prelude".to_owned()).collect();
    for (body, rejected) in [
        ("let value = vec_fold([1], 0, add)", false),
        ("let fold = vec_fold\n let value = fold([1], 0, add)", false),
        (
            "let fold: fn(Vec<Int>, Int, fn(Int, Int) -> Int) -> Int = vec_fold\n let value = fold([1], 0, add)",
            false,
        ),
        (
            "let fold: fn(Vec<Int>, Int, fn(Int, Int) -> String) -> Int = vec_fold",
            true,
        ),
        ("let value = vec_fold([1], 0, text)", true),
    ] {
        let mut app = package_module(
            "app.veln",
            &format!("{CALLBACKS}fn main() -> ()\n {body}\n ()\nend\n"),
            "app",
            "main",
        );
        let mut import = veln_ast::UseDecl::implicit_standard_prelude(
            "main".into(),
            app.functions[0].span.clone(),
        );
        import.importing_package = Some("app".into());
        app.uses.push(import);
        let (diagnostics, lowered) =
            check_project_surface_module_with_standard_modules_environment(&app, &names, &reusable);
        if rejected {
            assert!(
                diagnostics
                    .iter()
                    .any(|diagnostic| diagnostic.id == "type.mismatch"),
                "{body}: {diagnostics:#?}"
            );
            assert!(lowered.ir.is_none());
        } else {
            assert!(diagnostics.is_empty(), "{body}: {diagnostics:#?}");
            let core = lowered.core.unwrap();
            let caller = core
                .functions
                .iter()
                .find(|function| function.name.ends_with("::main") || function.name == "main")
                .unwrap();
            let CoreStmtKind::Let { expr, .. } = &caller.body[caller.body.len() - 2].kind else {
                panic!()
            };
            assert_eq!(expr.ty, CoreType::int());
            if body == "let value = vec_fold([1], 0, add)" {
                let CoreExprKind::Call { target, .. } = &expr.kind else {
                    panic!()
                };
                assert!(
                    matches!(target, CoreCallTarget::CallbackBoundary { target: veln_core::CoreCallbackTarget::Function(name), .. } if name == "__veln_std$prelude$vec_fold")
                );
            }
            assert!(lowered.ir.is_some());
        }
    }
}

#[test]
fn fold_preserves_pure_callback_boundary_and_private_omitted_result() {
    let lowered = lower_checked_surface_module(&module(&format!(
        "{CALLBACKS}fn helper()\n vec_fold([1], 0, add)\nend\nfn caller() -> Int\n helper()\nend\n"
    )));
    assert!(lowered.diagnostics.is_empty(), "{:#?}", lowered.diagnostics);
    assert_eq!(
        lowered.core.unwrap().functions[2].return_type,
        CoreType::int()
    );
    let lowered = lower_checked_surface_module(&module(
        "fn noisy(acc: Int, item: Int) -> Int effects [stdio]\n stdio::println(\"item\")\n acc + item\nend\nfn caller() -> Int effects [stdio]\n vec_fold([1], 0, noisy)\nend\n",
    ));
    assert!(
        lowered
            .diagnostics
            .iter()
            .any(|diagnostic| diagnostic.id == "type.mismatch"),
        "{:#?}",
        lowered.diagnostics
    );
    assert!(lowered.ir.is_none());
}
