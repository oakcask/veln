use super::*;

fn factory_pairs(count: usize, wide: bool) -> String {
    let bound = if wide { " effects [net]" } else { "" };
    let mut source = format!("fn consume(x: fn() -> Int{bound}) -> () effects [net]\n ()\nend\n");
    for index in 0..count {
        source.push_str(&format!(
            "fn factory_{index}()\n wrapper_{index}\nend\nfn wrapper_{index}() -> Int\n consume(factory_{index}())\n 1\nend\n"
        ));
    }
    source
}

fn factory_pairs_route(count: usize, wide: bool, route: &str) -> String {
    let source = factory_pairs(count, wide);
    match route {
        "noalias" => source,
        "unused" => format!("{source}pub fn unused = consume\n"),
        "joint" => {
            let bound = if wide { " effects [net]" } else { "" };
            source
                .replace(
                    &format!("fn consume(x: fn() -> Int{bound})"),
                    "fn consume<T, effect E>(x: T)",
                )
                .replace(
                    " consume(factory_",
                    &format!(" used<fn() -> Int{bound}>(factory_"),
                )
                + "pub fn used = consume\n"
        }
        _ => unreachable!(),
    }
}

fn factory_pairs_module(count: usize, wide: bool, route: &str) -> SurfaceModule {
    if route == "reexport" {
        let source = factory_pairs_route(count, wide, "joint");
        let (consume, pairs) = source.split_once("fn factory_0").unwrap();
        let pairs = format!("fn factory_0{pairs}")
            .replace("pub fn used = consume\n", "")
            .replace("used<", "selected::used<");
        let mut module = package_owned_module(
            &format!("use facade as selected from \"dependency/pkg\"\n{pairs}"),
            "consumer/pkg",
            "app",
        );
        extend_surface_module(
            &mut module,
            package_owned_module(
                "use api\npub fn used = api::chained\n",
                "dependency/pkg",
                "facade",
            ),
        );
        extend_surface_module(
            &mut module,
            package_owned_module(
                &format!("{consume}pub fn exposed = consume\npub fn chained = exposed\n"),
                "dependency/pkg",
                "api",
            ),
        );
        module
    } else {
        let source = factory_pairs_route(count, wide, route);
        let parsed = parse(&SourceFile::new("main.veln", &source));
        assert!(parsed.diagnostics.is_empty(), "{:#?}", parsed.diagnostics);
        lower_surface_ast(&parsed.tree)
    }
}

#[test]
fn independent_factory_release_replays_are_dependency_local() {
    for route in ["noalias", "unused", "joint", "reexport"] {
        for wide in [false, true] {
            for count in [32, 64, 128] {
                let module = factory_pairs_module(count, wide, route);
                crate::types::effect_inference_counters::reset();
                crate::types::private_inference::private_inference_counters::reset();
                let started = std::time::Instant::now();
                let diagnostics = analyze_surface_module(&module);
                let counters = crate::types::effect_inference_counters::snapshot();
                let private =
                    crate::types::private_inference::private_inference_counters::snapshot();
                eprintln!(
                    "factory release route={route} pairs={count} wide={wide}: analyze={:?}, counters={counters:?}, private={private:?}",
                    started.elapsed()
                );
                assert_eq!(
                    diagnostics.len(),
                    if wide { 0 } else { count },
                    "{diagnostics:#?}"
                );
                assert!(
                    diagnostics.iter().all(|d| d.id == "type.mismatch"),
                    "{diagnostics:#?}"
                );
                assert_eq!(counters.coupled_release_fallbacks, 0, "{counters:?}");
                assert!(
                    counters.comparison_group_expressions <= module.functions.len() * 8,
                    "{counters:?}"
                );
                assert!(
                    counters.coupled_private_reinference_functions <= module.functions.len() * 10,
                    "{counters:?}"
                );
                assert!(
                    counters.argument_signature_copies <= module.functions.len() * 12,
                    "{counters:?}"
                );
                assert!(
                    counters.dependency_discovery_scans <= module.functions.len() * 12,
                    "{counters:?}"
                );
                assert!(
                    counters.function_body_collections <= module.functions.len() * 22,
                    "{counters:?}"
                );
                assert_eq!(
                    private.body_return_scans,
                    count * if wide { 2 } else { 10 },
                    "{private:?}"
                );
                if wide {
                    assert_eq!(counters.coupled_release_probes, 0, "{counters:?}");
                    assert_eq!(counters.coupled_replay_plan_functions, 0, "{counters:?}");
                } else {
                    assert_eq!(counters.coupled_release_probes, count, "{counters:?}");
                    assert_eq!(
                        counters.coupled_release_probe_functions,
                        count * 2,
                        "{counters:?}"
                    );
                    assert_eq!(
                        counters.coupled_replay_signature_copies,
                        count * 3,
                        "{counters:?}"
                    );
                    assert_eq!(
                        counters.coupled_replay_witness_entries, count,
                        "{counters:?}"
                    );
                    assert_eq!(
                        counters.coupled_replay_plan_functions,
                        module.functions.len(),
                        "{counters:?}"
                    );
                }
            }
        }
    }
}

