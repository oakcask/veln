use super::*;

fn source_module(text: &str) -> SurfaceModule {
    let parsed = parse(&SourceFile::new("main.veln", text));
    assert!(parsed.diagnostics.is_empty(), "{:#?}", parsed.diagnostics);
    lower_surface_ast(&parsed.tree)
}

#[test]
fn unwrap_infers_payload_from_fallback_and_preserves_core_ir() {
    for name in [
        "option_unwrap_or",
        "prelude::option_unwrap_or",
        "prelude_builtin::option_unwrap_or",
    ] {
        let module = source_module(&format!("fn main() -> Bool\n {name}(None, 7) == 7\nend\n"));
        let lowered = lower_checked_surface_module(&module);
        assert!(
            lowered.diagnostics.is_empty(),
            "{name}: {:#?}",
            lowered.diagnostics
        );
        let core = lowered.core.unwrap();
        let CoreStmtKind::Return { expr } = &core.functions[0].body[0].kind else {
            panic!()
        };
        let CoreExprKind::Binary { left, .. } = &expr.kind else {
            panic!()
        };
        assert_eq!(left.ty, CoreType::int());
        let CoreExprKind::Call { target, args } = &left.kind else {
            panic!()
        };
        assert!(
            matches!(target, CoreCallTarget::PreludeBuiltin(name) if name == "option_unwrap_or")
        );
        assert_eq!(args[0].ty, CoreType::option(CoreType::int()));
        let ir = lowered.ir.unwrap();
        let IrStmtKind::Return { value } = &ir.functions[0].body[0].kind else {
            panic!()
        };
        let IrExprKind::Binary { left, .. } = &value.kind else {
            panic!()
        };
        assert_eq!(left.ty, CoreType::int());
    }
}

#[test]
fn unwrap_rejects_conflicting_payload_and_fallback() {
    let module =
        source_module("fn main() -> Bool\n option_unwrap_or(Some(\"text\"), 7) == 7\nend\n");
    let lowered = lower_checked_surface_module(&module);
    assert!(
        lowered.diagnostics.iter().any(|d| d.id == "type.mismatch"),
        "{:#?}",
        lowered.diagnostics
    );
    assert!(lowered.ir.is_none());
}

#[test]
fn unwrap_completes_private_result_and_accepts_explicit_arguments() {
    for call in [
        "option_unwrap_or(None, 7)",
        "option_unwrap_or<Int>(None, 7)",
    ] {
        let module = source_module(&format!(
            "fn helper()\n {call}\nend\nfn main() -> Int\n helper()\nend\n"
        ));
        let lowered = lower_checked_surface_module(&module);
        assert!(
            lowered.diagnostics.is_empty(),
            "{call}: {:#?}",
            lowered.diagnostics
        );
        assert!(lowered.ir.is_some());
        assert_eq!(
            lowered.core.unwrap().functions[0].return_type,
            CoreType::int()
        );
    }
}

#[test]
fn loaded_standard_unwrap_retains_declared_target_and_shadowing() {
    let file = veln_stdlib::package_bundle()
        .lowered_files
        .iter()
        .find(|file| file.path == "prelude.veln")
        .unwrap();
    let embedded = veln_ast::decode_surface_module(file.module).unwrap();
    let mut module = empty_surface_module();
    module.functions = embedded
        .functions
        .into_iter()
        .filter(|function| function.name.as_deref() == Some("option_unwrap_or"))
        .collect();
    let app = package_module(
        "app.veln",
        "fn main() -> Bool\n let n = option_unwrap_or(None, 7)\n let s = prelude::option_unwrap_or(None, \"ok\")\n n == 7 and s == \"ok\"\nend\n",
        "app",
        "main",
    );
    let mut import =
        veln_ast::UseDecl::implicit_standard_prelude("main".into(), app.functions[0].span.clone());
    import.importing_package = Some("app".into());
    module.uses.push(import);
    module.module = app.module.clone();
    extend_surface_module(&mut module, app);
    let lowered = lower_checked_surface_module(&module);
    assert!(lowered.diagnostics.is_empty(), "{:#?}", lowered.diagnostics);
    let core = lowered.core.unwrap();
    let main = core
        .functions
        .iter()
        .find(|function| function.name.ends_with("main"))
        .unwrap();
    for (statement, expected) in main.body.iter().zip([CoreType::int(), CoreType::string()]) {
        let CoreStmtKind::Let { expr, .. } = &statement.kind else {
            panic!()
        };
        assert_eq!(expr.ty, expected);
        let CoreExprKind::Call { target, .. } = &expr.kind else {
            panic!()
        };
        assert!(
            matches!(target, CoreCallTarget::Function(name) if name == "__veln_std$prelude$option_unwrap_or")
        );
    }
    let module = source_module(
        "fn option_unwrap_or(value: Int, fallback: Int) -> String\n \"local\"\nend\nfn main() -> String\n option_unwrap_or(1, 2)\nend\n",
    );
    let lowered = lower_checked_surface_module(&module);
    assert!(lowered.diagnostics.is_empty(), "{:#?}", lowered.diagnostics);
    assert!(lowered.ir.is_some());
}

