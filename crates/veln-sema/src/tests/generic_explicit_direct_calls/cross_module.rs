use super::*;
use crate::call_resolution::generic;
use veln_ast::{BodyLineKind, ExprKind};

fn project(api: &str, app: &str) -> SurfaceModule {
    merged_modules_with_identities(vec![
        ("api", SourceFile::new("api.veln", api)),
        ("app", SourceFile::new("app.veln", app)),
    ])
}

#[test]
fn generic_cross_module_instances_and_queries_keep_selected_owner_in_both_orders() {
    for calls in [
        " let number: Int = lib::api::identity<Int>(42)\n let text: String = selected::identity<String>(\"ok\")\n",
        " let text: String = lib::api::identity<String>(\"ok\")\n let number: Int = selected::identity<Int>(42)\n",
    ] {
        let mut module = merged_modules_with_identities(vec![
            (
                "lib::api",
                SourceFile::new("api.veln", format!("pub {IDENTITY}")),
            ),
            (
                "app",
                SourceFile::new(
                    "app.veln",
                    format!(
                        "use lib::api as selected\nuse other\nfn caller() -> ()\n{calls} let other: String = other::identity<Int>(1)\n ()\nend\n"
                    ),
                ),
            ),
        ]);
        extend_surface_module(
            &mut module,
            merged_modules_with_identities(vec![(
                "other",
                SourceFile::new(
                    "other.veln",
                    "pub fn identity<T>(value: T) -> String\n \"other\"\nend\n",
                ),
            )]),
        );
        let diagnostics = analyze_surface_module(&module);
        assert!(diagnostics.is_empty(), "{diagnostics:#?}");
        let env = TypeEnvironment::from_module(&module);
        let selected = env
            .function_path_in_owner(
                &["lib".into(), "api".into(), "identity".into()],
                Some("app"),
                None,
            )
            .unwrap();
        let namesake = env
            .function_path_in_owner(&["other".into(), "identity".into()], Some("app"), None)
            .unwrap();
        assert_ne!(
            selected.type_parameters[0].identity,
            namesake.type_parameters[0].identity
        );
        assert_ne!(selected.target_name, namesake.target_name);
        let rigid = selected.params[0].clone();
        assert_eq!(rigid, selected.return_type);
        assert!(
            matches!(&rigid, Type::Named { identity, .. } if identity.as_ref() == selected.type_parameters[0].identity)
        );
        let caller = module
            .functions
            .iter()
            .find(|f| f.name.as_deref() == Some("caller"))
            .unwrap();
        let lowered = lower_checked_surface_module(&module);
        assert!(lowered.diagnostics.is_empty(), "{:#?}", lowered.diagnostics);
        let core = lowered.core.unwrap();
        let ir = lowered.ir.unwrap();
        let checked = core.functions.iter().find(|f| f.name == "caller").unwrap();
        let typed = ir.functions.iter().find(|f| f.name == "caller").unwrap();
        for index in 0..3 {
            let BodyLineKind::Let { expr, .. } = &caller.body[index].kind else {
                panic!()
            };
            let ExprKind::Call { callee, .. } = &expr.kind else {
                panic!()
            };
            let semantic = generic::type_signature(callee, caller, &env).unwrap();
            let signature = generic::core_signature(callee, caller, &env).unwrap();
            let result_type = if index == 2 || (index == 0) != calls.starts_with(" let number") {
                Type::string()
            } else {
                Type::int()
            };
            assert_eq!(semantic.return_type, result_type);
            if index < 2 {
                assert_eq!(semantic.params, [result_type]);
            }
            let expected = if index == 2 { namesake } else { selected };
            assert_eq!(semantic.origin.node_id, expected.node_id);
            assert_eq!(semantic.origin.span.file, expected.span.file);
            assert_eq!(
                signature.target,
                CoreCallTarget::Function(expected.target_name.clone())
            );
            let CoreStmtKind::Let { expr, .. } = &checked.body[index].kind else {
                panic!()
            };
            assert_eq!(
                expr.ty,
                crate::type_lowering::core_type(&semantic.return_type)
            );
            assert_eq!(expr.ty, signature.return_type);
            assert!(
                matches!(&expr.kind, CoreExprKind::Call { target, .. } if *target == signature.target)
            );
            let veln_ir::IrStmtKind::Let {
                value: typed_expr, ..
            } = &typed.body[index].kind
            else {
                panic!()
            };
            assert_eq!(typed_expr.ty, expr.ty);
            assert!(
                matches!(&typed_expr.kind, veln_ir::IrExprKind::Call { target: veln_ir::IrCallTarget::Function(name), .. } if name == &expected.target_name)
            );
        }
        assert_eq!(selected.params[0], rigid);
        assert_eq!(selected.return_type, rigid);
    }
}

