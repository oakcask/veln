use super::*;

const DECLARATIONS: &str = "fn original<T, U, effect E>() -> Int effects [net]\n 42\nend\npub fn renamed = original\ntype Pair<A, B>\n Pair(A, B)\nend\n";

fn wrap(value: &str, wrapper: &str) -> String {
    match wrapper {
        "direct" => value.into(),
        "begin" => format!("begin\n {value}\n end"),
        "if" => format!("if true\n {value}\n else\n {value}\n end"),
        "match" => format!("match true\n true => {value}\n false => {value}\n end"),
        _ => unreachable!(),
    }
}

fn aggregate(value: &str, kind: &str) -> String {
    match kind {
        "list" => format!("[{value}]"),
        "dict_key" => format!("{{({value}): 1}}"),
        "dict_value" => format!("{{1: {value}}}"),
        "some" => format!("Some({value})"),
        "some_pipe" => format!("{value} |> Some()"),
        "pair_first" => format!("Pair({value}, 1)"),
        "pair_second" => format!("Pair(1, {value})"),
        _ => unreachable!(),
    }
}

fn contains_callable(ty: &Type) -> bool {
    match ty {
        Type::Unknown => false,
        Type::Function { .. } => true,
        Type::Record(fields) => fields.iter().any(|(_, ty)| contains_callable(ty)),
        Type::Named { args, .. } | Type::VariantRefinement { args, .. } => {
            args.iter().any(contains_callable)
        }
    }
}

fn aggregate_type(kind: &str) -> &'static str {
    match kind {
        "list" => "Vec<String>",
        "dict_key" => "Dict<String, Int>",
        "dict_value" => "Dict<Int, String>",
        "some" | "some_pipe" => "Option<String>::Some",
        "pair_first" => "Pair<String, Int>::Pair",
        "pair_second" => "Pair<Int, String>::Pair",
        _ => unreachable!(),
    }
}

#[test]
fn rejected_aggregate_members_never_publish_private_callable_constraints() {
    for kind in [
        "list",
        "dict_key",
        "dict_value",
        "some",
        "some_pipe",
        "pair_first",
        "pair_second",
    ] {
        for value in ["renamed", "{bad: renamed}.bad"] {
            for wrapper in ["direct", "begin", "if", "match"] {
                for wrap_member in [false, true] {
                    for caller in ["none", "before", "after"] {
                        let bad = if wrap_member {
                            aggregate(&wrap(value, wrapper), kind)
                        } else {
                            wrap(&aggregate(value, kind), wrapper)
                        };
                        let good = aggregate("\"valid\"", kind);
                        let source = format!(
                            "{DECLARATIONS}fn produce()\n {bad}\nend\nfn relay(value) -> ()\n ()\nend\npub fn main() -> ()\n {} relay(produce())\n {} ()\nend\n",
                            if caller == "before" {
                                format!("relay({good})\n")
                            } else {
                                String::new()
                            },
                            if caller == "after" {
                                format!("relay({good})\n")
                            } else {
                                String::new()
                            },
                        );
                        let (module, diagnostics) = analyze(&source);
                        assert!(
                            diagnostics
                                .iter()
                                .any(|d| d.id == "type.explicit_type_arguments"),
                            "{source}\n{diagnostics:#?}"
                        );
                        assert!(
                            diagnostics.iter().all(|d| [
                                "type.explicit_type_arguments",
                                "type.inference_ambiguous",
                                "type.private_inference_incomplete",
                                "type.local_inference_incomplete"
                            ]
                            .contains(&d.id.as_str())),
                            "{source}\n{diagnostics:#?}"
                        );
                        let environment = TypeEnvironment::from_module(&module);
                        let relay = &environment.function("relay").unwrap().params[0];
                        assert!(!contains_callable(relay), "{source}\n{relay:?}");
                        let produced = &environment.function("produce").unwrap().return_type;
                        assert!(!contains_callable(produced), "{source}\n{produced:?}");
                        if caller == "none" {
                            assert_eq!(relay, &Type::Unknown, "{source}");
                            assert!(produced.contains_unknown(), "{source}\n{produced:?}");
                        } else {
                            assert_eq!(relay.render(), aggregate_type(kind), "{source}");
                        }
                        for owner in ["produce", "relay", "main"] {
                            let checked = facts(&module, owner);
                            assert!(checked.generic.is_empty(), "{source}");
                            assert!(checked.generic_values.is_empty(), "{source}");
                            assert!(checked.row_calls.is_empty(), "{source}");
                            assert!(
                                environment.function(owner).unwrap().effects.is_empty(),
                                "{source}"
                            );
                        }
                    }
                }
            }
        }
    }
}

