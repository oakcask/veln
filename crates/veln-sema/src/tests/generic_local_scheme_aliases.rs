use super::*;
use crate::semantic_model::Type;
use crate::types::TypeEnvironment;

const IDENTITY: &str = "fn identity<T>(value: T) -> T\n value\nend\n";

fn analyze(text: &str) -> (SurfaceModule, Vec<Diagnostic>) {
    let parsed = parse(&SourceFile::new("main.veln", text));
    assert!(parsed.diagnostics.is_empty(), "{:#?}", parsed.diagnostics);
    let module = lower_surface_ast(&parsed.tree);
    let diagnostics = analyze_surface_module(&module);
    (module, diagnostics)
}

fn facts(module: &SurfaceModule, name: &str) -> crate::semantic_model::FunctionCallTypes {
    let env = TypeEnvironment::from_module(module);
    let function = module
        .functions
        .iter()
        .find(|f| f.name.as_deref() == Some(name))
        .unwrap();
    crate::analysis::check_function_body_with_facts(
        function,
        &env,
        &mut crate::analysis::VariantDiagnosticInterner::default(),
    )
    .checked_call_types
}

fn assert_lowered_alias_call_owners(
    module: &SurfaceModule,
    owner: &str,
    is_caller: impl Fn(&str) -> bool,
) {
    let lowered = lower_checked_surface_module(module);
    assert!(lowered.diagnostics.is_empty(), "{:#?}", lowered.diagnostics);
    let core = lowered.core.unwrap();
    let ir = lowered.ir.unwrap();
    let core = core.functions.iter().find(|f| is_caller(&f.name)).unwrap();
    let ir = ir.functions.iter().find(|f| f.name == core.name).unwrap();
    for (core, ir) in core.body.iter().zip(&ir.body).skip(2).take(2) {
        let CoreStmtKind::Let { expr, .. } = &core.kind else {
            panic!()
        };
        let veln_ir::IrStmtKind::Let { value, .. } = &ir.kind else {
            panic!()
        };
        assert_eq!(expr.ty, value.ty);
        assert!(
            matches!(&expr.kind, CoreExprKind::Call { target: CoreCallTarget::Function(name), .. } if name == owner)
        );
        assert!(
            matches!(&value.kind, veln_ir::IrExprKind::Call { target: veln_ir::IrCallTarget::Function(name), .. } if name == owner)
        );
    }
}

#[test]
fn generic_local_scheme_aliases_instantiate_independently_and_keep_core_ir_owners() {
    for calls in [
        " let n = f(42)\n let s = g<String>(\"hello\")\n",
        " let s = g(\"hello\")\n let n = f<Int>(42)\n",
    ] {
        let (module, diagnostics) = analyze(&format!(
            "{IDENTITY}fn caller() -> ()\n let f = (identity)\n let g = ((f))\n{calls} let fixed: fn(Int) -> Int = g\n let callback = invoke(g)\n ()\nend\nfn invoke(f: fn(String) -> String) -> String\n f(\"ok\")\nend\n"
        ));
        assert!(diagnostics.is_empty(), "{diagnostics:#?}");
        let checked = facts(&module, "caller");
        assert_eq!(checked.generic.len(), 2);
        let mut results = checked
            .generic
            .values()
            .map(|i| {
                assert_eq!(i.target_name, "identity");
                assert_eq!(i.params, vec![i.result.clone()]);
                i.result.render()
            })
            .collect::<Vec<_>>();
        results.sort();
        assert_eq!(results, ["Int", "String"]);
        assert_eq!(checked.generic_values.len(), 2);
        assert_lowered_alias_call_owners(&module, "identity", |name| name == "caller");
    }
}

