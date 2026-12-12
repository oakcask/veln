use super::*;

fn module(text: &str) -> SurfaceModule {
    let parsed = parse(&SourceFile::new("main.veln", text));
    assert!(parsed.diagnostics.is_empty(), "{:#?}", parsed.diagnostics);
    lower_surface_ast(&parsed.tree)
}

const CALLBACKS: &str = "fn double(item: Int) -> Int\n item + item\nend\nfn floating(item: Int) -> Float\n 1.5\nend\nfn text(item: String) -> String\n item\nend\n";

#[test]
fn map_solves_input_callback_and_result_without_annotations() {
    for name in ["vec_map", "prelude::vec_map", "prelude_builtin::vec_map"] {
        let module = module(&format!(
            "{CALLBACKS}fn caller() -> ()\n let mapped = {name}([1], double)\n let empty = {name}([], floating)\n let text = {name}([\"text\"], text)\n let size = vec_len({name}([1], double))\n ()\nend\n"
        ));
        let caller = module.functions.last().unwrap();
        let checked = crate::analysis::check_function_body_with_facts(
            caller,
            &crate::types::TypeEnvironment::from_module(&module),
            &mut crate::analysis::VariantDiagnosticInterner::default(),
        );
        assert!(checked.diagnostics.is_empty(), "{:#?}", checked.diagnostics);
        assert_eq!(checked.checked_call_types.generic.len(), 4);
        let lowered = lower_checked_surface_module(&module);
        assert!(lowered.diagnostics.is_empty(), "{:#?}", lowered.diagnostics);
        let core = lowered.core.unwrap();
        let ir = lowered.ir.unwrap();
        for (index, expected) in [
            CoreType::vec(CoreType::int()),
            CoreType::vec(CoreType::float()),
            CoreType::vec(CoreType::string()),
            CoreType::int(),
        ]
        .into_iter()
        .enumerate()
        {
            let CoreStmtKind::Let { expr, .. } = &core.functions.last().unwrap().body[index].kind
            else {
                panic!()
            };
            let IrStmtKind::Let { value, .. } = &ir.functions.last().unwrap().body[index].kind
            else {
                panic!()
            };
            assert_eq!(expr.ty, expected);
            assert_eq!(value.ty, expected);
            let CoreExprKind::Call { args, .. } = &expr.kind else {
                panic!()
            };
            assert!(args.iter().all(|arg| !arg.ty.contains_unknown()));
        }
    }
}

#[test]
fn map_rejects_incompatible_callback_and_does_not_publish_bad_facts() {
    let module = module(&format!(
        "{CALLBACKS}fn caller() -> ()\n let good = vec_map([], double)\n let bad = vec_map([1], text)\n let after = vec_map([], floating)\n ()\nend\n"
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
    assert!(lower_checked_surface_module(&module).ir.is_none());
}

#[test]
fn loaded_map_preserves_source_target_and_rejects_incompatible_callback() {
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
            matches!(
                function.name.as_deref(),
                Some(
                    "vec_map"
                        | "vec_map_step"
                        | "vec_fold"
                        | "vec_push"
                        | "vec_concat"
                        | "vec_append"
                )
            )
        })
        .collect();
    let reusable = prepare_reusable_standard_surface_module_environment(&standard)
        .with_current_identity_for_test();
    let names = std::iter::once("std::prelude".to_owned()).collect();
    for (call, rejected) in [
        ("vec_map([], floating)", false),
        ("vec_map([1], text)", true),
    ] {
        let mut app = package_module(
            "app.veln",
            &format!("{CALLBACKS}fn main() -> ()\n let mapped = {call}\n ()\nend\n"),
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
                "{diagnostics:#?}"
            );
            assert!(lowered.ir.is_none());
        } else {
            assert!(diagnostics.is_empty(), "{diagnostics:#?}");
            let core = lowered.core.unwrap();
            let caller = core
                .functions
                .iter()
                .find(|function| function.name.ends_with("::main"))
                .unwrap();
            let CoreStmtKind::Let { expr, .. } = &caller.body[0].kind else {
                panic!()
            };
            assert_eq!(expr.ty, CoreType::vec(CoreType::float()));
            let CoreExprKind::Call { target, .. } = &expr.kind else {
                panic!()
            };
            assert!(
                matches!(target, CoreCallTarget::CallbackBoundary { target: veln_core::CoreCallbackTarget::Function(name), .. } if name == "__veln_std$prelude$vec_map")
            );
            assert!(lowered.ir.is_some());
        }
    }
}