#[test]
fn aggregates_keep_clean_selected_fields_despite_rejected_siblings() {
    for kind in [
        "list",
        "dict_key",
        "dict_value",
        "some",
        "some_pipe",
        "pair_first",
        "pair_second",
    ] {
        for wrapper in ["direct", "begin", "if", "match"] {
            let value = aggregate(&wrap("{bad: renamed, good: \"valid\"}.good", wrapper), kind);
            let source = format!(
                "{DECLARATIONS}fn produce()\n {value}\nend\nfn relay(value) -> ()\n ()\nend\npub fn main() -> ()\n relay(produce())\nend\n"
            );
            let (module, diagnostics) = analyze(&source);
            assert!(
                diagnostics
                    .iter()
                    .all(|d| d.id == "type.explicit_type_arguments"),
                "{source}\n{diagnostics:#?}"
            );
            assert!(!diagnostics.is_empty(), "{source}");
            let environment = TypeEnvironment::from_module(&module);
            let produced = &environment.function("produce").unwrap().return_type;
            let relay = &environment.function("relay").unwrap().params[0];
            assert!(!produced.contains_unknown(), "{source}\n{produced:?}");
            assert_eq!(relay.render(), aggregate_type(kind), "{source}");
            assert!(!contains_callable(relay), "{source}");
            assert!(
                environment.function("main").unwrap().effects.is_empty(),
                "{source}"
            );
        }
    }
}

#[test]
fn constructor_patterns_preserve_clean_payload_fields_and_reject_bad_callbacks() {
    for (value, pattern) in [
        (
            "Some(Some({bad: renamed, good: \"valid\"}))",
            "Some(Some({good: selected}))",
        ),
        (
            "if true\n Some({bad: renamed, good: \"valid\"})\n else\n Some({bad: renamed, good: \"valid\"})\n end",
            "Some({good: selected})",
        ),
        (
            "Some({bad: renamed, good: \"valid\"})",
            "Some({good: selected})",
        ),
        (
            "Pair({bad: renamed, good: \"valid\"}, 1)",
            "Pair({good: selected}, _)",
        ),
        ("Pair({bad: renamed}.bad, \"valid\")", "Pair(_, selected)"),
        ("Pair(\"valid\", {bad: renamed}.bad)", "Pair(selected, _)"),
    ] {
        for local in [false, true] {
            let (setup, scrutinee) = if local {
                (format!("let value = {value}\n"), "value")
            } else {
                (String::new(), value)
            };
            let source = format!(
                "{DECLARATIONS}fn produce()\n {setup} match {scrutinee}\n {pattern} => selected\n end\nend\nfn relay(value) -> ()\n ()\nend\npub fn main() -> ()\n relay(produce())\nend\n"
            );
            let (module, diagnostics) = analyze(&source);
            let environment = TypeEnvironment::from_module(&module);
            assert_eq!(
                environment.function("produce").unwrap().return_type,
                Type::string(),
                "{source}\n{diagnostics:#?}"
            );
            assert_eq!(
                environment.function("relay").unwrap().params,
                [Type::string()],
                "{source}\n{diagnostics:#?}"
            );
        }
    }
}

#[test]
fn rejected_constructor_callback_cannot_publish_derived_invocation_effects() {
    for value in ["renamed", "{bad: renamed}.bad"] {
        for local in [false, true] {
            let (setup, scrutinee) = if local {
                (format!("let value = Some({value})\n"), "value".into())
            } else {
                (String::new(), format!("Some({value})"))
            };
            let source = format!(
                "{DECLARATIONS}fn produce()\n {setup} match {scrutinee}\n Some(callback) => callback()\n None => 0\n end\nend\npub fn main() -> ()\n produce()\n ()\nend\n"
            );
            let (module, diagnostics) = analyze(&source);
            let environment = TypeEnvironment::from_module(&module);
            assert!(
                diagnostics
                    .iter()
                    .any(|d| d.id == "type.explicit_type_arguments"),
                "{source}\n{diagnostics:#?}"
            );
            assert!(
                !diagnostics.iter().any(|d| d.id == "effect.missing_public"),
                "{source}\n{diagnostics:#?}"
            );
            for owner in ["produce", "main"] {
                assert!(
                    environment.function(owner).unwrap().effects.is_empty(),
                    "{source}"
                );
                assert!(facts(&module, owner).generic_values.is_empty(), "{source}");
                assert!(facts(&module, owner).generic.is_empty(), "{source}");
            }
        }
    }
}

