use super::*;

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
                let mut module = mutable_alias_module(&source, &caller, reexport);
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
                assert_mutable_alias_signatures(&environment, wide, reexport);
                let checked = facts(&module, "wrapper");
                assert_eq!(checked.generic.len(), usize::from(wide));
                for instance in checked.generic.values() {
                    assert!(instance.target_name.ends_with("consume"));
                    assert_eq!(instance.result, Type::unit());
                }
                // A real unsupported contributor boundary supplies the full
                // replay oracle; aliases themselves no longer force fallback.
                let fallback_module = with_replay_boundary(&module);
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

fn mutable_alias_module(source: &str, caller: &str, reexport: bool) -> SurfaceModule {
    if reexport {
        let mut module =
            package_owned_module(&format!("use facade\n{caller}"), "consumer/pkg", "app");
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
            package_owned_module(source, "consumer/pkg", "api"),
        );
        module
    } else {
        let parsed = parse(&SourceFile::new(
            "main.veln",
            format!("{source}pub fn exported = wrapper_alias\n{caller}",),
        ));
        assert!(parsed.diagnostics.is_empty());
        lower_surface_ast(&parsed.tree)
    }
}

fn assert_mutable_alias_signatures(environment: &TypeEnvironment, wide: bool, reexport: bool) {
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
}