#[test]
fn generic_local_scheme_aliases_complete_results_not_schemes_and_use_bounded_constraints() {
    let (module, diagnostics) = analyze(&format!(
        "{IDENTITY}fn empty<T>() -> Vec<T>\n []\nend\nfn first<T>(a: T, b: T) -> T\n a\nend\nfn caller() -> ()\n let f = empty\n let a = f()\n let b = f()\n let alias = a\n let ints: Vec<Int> = alias\n let texts: Vec<String> = b\n let pick = first\n let small: {{x: Int}} = pick({{x: 1, y: 2}}, {{x: 3}})\n let id = identity\n let chosen: fn({{x: Int, y: Int}}, {{x: Int}}) -> {{x: Int}} = pick\n let n: Int = id(42)\n let s: String = id(\"ok\")\n ()\nend\n"
    ));
    assert!(diagnostics.is_empty(), "{diagnostics:#?}");
    let checked = facts(&module, "caller");
    assert_eq!(checked.generic.len(), 5);
    assert!(
        checked
            .generic
            .values()
            .all(|i| !i.result.contains_unknown())
    );
    let lowered = lower_checked_surface_module(&module);
    assert!(lowered.diagnostics.is_empty(), "{:#?}", lowered.diagnostics);
}

#[test]
fn generic_local_scheme_aliases_reject_failures_without_publishing_instances_or_completion() {
    let (module, diagnostics) = analyze(&format!(
        "{IDENTITY}fn first<T>(a: T, b: T) -> T\n a\nend\nfn caller() -> ()\n let f = first\n let id = identity\n let xs = []\n let bad = f<Vec<Int>>(id(xs), [\"bad\"])\n let count = id<Int, String>(1)\n let good = f<Vec<String>>(xs, [\"ok\"])\n let fixed: Vec<String> = xs\n let s = id(\"independent\")\n ()\nend\n"
    ));
    assert_eq!(diagnostics.len(), 2, "{diagnostics:#?}");
    assert!(
        diagnostics
            .iter()
            .any(|d| d.id == "type.type_argument_count")
    );
    let checked = facts(&module, "caller");
    assert_eq!(checked.generic.len(), 2);
    assert!(
        checked
            .generic
            .values()
            .all(|i| i.result == Type::string() || i.result == Type::vec(Type::string()))
    );
}

#[test]
fn generic_local_scheme_aliases_do_not_generalize_monotypes_aggregates_or_recursive_changes() {
    for body in [
        " let fixed: fn(Int) -> Int = f\n let alias = fixed\n let bad = alias(\"no\")\n",
        " let record = {call: f}\n",
        " let chosen = if true\n f\n else\n f\n end\n",
        " let factory = begin\n f\n end\n",
        " let list = [f]\n let fixed: Vec<fn(Int) -> Int> = list\n",
        " let result = f(1)\n let bad: String = result\n",
    ] {
        let (_, diagnostics) = analyze(&format!(
            "{IDENTITY}fn caller() -> ()\n let f = identity\n{body} ()\nend\n"
        ));
        assert!(!diagnostics.is_empty(), "{body}");
    }
    let (_, diagnostics) = analyze(
        "fn recursive<T>(value: T) -> T\n let f = recursive\n let g = f\n let bad = g(42)\n value\nend\n",
    );
    assert!(
        diagnostics
            .iter()
            .any(|d| d.id == "type.polymorphic_recursion"),
        "{diagnostics:#?}"
    );
}

#[test]
fn generic_local_scheme_aliases_infer_private_results_and_concrete_invocation_effects() {
    let (module, diagnostics) = analyze(&format!(
        "{IDENTITY}fn noisy<T>(value: T) -> T effects [stdio]\n stdio::println(\"body\")\n value\nend\nfn pure_factory()\n let f = noisy\n let g = f\n let selected: fn(Int) -> Int effects [stdio] = g\n selected\nend\nfn explicit()\n let f = noisy\n f<String>(\"ok\")\nend\nfn implicit()\n let f = noisy\n f(42)\nend\nfn callback()\n let f = identity\n invoke(f, \"ok\")\nend\nfn invoke<T>(f: fn(Int) -> Int, value: T) -> Int effects [stdio]\n stdio::println(\"invoke\")\n f(42)\nend\n"
    ));
    assert!(diagnostics.is_empty(), "{diagnostics:#?}");
    let env = TypeEnvironment::from_module(&module);
    assert!(env.function("pure_factory").unwrap().effects.is_empty());
    for (name, result) in [
        ("explicit", Type::string()),
        ("implicit", Type::int()),
        ("callback", Type::int()),
    ] {
        let f = env.function(name).unwrap();
        assert_eq!(f.return_type, result, "{name}");
        assert_eq!(f.effects, ["stdio"], "{name}");
    }
}