#[test]
fn independent_aggregate_members_and_tails_keep_types_and_evaluation_effects() {
    for (value, expected) in [
        ("[{bad: renamed}.bad, \"valid\"]", Type::vec(Type::string())),
        ("[\"valid\", {bad: renamed}.bad]", Type::vec(Type::string())),
        (
            "{1: {bad: renamed}.bad, 2: \"valid\"}",
            Type::dict(Type::int(), Type::string()),
        ),
        (
            "{1: \"valid\", 2: {bad: renamed}.bad}",
            Type::dict(Type::int(), Type::string()),
        ),
        (
            "begin\n Some({bad: renamed}.bad)\n \"valid\"\n end",
            Type::string(),
        ),
    ] {
        let source = format!(
            "{DECLARATIONS}fn evaluate() -> () effects [fs]\n ()\nend\nfn produce()\n evaluate()\n {value}\nend\nfn relay(value) -> ()\n ()\nend\npub fn main() -> () effects [fs]\n relay(produce())\nend\n"
        );
        let (module, diagnostics) = analyze(&source);
        let environment = TypeEnvironment::from_module(&module);
        assert_eq!(
            environment.function("produce").unwrap().return_type,
            expected,
            "{source}\n{diagnostics:#?}"
        );
        assert_eq!(
            environment.function("relay").unwrap().params,
            [expected],
            "{source}\n{diagnostics:#?}"
        );
        for owner in ["produce", "main"] {
            assert_eq!(
                environment.function(owner).unwrap().effects,
                ["fs"],
                "{source}\n{diagnostics:#?}"
            );
        }
        assert!(
            !diagnostics
                .iter()
                .any(|d| d.id == "type.mismatch" || d.id == "effect.missing_public"),
            "{source}\n{diagnostics:#?}"
        );
    }
}

#[test]
fn concrete_constructor_payload_does_not_recreate_rejected_callable_evidence() {
    for selected in ["bad", "good"] {
        let source = format!(
            "{DECLARATIONS}type Callbacks\n Callbacks(bad: fn() -> Int effects [net], good: fn() -> Int)\nend\nfn clean() -> Int\n 1\nend\nfn produce()\n match Callbacks({{bad: renamed}}.bad, clean)\n Callbacks(bad, good) => {selected}()\n end\nend\npub fn main() -> ()\n produce()\n ()\nend\n"
        );
        let (module, diagnostics) = analyze(&source);
        let environment = TypeEnvironment::from_module(&module);
        assert!(
            diagnostics
                .iter()
                .any(|d| d.id == "type.explicit_type_arguments"),
            "{source}\n{diagnostics:#?}"
        );
        assert_eq!(
            environment.function("produce").unwrap().return_type,
            if selected == "bad" {
                Type::Unknown
            } else {
                Type::int()
            },
            "{source}\n{diagnostics:#?}"
        );
        for owner in ["produce", "main"] {
            assert!(
                environment.function(owner).unwrap().effects.is_empty(),
                "{source}\n{diagnostics:#?}"
            );
        }
    }
}

