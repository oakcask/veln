use super::*;

#[test]
fn negative_feedback_pair_does_not_freeze_independent_comparison() {
    for route in ["public", "direct", "local", "ordinary", "monomorphic"] {
        for independent in ["", "db"] {
            for reverse in [false, true] {
                for (a, b) in [("a", "b"), ("zeta", "alpha")] {
                    let binders = match route {
                        "monomorphic" => "",
                        "ordinary" => "<T>",
                        _ => "<T, effect E>",
                    };
                    let bound = if independent.is_empty() {
                        String::new()
                    } else {
                        format!(" effects [{independent}]")
                    };
                    let parameter = if route == "monomorphic" {
                        format!("fn() -> Int{bound}")
                    } else {
                        "T".to_owned()
                    };
                    let callee = if route == "direct" {
                        "consume"
                    } else if route == "local" {
                        "local"
                    } else {
                        "sink"
                    };
                    let types = if route == "monomorphic" {
                        String::new()
                    } else {
                        format!("<fn() -> Int{bound}>")
                    };
                    let first = format!(
                        "fn {a}() -> Int\n let local = sink\n harmless{types}({a})\n {callee}{types}({b})\n 1\nend\n"
                    );
                    let second = format!(
                        "fn {b}() -> Int\n let local = sink\n {callee}{types}({a})\n 1\nend\n"
                    );
                    let source = format!(
                        "fn consume{binders}(x: {parameter}) -> () effects [net]\n ()\nend\npub fn sink = consume\nfn harmless{binders}(x: {parameter}) -> (){bound}\n ()\nend\n{}{}pub fn caller() -> Int\n {a}()\nend\npub fn outside() -> (){bound}\n harmless{types}({a})\nend\n",
                        if reverse { &second } else { &first },
                        if reverse { &first } else { &second }
                    );
                    let (module, diagnostics) = analyze(&source);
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
                    let environment = TypeEnvironment::from_module(&module);
                    for name in [a, b, "caller", "outside"] {
                        let effects = &environment.function(name).unwrap().effects;
                        assert!(
                            !effects.iter().any(|e| e == "net"),
                            "{source}\n{name}: {effects:?}"
                        );
                    }
                    assert_eq!(
                        environment.function(a).unwrap().effects,
                        if independent.is_empty() {
                            vec![]
                        } else {
                            vec![independent]
                        },
                        "{source}"
                    );
                    assert_eq!(
                        facts(&module, a)
                            .generic
                            .values()
                            .filter(|i| i.target_name == "harmless")
                            .count(),
                        usize::from(!["ordinary", "monomorphic"].contains(&route)),
                        "{source}"
                    );
                    assert!(facts(&module, b).generic.is_empty(), "{source}");
                }
            }
        }
    }
}

