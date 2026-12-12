use super::*;

fn module(text: &str) -> SurfaceModule {
    let parsed = parse(&SourceFile::new("main.veln", text));
    assert!(parsed.diagnostics.is_empty(), "{:#?}", parsed.diagnostics);
    lower_surface_ast(&parsed.tree)
}

const CALLBACKS: &str = "fn floating(value: Int) -> Float\n 1.5\nend\nfn optional(value: Int) -> Option<Float>\n Some(1.5)\nend\nfn text(value: String) -> String\n value\nend\n";

#[test]
fn option_transformations_infer_callback_payloads_and_keep_core_ir_types() {
    for prefix in ["", "prelude::", "prelude_builtin::"] {
        let module = module(&format!(
            "{CALLBACKS}fn caller() -> ()\n let mapped = {prefix}option_map(Some(1), floating)\n let absent = {prefix}option_map(None, floating)\n let chained = {prefix}option_and_then(Some(1), optional)\n let empty_chain = {prefix}option_and_then(None, optional)\n let other = {prefix}option_map(Some(\"text\"), text)\n ()\nend\n"
        ));
        let checked = crate::analysis::check_function_body_with_facts(
            module.functions.last().unwrap(),
            &crate::types::TypeEnvironment::from_module(&module),
            &mut crate::analysis::VariantDiagnosticInterner::default(),
        );
        assert!(checked.diagnostics.is_empty(), "{:#?}", checked.diagnostics);
        assert_eq!(checked.checked_call_types.generic.len(), 5);
        assert!(checked.checked_call_types.generic.values().all(|instance| {
            !instance.result.contains_unknown()
                && instance.params.iter().all(|ty| !ty.contains_unknown())
        }));
        let lowered = lower_checked_surface_module(&module);
        assert!(lowered.diagnostics.is_empty(), "{:#?}", lowered.diagnostics);
        let core = lowered.core.unwrap();
        let ir = lowered.ir.unwrap();
        for index in 0..5 {
            let expected = CoreType::option(if index == 4 {
                CoreType::string()
            } else {
                CoreType::float()
            });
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
            let CoreExprKind::Call { target, args } = &expr.kind else {
                panic!()
            };
            assert!(matches!(target, CoreCallTarget::CallbackBoundary { .. }));
            assert_eq!(
                args[0].ty,
                CoreType::option(if index == 4 {
                    CoreType::string()
                } else {
                    CoreType::int()
                })
            );
        }
    }
}

#[test]
fn option_transform_rejection_does_not_publish_instances_or_poison_siblings() {
    for bad in [
        "option_map(Some(1), text)",
        "option_and_then(Some(1), floating)",
    ] {
        let module = module(&format!(
            "{CALLBACKS}fn caller() -> ()\n let before = option_map(None, floating)\n let rejected = {bad}\n let after = option_map(Some(\"text\"), text)\n ()\nend\n"
        ));
        let checked = crate::analysis::check_function_body_with_facts(
            module.functions.last().unwrap(),
            &crate::types::TypeEnvironment::from_module(&module),
            &mut crate::analysis::VariantDiagnosticInterner::default(),
        );
        assert!(
            checked.diagnostics.iter().any(|d| d.id == "type.mismatch"),
            "{:#?}",
            checked.diagnostics
        );
        assert_eq!(checked.checked_call_types.generic.len(), 2);
        assert!(lower_checked_surface_module(&module).ir.is_none());
    }
}

#[test]
fn loaded_option_transformations_keep_declaration_targets_and_local_scheme_aliases() {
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
                Some("option_map" | "option_and_then")
            )
        })
        .collect();
    let reusable = prepare_reusable_standard_surface_module_environment(&standard)
        .with_current_identity_for_test();
    let names = std::iter::once("std::prelude".to_owned()).collect();
    let mut app = package_module(
        "app.veln",
        &format!(
            "{CALLBACKS}fn main() -> ()\n let transform = option_map\n let mapped = transform(None, floating)\n let chained = option_and_then(Some(1), optional)\n ()\nend\n"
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
    // Transparent scheme aliases have no runtime initializer statement.
    let calls = caller
        .body
        .iter()
        .filter_map(|statement| {
            let CoreStmtKind::Let { expr, .. } = &statement.kind else {
                return None;
            };
            let CoreExprKind::Call { target, .. } = &expr.kind else {
                return None;
            };
            Some((expr, target))
        })
        .collect::<Vec<_>>();
    assert_eq!(calls.len(), 2);
    for ((expr, target), name) in calls.into_iter().zip(["option_map", "option_and_then"]) {
        assert_eq!(expr.ty, CoreType::option(CoreType::float()));
        assert!(
            matches!(target, CoreCallTarget::CallbackBoundary { target: veln_core::CoreCallbackTarget::Function(target), .. } if target == &format!("__veln_std$prelude${name}"))
        );
    }
    assert!(lowered.ir.is_some());
}