#[test]
fn generic_cross_module_substitution_resolves_types_in_the_caller() {
    let module = project(
        concat!(
            "pub fn identity<T>(value: T) -> T\n value\nend\n",
            "pub fn record<T>(value: {item: T}) -> {item: T}\n value\nend\n",
            "pub fn nested<T>(value: Option<Vec<T>>) -> Option<Vec<T>>\n value\nend\n",
            "pub fn callback<T>(value: fn(T) -> T) -> fn(T) -> T\n value\nend\n",
        ),
        concat!(
            "use api as selected\n",
            "type Item\n Item\nend\n",
            "fn increment(value: Int) -> Int\n value + 1\nend\n",
            "fn caller() -> ()\n",
            " let a: Item = selected::identity<Item>(Item)\n",
            " let b: {item: String} = selected::record<String>({item: \"ok\"})\n",
            " let c: Option<Vec<Item>> = selected::nested<Item>(Some([Item]))\n",
            " let d: fn(Int) -> Int = selected::callback<Int>(increment)\n",
            " ()\nend\n",
            "fn helper<T>(value: T) -> Vec<T>\n selected::identity<Vec<T>>([value])\nend\n",
        ),
    );
    let lowered = lower_checked_surface_module(&module);
    assert!(lowered.diagnostics.is_empty(), "{:#?}", lowered.diagnostics);
    let core = lowered.core.unwrap();
    let ir = lowered.ir.unwrap();
    let checked = core.functions.iter().find(|f| f.name == "caller").unwrap();
    let typed = ir.functions.iter().find(|f| f.name == "caller").unwrap();
    let caller = module
        .functions
        .iter()
        .find(|f| f.name.as_deref() == Some("caller"))
        .unwrap();
    let env = TypeEnvironment::from_module(&module);
    for (index, (name, expected)) in [
        ("identity", "Item"),
        ("record", "{item: String}"),
        ("nested", "Option<Vec<Item>>"),
        ("callback", "fn(Int) -> Int"),
    ]
    .into_iter()
    .enumerate()
    {
        let expected = env.canonicalize_type_annotation_in_owner(
            crate::type_syntax::parse_type_annotation(expected).unwrap(),
            Some("app"),
            None,
        );
        let BodyLineKind::Let { expr, .. } = &caller.body[index].kind else {
            panic!()
        };
        let ExprKind::Call { callee, .. } = &expr.kind else {
            panic!()
        };
        let semantic = generic::type_signature(callee, caller, &env).unwrap();
        assert_eq!(semantic.params.as_slice(), std::slice::from_ref(&expected));
        assert_eq!(semantic.return_type, expected);
        let declaration = env
            .function_path_in_owner(&["selected".into(), name.into()], Some("app"), None)
            .unwrap();
        assert_eq!(semantic.origin.span.file, declaration.span.file);
        let CoreStmtKind::Let { expr, .. } = &checked.body[index].kind else {
            panic!()
        };
        assert_eq!(expr.ty, crate::type_lowering::core_type(&expected));
        let CoreExprKind::Call { target, .. } = &expr.kind else {
            panic!()
        };
        let target = match target {
            CoreCallTarget::Function(name) => name,
            CoreCallTarget::CallbackBoundary {
                target: veln_core::CoreCallbackTarget::Function(name),
                ..
            } => name,
            target => panic!("{target:?}"),
        };
        assert_eq!(target, &declaration.target_name);
        let IrStmtKind::Let { value, .. } = &typed.body[index].kind else {
            panic!()
        };
        assert_eq!(value.ty, expr.ty);
        let IrExprKind::Call { target, .. } = &value.kind else {
            panic!()
        };
        let target = match target {
            IrCallTarget::Function(name) => name,
            IrCallTarget::CallbackBoundary {
                target: veln_ir::IrCallbackTarget::Function(name),
                ..
            } => name,
            target => panic!("{target:?}"),
        };
        assert_eq!(target, &declaration.target_name);
    }
}

