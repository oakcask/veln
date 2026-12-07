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
        assert_dependency_instances(&module);
        assert_dependency_lowering(&module);
    }
}

fn assert_dependency_instances(module: &SurfaceModule) {
    let diagnostics = analyze_surface_module(module);
    assert!(diagnostics.is_empty(), "{diagnostics:#?}");
    let environment = TypeEnvironment::from_module(module);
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
            crate::call_resolution::generic::direct_function(callee, caller, &environment).unwrap();
        assert_eq!(declaration.package_name.as_deref(), Some("dependency/pkg"));
        assert_eq!(instance.target_name, declaration.target_name);
        assert_distinct_nominal_owners(&instance.result);
    }
}

fn assert_distinct_nominal_owners(result: &Type) {
    if let Type::Record(fields) = result {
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

fn assert_dependency_lowering(module: &SurfaceModule) {
    let lowered = lower_checked_surface_module(module);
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

#[test]
fn shallow_field_evidence_keeps_resolved_nominal_channel_payloads() {
    let mut module = owned(
        concat!(
            "use api\n",
            "fn caller() -> () effects [concurrency]\n",
            " let reports = channel::bounded<api::Report>(2)\n",
            " let first = channel::recv(reports.rx)\n",
            " let second = channel::recv(reports.rx)\n",
            " match first\n Some(api::Report) => ()\n None => ()\n end\n",
            " match second\n Some(api::Report) => ()\n None => ()\n end\n",
            "end\n",
        ),
        "consumer/pkg",
        "app",
    );
    extend_surface_module(
        &mut module,
        owned("pub type Report\n pub Report\nend\n", "consumer/pkg", "api"),
    );
    let diagnostics = analyze_surface_module(&module);
    assert!(diagnostics.is_empty(), "{diagnostics:#?}");
    let lowered = lower_checked_surface_module(&module);
    assert!(lowered.diagnostics.is_empty(), "{:#?}", lowered.diagnostics);
}

#[test]
fn private_callable_results_resolve_qualified_owners_and_lexical_shadowing() {
    let module = merged_modules_with_identities(vec![
        (
            "library::api",
            SourceFile::new(
                "api.veln",
                "pub fn answer() -> Int effects [stdio]\n stdio::println(\"noise\")\n 42\nend\nfn hidden() -> Int\n 0\nend\n",
            ),
        ),
        (
            "app",
            SourceFile::new(
                "app.veln",
                format!(
                    "use library::api as selected\n{IDENTITY}\
                    fn answer() -> String\n \"local\"\nend\n\
                    fn wrapper()\n identity(match true\n true => selected::answer\n false => library::api::answer\nend)\nend\n\
                    fn shadowed()\n let answer: fn() -> Int effects [stdio] = selected::answer\n identity(if true\n answer\nelse\n answer\nend)\nend\n\
                    fn caller() -> ()\n let f = wrapper()\n let g = shadowed()\n let a: Int = f()\n let b: Int = g()\n ()\nend\n"
                ),
            ),
        ),
    ]);
    let diagnostics = analyze_surface_module(&module);
    assert!(diagnostics.is_empty(), "{diagnostics:#?}");
    let environment = TypeEnvironment::from_module(&module);
    for name in ["wrapper", "shadowed"] {
        let function = environment
            .unqualified_function_in_owner(name, Some("app"), None)
            .found()
            .unwrap();
        assert_eq!(function.return_type.render(), "fn() -> Int effects [stdio]");
    }
    let caller = environment
        .unqualified_function_in_owner("caller", Some("app"), None)
        .found()
        .unwrap();
    assert_eq!(caller.effects, ["stdio"]);
    let lowered = lower_checked_surface_module(&module);
    assert!(lowered.diagnostics.is_empty(), "{:#?}", lowered.diagnostics);

    // The imported private value must not become callable via inference.
    let inaccessible = merged_modules_with_identities(vec![
        (
            "library::api",
            SourceFile::new("api.veln", "fn hidden() -> Int\n 0\nend\n"),
        ),
        (
            "app",
            SourceFile::new(
                "app.veln",
                format!(
                    "use library::api as selected\n{IDENTITY}fn wrapper()\n identity(selected::hidden)\nend\n"
                ),
            ),
        ),
    ]);
    let diagnostics = analyze_surface_module(&inaccessible);
    assert!(
        diagnostics
            .iter()
            .any(|d| d.id == "name.unresolved" && d.message.contains("selected::hidden")),
        "{diagnostics:#?}"
    );
}

#[test]
fn pending_source_dependency_calls_retain_owners_nominal_identity_and_typed_ir() {
    let mut module = owned(
        "use api as channel from \"dependency/pkg\"\ntype Item\n Item(value: String)\nend\nfn pending<T>(owned: Item) -> Bool\n true\nend\nfn caller() -> ()\n let first = channel::pending(channel::Item(1))\n let second = api::pending(channel::Item(2))\n let ints: {owned: channel::Item, items: Vec<Int>} = first\n let locals: {owned: channel::Item, items: Vec<Item>} = second\n ()\nend\n",
        "consumer/pkg",
        "app",
    );
    extend_surface_module(
        &mut module,
        owned(
            "pub type Item\n pub Item(value: Int)\nend\npub fn pending<T>(owned: Item) -> {owned: Item, items: Vec<T>}\n {owned: owned, items: []}\nend\n",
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
        &mut Default::default(),
    );
    assert_eq!(facts.checked_call_types.generic.len(), 2);
    for line in caller.body.iter().take(2) {
        let instance = &facts.checked_call_types.generic[&let_call_callee(line).node_id];
        assert!(
            instance.target_name.contains("dependency/pkg"),
            "{}",
            instance.target_name
        );
        let Type::Record(fields) = &instance.result else {
            panic!()
        };
        let Type::Named { identity, .. } = &fields[0].1 else {
            panic!()
        };
        assert!(identity.contains("dependency/pkg"), "{identity}");
    }
    let second = &facts.checked_call_types.generic[&let_call_callee(&caller.body[1]).node_id];
    let Type::Record(fields) = &second.result else {
        panic!()
    };
    let Type::Named { args, .. } = &fields[1].1 else {
        panic!()
    };
    let Type::Named { identity, .. } = &args[0] else {
        panic!()
    };
    assert!(identity.contains("consumer/pkg"), "{identity}");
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
    for (checked, typed) in checked.body.iter().zip(&typed.body).take(2) {
        let CoreStmtKind::Let { expr, .. } = &checked.kind else {
            panic!()
        };
        let veln_ir::IrStmtKind::Let { value, .. } = &typed.kind else {
            panic!()
        };
        assert_eq!(expr.ty, value.ty);
        assert!(
            matches!(&expr.kind, CoreExprKind::Call { target: CoreCallTarget::Function(owner), .. } if owner.contains("dependency/pkg"))
        );
    }
}
