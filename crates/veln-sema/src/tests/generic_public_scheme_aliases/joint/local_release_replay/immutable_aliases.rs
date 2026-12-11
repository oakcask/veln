use super::*;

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
    let fallback_module = with_replay_boundary(&module);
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
                assert_released_factory_signatures(&environment, 4);
                assert_immutable_base_signatures(&base, &environment, joint, reexport);
            }
        }
    }
}

fn assert_released_factory_signatures(environment: &TypeEnvironment, count: usize) {
    for index in 0..count {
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
}

fn assert_immutable_base_signatures(
    base: &TypeEnvironment,
    environment: &TypeEnvironment,
    joint: bool,
    reexport: bool,
) {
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
