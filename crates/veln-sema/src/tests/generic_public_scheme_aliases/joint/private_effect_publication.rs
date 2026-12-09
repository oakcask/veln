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
    for callee in ["consume", "sink", "local"] {
        for result in [" -> Int", ""] {
            for reverse in [false, true] {
                let callback = format!("fn callback(){result}\n wrapper()\nend\n");
                let wrapper = format!(
                    "fn wrapper()\n let local = ((sink))\n {callee}<Int>(begin\n let cb: fn() -> Int effects [Other] = callback\n cb()\n end)\nend\n"
                );
                let source = format!(
                    "pub effect Other\n value() -> Int\nend\nfn consume<T, effect E>(x: T) -> T effects [net]\n x\nend\npub fn sink = consume\n{}{}pub fn caller() -> () effects [Other]\n let value = wrapper()\n ()\nend\n",
                    if reverse {
                        wrapper.as_str()
                    } else {
                        callback.as_str()
                    },
                    if reverse {
                        callback.as_str()
                    } else {
                        wrapper.as_str()
                    },
                );
                let (module, diagnostics) = analyze(&source);
                assert!(
                    diagnostics.iter().any(|d| d.id == "type.mismatch"),
                    "{source}\n{diagnostics:#?}"
                );
                assert!(
                    diagnostics
                        .iter()
                        .any(|d| d.id == "type.private_inference_incomplete"),
                    "{diagnostics:#?}"
                );
                assert!(
                    !diagnostics.iter().any(|d| d.id == "effect.missing_public"),
                    "{source}\n{diagnostics:#?}"
                );
                assert!(facts(&module, "wrapper").generic.is_empty());
                let environment = TypeEnvironment::from_module(&module);
                // callback's written Int return independently constrains wrapper's
                // recovery signature; it does not certify wrapper's rejected body.
                if !result.is_empty() {
                    assert_eq!(
                        environment.function("wrapper").unwrap().return_type,
                        Type::int()
                    );
                }
                for name in ["wrapper", "callback", "caller"] {
                    assert!(
                        !environment
                            .function(name)
                            .unwrap()
                            .effects
                            .iter()
                            .any(|e| e == "net"),
                        "{name}: {source}"
                    );
                }
            }
        }
    }
}

#[test]
fn cyclic_rejection_keeps_independent_effects_and_valid_recursive_instances() {
    for callee in ["consume", "sink", "local"] {
        for (bound, written, argument, later, expected_net, rejected) in [
            ("Other", "", "", "", false, true),
            ("Other, net", "", "", "", true, false),
            ("Other", " effects [net]", "", "", true, true),
            ("Other", "", "evaluate()", "", false, true),
            (
                "Other",
                "",
                "",
                "let later = sink<String>(\"later\")",
                true,
                true,
            ),
        ] {
            let source = format!(
                "pub effect Other\n value() -> Int\nend\nfn consume<T, effect E>(x: T) -> T effects [net]\n x\nend\npub fn sink = consume\nfn evaluate() -> () effects [fs]\n ()\nend\nfn callback() -> Int\n wrapper()\nend\nfn wrapper(){written}\n let local = ((sink))\n {later}\n {callee}<Int>(begin\n {argument}\n let cb: fn() -> Int effects [{bound}] = callback\n cb()\n end)\nend\npub fn caller() -> () effects [Other, fs, net]\n let value = wrapper()\n ()\nend\n"
            );
            let (module, diagnostics) = analyze(&source);
            assert_eq!(
                diagnostics.iter().any(|d| d.id == "type.mismatch"),
                rejected,
                "{source}\n{diagnostics:#?}"
            );
            assert!(
                !diagnostics.iter().any(|d| d.id == "effect.missing_public"),
                "{diagnostics:#?}"
            );
            let environment = TypeEnvironment::from_module(&module);
            for name in ["wrapper", "callback"] {
                let effects = &environment.function(name).unwrap().effects;
                assert_eq!(
                    effects.iter().any(|e| e == "net"),
                    expected_net,
                    "{name}: {source}\n{effects:?}"
                );
                assert_eq!(
                    effects.iter().any(|e| e == "fs"),
                    !argument.is_empty(),
                    "{source}"
                );
            }
            assert_eq!(
                facts(&module, "wrapper").generic.len(),
                usize::from(!rejected) + usize::from(!later.is_empty()),
                "{source}"
            );
        }
    }
}