#[test]
fn factory_feedback_pair_recovers_collateral_private_types_and_effects() {
    for route in ["public", "direct", "local", "ordinary", "monomorphic"] {
        for independent in ["", "db"] {
            for reverse in [false, true] {
                let bound = if independent.is_empty() {
                    String::new()
                } else {
                    format!(" effects [{independent}]")
                };
                let binders = match route {
                    "monomorphic" => "",
                    "ordinary" => "<T>",
                    _ => "<T, effect E>",
                };
                let parameter = if route == "monomorphic" {
                    format!("fn() -> Int{bound}")
                } else {
                    "T".to_owned()
                };
                let result = if route == "monomorphic" {
                    parameter.as_str()
                } else {
                    "T"
                };
                let types = if route == "monomorphic" {
                    String::new()
                } else {
                    format!("<fn() -> Int{bound}>")
                };
                let callee = match route {
                    "direct" => "consume",
                    "local" => "local",
                    _ => "sink",
                };
                let first = format!(
                    "fn a() -> Int\n let local = sink\n let copied = relay(harmless{types}(factory_a()))\n {callee}{types}(factory_b())\n 1\nend\nfn factory_a()\n a\nend\n"
                );
                let second = format!(
                    "fn b() -> Int\n let local = sink\n {callee}{types}(factory_a())\n 1\nend\nfn factory_b()\n b\nend\n"
                );
                let source = format!(
                    "fn consume{binders}(x: {parameter}) -> () effects [net]\n ()\nend\npub fn sink = consume\nfn harmless{binders}(x: {parameter}) -> {result}{bound}\n x\nend\nfn relay(value)\n value\nend\n{}{}pub fn caller() -> Int\n a()\nend\npub fn outside() -> (){bound}\n harmless{types}(factory_a())\n ()\nend\n",
                    if reverse { &second } else { &first },
                    if reverse { &first } else { &second }
                );
                let (module, diagnostics) = analyze(&source);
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
                let environment = TypeEnvironment::from_module(&module);
                let effects = if independent.is_empty() {
                    vec![]
                } else {
                    vec![independent.to_owned()]
                };
                let callback = Type::function(vec![], Type::int(), effects.clone());
                assert_eq!(
                    environment.function("a").unwrap().effects,
                    effects,
                    "{source}"
                );
                assert_eq!(
                    environment.function("factory_a").unwrap().return_type,
                    callback,
                    "{source}"
                );
                assert_eq!(
                    environment.function("relay").unwrap().params.as_slice(),
                    std::slice::from_ref(&callback),
                    "{source}\n{diagnostics:#?}"
                );
                assert_eq!(
                    environment.function("relay").unwrap().return_type,
                    callback,
                    "{source}"
                );
                assert_eq!(
                    facts(&module, "a")
                        .generic
                        .values()
                        .filter(|i| i.target_name == "harmless")
                        .count(),
                    usize::from(!["ordinary", "monomorphic"].contains(&route)),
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
                            .any(|e| e == "net"),
                        "{name}: {source}"
                    );
                }
            }
        }
    }
}

#[test]
fn block_transported_sink_arguments_do_not_freeze_independent_invocations() {
    for bound in ["", " effects [db]"] {
        for wrapped in [
            "begin\n b\n end",
            "if true\n b\n else\n b\n end",
            "match true\n true => b\n false => b\n end",
        ] {
            let source = format!(
                "fn consume<T, effect E>(x: T) -> () effects [net]\n ()\nend\npub fn sink = consume\nfn harmless<T, effect E>(x: T) -> (){bound}\n ()\nend\nfn a() -> Int\n harmless<fn() -> Int{bound}>(a)\n sink<fn() -> Int{bound}>({wrapped})\n 1\nend\nfn b() -> Int\n sink<fn() -> Int{bound}>(a)\n 1\nend\npub fn caller() -> Int\n a()\nend\npub fn outside() -> (){bound}\n harmless<fn() -> Int{bound}>(a)\nend\n"
            );
            let (module, diagnostics) = analyze(&source);
            // Branch alternatives are separate source comparisons; each
            // remains a recursive failure, but harmless is never one of them.
            assert!(
                !diagnostics
                    .iter()
                    .filter(|d| d.id == "type.mismatch")
                    .any(|d| {
                        let span = d.span.as_ref().unwrap();
                        span.start.line == 9
                    }),
                "{source}\n{diagnostics:#?}"
            );
            assert_eq!(
                diagnostics
                    .iter()
                    .filter(|d| d.id == "effect.missing_public")
                    .count(),
                usize::from(!bound.is_empty()),
                "{source}\n{diagnostics:#?}"
            );
            assert_eq!(
                facts(&module, "a")
                    .generic
                    .values()
                    .filter(|i| i.target_name == "harmless")
                    .count(),
                1,
                "{source}\n{diagnostics:#?}"
            );
            assert_eq!(facts(&module, "a").generic.len(), 1, "{source}");
            assert!(facts(&module, "b").generic.is_empty(), "{source}");
            let environment = TypeEnvironment::from_module(&module);
            for name in ["a", "b", "caller", "outside"] {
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
    }
}
