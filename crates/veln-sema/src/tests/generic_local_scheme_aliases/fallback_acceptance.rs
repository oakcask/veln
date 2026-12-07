use super::callback_constraints::CALLBACK_IDENTITY;
use super::*;

const ARGUMENT: &str = "fn argument() -> Int effects [time]\n 42\nend\n";

#[test]
fn generic_local_scheme_aliases_nested_regions_preserve_acceptance_and_state() {
    for outer in ["consume", "outer"] {
        for inner in ["unresolved", "inner"] {
            for explicit in ["", "<Int>"] {
                let call = format!("{inner}{explicit}(id, argument())");
                for argument in [
                    call.clone(),
                    format!("begin\n {call}\n end"),
                    format!("if true\n {call}\n else\n 42\n end"),
                    format!("if true\n 42\n else\n {call}\n end"),
                    format!("begin\n let non_tail = {call}\n 42\n end"),
                    format!("begin\n let non_tail: Int = {call}\n 42\n end"),
                    format!("if true\n begin\n let non_tail = {call}\n 42\n end\n else\n 42\n end"),
                ] {
                    let source = format!(
                        "{CALLBACK_IDENTITY}{ARGUMENT}fn empty<T>() -> Vec<T>\n []\nend\nfn unresolved<T>(callback: fn(T) -> T, n: Int) -> Int\n n\nend\nfn consume<T>(n: T) -> T effects [stdio]\n stdio::println(\"body\")\n n\nend\nfn wrapper() -> ()\n let id = identity\n let inner = unresolved\n let outer = consume\n let pending = empty()\n let rejected = {outer}({argument})\n let too_late: Int = rejected\n let after_string = id(\"ok\")\n let after_int = id(42)\n let fixed: Vec<String> = pending\n ()\nend\npub fn entry() -> () effects [time]\n wrapper()\nend\n"
                    );
                    let (module, diagnostics) = analyze(&source);
                    let selected = !explicit.is_empty();
                    assert_eq!(diagnostics.len(), 1, "{source}\n{diagnostics:#?}");
                    assert_eq!(
                        diagnostics[0].id,
                        if selected {
                            "effect.missing_public"
                        } else {
                            "type.generic_ambiguity"
                        },
                        "{source}"
                    );
                    assert_eq!(
                        TypeEnvironment::from_module(&module)
                            .function("wrapper")
                            .unwrap()
                            .effects,
                        if selected {
                            vec!["stdio", "time"]
                        } else {
                            vec!["time"]
                        },
                        "{source}"
                    );
                    let checked = facts(&module, "wrapper");
                    assert_eq!(
                        checked.generic.len(),
                        3 + if selected {
                            1 + usize::from(inner == "inner")
                        } else {
                            0
                        },
                        "{source}"
                    );
                    for ty in [Type::string(), Type::int()] {
                        assert!(
                            checked.generic.values().any(|i| i.target_name == "identity"
                                && i.params == vec![ty.clone()]
                                && i.result == ty),
                            "{source}"
                        );
                    }
                    assert!(
                        checked
                            .generic
                            .values()
                            .any(|i| i.target_name == "empty"
                                && i.result == Type::vec(Type::string()))
                    );
                    assert_eq!(
                        checked.generic_values.len(),
                        usize::from(selected),
                        "{source}"
                    );
                    if selected {
                        let callback = checked.generic_values.values().next().unwrap();
                        assert_eq!(callback.target_name, "identity");
                        assert_eq!(callback.ty.render(), "fn(Int) -> Int");
                        for owner in if inner == "inner" {
                            vec!["consume", "unresolved"]
                        } else {
                            vec!["consume"]
                        } {
                            assert!(
                                checked
                                    .generic
                                    .values()
                                    .any(|i| i.target_name == owner && i.result == Type::int()),
                                "{source}"
                            );
                        }
                    } else {
                        assert!(
                            checked
                                .generic
                                .values()
                                .all(|i| !["consume", "unresolved"]
                                    .contains(&i.target_name.as_str())),
                            "{source}"
                        );
                    }
                }
            }
        }
    }
}