fn package_owned_module(text: &str, package: &str, name: &str) -> SurfaceModule {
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

fn imported_alias_module(dependency: bool) -> SurfaceModule {
    let body = "type Item\n Item(value: String)\nend\nfn identity<T>(value: T) -> Bool\n true\nend\nfn caller() -> ()\n let f = (selected::identity)\n let g = ((f))\n let local: Item = f<Item>(Item(\"local\"))\n let foreign: selected::Item = g(selected::Item(1))\n let fixed: fn(selected::Item) -> selected::Item = f\n let full = api::identity\n let s: String = full(\"ok\")\n ()\nend\n";
    if dependency {
        let mut module = package_owned_module(
            &format!("use api as selected from \"dependency/pkg\"\n{body}"),
            "consumer/pkg",
            "app",
        );
        extend_surface_module(
            &mut module,
            package_owned_module(
                &format!("pub {IDENTITY}pub type Item\n pub Item(value: Int)\nend\n"),
                "dependency/pkg",
                "api",
            ),
        );
        module
    } else {
        merged_modules_with_identities(vec![
            (
                "api",
                SourceFile::new(
                    "api.veln",
                    format!("pub {IDENTITY}pub type Item\n pub Item(value: Int)\nend\n"),
                ),
            ),
            (
                "app",
                SourceFile::new("app.veln", format!("use api as selected\n{body}")),
            ),
        ])
    }
}

fn assert_imported_alias_facts(checked: &crate::semantic_model::FunctionCallTypes, owner: &str) {
    assert_eq!(checked.generic.len(), 3);
    assert!(checked.generic.values().all(|i| i.target_name == owner));
    assert!(
        checked
            .generic_values
            .values()
            .all(|i| i.target_name == owner)
    );
    let identities = checked
        .generic
        .values()
        .filter_map(|i| match &i.result {
            Type::Named { name, identity, .. } if name.ends_with("Item") => Some(identity),
            _ => None,
        })
        .collect::<Vec<_>>();
    assert_eq!(identities.len(), 2);
    assert_ne!(identities[0], identities[1]);
}

#[test]
fn generic_local_scheme_aliases_keep_imported_and_dependency_owners() {
    for dependency in [false, true] {
        let module = imported_alias_module(dependency);
        let diagnostics = analyze_surface_module(&module);
        assert!(diagnostics.is_empty(), "{diagnostics:#?}");
        let checked = facts(&module, "caller");
        let owner = if dependency {
            "dependency/pkg::api::identity"
        } else {
            "api::identity"
        };
        assert_imported_alias_facts(&checked, owner);
        assert_lowered_alias_call_owners(&module, owner, |name| name.ends_with("caller"));
    }
}

#[test]
fn generic_local_scheme_aliases_keep_numeric_context_and_reject_monotype_type_application() {
    let (_, diagnostics) = analyze(&format!(
        "{IDENTITY}fn caller() -> ()\n let f = identity\n let a = f<Float>(1.5) + f<Float>(2.5)\n let b = f(1.5) + f(2.5)\n let fixed: fn(Int) -> Int = f\n let bad = fixed<Int>(1)\n ()\nend\n"
    ));
    assert_eq!(diagnostics.len(), 1, "{diagnostics:#?}");
    assert_eq!(diagnostics[0].id, "type.explicit_type_arguments");
}

#[test]
fn generic_local_scheme_aliases_preserve_shadowing_and_do_not_bypass_visibility_or_public_alias_limits()
 {
    let module = merged_modules_with_identities(vec![
        (
            "api",
            SourceFile::new(
                "api.veln",
                format!(
                    "{IDENTITY}pub fn exported<T>(value: T) -> T\n value\nend\npub fn renamed = exported\n"
                ),
            ),
        ),
        (
            "app",
            SourceFile::new(
                "app.veln",
                "use api as selected\nfn caller() -> ()\n let hidden = selected::identity\n let public_alias = selected::renamed\n let bad = public_alias<Int>(1)\n let f = selected::exported\n let good = f(42)\n let other = begin\n let selected: fn(String) -> String = f\n selected(\"ok\")\n end\n let still_generic = f(true)\n ()\nend\n",
            ),
        ),
    ]);
    let diagnostics = analyze_surface_module(&module);
    assert_eq!(diagnostics.len(), 2, "{diagnostics:#?}");
    assert!(diagnostics.iter().any(|d| d.id == "name.unresolved"));
    assert!(
        diagnostics
            .iter()
            .any(|d| d.id == "type.explicit_type_arguments")
    );
    assert_eq!(facts(&module, "caller").generic.len(), 2);
}

#[test]
fn generic_local_scheme_aliases_keep_complete_aggregate_contexts_and_callback_parameters_monomorphic()
 {
    let (_, diagnostics) = analyze(&format!(
        "{IDENTITY}fn caller() -> ()\n let f = identity\n let record: {{call: fn(Int) -> Int}} = {{call: f}}\n let list: Vec<fn(String) -> String> = [f]\n let call = record.call\n let good = call(42)\n let bad = call(\"no\")\n ()\nend\nfn mono(f: fn(Int) -> Int) -> ()\n let alias = f\n let bad = alias<String>(\"no\")\n ()\nend\n"
    ));
    assert_eq!(diagnostics.len(), 2, "{diagnostics:#?}");
    assert!(diagnostics.iter().any(|d| d.id == "type.mismatch"));
    assert!(
        diagnostics
            .iter()
            .any(|d| d.id == "type.explicit_type_arguments")
    );
}

#[test]
fn generic_local_scheme_aliases_rejected_calls_do_not_infer_invocation_effects() {
    let (module, diagnostics) = analyze(&format!(
        "{IDENTITY}fn noisy<T>(value: T) -> T\n stdio::println(\"body\")\n value\nend\nfn wrapper() -> String\n let f = noisy\n let a = f<Int>(\"no\")\n let b = f<Int, String>(1)\n let c = f<Int>()\n let d = f()\n let good = identity(\"ok\")\n good\nend\nfn accepted()\n let f = noisy\n f(42)\nend\n"
    ));
    assert_eq!(diagnostics.len(), 4, "{diagnostics:#?}");
    assert_eq!(
        diagnostics
            .iter()
            .filter(|d| d.id == "core.call_arity_mismatch")
            .count(),
        2
    );
    let env = TypeEnvironment::from_module(&module);
    assert!(env.function("wrapper").unwrap().effects.is_empty());
    assert_eq!(env.function("accepted").unwrap().effects, ["stdio"]);
    assert_eq!(facts(&module, "wrapper").generic.len(), 1);
    assert!(
        facts(&module, "wrapper")
            .generic
            .values()
            .all(|i| i.target_name == "identity")
    );
}

#[test]
fn generic_local_scheme_aliases_do_not_inherit_companion_direct_call_privilege() {
    let module = merged_modules_with_identities(vec![
        (
            "math__test_companion",
            SourceFile::new(
                "math.test.veln",
                "use math\ntest check_value() -> ()\n let direct = math::identity<Int>(1)\n let f = math::identity\n ()\nend\n",
            ),
        ),
        ("math", SourceFile::new("math.veln", IDENTITY)),
    ]);
    let diagnostics = analyze_surface_module(&module);
    assert_eq!(diagnostics.len(), 1, "{diagnostics:#?}");
    assert_eq!(diagnostics[0].id, "name.unresolved");
    assert_eq!(diagnostics[0].message, "unresolved value `math::identity`");
}

#[test]
fn generic_local_scheme_aliases_defer_capture_across_call_paths_keeps_binding_owners() {
    let mut failures = Vec::new();
    for transitive in [false, true] {
        let (alias, declaration) = if transitive {
            ("g", " let g = f\n")
        } else {
            ("f", "")
        };
        for (body, result) in [
            (format!("let x = {alias}(1)"), Type::int()),
            (format!("let x = {alias}<Int>(1)"), Type::int()),
            (format!("let x: Int = {alias}(1)"), Type::int()),
            (format!("let x: Int = {alias}<Int>(1)"), Type::int()),
            (format!("{alias}(())"), Type::unit()),
            (format!("{alias}<()>(())"), Type::unit()),
        ] {
            let (module, diagnostics) = analyze(&format!(
                "{IDENTITY}fn replacement<T>(value: T) -> T\n value\nend\nfn caller() -> ()\n let f = identity\n{declaration} defer\n {body}\n ()\n end\n let {alias} = replacement\n let after = {alias}(\"new\")\n ()\nend\n"
            ));
            if !diagnostics.is_empty() {
                failures.push(format!("{alias}: {body}: {diagnostics:#?}"));
                continue;
            }
            let checked = facts(&module, "caller");
            assert_eq!(checked.generic.len(), 2, "{body}");
            for (owner, ty) in [("identity", result), ("replacement", Type::string())] {
                let instance = checked
                    .generic
                    .values()
                    .find(|i| i.target_name == owner)
                    .unwrap();
                assert_eq!(instance.params, vec![ty.clone()], "{body}");
                assert_eq!(instance.result, ty, "{body}");
            }
        }
    }
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}

#[test]
fn generic_local_scheme_aliases_defer_capture_does_not_admit_uncaptured_duplicates() {
    for (setup, body, later) in [
        ("", "()", "let f = identity"),
        ("let g = f", "let x = g(1)", "let f = identity"),
        ("", "let x = f(1)", "let f = identity\n let f = identity"),
        (
            "",
            "let x = f<Int>(1)",
            "let f = identity\n let f = identity",
        ),
    ] {
        let (_, diagnostics) = analyze(&format!(
            "{IDENTITY}fn caller() -> ()\n let f = identity\n {setup}\n defer\n {body}\n ()\n end\n {later}\n ()\nend\n"
        ));
        assert_eq!(diagnostics.len(), 1, "{body}: {diagnostics:#?}");
        assert_eq!(diagnostics[0].id, "name.duplicate");
        assert_eq!(diagnostics[0].message, "duplicate local binding name `f`");
    }
}

#[test]
fn generic_local_scheme_aliases_defer_capture_survives_rejected_instances() {
    for call in ["f<Int>(\"bad\")", "f()"] {
        let (module, diagnostics) = analyze(&format!(
            "{IDENTITY}fn caller() -> ()\n let f = identity\n defer\n let bad = {call}\n ()\n end\n let f = identity\n let good = f(\"new\")\n ()\nend\n"
        ));
        assert_eq!(diagnostics.len(), 1, "{call}: {diagnostics:#?}");
        assert!(matches!(
            diagnostics[0].id.as_str(),
            "type.mismatch" | "core.call_arity_mismatch"
        ));
        let checked = facts(&module, "caller");
        assert_eq!(checked.generic.len(), 1);
        assert_eq!(
            checked.generic.values().next().unwrap().result,
            Type::string()
        );
    }
}

#[test]
fn generic_local_scheme_aliases_defer_capture_matches_monomorphic_call_control() {
    for body in ["let x = f(1)", "let x: Int = f(1)", "f(1)\n ()"] {
        let (_, diagnostics) = analyze(&format!(
            "{IDENTITY}fn caller() -> ()\n let f: fn(Int) -> Int = identity\n defer\n {body}\n ()\n end\n let f = identity\n ()\nend\n"
        ));
        assert!(diagnostics.is_empty(), "{body}: {diagnostics:#?}");
    }
}

fn alias_work_source(mode: &str, count: usize) -> SourceFile {
    let mut body = String::new();
    for index in 0..count {
        let (f, g) = if mode == "alias" || mode == "aggregate" {
            body.push_str(&format!(
                " let f{index} = identity\n let g{index} = f{index}\n"
            ));
            (format!("f{index}"), format!("g{index}"))
        } else {
            ("identity".into(), "identity".into())
        };
        if mode == "aggregate" {
            body.push_str(&format!(
                " let n{index} = call([{f}], 42)\n let s{index} = call([{g}], \"ok\")\n"
            ));
        } else {
            body.push_str(&format!(
                " let n{index} = {f}(42)\n let s{index} = {g}<String>(\"ok\")\n"
            ));
        }
    }
    SourceFile::new(
        "main.veln",
        format!(
            "{IDENTITY}fn invoke<T>(callbacks: Vec<fn(T) -> T>, value: T) -> T effects [stdio]\n stdio::println(\"body\")\n value\nend\nfn caller() -> ()\n let call = invoke\n{body} ()\nend\n"
        ),
    )
}

fn measure_alias_analysis_work(mode: &str, count: usize) -> usize {
    let source = alias_work_source(mode, count);
    let started = std::time::Instant::now();
    let parsed = parse(&source);
    assert!(parsed.diagnostics.is_empty());
    let parse_time = started.elapsed();
    let started = std::time::Instant::now();
    let module = lower_surface_ast(&parsed.tree);
    let lower_time = started.elapsed();
    crate::aggregate_type_join::reset_work();
    let started = std::time::Instant::now();
    let (diagnostics, clones) =
        crate::semantic_model::measure_type_clone_nodes(|| analyze_surface_module(&module));
    assert!(diagnostics.is_empty(), "{diagnostics:#?}");
    let work = clones + crate::aggregate_type_join::take_work();
    eprintln!(
        "generic {mode} pairs={count}: parse={parse_time:?}, lower={lower_time:?}, analyze={:?}, work={work}",
        started.elapsed()
    );
    work
}

#[test]
fn generic_local_scheme_aliases_have_bounded_work_at_adjacent_sizes() {
    for mode in ["direct", "alias", "aggregate"] {
        let measurements = [32, 64, 128].map(|count| measure_alias_analysis_work(mode, count));
        for pair in measurements.windows(2) {
            assert!(pair[1] <= pair[0] * 3, "{mode}: {measurements:?}");
        }
    }
}

#[test]
fn generic_local_scheme_aliases_keep_effects_after_sibling_constraints_select_callbacks() {
    for (parameters, arguments) in [
        ("f: fn(T) -> T, value: T", "id, 42"),
        ("value: T, f: fn(T) -> T", "42, id"),
    ] {
        let (module, diagnostics) = analyze(&format!(
            "{IDENTITY}fn invoke<T>({parameters}) -> T effects [stdio]\n stdio::println(\"body\")\n f(value)\nend\nfn wrapper() -> Int\n let id = identity\n let call = invoke\n call({arguments})\nend\npub fn caller() -> Int\n wrapper()\nend\n"
        ));
        assert_eq!(diagnostics.len(), 1, "{diagnostics:#?}");
        assert_eq!(diagnostics[0].id, "effect.missing_public");
        assert_eq!(
            TypeEnvironment::from_module(&module)
                .function("wrapper")
                .unwrap()
                .effects,
            ["stdio"]
        );
    }
}

#[test]
fn generic_local_scheme_aliases_keep_effects_when_result_context_selects_callback_monotypes() {
    let (module, diagnostics) = analyze(&format!(
        "{IDENTITY}fn make<T>(f: fn(T) -> T) -> Vec<T> effects [stdio]\n stdio::println(\"body\")\n []\nend\nfn wrapper() -> Vec<Int>\n let id = identity\n let call = make\n let items: Vec<Int> = call(id)\n items\nend\npub fn caller() -> Vec<Int>\n wrapper()\nend\n"
    ));
    assert_eq!(diagnostics.len(), 1, "{diagnostics:#?}");
    assert_eq!(diagnostics[0].id, "effect.missing_public");
    assert_eq!(
        TypeEnvironment::from_module(&module)
            .function("wrapper")
            .unwrap()
            .effects,
        ["stdio"]
    );
}

#[test]
fn generic_local_scheme_aliases_keep_aggregate_callback_invocation_effects() {
    for (callback_type, callback) in [
        ("fn(T) -> T", "id"),
        ("Vec<fn(T) -> T>", "[id]"),
        ("{callback: fn(T) -> T}", "{callback: id}"),
    ] {
        for value_first in [false, true] {
            let (params, args) = if value_first {
                (
                    format!("value: T, callbacks: {callback_type}"),
                    format!("42, {callback}"),
                )
            } else {
                (
                    format!("callbacks: {callback_type}, value: T"),
                    format!("{callback}, 42"),
                )
            };
            for (binding, callee) in [
                ("let id = identity", "call"),
                ("let id = identity", "invoke"),
                ("let id = identity", "call<Int>"),
                ("let id: fn(Int) -> Int = identity", "call"),
            ] {
                let source = format!(
                    "{IDENTITY}fn invoke<T>({params}) -> T effects [stdio]\n stdio::println(\"body\")\n value\nend\nfn wrapper() -> Int\n {binding}\n let call = invoke\n {callee}({args})\nend\npub fn caller() -> Int\n wrapper()\nend\n"
                );
                let (module, diagnostics) = analyze(&source);
                let checked = facts(&module, "wrapper");
                assert_eq!(checked.generic.len(), 1, "{source}\n{diagnostics:#?}");
                let instance = checked.generic.values().next().unwrap();
                assert_eq!(instance.target_name, "invoke");
                assert_eq!(instance.result, Type::int());
                assert!(!instance.params.iter().any(Type::contains_unknown));
                assert_eq!(checked.generic_values.len(), 1);
                let callback = checked.generic_values.values().next().unwrap();
                assert_eq!(callback.target_name, "identity");
                assert!(
                    matches!(&callback.ty, Type::Function { params, return_type, effects, .. }
                    if params == &[Type::int()] && return_type.as_ref() == &Type::int() && effects.is_empty())
                );
                assert_eq!(diagnostics.len(), 1, "{source}\n{diagnostics:#?}");
                assert_eq!(diagnostics[0].id, "effect.missing_public");
                assert_eq!(
                    TypeEnvironment::from_module(&module)
                        .function("wrapper")
                        .unwrap()
                        .effects,
                    ["stdio"],
                    "{source}"
                );
            }
        }
    }
}

#[test]
fn generic_local_scheme_aliases_keep_aggregate_result_context_effects() {
    for (callback_type, callback) in [
        ("Vec<fn(T) -> T>", "[id]"),
        ("{callback: fn(T) -> T}", "{callback: id}"),
    ] {
        let (module, diagnostics) = analyze(&format!(
            "{IDENTITY}fn make<T>(callbacks: {callback_type}) -> Vec<T> effects [stdio]\n stdio::println(\"body\")\n []\nend\nfn wrapper() -> Vec<Int>\n let id = identity\n let call = make\n let items: Vec<Int> = call({callback})\n items\nend\npub fn caller() -> Vec<Int>\n wrapper()\nend\n"
        ));
        assert_eq!(facts(&module, "wrapper").generic.len(), 1);
        assert_eq!(diagnostics.len(), 1, "{diagnostics:#?}");
        assert_eq!(diagnostics[0].id, "effect.missing_public");
        assert_eq!(
            TypeEnvironment::from_module(&module)
                .function("wrapper")
                .unwrap()
                .effects,
            ["stdio"]
        );
    }
}

#[test]
fn generic_local_scheme_aliases_reject_aggregate_callbacks_without_callee_effects() {
    for (callback_type, callback, bad_callback) in [
        ("Vec<fn(T) -> T>", "[id]", "[bad]"),
        (
            "{callback: fn(T) -> T}",
            "{callback: id}",
            "{callback: bad}",
        ),
    ] {
        for rejected_args in [
            format!("{bad_callback}, argument(), 42"),
            format!("{callback}, argument(), \"conflict\""),
        ] {
            let source = format!(
                "{IDENTITY}fn incompatible<T>(value: T) -> String\n \"bad\"\nend\nfn argument() -> Int effects [time]\n 42\nend\nfn invoke<T>(callbacks: {callback_type}, left: T, right: T) -> T effects [stdio]\n stdio::println(\"body\")\n left\nend\nfn wrapper() -> ()\n let id = identity\n let bad = incompatible\n let call = invoke\n let rejected = call({rejected_args})\n let valid: String = call({callback}, \"ok\", \"ok\")\n ()\nend\nfn rejected_only() -> ()\n let id = identity\n let bad = incompatible\n let call = invoke\n let rejected = call({rejected_args})\n ()\nend\n"
            );
            let (module, diagnostics) = analyze(&source);
            assert!(!diagnostics.is_empty(), "{source}");
            assert!(
                diagnostics.iter().all(|d| d.id.starts_with("type.")),
                "{diagnostics:#?}"
            );
            let env = TypeEnvironment::from_module(&module);
            assert_eq!(
                env.function("rejected_only").unwrap().effects,
                ["time"],
                "{source}"
            );
            let effects = &env.function("wrapper").unwrap().effects;
            assert!(
                effects.iter().any(|e| e == "time") && effects.iter().any(|e| e == "stdio"),
                "{effects:?}"
            );
            let checked = facts(&module, "wrapper");
            let instances = checked
                .generic
                .values()
                .filter(|i| i.target_name == "invoke")
                .collect::<Vec<_>>();
            assert_eq!(instances.len(), 1, "{diagnostics:#?}");
            assert_eq!(instances[0].result, Type::string());
            // The failed callback selection must not leave value facts either.
            assert_eq!(checked.generic_values.len(), 1);
            let callback = checked.generic_values.values().next().unwrap();
            assert_eq!(callback.target_name, "identity");
            assert!(
                matches!(&callback.ty, Type::Function { params, return_type, .. }
                if params == &[Type::string()] && return_type.as_ref() == &Type::string())
            );
        }
    }
}

#[test]
fn generic_local_scheme_aliases_do_not_accept_unselectable_aggregate_shapes() {
    let (module, diagnostics) = analyze(
        "fn unused<U>(value: Int) -> Int\n value\nend\nfn invoke<T>(callbacks: Vec<fn(T) -> T>, value: T) -> T effects [stdio]\n stdio::println(\"body\")\n value\nend\nfn wrapper() -> Int\n let id = unused\n let call = invoke\n call([id], 42)\nend\n",
    );
    assert!(
        diagnostics.iter().any(|d| d.id == "type.generic_ambiguity"),
        "{diagnostics:#?}"
    );
    assert!(facts(&module, "wrapper").generic.is_empty());
    assert!(facts(&module, "wrapper").generic_values.is_empty());
    assert!(
        TypeEnvironment::from_module(&module)
            .function("wrapper")
            .unwrap()
            .effects
            .is_empty()
    );
}