#[test]
fn ambiguous_unwrap_does_not_default_or_publish_an_instance() {
    let module =
        source_module("fn main() -> ()\n let value = option_unwrap_or(None, None)\n ()\nend\n");
    let lowered = lower_checked_surface_module(&module);
    assert!(
        lowered
            .diagnostics
            .iter()
            .any(|d| d.id == "type.inference_ambiguous"),
        "{:#?}",
        lowered.diagnostics
    );
    assert!(lowered.ir.is_none());
}

struct CheckedFacts {
    diagnostics: Vec<Diagnostic>,
    checked_call_types: crate::semantic_model::FunctionCallTypes,
}

fn checked_facts(module: &SurfaceModule) -> CheckedFacts {
    let caller = module
        .functions
        .iter()
        .find(|function| function.name.as_deref() == Some("caller"))
        .unwrap();
    let result = crate::analysis::check_function_body_with_facts(
        caller,
        &crate::types::TypeEnvironment::from_module(module),
        &mut crate::analysis::VariantDiagnosticInterner::default(),
    );
    CheckedFacts {
        diagnostics: result.diagnostics,
        checked_call_types: result.checked_call_types,
    }
}

#[test]
fn rejected_unwrap_discards_nested_instances_but_preserves_independent_facts() {
    let module = source_module(
        "fn caller() -> ()\n let before = option_unwrap_or(None, true)\n let bad = option_unwrap_or(Some(\"text\"), option_unwrap_or(None, 7))\n let after = option_unwrap_or(None, \"ok\")\n ()\nend\n",
    );
    let checked = checked_facts(&module);
    assert!(
        checked
            .diagnostics
            .iter()
            .any(|diagnostic| diagnostic.id == "type.mismatch"),
        "{:#?}",
        checked.diagnostics
    );
    let results = checked
        .checked_call_types
        .generic
        .values()
        .map(|instance| instance.result.render())
        .collect::<Vec<_>>();
    assert_eq!(results.len(), 2, "{results:?}");
    assert!(results.contains(&"Bool".to_owned()), "{results:?}");
    assert!(results.contains(&"String".to_owned()), "{results:?}");
    assert!(lower_checked_surface_module(&module).ir.is_none());
}

#[test]
fn source_less_unwrap_work_and_fact_retention_grow_linearly() {
    let mut measurements = Vec::new();
    for count in [32, 64, 128, 256] {
        let calls = (0..count)
            .map(|index| format!(" let value{index} = option_unwrap_or(None, 7)\n"))
            .collect::<String>();
        let started = std::time::Instant::now();
        let module = source_module(&format!("fn caller() -> ()\n{calls} ()\nend\n"));
        let parse_time = started.elapsed();
        crate::aggregate_type_join::reset_work();
        crate::aggregate_type_join::reset_bounded_frames();
        crate::call_resolution::generic::inference_work::take();
        let started = std::time::Instant::now();
        let (checked, clones) =
            crate::semantic_model::measure_type_clone_nodes(|| checked_facts(&module));
        let check_time = started.elapsed();
        let counts = crate::call_resolution::generic::inference_work::take();
        let work = clones
            + crate::aggregate_type_join::take_work()
            + crate::aggregate_type_join::take_bounded_frames();
        assert!(checked.diagnostics.is_empty(), "{:#?}", checked.diagnostics);
        assert_eq!(checked.checked_call_types.generic.len(), count);
        assert!(
            checked
                .checked_call_types
                .generic
                .values()
                .all(|instance| instance.result == crate::semantic_model::Type::int())
        );
        let started = std::time::Instant::now();
        let lowered = lower_checked_surface_module(&module);
        assert!(lowered.diagnostics.is_empty(), "{:#?}", lowered.diagnostics);
        assert!(lowered.ir.is_some());
        eprintln!(
            "unwrap size={count}: parse+surface={parse_time:?}, check={check_time:?}, check+Core+IR={:?}, work={work}, visits={}, queries={}, misses={}",
            started.elapsed(),
            counts.checker_visits,
            counts.instance_queries,
            counts.probe_misses
        );
        measurements.push([work, counts.checker_visits, counts.instance_queries]);
    }
    for pair in measurements.windows(2) {
        for index in 0..3 {
            assert!(pair[1][index] <= pair[0][index] * 3, "{measurements:?}");
        }
    }
}

#[test]
fn reusable_standard_environment_retains_unwrap_generic_eligibility() {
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
        .filter(|function| function.name.as_deref() == Some("option_unwrap_or"))
        .collect();
    let reusable = prepare_reusable_standard_surface_module_environment(&standard)
        .with_current_identity_for_test();
    let names = std::iter::once("std::prelude".to_owned()).collect();
    for (call, rejected) in [
        ("option_unwrap_or(None, 7)", false),
        ("option_unwrap_or(Some(\"text\"), 7)", true),
    ] {
        let mut app = package_module(
            "app.veln",
            &format!("fn main() -> Bool\n {call} == 7\nend\n"),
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
            assert!(lowered.ir.is_some());
            let core = lowered.core.unwrap();
            let CoreStmtKind::Return { expr } = &core.functions[0].body[0].kind else {
                panic!()
            };
            let CoreExprKind::Binary { left, .. } = &expr.kind else {
                panic!()
            };
            assert_eq!(left.ty, CoreType::int());
        }
    }
}