#[test]
fn generic_local_scheme_aliases_lists_supply_independent_element_evidence() {
    for callee in ["consume", "outer"] {
        for explicit in ["", "<Vec<Int>>"] {
            let source = format!(
                "fn consume<T>(value: T) -> T effects [stdio]\n stdio::println(\"body\")\n value\nend\nfn wrapper() -> ()\n let outer = consume\n let result = {callee}{explicit}([42])\n ()\nend\npub fn entry() -> ()\n wrapper()\nend\n"
            );
            let (module, diagnostics) = analyze(&source);
            assert_eq!(diagnostics.len(), 1, "{source}\n{diagnostics:#?}");
            assert_eq!(diagnostics[0].id, "effect.missing_public", "{source}");
            assert_eq!(
                TypeEnvironment::from_module(&module)
                    .function("wrapper")
                    .unwrap()
                    .effects,
                ["stdio"],
                "{source}"
            );
            let checked = facts(&module, "wrapper");
            if explicit.is_empty() || callee == "outer" {
                let instance = checked.generic.values().next().unwrap();
                assert_eq!(instance.target_name, "consume");
                assert_eq!(instance.params, vec![Type::vec(Type::int())]);
                assert_eq!(instance.result, Type::vec(Type::int()));
            }
        }
    }
}

#[test]
fn generic_local_scheme_aliases_list_joins_match_checked_shapes() {
    // Unknown context must use independent scalar/record/ADT evidence, not an
    // invented Unknown join domain or a copy of the enclosing binding table.
    for (argument, ty) in [
        ("[42, 43]", "Vec<Int>"),
        ("[{n: 42}, {n: 43}]", "Vec<{n: Int}>"),
        ("[Option::Some(42), Option::None]", "Vec<Option<Int>>"),
        ("[[], [42]]", "Vec<Vec<Int>>"),
        ("[[42], []]", "Vec<Vec<Int>>"),
    ] {
        for callee in ["consume", "outer"] {
            let source = format!(
                "fn consume<T>(value: T) -> T effects [stdio]\n stdio::println(\"body\")\n value\nend\nfn wrapper() -> ()\n let outer = consume\n let result = {callee}({argument})\n ()\nend\npub fn entry() -> ()\n wrapper()\nend\n"
            );
            let (module, diagnostics) = analyze(&source);
            assert_eq!(diagnostics.len(), 1, "{source}\n{diagnostics:#?}");
            assert_eq!(diagnostics[0].id, "effect.missing_public", "{source}");
            assert_eq!(
                TypeEnvironment::from_module(&module)
                    .function("wrapper")
                    .unwrap()
                    .effects,
                ["stdio"],
                "{source}"
            );
            let checked = facts(&module, "wrapper");
            let instance = checked.generic.values().next().unwrap();
            assert_eq!(instance.target_name, "consume");
            assert_eq!(instance.result.render(), ty, "{source}");
        }
    }
}

#[test]
fn generic_local_scheme_aliases_selected_nested_list_calls_keep_both_owners() {
    for outer in ["consume", "outer"] {
        for inner in ["invoke", "inner"] {
            let source = format!(
                "{CALLBACK_IDENTITY}{ARGUMENT}fn invoke<T>(callback: fn(T) -> T, n: Int) -> Int effects [stdio]\n stdio::println(\"inner\")\n n\nend\nfn consume<T>(value: T) -> T\n value\nend\nfn wrapper() -> ()\n let id = identity\n let outer = consume\n let inner = invoke\n let result = {outer}([{inner}<Int>(id, argument())])\n ()\nend\npub fn entry() -> () effects [time]\n wrapper()\nend\n"
            );
            let (module, diagnostics) = analyze(&source);
            assert_eq!(diagnostics.len(), 1, "{source}\n{diagnostics:#?}");
            assert_eq!(diagnostics[0].id, "effect.missing_public", "{source}");
            assert_eq!(
                TypeEnvironment::from_module(&module)
                    .function("wrapper")
                    .unwrap()
                    .effects,
                ["stdio", "time"],
                "{source}"
            );
            let checked = facts(&module, "wrapper");
            assert_eq!(checked.generic.len(), 1 + usize::from(inner == "inner"));
            assert!(
                checked
                    .generic
                    .values()
                    .any(|i| i.target_name == "consume" && i.result == Type::vec(Type::int()))
            );
            let callback = checked.generic_values.values().next().unwrap();
            assert_eq!(callback.target_name, "identity");
            assert_eq!(callback.ty.render(), "fn(Int) -> Int");
        }
    }
}