#[test]
fn rejected_aggregate_payloads_rollback_completion_but_keep_later_instances() {
    for kind in ["list", "dict_value", "some", "pair_first"] {
        let value = aggregate(
            "begin\n evaluate()\n pin<Vec<Int>>(xs)\n {bad: renamed}.bad\n end",
            kind,
        );
        let source = format!(
            "{DECLARATIONS}fn pin<T>(value: T) -> ()\n ()\nend\nfn keep<T, effect E>(value: T) -> T effects [db]\n value\nend\npub fn kept = keep\nfn evaluate() -> () effects [fs]\n ()\nend\npub fn main() -> () effects [fs, db]\n let xs = []\n {value}\n kept<Vec<String>>(xs)\n let fixed: Vec<String> = xs\n ()\nend\n"
        );
        let (module, diagnostics) = analyze(&source);
        assert!(
            diagnostics
                .iter()
                .any(|d| d.id == "type.explicit_type_arguments"),
            "{source}\n{diagnostics:#?}"
        );
        assert!(
            !diagnostics
                .iter()
                .any(|d| d.id == "type.mismatch" || d.id == "effect.missing_public"),
            "{source}\n{diagnostics:#?}"
        );
        let environment = TypeEnvironment::from_module(&module);
        assert_eq!(
            environment.function("main").unwrap().effects,
            ["fs", "db"],
            "{source}"
        );
        let checked = facts(&module, "main");
        assert_eq!(checked.generic.len(), 1, "{source}");
        let instance = checked.generic.values().next().unwrap();
        assert_eq!(instance.target_name, "keep", "{source}");
        assert_eq!(instance.result, Type::vec(Type::string()), "{source}");
        assert!(checked.generic_values.is_empty(), "{source}");
        assert!(checked.row_calls.is_empty(), "{source}");
    }
}

#[test]
fn rejected_aggregates_do_not_publish_parameter_constraints_without_a_factory() {
    for kind in [
        "list",
        "dict_key",
        "dict_value",
        "some",
        "some_pipe",
        "pair_first",
        "pair_second",
    ] {
        for value in ["renamed", "{bad: renamed}.bad"] {
            for caller in ["none", "before", "after"] {
                let bad = aggregate(value, kind);
                let good = aggregate("\"valid\"", kind);
                let source = format!(
                    "{DECLARATIONS}fn relay(value) -> ()\n ()\nend\npub fn main() -> ()\n {} relay({bad})\n {} ()\nend\n",
                    if caller == "before" {
                        format!("relay({good})\n")
                    } else {
                        String::new()
                    },
                    if caller == "after" {
                        format!("relay({good})\n")
                    } else {
                        String::new()
                    },
                );
                let (module, diagnostics) = analyze(&source);
                assert!(
                    diagnostics
                        .iter()
                        .any(|d| d.id == "type.explicit_type_arguments"),
                    "{source}\n{diagnostics:#?}"
                );
                assert!(
                    !diagnostics
                        .iter()
                        .any(|d| d.id == "type.mismatch" || d.id == "effect.missing_public"),
                    "{source}\n{diagnostics:#?}"
                );
                let environment = TypeEnvironment::from_module(&module);
                let relay = &environment.function("relay").unwrap().params[0];
                if caller == "none" {
                    assert_eq!(relay, &Type::Unknown, "{source}");
                } else {
                    assert_eq!(relay.render(), aggregate_type(kind), "{source}");
                }
                let checked = facts(&module, "main");
                assert!(checked.generic.is_empty(), "{source}");
                assert!(checked.generic_values.is_empty(), "{source}");
                assert!(checked.row_calls.is_empty(), "{source}");
                assert!(
                    environment.function("main").unwrap().effects.is_empty(),
                    "{source}"
                );
            }
        }
    }
}

#[test]
fn direct_aggregate_constraints_keep_independent_members_without_admitting_the_call() {
    for (value, expected) in [
        ("[{bad: renamed}.bad, \"valid\"]", Type::vec(Type::string())),
        ("[\"valid\", {bad: renamed}.bad]", Type::vec(Type::string())),
        (
            "{1: {bad: renamed}.bad, 2: \"valid\"}",
            Type::dict(Type::int(), Type::string()),
        ),
        (
            "{1: \"valid\", 2: {bad: renamed}.bad}",
            Type::dict(Type::int(), Type::string()),
        ),
    ] {
        let source = format!(
            "{DECLARATIONS}fn relay(value) -> ()\n ()\nend\nfn consume<T, effect E>(value: T) -> () effects [net]\n ()\nend\npub fn main() -> ()\n relay({value})\n consume<{}>({value})\nend\n",
            expected.render()
        );
        let (module, diagnostics) = analyze(&source);
        let environment = TypeEnvironment::from_module(&module);
        assert_eq!(
            environment.function("relay").unwrap().params,
            [expected],
            "{source}\n{diagnostics:#?}"
        );
        assert!(facts(&module, "main").generic.is_empty(), "{source}");
        assert!(
            environment.function("main").unwrap().effects.is_empty(),
            "{source}"
        );
    }
}
