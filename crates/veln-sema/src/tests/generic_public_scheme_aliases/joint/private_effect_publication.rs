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

#[test]
fn callback_factory_coupled_type_effect_orbit_rejects_without_publishing_invocation() {
    for route in ["sink", "consume", "local", "ordinary", "monomorphic"] {
        for reverse in [false, true] {
            for (written, wide, direct) in [
                (false, false, false),
                (true, false, false),
                (false, true, false),
                (false, false, true),
            ] {
                let consumer = match route {
                    "ordinary" => "fn consume<T>(x: T) -> () effects [net]",
                    "monomorphic" if wide => {
                        "fn consume(x: fn() -> Int effects [net]) -> () effects [net]"
                    }
                    "monomorphic" => "fn consume(x: fn() -> Int) -> () effects [net]",
                    _ => "fn consume<T, effect E>(x: T) -> () effects [net]",
                };
                let callee = match route {
                    "ordinary" | "monomorphic" => "sink",
                    other => other,
                };
                let list = if route == "monomorphic" {
                    ""
                } else if wide {
                    "<fn() -> Int effects [net]>"
                } else {
                    "<fn() -> Int>"
                };
                let factory = format!(
                    "fn factory(){}\n wrapper\nend\n",
                    if written {
                        " -> fn() -> Int effects [net]"
                    } else {
                        ""
                    }
                );
                let wrapper = format!(
                    "fn wrapper() -> Int\n let local = ((sink))\n {callee}{list}({})\n 1\nend\n",
                    if direct { "wrapper" } else { "factory()" }
                );
                let source = format!(
                    "{consumer}\n ()\nend\npub fn sink = consume\n{}{}pub fn caller() -> Int effects [net]\n wrapper()\nend\n",
                    if reverse { &wrapper } else { &factory },
                    if reverse { &factory } else { &wrapper }
                );
                let started = std::time::Instant::now();
                let (module, diagnostics) = analyze(&source);
                eprintln!(
                    "factory route={route} written={written} wide={wide} direct={direct}: {:?}",
                    started.elapsed()
                );
                assert_eq!(
                    diagnostics.len(),
                    usize::from(!wide),
                    "{source}\n{diagnostics:#?}"
                );
                if !wide {
                    assert_eq!(
                        diagnostics[0].id, "type.mismatch",
                        "{source}\n{diagnostics:#?}"
                    );
                }
                let environment = TypeEnvironment::from_module(&module);
                assert_eq!(
                    environment.function("wrapper").unwrap().effects,
                    if wide { vec!["net"] } else { vec![] },
                    "{source}"
                );
                assert_eq!(
                    environment.function("factory").unwrap().return_type,
                    Type::function(
                        vec![],
                        Type::int(),
                        if written || wide {
                            vec!["net".to_owned()]
                        } else {
                            vec![]
                        }
                    ),
                    "{source}"
                );
                let checked = facts(&module, "wrapper");
                assert_eq!(
                    checked.generic.len(),
                    usize::from(wide && !["ordinary", "monomorphic"].contains(&route)),
                    "{source}"
                );
                assert!(checked.row_calls.is_empty(), "{source}");
                if let Some(instance) = checked.generic.values().next() {
                    assert_eq!(instance.target_name, "consume");
                }
            }
        }
    }
}

#[test]
fn callback_factory_orbit_releases_collateral_comparisons_from_the_same_snapshot() {
    for reverse in [false, true] {
        for (factory_name, wrapper_name) in [("factory", "wrapper"), ("zeta", "alpha")] {
            let factory = format!(
                "fn {factory_name}()\n let copied = relay(harmless<fn() -> Int>({wrapper_name}))\n {wrapper_name}\nend\n"
            );
            let wrapper = format!(
                "fn {wrapper_name}() -> Int\n sink<fn() -> Int>({factory_name}())\n 1\nend\n"
            );
            let source = format!(
                "fn consume<T, effect E>(x: T) -> () effects [net]\n ()\nend\npub fn sink = consume\nfn harmless<T, effect E>(x: T) -> T\n x\nend\nfn relay(value)\n value\nend\n{}{}pub fn caller() -> Int\n {wrapper_name}()\nend\n",
                if reverse { &wrapper } else { &factory },
                if reverse { &factory } else { &wrapper }
            );
            let (module, diagnostics) = analyze(&source);
            assert_eq!(diagnostics.len(), 1, "{source}\n{diagnostics:#?}");
            assert_eq!(diagnostics[0].id, "type.mismatch");
            let span = diagnostics[0].span.as_ref().unwrap();
            assert_eq!(
                &source[span.start.offset..span.end.offset],
                format!("{factory_name}()")
            );
            let environment = TypeEnvironment::from_module(&module);
            assert_eq!(
                environment.function(factory_name).unwrap().return_type,
                Type::function(vec![], Type::int(), vec![])
            );
            let callback_type = Type::function(vec![], Type::int(), vec![]);
            assert_eq!(
                environment.function("relay").unwrap().params.as_slice(),
                std::slice::from_ref(&callback_type),
                "{source}"
            );
            assert_eq!(
                environment.function("relay").unwrap().return_type,
                callback_type,
                "{source}"
            );
            for name in [factory_name, wrapper_name, "caller"] {
                assert!(
                    environment.function(name).unwrap().effects.is_empty(),
                    "{source}"
                );
            }
            assert!(facts(&module, wrapper_name).generic.is_empty());
            let checked = facts(&module, factory_name);
            assert_eq!(checked.generic.len(), 1, "{source}");
            assert_eq!(
                checked.generic.values().next().unwrap().target_name,
                "harmless"
            );
        }
    }
}

