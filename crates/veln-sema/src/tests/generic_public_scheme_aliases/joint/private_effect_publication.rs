use super::nominal_private_results::assert_inferred_private_result;
use super::*;

#[test]
fn joint_private_results_wait_for_callback_effect_acceptance() {
    for callee in ["consume", "sink", "local"] {
        for inferred_effects in [false, true] {
            for (annotation, accepted) in [
                ("", true),
                (": fn() -> Int effects [Ask]", true),
                (": fn() -> Int effects [Other]", false),
            ] {
                for constrained in [false, true] {
                    let source = format!(
                        "pub effect Ask\n value() -> Int\nend\npub effect Other\n value() -> Int\nend\n\
                         fn ask() -> Int{}\n perform Ask::value()\nend\n\
                         fn consume<T, effect E>(x: T) -> T effects [stdio]\n x\nend\npub fn sink = consume\n\
                         fn wrapper()\n let local = ((sink))\n {callee}<Int>(begin\n let cb{annotation} = ask\n cb()\n end)\nend\n\
                         pub fn caller() -> () effects [Ask, Other{}]\n let value{} = wrapper()\n ()\nend\n",
                        if inferred_effects {
                            ""
                        } else {
                            " effects [Ask]"
                        },
                        if accepted { ", stdio" } else { "" },
                        if constrained {
                            if accepted { ": Int" } else { ": String" }
                        } else {
                            ""
                        },
                    );
                    // Put the callback last too: declaration order cannot make
                    // a rejected invocation retain a provisional effect union.
                    let ask_start = source.find("fn ask()").unwrap();
                    let ask_end = source[ask_start..].find("\nend\n").unwrap() + ask_start + 5;
                    let reordered = format!(
                        "{}{}{}",
                        &source[..ask_start],
                        &source[ask_end..],
                        &source[ask_start..ask_end]
                    );
                    for source in [source, reordered] {
                        let module = merged_modules_with_identities(vec![(
                            "main",
                            SourceFile::new("main.veln", &source),
                        )]);
                        let diagnostics = analyze_surface_module(&module);
                        if accepted {
                            assert!(diagnostics.is_empty(), "{source}\n{diagnostics:#?}");
                            assert_inferred_private_result(&module, &source);
                        } else {
                            let mut ids = diagnostics
                                .iter()
                                .map(|d| d.id.as_str())
                                .collect::<Vec<_>>();
                            ids.sort();
                            let mut expected =
                                vec!["type.mismatch", "type.private_inference_incomplete"];
                            if !constrained {
                                expected.push("type.local_inference_incomplete");
                            }
                            expected.sort();
                            assert_eq!(ids, expected, "{source}\n{diagnostics:#?}");
                            let env = TypeEnvironment::from_module(&module);
                            assert_eq!(
                                env.function("wrapper").unwrap().return_type,
                                if constrained {
                                    Type::string()
                                } else {
                                    Type::Unknown
                                },
                                "{source}"
                            );
                            assert!(
                                !env.function("wrapper")
                                    .unwrap()
                                    .effects
                                    .iter()
                                    .any(|e| e == "stdio"),
                                "{source}"
                            );
                            assert!(facts(&module, "wrapper").generic.is_empty(), "{source}");
                        }
                    }
                }
            }
        }
    }
}

#[test]
fn rejected_joint_results_do_not_supply_transitive_private_constraints() {
    for callee in ["consume", "sink", "local"] {
        let source = format!(
            "pub effect Ask\n value() -> Int\nend\npub effect Other\n value() -> Int\nend\nfn ask() -> Int\n perform Ask::value()\nend\nfn consume<T, effect E>(x: T) -> T effects [net]\n x\nend\npub fn sink = consume\nfn wrapper()\n let local = ((sink))\n {callee}<Int>(begin\n let cb: fn() -> Int effects [Other] = ask\n cb()\n end)\nend\nfn relay(value)\n value\nend\nfn bridge()\n relay(wrapper())\nend\npub fn caller() -> () effects [Other]\n let value = bridge()\n ()\nend\n"
        );
        let module =
            merged_modules_with_identities(vec![("main", SourceFile::new("main.veln", &source))]);
        let environment = TypeEnvironment::from_module(&module);
        for name in ["wrapper", "relay", "bridge"] {
            assert_eq!(
                environment.function(name).unwrap().return_type,
                Type::Unknown,
                "{name}: {source}"
            );
        }
        assert_eq!(
            environment.function("relay").unwrap().params.as_slice(),
            &[Type::Unknown]
        );
        let diagnostics = analyze_surface_module(&module);
        assert_eq!(
            diagnostics
                .iter()
                .filter(|d| d.id == "type.mismatch")
                .count(),
            1,
            "{source}\n{diagnostics:#?}"
        );
        assert!(
            diagnostics
                .iter()
                .any(|d| d.id == "type.local_inference_incomplete"),
            "{diagnostics:#?}"
        );
        assert!(
            !diagnostics.iter().any(|d| d.id == "effect.missing_public"),
            "{diagnostics:#?}"
        );
    }
}

#[test]
fn recursive_callback_effect_recovery_does_not_oscillate() {
    let (module, diagnostics) = analyze(
        "pub effect Other\n value() -> Int\nend\nfn consume<T, effect E>(x: T) -> T effects [net]\n x\nend\npub fn sink = consume\nfn callback() -> Int\n wrapper()\nend\nfn wrapper()\n sink<Int>(begin\n let cb: fn() -> Int effects [Other] = callback\n cb()\n end)\nend\n",
    );
    assert!(
        diagnostics.iter().any(|d| d.id == "type.mismatch"),
        "{diagnostics:#?}"
    );
    assert!(facts(&module, "wrapper").generic.is_empty());
}
