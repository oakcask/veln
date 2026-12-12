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

#[test]
fn monotype_function_values_are_independent_and_lower_with_types_and_owner() {
    for selections in [
        " let ints: fn(Int) -> Int = identity\n let texts: fn(String) -> String = (identity)\n",
        " let texts: fn(String) -> String = (identity)\n let ints: fn(Int) -> Int = identity\n",
    ] {
        for calls in [
            " let n = invoke(((identity)), ints(42))\n let t = texts(\"ok\")\n",
            " let t = texts(\"ok\")\n let n = invoke(((identity)), ints(42))\n",
        ] {
            let (module, diagnostics) = analyze(&format!(
                "{IDENTITY}fn invoke(f: fn(Int) -> Int, value: Int) -> Int\n f(value)\nend\nfn caller() -> ()\n{selections}{calls} ()\nend\n"
            ));
            assert!(diagnostics.is_empty(), "{diagnostics:#?}");
            assert_instances_and_lowering(&module, "caller", 3, "identity");
            let env = TypeEnvironment::from_module(&module);
            let signature = env.function("identity").unwrap();
            assert_eq!(signature.params[0], signature.return_type);
            assert!(
                matches!(&signature.return_type, Type::Named { identity, .. } if identity.as_ref() == signature.type_parameters[0].identity)
            );
        }
    }
}

fn assert_instances_and_lowering(module: &SurfaceModule, caller: &str, count: usize, owner: &str) {
    let instances = checked_function_value_instances(module, caller);
    assert_eq!(instances.len(), count);
    for instance in &instances {
        assert!(
            instance.target_name.ends_with(owner),
            "{}",
            instance.target_name
        );
        assert!(!instance.ty.contains_unknown());
    }
    assert_function_value_lowering(module, caller, owner);
}

fn checked_function_value_instances(
    module: &SurfaceModule,
    caller: &str,
) -> Vec<crate::semantic_model::GenericFunctionValueInstance> {
    let env = TypeEnvironment::from_module(module);
    let function = module
        .functions
        .iter()
        .find(|f| f.name.as_deref() == Some(caller))
        .unwrap();
    let facts = crate::analysis::check_function_body_with_facts(
        function,
        &env,
        &mut crate::analysis::VariantDiagnosticInterner::default(),
    );
    assert!(facts.diagnostics.is_empty(), "{:#?}", facts.diagnostics);
    facts
        .checked_call_types
        .generic_values
        .into_values()
        .collect()
}

fn assert_function_value_lowering(module: &SurfaceModule, caller: &str, owner: &str) {
    let lowered = lower_checked_surface_module(module);
    assert!(lowered.diagnostics.is_empty(), "{:#?}", lowered.diagnostics);
    let core = lowered.core.unwrap();
    let ir = lowered.ir.unwrap();
    let checked = core
        .functions
        .iter()
        .find(|f| f.name.ends_with(caller))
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
            matches!(&expr.kind, CoreExprKind::FunctionValue { name, .. } if name.ends_with(owner))
        );
    }
}

#[test]
fn monotype_function_values_accept_nested_structures_and_outer_rigid_types() {
    let (module, diagnostics) = analyze(&format!(
        "{IDENTITY}type Boxed<T>\n Boxed(value: T)\nend\nfn callback<T>(f: fn(T) -> T) -> fn(T) -> T\n f\nend\nfn outer<U>(value: U) -> U\n let a: fn(U) -> U = identity\n let b: fn(U) -> U = identity\n a(b(value))\nend\nfn caller() -> ()\n let record: fn({{item: Int}}) -> {{item: Int}} = identity\n let nested: fn(Boxed<Option<Int>>) -> Boxed<Option<Int>> = identity\n let higher: fn(fn(Int) -> Int) -> fn(Int) -> Int = callback\n ()\nend\n"
    ));
    assert!(diagnostics.is_empty(), "{diagnostics:#?}");
    assert_instances_and_lowering(&module, "outer", 2, "identity");
    let lowered = lower_checked_surface_module(&module);
    assert!(lowered.diagnostics.is_empty(), "{:#?}", lowered.diagnostics);
}

