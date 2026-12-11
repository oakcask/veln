use super::*;

fn cycle_source(route: &str, control: &str, count: usize) -> String {
    let binder = if route == "ordinary" {
        "<T>"
    } else {
        "<T, effect E>"
    };
    let effect = if control == "pure" {
        ""
    } else {
        " effects [net]"
    };
    let callee = match route {
        "direct" | "ordinary" => "consume",
        "local" => "local",
        _ => "sink",
    };
    let mut source = format!("fn consume{binder}(x: T) -> Int{effect}\n 1\nend\n");
    if !["direct", "ordinary"].contains(&route) {
        source.push_str("pub fn sink = consume\n");
    }
    source.push_str(&format!(
        "fn wrapper0(){}\n{} {callee}<fn() -> Int>(factory())\n {}\nend\nfn factory()\n wrapper1\nend\n",
        if control == "written" { " -> Int" } else { "" },
        if route == "local" { " let local = ((sink))\n" } else { "" },
        if control == "clean_tail" { "1" } else { "factory()" },
    ));
    for index in 1..count - 1 {
        source.push_str(&format!(
            "fn wrapper{index}()\n wrapper{}\nend\n",
            if index == count - 2 { 0 } else { index + 1 }
        ));
    }
    source
}

#[test]
fn callable_result_cycles_terminate_across_routes_and_effect_snapshots() {
    for route in ["public", "direct", "ordinary", "local"] {
        for control in ["omitted", "pure", "written", "clean_tail"] {
            for count in [3, 4, 7] {
                let source = cycle_source(route, control, count);
                let (module, _) = analyze(&source);
                for reverse in [false, true] {
                    let mut module = module.clone();
                    if reverse {
                        module.functions.reverse();
                    }
                    let diagnostics = analyze_surface_module(&module);
                    let unresolved = ["omitted", "pure"].contains(&control);
                    assert_eq!(
                        diagnostics.len(),
                        if unresolved {
                            count
                        } else {
                            1 + usize::from(control == "written")
                        },
                        "{route}/{control}/reverse={reverse}: {source}\n{diagnostics:#?}"
                    );
                    assert!(
                        diagnostics.iter().all(|d| d.id
                            == if unresolved {
                                "type.private_inference_incomplete"
                            } else {
                                "type.mismatch"
                            }),
                        "{source}\n{diagnostics:#?}"
                    );
                    let environment = TypeEnvironment::from_module(&module);
                    let wrapper = environment.function("wrapper0").unwrap();
                    if unresolved {
                        // No accepted constraint resolves this recursive ordinary
                        // result equation. Do not select Int from the consumer.
                        for function in module
                            .functions
                            .iter()
                            .filter(|f| f.name.as_deref() != Some("consume"))
                        {
                            assert!(
                                environment
                                    .function(function.name.as_ref().unwrap())
                                    .unwrap()
                                    .return_type
                                    .contains_unknown(),
                                "{source}"
                            );
                        }
                    } else {
                        assert_eq!(wrapper.return_type, Type::int(), "{source}");
                        assert!(wrapper.effects.is_empty(), "{source}");
                        assert!(facts(&module, "wrapper0").generic.is_empty(), "{source}");
                    }
                }
            }
        }
    }
}

#[test]
fn rejected_callable_result_cycles_keep_argument_effects_and_independent_instances() {
    for route in ["public", "direct", "ordinary", "local"] {
        for control in ["written", "clean_tail"] {
            let source = cycle_source(route, control, 3).replace(
                "fn factory()\n",
                "fn evaluate() -> () effects [fs]\n ()\nend\nfn factory()\n evaluate()\n",
            ) + "fn later() -> Int effects [net]\n consume<String>(\"independent\")\nend\npub fn caller() -> () effects [fs]\n wrapper0()\n ()\nend\n";
            let (module, diagnostics) = analyze(&source);
            assert_eq!(
                diagnostics.len(),
                1 + usize::from(control == "written"),
                "{source}\n{diagnostics:#?}"
            );
            assert!(
                diagnostics.iter().all(|d| d.id == "type.mismatch"),
                "{source}\n{diagnostics:#?}"
            );
            let environment = TypeEnvironment::from_module(&module);
            for name in ["factory", "wrapper0", "caller"] {
                assert_eq!(
                    environment.function(name).unwrap().effects,
                    ["fs"],
                    "{name}: {source}"
                );
            }
            assert_eq!(
                environment.function("wrapper0").unwrap().return_type,
                Type::int(),
                "{source}"
            );
            assert!(facts(&module, "wrapper0").generic.is_empty(), "{source}");
            let later = facts(&module, "later");
            // Ordinary-only instances use the separate ordinary-call facts.
            assert_eq!(
                later.generic.len(),
                usize::from(route != "ordinary"),
                "{source}"
            );
            if let Some(instance) = later.generic.values().next() {
                assert_eq!(instance.params.as_slice(), &[Type::string()]);
                assert_eq!(instance.target_name, "consume");
            }
            assert_eq!(
                environment.function("later").unwrap().effects,
                ["net"],
                "{source}"
            );
        }
    }
}