#[test]
fn local_release_preserves_all_contributors_to_reset_private_slots() {
    let source = "fn consume(x: fn() -> Int) -> () effects [net]\n ()\nend\n\
        fn factory()\n wrapper\nend\n\
        fn wrapper() -> Int\n consume(factory())\n 1\nend\n\
        fn relay(value)\n value\nend\n\
        fn independent() -> Int\n 2\nend\n\
        fn first_source() -> fn() -> Int\n relay(factory())\nend\n\
        fn second_source() -> fn() -> Int\n relay(independent)\nend\n\
        pub fn caller() -> Int\n let f = first_source()\n f()\nend\n";
    for reverse in [false, true] {
        let parsed = parse(&SourceFile::new("main.veln", source));
        assert!(parsed.diagnostics.is_empty());
        let mut module = lower_surface_ast(&parsed.tree);
        if reverse {
            module.functions.reverse();
        }
        crate::types::effect_inference_counters::reset();
        let environment = TypeEnvironment::from_module(&module);
        let counters = crate::types::effect_inference_counters::snapshot();
        assert!(counters.coupled_release_probes > 0, "{counters:?}");
        assert_eq!(counters.coupled_release_fallbacks, 0, "{counters:?}");
        assert_reset_slot_contributors(&environment);
        let diagnostics = analyze_surface_module(&module);
        assert_eq!(diagnostics.len(), 1, "{diagnostics:#?}");
        assert_eq!(diagnostics[0].id, "type.mismatch");
        // Module-value contributors are still an unsupported owner boundary.
        // The unused value forces full replay without changing existing calls.
        let fallback_source = format!("{source}let replay_boundary: Int = 0\n");
        crate::types::effect_inference_counters::reset();
        let (fallback_module, fallback_diagnostics) = analyze(&fallback_source);
        let fallback_counters = crate::types::effect_inference_counters::snapshot();
        assert!(
            fallback_counters.coupled_release_fallbacks > 0,
            "{fallback_counters:?}"
        );
        assert_eq!(
            fallback_counters.coupled_replay_plan_functions, 0,
            "{fallback_counters:?}"
        );
        let fallback = TypeEnvironment::from_module(&fallback_module);
        assert_replay_diagnostics(&diagnostics, &fallback_diagnostics, source);
        assert_replay_signatures(
            &environment,
            &fallback,
            &[
                "factory",
                "wrapper",
                "relay",
                "first_source",
                "second_source",
                "caller",
            ],
            source,
        );
    }
}