#[test]
fn generic_local_scheme_aliases_empty_lists_need_element_selection() {
    for callee in ["consume", "outer"] {
        for explicit in ["", "<Int>"] {
            let source = format!(
                "fn consume<T>(value: Vec<T>) -> Int effects [stdio]\n stdio::println(\"body\")\n 42\nend\nfn wrapper() -> ()\n let outer = consume\n let result = {callee}{explicit}([])\n ()\nend\npub fn entry() -> ()\n wrapper()\nend\n"
            );
            let (module, diagnostics) = analyze(&source);
            let selected = !explicit.is_empty();
            assert_eq!(diagnostics.len(), 1, "{source}\n{diagnostics:#?}");
            assert_eq!(
                diagnostics[0].id,
                if selected {
                    "effect.missing_public"
                } else {
                    "type.inference_ambiguous"
                },
                "{source}"
            );
            assert_eq!(
                TypeEnvironment::from_module(&module)
                    .function("wrapper")
                    .unwrap()
                    .effects,
                if selected { vec!["stdio"] } else { vec![] },
                "{source}"
            );
            let checked = facts(&module, "wrapper");
            assert_eq!(
                checked.generic.len(),
                usize::from(selected && callee == "outer"),
                "{source}"
            );
        }
        let source = format!(
            "fn consume<T>(value: T) -> T effects [stdio]\n stdio::println(\"body\")\n value\nend\nfn wrapper() -> ()\n let outer = consume\n let result: Vec<Int> = {callee}([])\n ()\nend\npub fn entry() -> ()\n wrapper()\nend\n"
        );
        let (module, diagnostics) = analyze(&source);
        assert_eq!(diagnostics.len(), 1, "{source}\n{diagnostics:#?}");
        assert_eq!(diagnostics[0].id, "effect.missing_public");
        let checked = facts(&module, "wrapper");
        let instance = checked.generic.values().next().unwrap();
        assert_eq!(instance.target_name, "consume");
        assert_eq!(instance.params, vec![Type::vec(Type::int())]);
        assert_eq!(instance.result, Type::vec(Type::int()));
    }
}

#[test]
fn generic_local_scheme_aliases_effect_queries_have_bounded_work() {
    for (mode, expression) in [
        (
            "pipeline",
            "begin\n call(id, argument())\n end |> consume()",
        ),
        ("list", "outer([42])"),
        (
            "fallback",
            "outer(if true\n inner<Int>(id, argument())\n else\n 42\n end)",
        ),
    ] {
        let mut measurements = Vec::new();
        for count in [16, 32, 64] {
            let body = format!(" let _ = {expression}\n").repeat(count);
            let source = SourceFile::new(
                "main.veln",
                format!(
                    "{CALLBACK_IDENTITY}{ARGUMENT}fn invoke<T>(callback: fn(T) -> T, n: Int) -> Vec<T> effects [stdio]\n stdio::println(\"body\")\n []\nend\nfn unresolved<T>(callback: fn(T) -> T, n: Int) -> Int\n n\nend\nfn preserve<T>(value: T) -> T effects [stdio]\n stdio::println(\"body\")\n value\nend\nfn consume(value: Vec<Int>) -> ()\n ()\nend\nfn wrapper() -> ()\n let id = identity\n let call = invoke\n let inner = unresolved\n let outer = preserve\n{body} ()\nend\n"
                ),
            );
            let started = std::time::Instant::now();
            let parsed = parse(&source);
            assert!(parsed.diagnostics.is_empty());
            let parse_time = started.elapsed();
            let started = std::time::Instant::now();
            let module = lower_surface_ast(&parsed.tree);
            let lower_time = started.elapsed();
            crate::aggregate_type_join::reset_work();
            let started = std::time::Instant::now();
            let (diagnostics, clones) =
                crate::semantic_model::measure_type_clone_nodes(|| analyze_surface_module(&module));
            assert!(diagnostics.is_empty(), "{diagnostics:#?}");
            let work = clones + crate::aggregate_type_join::take_work();
            eprintln!(
                "generic effect {mode} count={count}: parse={parse_time:?}, lower={lower_time:?}, analyze={:?}, work={work}",
                started.elapsed()
            );
            measurements.push(work);
        }
        for pair in measurements.windows(2) {
            assert!(pair[1] <= pair[0] * 3, "{mode}: {measurements:?}");
        }
    }
}

#[test]
fn generic_local_scheme_aliases_scoped_initializers_complete_local_monotypes() {
    for outer in ["keep", "outer"] {
        for inner in ["first", "inner"] {
            let source = format!(
                "fn first<T>(first: T, second: T) -> T\n first\nend\nfn keep<T>(value: T) -> T\n value\nend\nfn helper()\n let outer = keep\n let inner = first\n {outer}(begin\n let xs = []\n let fixed = {inner}(xs, [42])\n xs\n end)\nend\npub fn entry() -> ()\n let result = helper()\n ()\nend\n"
            );
            let (module, diagnostics) = analyze(&source);
            assert!(diagnostics.is_empty(), "{source}\n{diagnostics:#?}");
            assert_eq!(
                TypeEnvironment::from_module(&module)
                    .function("helper")
                    .unwrap()
                    .return_type,
                Type::vec(Type::int())
            );
            let checked = facts(&module, "helper");
            for target in ["keep", "first"] {
                assert!(
                    checked
                        .generic
                        .values()
                        .any(|i| i.target_name == target && i.result == Type::vec(Type::int())),
                    "{source}"
                );
            }
        }
    }
}
