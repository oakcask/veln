use super::*;

fn module(text: &str) -> SurfaceModule {
    let parsed = parse(&SourceFile::new("main.veln", text));
    assert!(parsed.diagnostics.is_empty(), "{:#?}", parsed.diagnostics);
    lower_surface_ast(&parsed.tree)
}

#[test]
fn vector_preserving_schemes_complete_empty_siblings_and_retain_core_ir() {
    let module = module(
        "fn caller() -> ()\n let left = vec_concat([], [1])\n let right = vec_concat([1], [])\n let pushed = vec_push([], \"text\")\n let nested = vec_concat([], [{value: Some(1.5)}])\n ()\nend\n",
    );
    let lowered = lower_checked_surface_module(&module);
    assert!(lowered.diagnostics.is_empty(), "{:#?}", lowered.diagnostics);
    let core = lowered.core.unwrap();
    let ir = lowered.ir.unwrap();
    let expected = [
        CoreType::vec(CoreType::int()),
        CoreType::vec(CoreType::int()),
        CoreType::vec(CoreType::string()),
        CoreType::vec(CoreType::Record(vec![(
            "value".into(),
            CoreType::option(CoreType::float()),
        )])),
    ];
    for ((core, ir), expected) in core.functions[0]
        .body
        .iter()
        .zip(&ir.functions[0].body)
        .zip(expected)
    {
        let CoreStmtKind::Let { expr, .. } = &core.kind else {
            panic!()
        };
        let IrStmtKind::Let { value, .. } = &ir.kind else {
            panic!()
        };
        assert_eq!(expr.ty, expected);
        assert_eq!(value.ty, expected);
        let CoreExprKind::Call { target, args } = &expr.kind else {
            panic!()
        };
        assert!(matches!(target, CoreCallTarget::PreludeBuiltin(_)));
        assert!(args.iter().all(|arg| !arg.ty.contains_unknown()));
    }
}

#[test]
fn vector_preserving_schemes_reject_conflicts_and_ambiguous_payloads() {
    for (call, diagnostic) in [
        ("vec_concat([1], [\"text\"])", "type.mismatch"),
        ("vec_push([1], \"text\")", "type.mismatch"),
        ("vec_concat([], [])", "type.inference_ambiguous"),
    ] {
        let lowered = lower_checked_surface_module(&module(&format!(
            "fn caller() -> ()\n let bad = {call}\n ()\nend\n"
        )));
        assert!(
            lowered
                .diagnostics
                .iter()
                .any(|entry| entry.id == diagnostic),
            "{call}: {:#?}",
            lowered.diagnostics
        );
        assert!(lowered.ir.is_none());
    }
    let lowered = lower_checked_surface_module(&module("fn caller() -> ()\n []\n ()\nend\n"));
    assert!(lowered.diagnostics.is_empty(), "{:#?}", lowered.diagnostics);
    assert!(
        lowered.ir.is_some(),
        "literal erasure must remain independent of generic-call admission"
    );
}

#[test]
fn loaded_vector_schemes_preserve_declared_targets_and_reject_incompatible_bounds() {
    let _guard = super::standard_reuse::standard_reuse_test_lock_for_sibling();
    let file = veln_stdlib::package_bundle()
        .lowered_files
        .iter()
        .find(|file| file.path == "prelude.veln")
        .unwrap();
    let embedded = veln_ast::decode_surface_module(file.module).unwrap();
    let mut standard = empty_surface_module();
    standard.functions = embedded
        .functions
        .into_iter()
        .filter(|function| {
            matches!(
                function.name.as_deref(),
                Some("vec_push" | "vec_concat" | "vec_append")
            )
        })
        .collect();
    let reusable = prepare_reusable_standard_surface_module_environment(&standard)
        .with_current_identity_for_test();
    let names = std::iter::once("std::prelude".to_owned()).collect();
    for (call, rejected) in [
        ("vec_concat([], [1])", false),
        ("vec_concat([1], [\"text\"])", true),
    ] {
        let mut app = package_module(
            "app.veln",
            &format!("fn main() -> ()\n let result = {call}\n ()\nend\n"),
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
            let CoreStmtKind::Let { expr, .. } = &core.functions[0].body[0].kind else {
                panic!()
            };
            assert_eq!(expr.ty, CoreType::vec(CoreType::int()));
            let CoreExprKind::Call { target, .. } = &expr.kind else {
                panic!()
            };
            assert!(
                matches!(target, CoreCallTarget::Function(name) if name == "__veln_std$prelude$vec_concat")
            );
            let ir = lowered.ir.unwrap();
            let IrStmtKind::Let { value, .. } = &ir.functions[0].body[0].kind else {
                panic!()
            };
            assert_eq!(value.ty, CoreType::vec(CoreType::int()));
        }
    }
}