#[test]
fn source_alias_replay_republishes_mutable_owners_and_rolls_back_instances() {
    for reexport in [false, true] {
        for reverse in [false, true] {
            for wide in [false, true] {
                let bound = if wide { " effects [net]" } else { "" };
                let source = format!(
                    "fn consume<T, effect E>(x: T) -> () effects [net]\n ()\nend\npub fn sink = consume\n\
                     fn factory()\n wrapper_alias\nend\npub fn make = factory\n\
                     fn wrapper() -> Int\n let call = sink\n call<fn() -> Int{bound}>(make())\n 1\nend\npub fn wrapper_alias = wrapper\n"
                );
                let caller = format!(
                    "pub fn caller() -> Int{bound}\n let selected = exported\n selected()\nend\n"
                );
                let mut module = if reexport {
                    let mut module = package_owned_module(
                        &format!("use facade\n{caller}"),
                        "consumer/pkg",
                        "app",
                    );
                    extend_surface_module(
                        &mut module,
                        package_owned_module(
                            "use api\npub fn exported = api::wrapper_alias\n",
                            "consumer/pkg",
                            "facade",
                        ),
                    );
                    extend_surface_module(
                        &mut module,
                        package_owned_module(&source, "consumer/pkg", "api"),
                    );
                    module
                } else {
                    let parsed = parse(&SourceFile::new(
                        "main.veln",
                        format!("{source}pub fn exported = wrapper_alias\n{caller}",),
                    ));
                    assert!(parsed.diagnostics.is_empty());
                    lower_surface_ast(&parsed.tree)
                };
                if reverse {
                    module.functions.reverse();
                }
                crate::types::effect_inference_counters::reset();
                let diagnostics = analyze_surface_module(&module);
                let counters = crate::types::effect_inference_counters::snapshot();
                assert_eq!(counters.coupled_release_fallbacks, 0, "{counters:?}");
                assert_eq!(diagnostics.len(), usize::from(!wide), "{diagnostics:#?}");
                assert!(
                    diagnostics.iter().all(|d| d.id == "type.mismatch"),
                    "{diagnostics:#?}"
                );
                if !wide {
                    assert!(counters.coupled_release_probes > 0, "{counters:?}");
                }
                let environment = TypeEnvironment::from_module(&module);
                let expected_effects = if wide { vec!["net".to_owned()] } else { vec![] };
                for name in ["wrapper", "wrapper_alias", "exported"] {
                    let signature = environment.function(name).unwrap();
                    assert_eq!(signature.effects, expected_effects, "{name}");
                    assert_eq!(signature.return_type, Type::int(), "{name}");
                    assert_eq!(signature.declaration().name, "wrapper", "{name}");
                    if reexport {
                        assert_eq!(
                            signature.declaration().module_name.as_deref(),
                            Some("consumer/pkg::api")
                        );
                    }
                }
                for name in ["factory", "make"] {
                    let signature = environment.function(name).unwrap();
                    assert_eq!(
                        signature.return_type,
                        Type::function(vec![], Type::int(), expected_effects.clone()),
                        "{name}"
                    );
                    assert_eq!(signature.declaration().name, "factory");
                }
                let checked = facts(&module, "wrapper");
                assert_eq!(checked.generic.len(), usize::from(wide));
                for instance in checked.generic.values() {
                    assert!(instance.target_name.ends_with("consume"));
                    assert_eq!(instance.result, Type::unit());
                }
                // A real unsupported contributor boundary supplies the full
                // replay oracle; aliases themselves no longer force fallback.
                let mut fallback_module = module.clone();
                let parsed = parse(&SourceFile::new(
                    "boundary.veln",
                    "let replay_boundary: Int = 0\n",
                ));
                extend_surface_module(&mut fallback_module, lower_surface_ast(&parsed.tree));
                crate::types::effect_inference_counters::reset();
                let fallback_diagnostics = analyze_surface_module(&fallback_module);
                let fallback_counters = crate::types::effect_inference_counters::snapshot();
                if !wide {
                    assert!(
                        fallback_counters.coupled_release_fallbacks > 0,
                        "{fallback_counters:?}"
                    );
                }
                assert_replay_diagnostics(&diagnostics, &fallback_diagnostics, &source);
                let fallback = TypeEnvironment::from_module(&fallback_module);
                assert_replay_signatures(
                    &environment,
                    &fallback,
                    &[
                        "consume",
                        "sink",
                        "factory",
                        "make",
                        "wrapper",
                        "wrapper_alias",
                        "exported",
                        "caller",
                    ],
                    &source,
                );
            }
        }
    }
}

#[test]
fn source_alias_replay_keeps_direct_and_aliased_immutable_lookup_inputs() {
    let source = factory_pairs_route(2, false, "joint").replace(
        " used<fn() -> Int>(factory_0())",
        " consume<fn() -> Int>(factory_0())\n let local = used\n local<fn() -> Int>(factory_0())",
    );
    crate::types::effect_inference_counters::reset();
    let (module, diagnostics) = analyze(&source);
    let counters = crate::types::effect_inference_counters::snapshot();
    assert_eq!(counters.coupled_release_fallbacks, 0, "{counters:?}");
    assert!(counters.coupled_release_probes > 0, "{counters:?}");
    assert_eq!(diagnostics.len(), 3, "{diagnostics:#?}");
    assert!(
        diagnostics.iter().all(|d| d.id == "type.mismatch"),
        "{diagnostics:#?}"
    );
    assert!(facts(&module, "wrapper_0").generic.is_empty());
    let environment = TypeEnvironment::from_module(&module);
    let (fallback_module, fallback_diagnostics) =
        analyze(&format!("{source}let replay_boundary: Int = 0\n"));
    assert_replay_diagnostics(&diagnostics, &fallback_diagnostics, &source);
    let fallback = TypeEnvironment::from_module(&fallback_module);
    assert_replay_signatures(
        &environment,
        &fallback,
        &["factory_0", "factory_1", "wrapper_0", "wrapper_1"],
        &source,
    );
}