#[test]
fn finite_callable_result_chains_preserve_nested_effects_and_complete_private_types() {
    for count in [3, 4, 7] {
        let mut source =
            "fn consume<T, effect E>(x: T) -> Int\n 1\nend\npub fn sink = consume\n".to_owned();
        let mut expected = Type::int();
        let mut annotation = "Int".to_owned();
        for index in (0..count).rev() {
            let effect = if index % 2 == 0 { "net" } else { "fs" };
            source.push_str(&format!(
                "fn layer{index}() effects [{effect}]\n {}\nend\n",
                if index == count - 1 {
                    "1".to_owned()
                } else {
                    format!("layer{}", index + 1)
                }
            ));
            expected = Type::function(vec![], expected, vec![effect.to_owned()]);
            annotation = format!("fn() -> {annotation} effects [{effect}]");
        }
        source.push_str(&format!(
            "pub fn caller() -> Int\n sink<{annotation}>(layer0)\nend\n"
        ));
        let (module, diagnostics) = analyze(&source);
        assert!(diagnostics.is_empty(), "{source}\n{diagnostics:#?}");
        let instance = facts(&module, "caller");
        assert_eq!(instance.generic.len(), 1);
        assert_eq!(
            instance.generic.values().next().unwrap().params.as_slice(),
            &[expected]
        );
    }
}

#[test]
fn finite_callable_chains_still_complete_omitted_leaf_parameters_and_results() {
    for count in [3, 7] {
        let mut source = format!("fn layer{}(x) effects [net]\n x\nend\n", count - 1);
        let mut expected = Type::function(vec![Type::int()], Type::int(), vec!["net".to_owned()]);
        let mut annotation = "fn(Int) -> Int effects [net]".to_owned();
        for index in (0..count - 1).rev() {
            let effect = if index % 2 == 0 { "net" } else { "fs" };
            source.push_str(&format!(
                "fn layer{index}() effects [{effect}]\n layer{}\nend\n",
                index + 1
            ));
            expected = Type::function(vec![], expected, vec![effect.to_owned()]);
            annotation = format!("fn() -> {annotation} effects [{effect}]");
        }
        source.push_str(&format!("fn consume(x: {annotation}) -> Int\n 1\nend\npub fn caller() -> Int\n consume(layer0)\nend\n"));
        let (module, _) = analyze(&source);
        for reverse in [false, true] {
            let mut module = module.clone();
            if reverse {
                module.functions.reverse();
            }
            let diagnostics = analyze_surface_module(&module);
            assert!(diagnostics.is_empty(), "{source}\n{diagnostics:#?}");
            assert_completed_leaf_chain(&module, count, &expected);
        }
    }
}

fn assert_completed_leaf_chain(module: &SurfaceModule, count: usize, expected: &Type) {
    let environment = TypeEnvironment::from_module(module);
    let leaf = environment
        .function(&format!("layer{}", count - 1))
        .unwrap();
    assert_eq!(leaf.params.as_slice(), &[Type::int()]);
    assert_eq!(leaf.return_type, Type::int());
    assert_eq!(
        environment.function("consume").unwrap().params.as_slice(),
        std::slice::from_ref(expected)
    );
    assert!(environment.function("caller").unwrap().effects.is_empty());
}
