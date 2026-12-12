use super::*;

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
                    matches!(callback.ty.as_type(), Type::Function { params, return_type, effects, .. }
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
                matches!(callback.ty.as_type(), Type::Function { params, return_type, .. }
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