#[test]
fn monotype_function_values_reject_bad_contexts_without_poisoning_other_selections() {
    let (module, diagnostics) = analyze(&format!(
        "{IDENTITY}fn unused<T>(value: Int) -> Int\n value\nend\nfn noisy<T>(value: T) -> T effects [stdio]\n stdio::println(\"called\")\n value\nend\nfn caller() -> ()\n let bad: fn(Int) -> String = identity\n let missing: fn(Int) -> Int = unused\n let pure: fn(Int) -> Int = noisy\n let good: fn(String) -> String = identity\n let ints: fn(Int) -> Int = identity\n let alias = ints\n let wrong = alias(\"bad\")\n let fine = good(\"ok\")\n ()\nend\n"
    ));
    assert_eq!(diagnostics.len(), 4, "{diagnostics:#?}");
    assert_eq!(
        diagnostics
            .iter()
            .filter(|d| d.id == "type.generic_ambiguity")
            .count(),
        1
    );
    let env = TypeEnvironment::from_module(&module);
    let caller = module
        .functions
        .iter()
        .find(|f| f.name.as_deref() == Some("caller"))
        .unwrap();
    let facts = crate::analysis::check_function_body_with_facts(
        caller,
        &env,
        &mut crate::analysis::VariantDiagnosticInterner::default(),
    );
    assert_eq!(facts.checked_call_types.generic_values.len(), 2);
}

#[test]
fn monotype_function_values_do_not_generalize_callback_aliases_or_bypass_rigid_bodies() {
    let (_, diagnostics) = analyze(&format!(
        "{IDENTITY}fn use_callback(f: fn(Int) -> Int) -> ()\n let alias = f\n let bad = alias(\"no\")\n ()\nend\nfn invalid<T>(value: T) -> T\n value + 1\nend\nfn recursive<T>(value: T) -> T\n let changed: fn(Int) -> Int = recursive\n value\nend\n"
    ));
    assert!(
        diagnostics
            .iter()
            .any(|d| d.id == "type.polymorphic_recursion"),
        "{diagnostics:#?}"
    );
    assert_eq!(
        diagnostics
            .iter()
            .filter(|d| d.id == "type.mismatch")
            .count(),
        3,
        "{diagnostics:#?}"
    );
}

#[test]
fn monotype_function_values_keep_source_import_owners_and_nominal_identity() {
    let module = merged_modules_with_identities(vec![
        (
            "library::api",
            SourceFile::new(
                "api.veln",
                format!("pub {IDENTITY}pub type Item\n pub Item(value: Int)\nend\n"),
            ),
        ),
        (
            "app",
            SourceFile::new(
                "app.veln",
                "use library::api as selected\nfn identity<T>(value: T) -> Bool\n true\nend\nfn caller() -> ()\n let a: fn(selected::Item) -> selected::Item = selected::identity\n let b: fn(String) -> String = library::api::identity\n let n = a(selected::Item(1))\n let s = b(\"ok\")\n ()\nend\n",
            ),
        ),
    ]);
    let diagnostics = analyze_surface_module(&module);
    assert!(diagnostics.is_empty(), "{diagnostics:#?}");
    assert_instances_and_lowering(&module, "caller", 2, "library::api::identity");
}

#[test]
fn monotype_function_values_preserve_concrete_invocation_effects_and_private_queries() {
    let (module, diagnostics) = analyze(
        "fn noisy<T>(value: T) -> T effects [stdio]\n stdio::println(\"body\")\n value\nend\nfn invoke(f: fn(Int) -> Int effects [stdio]) -> Int effects [stdio]\n f(42)\nend\nfn factory()\n let f: fn(Int) -> Int effects [stdio] = noisy\n f\nend\nfn wrapper()\n invoke(noisy)\nend\nfn caller() -> Int effects [stdio]\n let f = factory()\n f(wrapper())\nend\n",
    );
    assert!(diagnostics.is_empty(), "{diagnostics:#?}");
    let env = TypeEnvironment::from_module(&module);
    assert_eq!(
        env.function("factory").unwrap().return_type.render(),
        "fn(Int) -> Int effects [stdio]"
    );
    assert!(env.function("factory").unwrap().effects.is_empty());
    assert_eq!(env.function("wrapper").unwrap().effects, ["stdio"]);
    let lowered = lower_checked_surface_module(&module);
    assert!(lowered.diagnostics.is_empty(), "{:#?}", lowered.diagnostics);
}