#[test]
fn callback_factory_orbit_preserves_evaluation_and_later_independent_completion() {
    for callee in ["consume", "sink", "local"] {
        let source = format!(
            "fn consume<T, effect E>(callback: T, xs: Vec<Int>) -> () effects [net]\n ()\nend\npub fn sink = consume\nfn identity<T>(x: T) -> T\n x\nend\nfn keep<T, effect E>(xs: Vec<T>) -> Vec<T>\n xs\nend\npub fn kept = keep\nfn evaluate() -> () effects [fs]\n ()\nend\nfn factory()\n wrapper\nend\nfn wrapper() -> Int\n let local = ((sink))\n let xs = []\n {callee}<fn() -> Int effects [fs]>(begin\n evaluate()\n identity<Vec<Int>>(xs)\n factory()\n end, xs)\n kept<String>(xs)\n let fixed: Vec<String> = xs\n 1\nend\npub fn caller() -> Int effects [fs]\n wrapper()\nend\n"
        );
        let (module, diagnostics) = analyze(&source);
        assert_eq!(diagnostics.len(), 1, "{source}\n{diagnostics:#?}");
        assert_eq!(diagnostics[0].id, "type.mismatch");
        let environment = TypeEnvironment::from_module(&module);
        for name in ["wrapper", "caller"] {
            assert_eq!(
                environment.function(name).unwrap().effects,
                ["fs"],
                "{name}: {source}"
            );
        }
        let checked = facts(&module, "wrapper");
        assert_eq!(checked.generic.len(), 1, "{source}");
        let instance = checked.generic.values().next().unwrap();
        assert_eq!(instance.target_name, "keep");
        assert_eq!(instance.result, Type::vec(Type::string()));
        assert!(checked.row_calls.is_empty());
    }
}

#[test]
fn callback_factory_collateral_release_restores_independent_invocation_effects() {
    for independent in ["db", "net"] {
        let source = format!(
            "fn consume<T, effect E>(x: T) -> () effects [net]\n ()\nend\npub fn sink = consume\nfn harmless<T, effect E>(x: T) -> T effects [{independent}]\n x\nend\nfn factory()\n harmless<fn() -> Int effects [{independent}]>(wrapper)\n wrapper\nend\nfn wrapper() -> Int\n sink<fn() -> Int effects [{independent}]>(factory())\n 1\nend\npub fn caller() -> Int effects [{independent}]\n wrapper()\nend\n"
        );
        let (module, diagnostics) = analyze(&source);
        let accepted_core = independent == "net";
        assert_eq!(
            diagnostics.len(),
            usize::from(!accepted_core),
            "{source}\n{diagnostics:#?}"
        );
        let environment = TypeEnvironment::from_module(&module);
        for name in ["factory", "wrapper"] {
            assert_eq!(
                environment.function(name).unwrap().effects,
                [independent],
                "{source}\n{diagnostics:#?}"
            );
        }
        assert_eq!(
            facts(&module, "factory")
                .generic
                .values()
                .filter(|i| i.target_name == "harmless")
                .count(),
            1,
            "{source}\n{diagnostics:#?}"
        );
        assert_eq!(
            facts(&module, "wrapper").generic.len(),
            usize::from(accepted_core),
            "{source}\n{diagnostics:#?}"
        );
    }
}
