use super::*;

fn module(text: &str) -> SurfaceModule {
    let parsed = parse(&SourceFile::new("main.veln", text));
    assert!(parsed.diagnostics.is_empty(), "{:#?}", parsed.diagnostics);
    lower_surface_ast(&parsed.tree)
}

const CALLBACKS: &str = "fn floating(value: Int) -> Float\n 1.5\nend\nfn fallible(value: Int) -> Result<Float, String>\n Ok(1.5)\nend\nfn error_flag(error: String) -> Bool\n true\nend\nfn wrong_error(value: Int) -> Result<Float, Bool>\n Ok(1.5)\nend\n";

#[test]
fn result_transformations_keep_success_and_error_constraints_independent() {
    for prefix in ["", "prelude::", "prelude_builtin::"] {
        let module = module(&format!(
            "{CALLBACKS}fn caller(input: Result<Int, String>) -> ()\n let mapped = {prefix}result_map(input, floating)\n let errors = {prefix}result_map_err(input, error_flag)\n let chained = {prefix}result_and_then(input, fallible)\n ()\nend\n"
        ));
        let checked = crate::analysis::check_function_body_with_facts(
            module.functions.last().unwrap(),
            &crate::types::TypeEnvironment::from_module(&module),
            &mut crate::analysis::VariantDiagnosticInterner::default(),
        );
        assert!(checked.diagnostics.is_empty(), "{:#?}", checked.diagnostics);
        assert_eq!(checked.checked_call_types.generic.len(), 3);
        assert!(checked.checked_call_types.generic.values().all(|instance| {
            !instance.result.contains_unknown()
                && instance.params.iter().all(|ty| !ty.contains_unknown())
        }));
        let lowered = lower_checked_surface_module(&module);
        assert!(lowered.diagnostics.is_empty(), "{:#?}", lowered.diagnostics);
        let core = lowered.core.unwrap();
        let ir = lowered.ir.unwrap();
        for (index, expected) in [
            CoreType::result(CoreType::float(), CoreType::string()),
            CoreType::result(CoreType::int(), CoreType::bool()),
            CoreType::result(CoreType::float(), CoreType::string()),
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
            assert_eq!(
                args[0].ty,
                CoreType::result(CoreType::int(), CoreType::string())
            );
        }
    }
}

#[test]
fn result_chain_rejects_unrelated_error_and_retains_only_independent_facts() {
    let module = module(&format!(
        "{CALLBACKS}fn caller(input: Result<Int, String>) -> ()\n let before = result_map(input, floating)\n let bad = result_and_then(input, wrong_error)\n let after = result_map_err(input, error_flag)\n ()\nend\n"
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

#[test]
fn result_map_does_not_default_the_unconstrained_error_of_ok() {
    let module = module(&format!(
        "{CALLBACKS}fn caller() -> ()\n let ambiguous = result_map(Ok(1), floating)\n ()\nend\n"
    ));
    let lowered = lower_checked_surface_module(&module);
    assert!(
        lowered.diagnostics.iter().any(|d| matches!(
            d.id.as_str(),
            "type.inference_ambiguous" | "type.generic_ambiguity"
        )),
        "{:#?}",
        lowered.diagnostics
    );
    assert!(lowered.ir.is_none());
}

#[test]
fn loaded_result_transformations_keep_standard_source_targets() {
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
                Some("result_map" | "result_map_err" | "result_and_then")
            )
        })
        .collect();
    let reusable = prepare_reusable_standard_surface_module_environment(&standard)
        .with_current_identity_for_test();
    let names = std::iter::once("std::prelude".to_owned()).collect();
    let mut app = package_module(
        "app.veln",
        &format!(
            "{CALLBACKS}fn main(input: Result<Int, String>) -> ()\n let mapped = result_map(input, floating)\n let errors = result_map_err(input, error_flag)\n let chained = result_and_then(input, fallible)\n ()\nend\n"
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
            .zip(["result_map", "result_map_err", "result_and_then"])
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