#[test]
fn monotype_function_values_rollback_nested_checked_facts_and_local_completion() {
    let (module, diagnostics) = analyze(&format!(
        "{IDENTITY}fn choose<T>(f: fn(T) -> T, first: T, second: T) -> T\n f(first)\nend\nfn caller() -> ()\n let xs = []\n let bad = choose<Vec<Int>>(identity, xs, [\"wrong\"])\n let good = choose<Vec<String>>(identity, xs, [\"ok\"])\n let fixed: Vec<String> = xs\n ()\nend\n"
    ));
    assert_eq!(diagnostics.len(), 1, "{diagnostics:#?}");
    assert_eq!(diagnostics[0].message, "expected `Int`, but found `String`");
    let env = TypeEnvironment::from_module(&module);
    let caller = module
        .functions
        .iter()
        .find(|f| f.name.as_deref() == Some("caller"))
        .unwrap();
    let facts = crate::analysis::check_function_body_with_facts(
        caller,
        &env,
        &mut crate::analysis::VariantDiagnosticInterner::default(),
    );
    assert_eq!(facts.checked_call_types.generic_values.len(), 1);
    assert_eq!(
        facts
            .checked_call_types
            .generic_values
            .values()
            .next()
            .unwrap()
            .ty
            .render(),
        "fn(Vec<String>) -> Vec<String>"
    );
}

#[test]
fn monotype_function_values_select_local_scheme_aliases_but_not_joint_binders() {
    let (_, diagnostics) = analyze(&format!(
        "{IDENTITY}fn joint<T, effect E>(value: T) -> T\n value\nend\nfn caller() -> ()\n let alias = identity\n let fixed: fn(Int) -> Int = alias\n let joint_value: fn(Int) -> Int = joint\n ()\nend\n"
    ));
    assert_eq!(diagnostics.len(), 1, "{diagnostics:#?}");
    assert!(diagnostics.iter().all(|d| d.id == "type.mismatch"));
}

#[test]
fn monotype_function_values_use_source_dependency_binders_not_consumer_namesakes() {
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
    let mut module = owned(
        "use api as selected from \"dependency/pkg\"\ntype Item\n Item(value: String)\nend\nfn identity<T>(value: T) -> Bool\n true\nend\nfn caller() -> ()\n let first: fn(selected::Item) -> selected::Item = selected::identity\n let second: fn(Item) -> Item = api::identity\n let n = first(selected::Item(1))\n let s = second(Item(\"ok\"))\n ()\nend\n",
        "consumer/pkg",
        "app",
    );
    extend_surface_module(
        &mut module,
        owned(
            &format!("pub {IDENTITY}pub type Item\n pub Item(value: Int)\nend\n"),
            "dependency/pkg",
            "api",
        ),
    );
    let diagnostics = analyze_surface_module(&module);
    assert!(diagnostics.is_empty(), "{diagnostics:#?}");
    assert_instances_and_lowering(&module, "caller", 2, "dependency/pkg::api::identity");
    let instances = checked_function_value_instances(&module, "caller");
    let identities = instances
        .iter()
        .map(|instance| {
            let Type::Function { params, .. } = instance.ty.as_type() else {
                panic!()
            };
            let Type::Named { identity, .. } = &params[0] else {
                panic!()
            };
            identity.clone()
        })
        .collect::<Vec<_>>();
    assert_ne!(identities[0], identities[1]);
    assert!(identities.iter().any(|id| id.contains("consumer/pkg")));
    assert!(identities.iter().any(|id| id.contains("dependency/pkg")));
}

#[test]
fn monotype_function_values_solve_polarity_and_validate_complete_nested_shapes() {
    let (module, diagnostics) = analyze(
        "type Boxed<T>\n Boxed(value: T)\nend\nfn first<T>(a: T, b: T) -> T\n a\nend\nfn nested<T>(value: Boxed<T>) -> Boxed<T>\n value\nend\nfn record<T>(value: {item: T, fixed: Bool}) -> {item: T}\n {item: value.item}\nend\nfn empty<T>() -> Vec<T>\n []\nend\nfn caller() -> ()\n let bounded: fn({left: Int, right: Int}, {left: Int}) -> {left: Int} = first\n let adt: fn(Boxed<Int>) -> Boxed<Int> = nested\n let structure: fn({item: String, fixed: Bool}) -> {item: String} = record\n let result_only: fn() -> Vec<Int> = empty\n ()\nend\n",
    );
    assert!(diagnostics.is_empty(), "{diagnostics:#?}");
    let lowered = lower_checked_surface_module(&module);
    assert!(lowered.diagnostics.is_empty(), "{:#?}", lowered.diagnostics);
    let (_, diagnostics) = analyze(
        "type Boxed<T>\n Boxed(value: T)\nend\nfn nested<T>(value: Boxed<T>) -> Boxed<T>\n value\nend\nfn record<T>(value: {item: T, fixed: Bool}) -> {item: T}\n {item: value.item}\nend\nfn caller() -> ()\n let adt: fn(Boxed<Int>) -> Boxed<String> = nested\n let fixed: fn({item: String, fixed: Int}) -> {item: String} = record\n let arity: fn(Int, Int) -> Int = nested\n ()\nend\n",
    );
    assert_eq!(diagnostics.len(), 3, "{diagnostics:#?}");
    assert!(diagnostics.iter().all(|d| d.id == "type.mismatch"));
}