#[test]
fn cyclic_rejection_does_not_freeze_collateral_callback_failures() {
    for reverse in [false, true] {
        let callback = "fn callback() -> Int\n let ignored = wrapper()\n let copied = harmless<fn() -> Int effects [Other]>(callback)\n 1\nend\n";
        let wrapper = "fn wrapper()\n sink<Int>(begin\n let cb: fn() -> Int effects [Other] = callback\n cb()\n end)\nend\n";
        let source = format!(
            "pub effect Other\n value() -> Int\nend\nfn consume<T, effect E>(x: T) -> T effects [net]\n x\nend\npub fn sink = consume\nfn harmless<T, effect E>(x: T) -> T\n x\nend\n{}{}fn relay(value)\n value\nend\npub fn caller() -> () effects [Other]\n let value = relay(wrapper())\n ()\nend\n",
            if reverse { wrapper } else { callback },
            if reverse { callback } else { wrapper },
        );
        let (module, diagnostics) = analyze(&source);
        assert_eq!(
            diagnostics
                .iter()
                .filter(|d| d.id == "type.mismatch")
                .count(),
            1,
            "{source}\n{diagnostics:#?}"
        );
        assert!(
            !diagnostics.iter().any(|d| d.id == "effect.missing_public"),
            "{diagnostics:#?}"
        );
        let environment = TypeEnvironment::from_module(&module);
        for name in ["wrapper", "relay"] {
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
        assert!(facts(&module, "wrapper").generic.is_empty());
        let checked = facts(&module, "callback");
        assert_eq!(checked.generic.len(), 1, "{source}");
        assert!(
            checked
                .generic
                .values()
                .next()
                .unwrap()
                .target_name
                .ends_with("harmless")
        );
        for name in ["wrapper", "callback", "relay", "caller"] {
            assert!(
                !environment
                    .function(name)
                    .unwrap()
                    .effects
                    .iter()
                    .any(|e| e == "net"),
                "{name}: {source}"
            );
        }
    }
}

#[test]
fn cyclic_callback_parameter_rejection_does_not_publish_invocation_effects() {
    for callee in ["consume", "sink", "local"] {
        for argument in ["callback", "holder.cb", "begin\n callback\nend"] {
            let source = format!(
                "pub effect Other\n value() -> Int\nend\nfn consume<T, effect E>(callback: fn() -> T effects [Other]) -> T effects [net]\n callback()\nend\npub fn sink = consume\nfn callback() -> Int\n wrapper()\nend\nfn wrapper()\n let local = ((sink))\n let holder = {{cb: callback}}\n {callee}<Int>({argument})\nend\npub fn caller() -> () effects [Other]\n let value = wrapper()\n ()\nend\n"
            );
            let (module, diagnostics) = analyze(&source);
            assert_eq!(
                diagnostics
                    .iter()
                    .filter(|d| d.id == "type.mismatch")
                    .count(),
                1,
                "{source}\n{diagnostics:#?}"
            );
            assert!(
                !diagnostics.iter().any(|d| d.id == "effect.missing_public"),
                "{diagnostics:#?}"
            );
            assert!(facts(&module, "wrapper").generic.is_empty());
            let environment = TypeEnvironment::from_module(&module);
            for name in ["wrapper", "callback"] {
                assert!(
                    !environment
                        .function(name)
                        .unwrap()
                        .effects
                        .iter()
                        .any(|e| e == "net"),
                    "{source}"
                );
            }
        }
    }
}

#[test]
fn independent_cyclic_rejection_components_share_declaration_work() {
    let measurements = [8, 16, 32].map(|count| {
        let mut source = "pub effect Other\n value() -> Int\nend\nfn consume<T, effect E>(x: T) -> T effects [net]\n x\nend\npub fn sink = consume\n".to_owned();
        for index in 0..count {
            source.push_str(&format!(
                "fn callback_{index}() -> Int\n wrapper_{index}()\nend\nfn wrapper_{index}()\n sink<Int>(begin\n let cb: fn() -> Int effects [Other] = callback_{index}\n cb()\n end)\nend\npub fn caller_{index}() -> () effects [Other]\n let value = wrapper_{index}()\n ()\nend\n"
            ));
        }
        let parsed = parse(&SourceFile::new("main.veln", &source));
        assert!(parsed.diagnostics.is_empty());
        let module = lower_surface_ast(&parsed.tree);
        crate::types::effect_inference_counters::reset();
        let started = std::time::Instant::now();
        let (diagnostics, clones) = crate::semantic_model::measure_type_clone_nodes(|| analyze_surface_module(&module));
        let counters = crate::types::effect_inference_counters::snapshot();
        assert_eq!(diagnostics.iter().filter(|d| d.id == "type.mismatch").count(), count, "{diagnostics:#?}");
        assert!(!diagnostics.iter().any(|d| d.id == "effect.missing_public"));
        // Each effect/private-type pass builds one shared signature map and
        // discovers dependencies once, not once per cyclic argument comparison.
        assert!(counters.argument_signature_copies <= module.functions.len() * 4, "{counters:#?}");
        assert!(counters.dependency_discovery_scans <= module.functions.len() * 4, "{counters:#?}");
        eprintln!("cyclic rejection pairs={count}: analyze={:?}, clones={clones}, counters={counters:?}", started.elapsed());
        clones
    });
    for pair in measurements.windows(2) {
        assert!(pair[1] <= pair[0] * 5, "{measurements:?}");
    }
}
