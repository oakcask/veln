use super::*;

#[test]
fn source_aliases_republish_mutable_terminals_without_stale_rejected_effects() {
    let source = "fn consume<T, effect E>(x: T) -> () effects [net]\n ()\nend\n\
        pub fn sink = consume\npub fn consumer = sink\n\
        fn factory()\n wrapper\nend\n\
        fn wrapper() -> Int\n consumer<fn() -> Int>(factory())\n 1\nend\n\
        pub fn exposed = wrapper\npub fn chained = exposed\n\
        pub fn factory_copy = factory\nfn relay(value)\n value\nend\n\
        pub fn caller() -> Int\n let copied = relay(factory_copy())\n chained()\n copied()\nend\n";
    for reverse in [false, true] {
        let (mut module, _) = analyze(source);
        if reverse {
            module.functions.reverse();
            module.aliases.reverse();
        }
        crate::types::effect_inference_counters::reset();
        let diagnostics = analyze_surface_module(&module);
        let counters = crate::types::effect_inference_counters::snapshot();
        assert_eq!(diagnostics.len(), 1, "{diagnostics:#?}");
        assert_eq!(diagnostics[0].id, "type.mismatch");
        assert!(counters.coupled_release_probes > 0, "{counters:?}");
        assert_eq!(counters.coupled_release_fallbacks, 0, "{counters:?}");
        let environment = TypeEnvironment::from_module(&module);
        let callback = Type::function(vec![], Type::int(), vec![]);
        assert_pure_results(
            &environment,
            &["wrapper", "exposed", "chained", "caller"],
            &Type::int(),
        );
        assert_pure_results(
            &environment,
            &["factory", "factory_copy", "relay"],
            &callback,
        );
        assert_republished_alias_declarations(&environment);
        assert!(facts(&module, "wrapper").generic.is_empty());
        // A real unsupported contributor boundary retains the full replay.
        // It must give the same recovered callable types and diagnostics.
        let (fallback_module, fallback_diagnostics) =
            analyze(&format!("{source}let replay_boundary: Int = 0\n"));
        assert_eq!(fallback_diagnostics.len(), diagnostics.len());
        assert_eq!(fallback_diagnostics[0].message, diagnostics[0].message);
        let fallback = TypeEnvironment::from_module(&fallback_module);
        assert_replay_signatures(
            &environment,
            &fallback,
            &["factory_copy", "exposed", "chained", "relay", "caller"],
            source,
        );
    }
}

fn assert_pure_results(environment: &TypeEnvironment, names: &[&str], result: &Type) {
    for name in names {
        let signature = environment.function(name).unwrap();
        assert_eq!(&signature.return_type, result, "{name}");
        assert!(signature.effects.is_empty(), "{name}");
    }
}

pub(super) fn assert_replay_signatures(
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

fn assert_republished_alias_declarations(environment: &TypeEnvironment) {
    for (name, owner) in [
        ("exposed", "wrapper"),
        ("chained", "wrapper"),
        ("factory_copy", "factory"),
    ] {
        let signature = environment.function(name).unwrap();
        assert_eq!(signature.declaration().name, owner);
        assert!(signature.declaration().effects.is_empty());
    }
}