#[test]
fn monotype_callback_selection_preserves_inferred_generic_callee_effects() {
    for body in [
        " invoke(identity, \"ok\")",
        " invoke(((identity)), \"ok\")",
        " invoke<String>(identity, \"ok\")",
        " let selected: fn(Int) -> Int = identity\n invoke(selected, \"ok\")",
    ] {
        for declared in ["", " effects [stdio]"] {
            let (module, diagnostics) = analyze(&format!(
                "{IDENTITY}fn invoke<T>(f: fn(Int) -> Int, value: T) -> Int effects [stdio]\n stdio::println(\"called\")\n f(42)\nend\nfn wrapper()\n{body}\nend\npub fn main() -> Int{declared}\n wrapper()\nend\n"
            ));
            let env = TypeEnvironment::from_module(&module);
            assert_eq!(
                env.function("wrapper").unwrap().effects,
                ["stdio"],
                "{body}"
            );
            if declared.is_empty() {
                assert_eq!(diagnostics.len(), 1, "{body}: {diagnostics:#?}");
                assert_eq!(diagnostics[0].id, "effect.missing_public");
                assert!(
                    diagnostics[0].related.iter().any(|note| {
                        note.as_object().is_some_and(|fields| {
                            fields.iter().any(|(key, value)| {
                                key == "message"
                                    && value.as_text()
                                        == Some("Call to `wrapper` requires this effect.")
                            })
                        })
                    }),
                    "{diagnostics:#?}"
                );
            } else {
                assert!(diagnostics.is_empty(), "{body}: {diagnostics:#?}");
            }
        }
    }
}

#[test]
fn rejected_monotype_callbacks_do_not_publish_callee_effects_or_poison_selections() {
    for (callback_type, arguments) in [
        ("fn(Int) -> String", "identity, 1, 1"),
        ("fn(Int) -> Int", "unused, 1, 1"),
        ("fn(Int) -> Int", "identity, 1, argument()"),
    ] {
        let (module, diagnostics) = analyze(&format!(
            "{IDENTITY}fn unused<T>(value: Int) -> Int\n value\nend\nfn argument() -> String effects [time]\n \"wrong\"\nend\nfn invoke<T>(f: {callback_type}, first: T, second: T) -> Int effects [stdio]\n stdio::println(\"called\")\n 42\nend\nfn wrapper() -> Int\n let bad = invoke({arguments})\n let selected: fn(String) -> String = identity\n let ints: fn(Int) -> Int = identity\n ints(42)\nend\npub fn main() -> Int\n wrapper()\nend\n"
        ));
        let env = TypeEnvironment::from_module(&module);
        let expected_effects = if arguments.contains("argument()") {
            vec!["time"]
        } else {
            vec![]
        };
        assert_eq!(
            env.function("wrapper").unwrap().effects,
            expected_effects,
            "{diagnostics:#?}"
        );
        assert_eq!(
            diagnostics.len(),
            1 + expected_effects.len(),
            "{diagnostics:#?}"
        );
        assert!(
            diagnostics
                .iter()
                .any(|d| d.id == "type.mismatch" || d.id == "type.generic_ambiguity"),
            "{diagnostics:#?}"
        );
        assert_eq!(
            diagnostics
                .iter()
                .filter(|d| d.id == "effect.missing_public")
                .count(),
            expected_effects.len(),
            "{diagnostics:#?}"
        );
        assert!(
            !diagnostics
                .iter()
                .any(|d| d.message.contains("undeclared effect `stdio`")),
            "{diagnostics:#?}"
        );
        let caller = module
            .functions
            .iter()
            .find(|f| f.name.as_deref() == Some("wrapper"))
            .unwrap();
        let facts = crate::analysis::check_function_body_with_facts(
            caller,
            &env,
            &mut crate::analysis::VariantDiagnosticInterner::default(),
        );
        assert_eq!(facts.checked_call_types.generic_values.len(), 2);
    }
}