#[test]
fn generic_cross_module_failures_restore_locals_and_retain_declaration_context() {
    for rejected in [
        "selected::first<Vec<Int>>(xs, [\"bad\"])",
        "selected::first<Vec<Int>>(xs)",
        "selected::first<Vec<Int>, String>(xs, [\"bad\"])",
    ] {
        let module = project(
            "pub fn first<T>(first: T, second: T) -> T\n first\nend\n",
            &format!(
                "use api as selected\nfn caller() -> ()\n let xs = []\n let bad = {rejected}\n let good = selected::first<Vec<String>>(xs, [\"good\"])\n let fixed: Vec<String> = xs\n ()\nend\n"
            ),
        );
        let lowered = lower_checked_surface_module(&module);
        assert_eq!(
            lowered.diagnostics.len(),
            1,
            "{rejected}: {:#?}",
            lowered.diagnostics
        );
        let diagnostic = &lowered.diagnostics[0];
        assert_eq!(diagnostic.span.as_ref().unwrap().file.as_str(), "app.veln");
        assert_eq!(diagnostic.span.as_ref().unwrap().start.line, 4);
        assert!(
            diagnostic
                .related
                .iter()
                .any(|note| note.to_json().contains("api.veln")),
            "{diagnostic:#?}"
        );
        let env = TypeEnvironment::from_module(&module);
        let signature = env
            .function_path_in_owner(&["selected".into(), "first".into()], Some("app"), None)
            .unwrap();
        assert_eq!(signature.params[0], signature.return_type);
        assert!(
            matches!(&signature.return_type, Type::Named { identity, .. } if identity.as_ref() == signature.type_parameters[0].identity)
        );
    }
}

#[test]
fn generic_cross_module_visibility_and_lexical_shadowing_are_not_bypassed() {
    for (imports, call, id) in [
        ("use api", "api::hidden<Int>(1)", "name.unresolved"),
        ("", "api::identity<Int>(1)", "name.unresolved"),
        (
            "use api",
            "identity<Int>(1)",
            "type.explicit_type_arguments",
        ),
    ] {
        let module = project(
            &format!("pub {IDENTITY}fn hidden<T>(value: T) -> T\n value\nend\n"),
            &format!(
                "{imports}\nfn caller(identity: fn(Int) -> Int) -> ()\n let bad = {call}\n ()\nend\n"
            ),
        );
        let diagnostics = analyze_surface_module(&module);
        assert!(
            diagnostics.iter().any(|d| d.id == id),
            "{call}: {diagnostics:#?}"
        );
    }
}

#[test]
fn generic_cross_module_recursive_groups_preserve_rigid_definitions() {
    for (argument, failures) in [("T", 0), ("Vec<T>", 1)] {
        let value = if failures == 0 { "value" } else { "[value]" };
        let module = project(
            &format!(
                "use app\npub fn left<T>(value: T) -> ()\n app::right<{argument}>({value})\nend\n"
            ),
            "use api\npub fn right<U>(value: U) -> ()\n api::left<U>(value)\nend\n",
        );
        let diagnostics = analyze_surface_module(&module);
        assert_eq!(diagnostics.len(), failures, "{diagnostics:#?}");
        assert!(
            diagnostics
                .iter()
                .all(|d| d.id == "type.polymorphic_recursion" && !d.related.is_empty())
        );
    }
    let module = project(
        "pub fn invalid<T>(value: T) -> T\n value + 1\nend\n",
        "use api\nfn caller() -> Int\n api::invalid<Int>(1)\nend\n",
    );
    let diagnostics = analyze_surface_module(&module);
    assert!(!diagnostics.is_empty());
    assert!(diagnostics.iter().any(|d| {
        d.span
            .as_ref()
            .is_some_and(|s| s.file.as_str() == "api.veln" && s.start.line == 2)
    }));
}