#[test]
fn local_release_does_not_republish_ineligible_source_aliases() {
    let base_module = package_owned_module(
        "pub type State\n pub Visible\n Hidden\nend\npub type Broken\n pub Broken(hidden: State::Hidden)\nend\n",
        "dependency/pkg",
        "api",
    );
    let base = TypeEnvironment::from_module(&base_module);
    let source = format!(
        "use api as selected from \"dependency/pkg\"\n{}\
        fn hidden<T, effect E>(value: selected::Broken, other: T) -> T effects [net]\n other\nend\n\
        pub fn withheld = hidden\npub fn chained = withheld\n\
        fn caller(value: selected::Broken) -> ()\n let local = chained\n local<Int>(value, 1)\n ()\nend\n",
        factory_pairs(2, false)
    );
    let module = package_owned_module(&source, "consumer/pkg", "app");
    crate::types::effect_inference_counters::reset();
    let environment = TypeEnvironment::from_module_with_base_for_test(&module, &base);
    let counters = crate::types::effect_inference_counters::snapshot();
    assert_eq!(counters.coupled_release_probes, 2, "{counters:?}");
    assert_eq!(counters.coupled_release_fallbacks, 0, "{counters:?}");
    for name in ["withheld", "chained"] {
        assert!(environment.function(name).is_none());
    }
    assert!(environment.function("caller").unwrap().effects.is_empty());
    let caller = module
        .functions
        .iter()
        .find(|f| f.name.as_deref() == Some("caller"))
        .unwrap();
    let checked = crate::analysis::check_function_body_with_facts(
        caller,
        &environment,
        &mut crate::analysis::VariantDiagnosticInterner::default(),
    );
    assert!(checked.checked_call_types.generic.is_empty());
    let mut fallback_module = module.clone();
    let parsed = parse(&SourceFile::new(
        "boundary.veln",
        "let replay_boundary: Int = 0\n",
    ));
    extend_surface_module(&mut fallback_module, lower_surface_ast(&parsed.tree));
    crate::types::effect_inference_counters::reset();
    let fallback = TypeEnvironment::from_module_with_base_for_test(&fallback_module, &base);
    assert!(crate::types::effect_inference_counters::snapshot().coupled_release_fallbacks > 0);
    for name in ["withheld", "chained"] {
        assert!(fallback.function(name).is_none());
    }
    assert_replay_signatures(
        &environment,
        &fallback,
        &["factory_0", "factory_1", "wrapper_0", "wrapper_1", "caller"],
        &source,
    );
}

#[test]
fn local_release_keeps_immutable_base_alias_lookup_names() {
    for joint in [false, true] {
        let base_source = if joint {
            "pub fn base_value<T, effect E>(value: T) -> T\n value\nend\npub fn exported = base_value\n"
        } else {
            "pub fn base_value(value: Int) -> Int\n value\nend\npub fn exported = base_value\n"
        };
        let parsed = parse(&SourceFile::new("base.veln", base_source));
        assert!(parsed.diagnostics.is_empty());
        let base_module = lower_surface_ast(&parsed.tree);
        let base = TypeEnvironment::from_module(&base_module);
        for reexport in [false, true] {
            for used in [false, true] {
                let mut source = factory_pairs(4, false);
                let name = if reexport {
                    "through_source"
                } else {
                    "exported"
                };
                let arguments = if joint { "<Int>" } else { "" };
                if used {
                    source =
                        source.replace("\n 1\nend\n", &format!("\n {name}{arguments}(1)\nend\n"));
                }
                if reexport {
                    source.push_str("pub fn through_source = exported\n");
                }
                let parsed = parse(&SourceFile::new("main.veln", &source));
                assert!(parsed.diagnostics.is_empty());
                let module = lower_surface_ast(&parsed.tree);
                crate::types::effect_inference_counters::reset();
                let environment = TypeEnvironment::from_module_with_base_for_test(&module, &base);
                let counters = crate::types::effect_inference_counters::snapshot();
                assert_eq!(counters.coupled_release_probes, 4, "{source}\n{counters:?}");
                assert_eq!(
                    counters.coupled_release_fallbacks, 0,
                    "{source}\n{counters:?}"
                );
                assert_eq!(
                    counters.coupled_release_probe_functions, 8,
                    "{source}\n{counters:?}"
                );
                for index in 0..4 {
                    let wrapper = environment.function(&format!("wrapper_{index}")).unwrap();
                    assert!(wrapper.effects.is_empty());
                    assert_eq!(wrapper.return_type, Type::int());
                    assert_eq!(
                        environment
                            .function(&format!("factory_{index}"))
                            .unwrap()
                            .return_type,
                        Type::function(vec![], Type::int(), vec![])
                    );
                }
                for name in ["base_value", "exported"] {
                    let before = base.function(name).unwrap();
                    let after = environment.function(name).unwrap();
                    assert_eq!(before.params, after.params);
                    assert_eq!(before.return_type, after.return_type);
                    assert_eq!(before.effects, after.effects);
                    assert_eq!(after.declaration().name, "base_value");
                }
                if reexport {
                    let signature = environment.function("through_source").unwrap();
                    assert_eq!(signature.declaration().name, "base_value");
                    assert_eq!(signature.type_parameters.len(), usize::from(joint));
                }
            }
        }
    }
}

