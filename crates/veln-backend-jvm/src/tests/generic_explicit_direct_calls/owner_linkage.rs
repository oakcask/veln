use super::*;

fn cross_module_ir() -> TypedProgram {
    let files = [
        ("main.veln", include_str!("../../../../../examples/specification/run/generic-cross-module-explicit-calls/main.veln")),
        ("library/api.veln", include_str!("../../../../../examples/specification/run/generic-cross-module-explicit-calls/library/api.veln")),
        ("other.veln", include_str!("../../../../../examples/specification/run/generic-cross-module-explicit-calls/other.veln")),
    ].into_iter().map(|(path, text)| SourceFile::new(path, text)).collect();
    let analysis = analyze_project(
        Project {
            root: Default::default(),
            files,
            manifest: None,
        },
        DoctestMode::Exclude,
    );
    assert!(analysis.checked_diagnostics().is_empty());
    let lowered = analysis
        .lower_reachable_entry("main", FunctionKind::Function)
        .lowered;
    assert!(lowered.diagnostics.is_empty(), "{:#?}", lowered.diagnostics);
    lowered.ir.unwrap()
}

#[test]
fn generic_cross_module_reachability_links_one_shared_body_per_owner() {
    let ir = cross_module_ir();
    let program = generate_classfiles_with_entry(&ir, "main");
    let methods = class_methods(program.class("VelnProgram.class").unwrap());
    let functions = methods
        .iter()
        .filter(|(name, _)| name.starts_with("fn_"))
        .collect::<Vec<_>>();
    assert_eq!(functions.len(), ir.functions.len(), "{methods:?}");
    // Distinct owners of `bounded` must survive reachability as distinct bodies.
    let bounded = ir
        .functions
        .iter()
        .filter(|f| f.name.ends_with("::bounded"))
        .collect::<Vec<_>>();
    assert_eq!(
        bounded.len(),
        2,
        "{:?}",
        ir.functions.iter().map(|f| &f.name).collect::<Vec<_>>()
    );
    for function in bounded {
        assert_shared_object_method(&methods, function, 1);
    }
    for name in ["record", "nested", "callback", "emit", "recurse", "second"] {
        let function = ir
            .functions
            .iter()
            .find(|f| f.name == name || f.name.ends_with(&format!("::{name}")))
            .unwrap();
        assert_shared_object_method(&methods, function, function.params.len());
    }
}

#[test]
fn generic_cross_package_source_reachability_emits_one_object_method_per_owner() {
    for case in [
        "generic-cross-package-explicit-calls",
        "generic-cross-package-inferred-calls",
    ] {
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../examples/specification/run")
            .join(case);
        let project = Project::discover(root, &[".".into()]).unwrap();
        let analysis = analyze_project(project, DoctestMode::Exclude);
        let diagnostics = analysis.checked_diagnostics();
        assert!(diagnostics.is_empty(), "{diagnostics:#?}");
        let lowered = analysis
            .lower_reachable_entry("main", FunctionKind::Function)
            .lowered;
        assert!(lowered.diagnostics.is_empty(), "{:#?}", lowered.diagnostics);
        let ir = lowered.ir.unwrap();
        let program = generate_classfiles_with_entry(&ir, "main");
        let methods = class_methods(program.class("VelnProgram.class").unwrap());
        assert_eq!(
            methods
                .iter()
                .filter(|(name, _)| name.starts_with("fn_"))
                .count(),
            ir.functions.len()
        );
        assert_dependency_object_methods(&methods, &ir);
    }
}

fn assert_dependency_object_methods(methods: &[(String, String)], ir: &veln_ir::TypedProgram) {
    let bounded = ir
        .functions
        .iter()
        .filter(|f| f.name.ends_with("::bounded"))
        .collect::<Vec<_>>();
    // The consumer and two dependencies all own api::bounded, with distinct binders.
    assert_eq!(bounded.len(), 3, "{bounded:#?}");
    assert!(bounded.iter().any(|f| f.name.contains("example/selected")));
    assert!(bounded.iter().any(|f| f.name.contains("example/other")));
    for function in bounded {
        assert_shared_object_method(methods, function, 1);
    }
    for name in [
        "record", "nested", "callback", "emit", "recurse", "second", "concrete",
    ] {
        let suffix = format!("::{name}");
        let functions = ir
            .functions
            .iter()
            .filter(|f| f.name.ends_with(&suffix))
            .collect::<Vec<_>>();
        assert_eq!(functions.len(), 1, "{functions:#?}");
        assert!(functions[0].name.contains("example/selected"));
        assert_shared_object_method(methods, functions[0], functions[0].params.len());
    }
}