#[test]
fn generic_cross_module_effects_reach_public_boundaries() {
    for (clause, count) in [("", 1), (" effects [stdio]", 0)] {
        let module = project(
            "pub fn emit<T>(value: T) -> T effects [stdio]\n stdio::println(\"body\")\n value\nend\n",
            &format!(
                "use api\nfn wrapper()\n api::emit<Int>(42)\nend\npub fn main() -> Int{clause}\n wrapper()\nend\n"
            ),
        );
        let diagnostics = analyze_surface_module(&module);
        assert_eq!(diagnostics.len(), count, "{diagnostics:#?}");
        assert!(diagnostics.iter().all(|d| d.id == "effect.missing_public"));
        let env = TypeEnvironment::from_module(&module);
        assert_eq!(env.function("wrapper").unwrap().return_type, Type::int());
    }
}

#[test]
fn generic_cross_module_named_package_boundary_remains_closed_to_other_packages() {
    fn owned(text: &str, package: &str, module: &str) -> SurfaceModule {
        let source = SourceFile::new(format!("{module}.veln"), text);
        let parsed = parse(&source);
        assert!(parsed.diagnostics.is_empty());
        let mut module = veln_ast::lower_surface_ast_with_package_module_identity(
            &parsed.tree,
            package.into(),
            module.into(),
            source.span(veln_source::TextRange::at(0)),
        );
        // Package loading resolves the import's internal module name this way.
        for import in &mut module.uses {
            let target_package = import.package.as_deref().unwrap_or(package);
            import.name = format!("{target_package}::{}", import.written_name);
        }
        module
    }
    for (package, failures) in [("owner/pkg", 0), ("dependency/pkg", 1)] {
        let mut module = owned(
            &format!(
                "use api as selected from \"{package}\"\nfn caller() -> Int\n selected::identity<Int>(42)\nend\n"
            ),
            "owner/pkg",
            "app",
        );
        extend_surface_module(
            &mut module,
            owned(&format!("pub {IDENTITY}"), package, "api"),
        );
        let diagnostics = analyze_surface_module(&module);
        assert_eq!(diagnostics.len(), failures, "{diagnostics:#?}");
        assert!(
            diagnostics
                .iter()
                .all(|d| d.id == "type.explicit_type_arguments")
        );
    }
}

#[test]
fn generic_cross_module_recursive_analysis_scales_on_neighboring_sizes() {
    for size in [64, 128] {
        let mut api = "use app\n".to_string();
        let mut app = "use api\n".to_string();
        for index in 0..size {
            let next = (index + 1) % size;
            api.push_str(&format!(
                "pub fn left_{index}<T>(value: T) -> ()\n app::right_{index}<T>(value)\nend\n"
            ));
            let (argument, value) = if index == 0 {
                ("Vec<U>", "[value]")
            } else {
                ("U", "value")
            };
            app.push_str(&format!("pub fn right_{index}<U>(value: U) -> ()\n api::left_{next}<{argument}>({value})\nend\n"));
        }
        let started = std::time::Instant::now();
        let module = project(&api, &app);
        let parse_time = started.elapsed();
        let started = std::time::Instant::now();
        let diagnostics = analyze_surface_module(&module);
        eprintln!(
            "generic cross-module group size={size}: parse/lower={parse_time:?}, analysis={:?}",
            started.elapsed()
        );
        assert_eq!(diagnostics.len(), 1, "{diagnostics:#?}");
        assert_eq!(diagnostics[0].id, "type.polymorphic_recursion");
    }
}