#[test]
fn local_release_matches_full_replay_for_ordinary_shape_orbits() {
    for route in ["joint", "ordinary", "monomorphic"] {
        for wide in [false, true] {
            for clean_tail in [false, true] {
                let bound = if wide { " effects [net]" } else { "" };
                let (binder, parameter, arguments) = match route {
                    "joint" => (
                        "<T, effect E>",
                        "T".to_owned(),
                        format!("<fn() -> Int{bound}>"),
                    ),
                    "ordinary" => ("<T>", "T".to_owned(), format!("<fn() -> Int{bound}>")),
                    _ => ("", format!("fn() -> Int{bound}"), String::new()),
                };
                let source = format!(
                    "fn consume{binder}(value: {parameter}) -> Int effects [net]\n 1\nend\nfn factory()\n wrapper\nend\nfn wrapper()\n consume{arguments}(factory())\n{}end\npub fn caller() -> (){}\n wrapper()\n ()\nend\n",
                    if clean_tail { " 1\n" } else { "" },
                    if wide { " effects [net]" } else { "" }
                );
                crate::types::effect_inference_counters::reset();
                let (module, diagnostics) = analyze(&source);
                let counters = crate::types::effect_inference_counters::snapshot();
                assert_eq!(
                    counters.coupled_release_fallbacks, 0,
                    "{source}\n{counters:?}"
                );
                if !wide {
                    assert!(
                        counters.coupled_release_probes > 0,
                        "{source}\n{counters:?}"
                    );
                }
                assert_eq!(
                    diagnostics
                        .iter()
                        .filter(|d| d.id == "type.mismatch")
                        .count(),
                    usize::from(!wide),
                    "{source}\n{diagnostics:#?}"
                );
                let environment = TypeEnvironment::from_module(&module);
                assert_eq!(
                    environment.function("wrapper").unwrap().effects,
                    if wide { vec!["net"] } else { vec![] },
                    "{source}"
                );
                let fallback_source = format!("{source}let replay_boundary: Int = 0\n");
                let (fallback_module, fallback_diagnostics) = analyze(&fallback_source);
                assert_replay_diagnostics(&diagnostics, &fallback_diagnostics, &source);
                let fallback = TypeEnvironment::from_module(&fallback_module);
                assert_replay_signatures(
                    &environment,
                    &fallback,
                    &["factory", "wrapper", "caller"],
                    &source,
                );
            }
        }
    }
}

#[test]
fn local_release_preserves_feedback_pair_and_recovers_independent_instance() {
    for monomorphic in [false, true] {
        for independent in ["", "db"] {
            let source = feedback_pair_source(monomorphic, independent);
            crate::types::effect_inference_counters::reset();
            let (module, diagnostics) = analyze(&source);
            let counters = crate::types::effect_inference_counters::snapshot();
            assert!(
                counters.coupled_release_probes > 0,
                "{source}\n{counters:?}"
            );
            assert_eq!(
                counters.coupled_release_fallbacks, 0,
                "{source}\n{counters:?}"
            );
            assert_eq!(
                diagnostics
                    .iter()
                    .filter(|d| d.id == "type.mismatch")
                    .count(),
                2,
                "{source}\n{diagnostics:#?}"
            );
            assert_eq!(
                diagnostics
                    .iter()
                    .filter(|d| d.id == "effect.missing_public")
                    .count(),
                usize::from(!independent.is_empty()),
                "{source}\n{diagnostics:#?}"
            );
            assert_feedback_pair_recovery(&module, independent, &source);
            let fallback_source = format!("{source}let replay_boundary: Int = 0\n");
            let (_, fallback_diagnostics) = analyze(&fallback_source);
            assert_replay_diagnostics(&diagnostics, &fallback_diagnostics, &source);
        }
    }
}

