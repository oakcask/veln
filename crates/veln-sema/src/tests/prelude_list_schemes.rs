use super::*;

fn module(text: &str) -> SurfaceModule {
    let parsed = parse(&SourceFile::new("main.veln", text));
    assert!(parsed.diagnostics.is_empty(), "{:#?}", parsed.diagnostics);
    lower_surface_ast(&parsed.tree)
}

#[test]
fn list_preserving_schemes_retain_payloads_without_result_annotations() {
    let module = module(
        "fn caller(items: List<Int>) -> ()\n let reversed = list_reverse(items)\n let made = list_cons(1, Nil)\n let text = list_reverse(Cons(\"text\", Nil))\n ()\nend\n",
    );
    let lowered = lower_checked_surface_module(&module);
    assert!(lowered.diagnostics.is_empty(), "{:#?}", lowered.diagnostics);
    let core = lowered.core.unwrap();
    let ir = lowered.ir.unwrap();
    for ((core, ir), expected) in core.functions[0]
        .body
        .iter()
        .zip(&ir.functions[0].body)
        .zip([
            crate::adt::type_operations::core_list_type(CoreType::int()),
            crate::adt::type_operations::core_list_type(CoreType::int()),
            crate::adt::type_operations::core_list_type(CoreType::string()),
        ])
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
fn list_preserving_schemes_do_not_default_ambiguous_or_conflicting_payloads() {
    for (call, diagnostic) in [
        ("list_cons(1, Cons(\"text\", Nil))", "type.mismatch"),
        ("list_reverse(Nil)", "type.inference_ambiguous"),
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
    let lowered = lower_checked_surface_module(&module(
        "fn caller() -> List<Int>\n list_reverse(Nil)\nend\n",
    ));
    assert!(lowered.diagnostics.is_empty(), "{:#?}", lowered.diagnostics);
    assert!(lowered.ir.is_some());
}

#[test]
fn constructor_payload_bounds_survive_partial_generic_parameter_contexts() {
    let module = module(
        "type Chain<A>\n Stop\n Link(head: A, tail: Chain<A>)\nend\nfn keep<A>(value: Chain<A>) -> Chain<A>\n value\nend\nfn caller() -> ()\n let chain = keep(Link(1, Stop))\n ()\nend\n",
    );
    let lowered = lower_checked_surface_module(&module);
    assert!(lowered.diagnostics.is_empty(), "{:#?}", lowered.diagnostics);
    let core = lowered.core.unwrap();
    let caller = core
        .functions
        .iter()
        .find(|function| function.name == "caller")
        .unwrap();
    let CoreStmtKind::Let { expr, .. } = &caller.body[0].kind else {
        panic!()
    };
    assert_eq!(expr.ty, CoreType::named("Chain", vec![CoreType::int()]));
    assert!(lowered.ir.is_some());
}

#[test]
fn partial_constructor_context_projection_visits_shared_argument_dags_once() {
    use crate::semantic_model::Type;
    let adts = crate::adt::registry::AdtRegistry::from_module(&module(""));
    let crate::adt::registry::ConstructorLookup::Found(constructor) =
        adts.constructor(&["Cons".to_owned()], None, &[])
    else {
        panic!()
    };
    let constraints = crate::aggregate_type_join::ConstructorTypeArgConstraints::new(constructor);
    for depth in [16, 32, 64, 128] {
        let mut item = Type::int();
        for _ in 0..depth {
            item = Type::named("Pair", vec![item.clone(), item]);
        }
        let expected = crate::adt::type_operations::list_type(item.clone());
        let started = std::time::Instant::now();
        let actual = constraints.payload_expected(Some(&expected), constructor, 0);
        assert_eq!(actual, item);
        eprintln!(
            "constructor context shared depth={depth}: {:?}",
            started.elapsed()
        );
    }
}

#[test]
fn loaded_list_schemes_preserve_declared_targets_and_reject_incompatible_bounds() {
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
                Some("list_cons" | "list_reverse" | "list_reverse_step")
            )
        })
        .collect();
    let reusable = prepare_reusable_standard_surface_module_environment(&standard)
        .with_current_identity_for_test();
    let names = std::iter::once("std::prelude".to_owned()).collect();
    for (call, rejected) in [
        ("list_reverse(Cons(1, Nil))", false),
        ("list_cons(1, Cons(\"text\", Nil))", true),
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
            assert_eq!(
                expr.ty,
                crate::adt::type_operations::core_list_type(CoreType::int())
            );
            let CoreExprKind::Call { target, .. } = &expr.kind else {
                panic!()
            };
            assert!(
                matches!(target, CoreCallTarget::Function(name) if name == "__veln_std$prelude$list_reverse")
            );
            let ir = lowered.ir.unwrap();
            let IrStmtKind::Let { value, .. } = &ir.functions[0].body[0].kind else {
                panic!()
            };
            assert_eq!(
                value.ty,
                crate::adt::type_operations::core_list_type(CoreType::int())
            );
        }
    }
}
