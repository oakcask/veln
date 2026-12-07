use super::*;
use veln_ast::{BodyLineKind, ExprKind};

fn owned(text: &str, package: &str, name: &str) -> SurfaceModule {
    let source = SourceFile::new(format!("{name}.veln"), text);
    let parsed = parse(&source);
    assert!(parsed.diagnostics.is_empty(), "{:#?}", parsed.diagnostics);
    let mut module = veln_ast::lower_surface_ast_with_package_module_identity(
        &parsed.tree,
        package.into(),
        name.into(),
        source.span(veln_source::TextRange::at(0)),
    );
    for import in &mut module.uses {
        import.name = format!(
            "{}::{}",
            import.package.as_deref().unwrap_or(package),
            import.written_name
        );
    }
    module
}

#[test]
fn inferred_source_dependency_calls_keep_owners_nominal_types_and_typed_ir() {
    for calls in [
        " let number = channel::identity(42)\n let text = api::identity(\"hello\")\n",
        " let text = api::identity(\"hello\")\n let number = channel::identity(42)\n",
    ] {
        let mut module = owned(
            &format!(
                "use api as channel from \"dependency/pkg\"\n\
            type Item\n Item(value: String)\nend\n\
            fn identity<T>(value: T) -> Bool\n true\nend\n\
            fn caller() -> ()\n{calls}\
             let owned = channel::pair(channel::Item(1), Item(\"caller\"))\n ()\nend\n"
            ),
            "consumer/pkg",
            "app",
        );
        extend_surface_module(
            &mut module,
            owned(
                &format!(
                    "pub {IDENTITY}\
            pub type Item\n pub Item(value: Int)\nend\n\
            pub fn pair<T>(owned: Item, value: T) -> {{owned: Item, value: T}}\n {{owned: owned, value: value}}\nend\n"
                ),
                "dependency/pkg",
                "api",
            ),
        );
        let diagnostics = analyze_surface_module(&module);
        assert!(diagnostics.is_empty(), "{diagnostics:#?}");
        let environment = TypeEnvironment::from_module(&module);
        let caller = module
            .functions
            .iter()
            .find(|f| f.name.as_deref() == Some("caller"))
            .unwrap();
        let facts = crate::analysis::check_function_body_with_facts(
            caller,
            &environment,
            &mut crate::analysis::VariantDiagnosticInterner::default(),
        );
        assert_eq!(facts.checked_call_types.generic.len(), 3);
        for line in caller.body.iter().take(3) {
            let BodyLineKind::Let { expr, .. } = &line.kind else {
                panic!("{line:?}")
            };
            let ExprKind::Call { callee, .. } = &expr.kind else {
                panic!("{expr:?}")
            };
            let instance = &facts.checked_call_types.generic[&callee.node_id];
            let declaration =
                crate::call_resolution::generic::direct_function(callee, caller, &environment)
                    .unwrap();
            assert_eq!(declaration.package_name.as_deref(), Some("dependency/pkg"));
            assert_eq!(instance.target_name, declaration.target_name);
            if let Type::Record(fields) = &instance.result {
                let (
                    Type::Named {
                        identity: first, ..
                    },
                    Type::Named {
                        identity: second, ..
                    }
                    | Type::VariantRefinement {
                        identity: second, ..
                    },
                ) = (&fields[0].1, &fields[1].1)
                else {
                    panic!("{fields:?}")
                };
                assert_ne!(first, second);
                assert!(first.contains("dependency/pkg"), "{first}");
                assert!(second.contains("consumer/pkg"), "{second}");
            }
        }
        let lowered = lower_checked_surface_module(&module);
        assert!(lowered.diagnostics.is_empty(), "{:#?}", lowered.diagnostics);
        let core = lowered.core.unwrap();
        let ir = lowered.ir.unwrap();
        let checked = core
            .functions
            .iter()
            .find(|f| f.name.ends_with("::caller"))
            .unwrap();
        let typed = ir
            .functions
            .iter()
            .find(|f| f.name == checked.name)
            .unwrap();
        for (checked, typed) in checked.body.iter().zip(typed.body.iter()).take(3) {
            let CoreStmtKind::Let { expr: checked, .. } = &checked.kind else {
                panic!()
            };
            let veln_ir::IrStmtKind::Let { value: typed, .. } = &typed.kind else {
                panic!()
            };
            assert_eq!(checked.ty, typed.ty);
            assert!(
                matches!(&checked.kind, CoreExprKind::Call { target: CoreCallTarget::Function(owner), .. } if owner.contains("dependency/pkg"))
            );
        }
    }
}

#[test]
fn inferred_qualified_paths_use_existing_import_visibility_and_shadowing() {
    let module = merged_modules_with_identities(vec![
        (
            "library::api",
            SourceFile::new(
                "api.veln",
                format!("pub {IDENTITY}fn private<T>(value: T) -> T\n value\nend\n"),
            ),
        ),
        (
            "app",
            SourceFile::new(
                "app.veln",
                "use library::api as selected\nfn caller() -> ()\n let a = selected::identity(42)\n let b = library::api::identity(\"hello\")\n let c = selected::private(42)\n let identity = 1\n let d = identity(42)\n ()\nend\n",
            ),
        ),
    ]);
    let diagnostics = analyze_surface_module(&module);
    assert_eq!(diagnostics.len(), 2, "{diagnostics:#?}");
    assert!(
        diagnostics.iter().all(|d| d.id == "name.unresolved"),
        "{diagnostics:#?}"
    );
    assert!(
        diagnostics
            .iter()
            .any(|d| d.message.contains("selected::private"))
    );
    assert!(diagnostics.iter().any(|d| d.message.contains("`identity`")));
}