fn feedback_pair_source(monomorphic: bool, independent: &str) -> String {
    let bound = if independent.is_empty() {
        String::new()
    } else {
        format!(" effects [{independent}]")
    };
    let (binders, parameter, result, args) = if monomorphic {
        let callback = format!("fn() -> Int{bound}");
        ("", callback.clone(), callback, String::new())
    } else {
        (
            "<T, effect E>",
            "T".to_owned(),
            "T".to_owned(),
            format!("<fn() -> Int{bound}>"),
        )
    };
    format!(
        "fn consume{binders}(x: {parameter}) -> () effects [net]\n ()\nend\nfn harmless{binders}(x: {parameter}) -> {result}{bound}\n x\nend\nfn relay(value)\n value\nend\nfn a() -> Int\n let copied = relay(harmless{args}(factory_a()))\n consume{args}(factory_b())\n 1\nend\nfn factory_a()\n a\nend\nfn b() -> Int\n consume{args}(factory_a())\n 1\nend\nfn factory_b()\n b\nend\npub fn caller() -> Int\n a()\nend\npub fn outside() -> (){bound}\n harmless{args}(factory_a())\n ()\nend\n"
    )
}

fn assert_feedback_pair_recovery(module: &SurfaceModule, independent: &str, source: &str) {
    let environment = TypeEnvironment::from_module(module);
    let effects = if independent.is_empty() {
        vec![]
    } else {
        vec![independent.to_owned()]
    };
    let callback = Type::function(vec![], Type::int(), effects.clone());
    assert_eq!(
        environment.function("factory_a").unwrap().return_type,
        callback,
        "{source}"
    );
    assert_eq!(
        environment.function("relay").unwrap().params.as_slice(),
        std::slice::from_ref(&callback),
        "{source}"
    );
    assert_eq!(
        environment.function("relay").unwrap().return_type,
        callback,
        "{source}"
    );
    assert_eq!(
        environment.function("a").unwrap().effects,
        effects,
        "{source}"
    );
    for name in [
        "a",
        "b",
        "factory_a",
        "factory_b",
        "caller",
        "outside",
        "relay",
    ] {
        assert!(
            !environment
                .function(name)
                .unwrap()
                .effects
                .iter()
                .any(|effect| effect == "net"),
            "{name}: {source}"
        );
    }
}

fn assert_replay_diagnostics(actual: &[Diagnostic], expected: &[Diagnostic], source: &str) {
    assert_eq!(
        actual
            .iter()
            .map(|d| (&d.id, &d.message))
            .collect::<Vec<_>>(),
        expected
            .iter()
            .map(|d| (&d.id, &d.message))
            .collect::<Vec<_>>(),
        "{source}"
    );
}

fn assert_replay_signatures(
    actual: &TypeEnvironment,
    expected: &TypeEnvironment,
    names: &[&str],
    source: &str,
) {
    for name in names {
        let actual = actual.function(name).unwrap();
        let expected = expected.function(name).unwrap();
        assert_eq!(actual.params, expected.params, "{name}: {source}");
        assert_eq!(actual.return_type, expected.return_type, "{name}: {source}");
        assert_eq!(actual.effects, expected.effects, "{name}: {source}");
    }
}

fn assert_reset_slot_contributors(environment: &TypeEnvironment) {
    let callback = Type::function(vec![], Type::int(), vec![]);
    for name in ["factory", "relay", "first_source", "second_source"] {
        assert_eq!(
            environment.function(name).unwrap().return_type,
            callback,
            "{name}"
        );
    }
    assert_eq!(
        environment.function("relay").unwrap().params.as_slice(),
        std::slice::from_ref(&callback)
    );
    assert!(environment.function("wrapper").unwrap().effects.is_empty());
    assert!(environment.function("caller").unwrap().effects.is_empty());
}
