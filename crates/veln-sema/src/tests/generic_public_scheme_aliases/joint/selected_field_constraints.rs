use super::*;

fn projection_source(
    transport: &str,
    field: &str,
    valid: bool,
    local: bool,
    reverse: bool,
) -> String {
    let callee = if local { "local" } else { "renamed" };
    let argument = if valid { "String" } else { "Missing" };
    let producer = format!("{callee}<Int, {argument}>(42)");
    let record = if reverse {
        format!("{{bad: {producer}, good: \"independent\"}}")
    } else {
        format!("{{good: \"independent\", bad: {producer}}}")
    };
    let (helper, setup, value) = match transport {
        "literal" => (String::new(), String::new(), format!("{record}.{field}")),
        "record" => (
            String::new(),
            format!(" let record = {record}\n"),
            format!("record.{field}"),
        ),
        "selected" => (
            String::new(),
            format!(" let record = {record}\n let selected = record.{field}\n"),
            "selected".into(),
        ),
        "private_return" | "private_return_local" => {
            let body = if transport == "private_return_local" {
                format!("let record = {record}\n record.{field}")
            } else {
                format!("{record}.{field}")
            };
            (
                format!("fn produce()\n let local = renamed\n {body}\nend\n"),
                String::new(),
                "produce()".into(),
            )
        }
        _ => unreachable!(),
    };
    format!(
        "fn original<T, U, effect E>(value: T) -> T\n value\nend\n\
         pub fn renamed = original\nfn relay(value) -> ()\n ()\nend\n\
         {helper}pub fn main() -> ()\n let local = renamed\n{setup} relay({value})\nend\n"
    )
}

fn assert_projection_constraints(field: &str, valid: bool) {
    for (local, reverse) in [(false, false), (false, true), (true, false), (true, true)] {
        for transport in [
            "literal",
            "record",
            "selected",
            "private_return",
            "private_return_local",
        ] {
            let source = projection_source(transport, field, valid, local, reverse);
            let (module, diagnostics) = analyze(&source);
            let environment = TypeEnvironment::from_module(&module);
            let contributes = valid || field == "good";
            let expected = if field == "good" {
                Type::string()
            } else if valid {
                Type::int()
            } else {
                Type::Unknown
            };
            // There is deliberately no independent relay call supplying context.
            assert_eq!(
                environment.function("relay").unwrap().params.as_slice(),
                std::slice::from_ref(&expected),
                "{source}\n{diagnostics:#?}"
            );
            assert_eq!(
                diagnostics
                    .iter()
                    .filter(|d| d.id == "name.unresolved")
                    .count(),
                usize::from(!valid),
                "{source}\n{diagnostics:#?}"
            );
            assert_eq!(
                diagnostics
                    .iter()
                    .any(|d| d.id == "type.private_inference_incomplete"),
                !contributes,
                "{source}\n{diagnostics:#?}"
            );
            if !contributes {
                let parameter_offset = source.find("fn relay(value)").unwrap() + "fn relay(".len();
                assert!(
                    diagnostics.iter().any(|d| {
                        d.id == "type.private_inference_incomplete"
                            && d.span
                                .as_ref()
                                .is_some_and(|span| span.start.offset == parameter_offset)
                    }),
                    "{source}\n{diagnostics:#?}"
                );
            }
            assert!(
                diagnostics.iter().all(|d| d.id == "name.unresolved"
                    || (!contributes
                        && [
                            "type.private_inference_incomplete",
                            "type.local_inference_incomplete"
                        ]
                        .contains(&d.id.as_str()))),
                "{source}\n{diagnostics:#?}"
            );
            let owner = if transport.starts_with("private_return") {
                "produce"
            } else {
                "main"
            };
            let checked = facts(&module, owner);
            assert_eq!(checked.generic.len(), usize::from(valid), "{source}");
            assert!(checked.generic_values.is_empty(), "{source}");
            assert!(checked.row_calls.is_empty(), "{source}");
            if valid {
                let instance = checked.generic.values().next().unwrap();
                assert_eq!(instance.result, Type::int(), "{source}");
                assert_eq!(instance.params, [Type::int()], "{source}");
            }
            if owner == "produce" {
                assert_eq!(
                    environment.function("produce").unwrap().return_type,
                    expected,
                    "{source}"
                );
                assert!(facts(&module, "main").generic.is_empty(), "{source}");
            }
        }
    }
}

#[test]
fn independent_selected_field_alone_fixes_private_parameter() {
    assert_projection_constraints("good", false);
}

#[test]
fn rejected_selected_field_alone_cannot_fix_private_parameter() {
    assert_projection_constraints("bad", false);
}

#[test]
fn admitted_record_fields_publish_their_own_constraints_and_instance() {
    assert_projection_constraints("good", true);
    assert_projection_constraints("bad", true);
}

#[test]
fn eligible_projection_does_not_admit_the_containing_joint_invocation() {
    for local in [false, true] {
        let callee = if local { "local" } else { "renamed" };
        let source = format!(
            "fn original<T, U, effect E>(value: T) -> T\n value\nend\n\
             pub fn renamed = original\nfn relay(value) -> ()\n ()\nend\n\
             pub fn main() -> ()\n let local = renamed\n\
             let record = {{good: \"independent\", bad: {callee}<Int, Missing>(42)}}\n\
             relay(record.good)\n {callee}<String, String>({{good: \"independent\", bad: {callee}<Int, Missing>(42)}}.good)\n\
             {callee}<String, String>(\"admitted\")\n ()\nend\n"
        );
        let (module, diagnostics) = analyze(&source);
        assert_eq!(diagnostics.len(), 2, "{source}\n{diagnostics:#?}");
        assert!(diagnostics.iter().all(|d| d.id == "name.unresolved"));
        let environment = TypeEnvironment::from_module(&module);
        assert_eq!(
            environment.function("relay").unwrap().params.as_slice(),
            &[Type::string()]
        );
        let checked = facts(&module, "main");
        assert_eq!(checked.generic.len(), 1, "{source}");
        assert!(checked.generic_values.is_empty(), "{source}");
        assert!(checked.row_calls.is_empty(), "{source}");
        assert_eq!(
            checked.generic.values().next().unwrap().result,
            Type::string()
        );
    }
}

#[test]
fn selected_field_needs_its_own_admission_not_just_clean_diagnostic_provenance() {
    for body in [
        "relay({good: \"independent\", bad: renamed}.bad)",
        "let record = {good: \"independent\", bad: renamed}\n relay(record.bad)",
        "let record = {good: \"independent\", bad: renamed}\n let selected = record.bad\n relay(selected)",
    ] {
        let source = format!(
            "fn original<T, U, effect E>() -> Int\n 42\nend\npub fn renamed = original\n\
                  fn relay(value) -> ()\n ()\nend\npub fn main() -> ()\n\
                  {body}\nend\n"
        );
        let (module, diagnostics) = analyze(&source);
        let environment = TypeEnvironment::from_module(&module);
        assert_eq!(
            environment.function("relay").unwrap().params.as_slice(),
            &[Type::Unknown],
            "{diagnostics:#?}"
        );
        assert!(
            diagnostics
                .iter()
                .any(|d| d.id == "type.private_inference_incomplete")
        );
        assert!(facts(&module, "main").generic.is_empty());
        assert!(facts(&module, "main").generic_values.is_empty());
    }
}

#[test]
fn bare_joint_value_rejection_preserves_independent_fields_through_local_patterns() {
    for (setup, selected) in [
        ("", "{good: \"independent\", bad: renamed}.good"),
        (
            "let record = {good: \"independent\", bad: renamed}\n",
            "record.good",
        ),
        (
            "let record = {good: \"independent\", bad: renamed}\n let selected = record.good\n",
            "selected",
        ),
        (
            "let {good: selected} = {good: \"independent\", bad: renamed}\n",
            "selected",
        ),
    ] {
        let source = format!(
            "fn original<T, U, effect E>() -> Int\n 42\nend\npub fn renamed = original\n\
            fn relay(value) -> ()\n ()\nend\npub fn main() -> ()\n {setup} relay({selected})\nend\n"
        );
        let (module, diagnostics) = analyze(&source);
        let environment = TypeEnvironment::from_module(&module);
        assert_eq!(
            environment.function("relay").unwrap().params.as_slice(),
            &[Type::string()],
            "{source}\n{diagnostics:#?}"
        );
        assert!(
            !diagnostics
                .iter()
                .any(|d| d.id == "type.private_inference_incomplete"),
            "{source}\n{diagnostics:#?}"
        );
        assert!(facts(&module, "main").generic.is_empty());
        assert!(facts(&module, "main").generic_values.is_empty());
    }
}

#[test]
fn rejected_bare_joint_field_cannot_publish_through_patterns_or_private_returns() {
    for body in [
        "{good: \"independent\", bad: renamed}.bad",
        "let record = {good: \"independent\", bad: renamed}\n record.bad",
        "let record = {good: \"independent\", bad: renamed}\n let selected = record.bad\n selected",
        "let {bad: selected} = {good: \"independent\", bad: renamed}\n selected",
        "let record = {good: \"independent\", bad: renamed}\n let selected = record.bad\n selected()",
        "let record = {good: \"independent\", bad: renamed}\n record.bad()",
        "match {good: \"independent\", bad: renamed}\n {bad: selected} => selected\n end",
    ] {
        let source = format!(
            "fn original<T, U, effect E>() -> Int\n 42\nend\npub fn renamed = original\n\
            fn produce()\n {body}\nend\nfn relay(value) -> ()\n ()\nend\npub fn main() -> ()\n relay(produce())\nend\n"
        );
        let (module, diagnostics) = analyze(&source);
        let environment = TypeEnvironment::from_module(&module);
        assert_eq!(
            environment.function("relay").unwrap().params.as_slice(),
            &[Type::Unknown],
            "{source}\n{diagnostics:#?}"
        );
        assert_eq!(
            environment.function("produce").unwrap().return_type,
            Type::Unknown,
            "{source}\n{diagnostics:#?}"
        );
        assert!(facts(&module, "produce").generic.is_empty());
        assert!(facts(&module, "produce").generic_values.is_empty());
    }
}

fn wrapped_selection(value: &str, wrapper: &str) -> String {
    match wrapper {
        "direct" => value.into(),
        "begin" => format!("begin\n {value}\n end"),
        "if" => format!("if true\n {value}\n else\n {value}\n end"),
        "match" => format!("match true\n true => {value}\n false => {value}\n end"),
        _ => unreachable!(),
    }
}

#[test]
fn selected_value_provenance_survives_private_return_transport_matrix() {
    for rejected in ["bare", "explicit"] {
        let producer = if rejected == "bare" {
            "renamed"
        } else {
            "renamed<Int, Missing>()"
        };
        for field in ["bad", "good"] {
            let record = format!("{{bad: {producer}, good: \"independent\"}}");
            for transport in ["projection", "record", "selected", "pattern"] {
                let (setup, selected) = match transport {
                    "projection" => (String::new(), format!("{record}.{field}")),
                    "record" => (
                        format!("let record = {record}\n"),
                        format!("record.{field}"),
                    ),
                    "selected" => (
                        format!("let selected = {record}.{field}\n"),
                        "selected".into(),
                    ),
                    "pattern" => (
                        format!("let {{{field}: selected}} = {record}\n"),
                        "selected".into(),
                    ),
                    _ => unreachable!(),
                };
                for wrapper in ["direct", "begin", "if", "match"] {
                    for caller in ["none", "before", "after"] {
                        let calls = match caller {
                            "none" => "relay(produce())",
                            "before" => "relay(\"valid\")\n relay(produce())",
                            "after" => "relay(produce())\n relay(\"valid\")",
                            _ => unreachable!(),
                        };
                        let source = format!(
                            "fn original<T, U, effect E>() -> Int effects [net]\n 42\nend\n\
                             pub fn renamed = original\nfn produce()\n {setup} {}\nend\n\
                             fn relay(value) -> ()\n ()\nend\npub fn main() -> ()\n {calls}\nend\n",
                            wrapped_selection(&selected, wrapper)
                        );
                        let (module, diagnostics) = analyze(&source);
                        let environment = TypeEnvironment::from_module(&module);
                        let contributes = field == "good";
                        let expected = if contributes || caller != "none" {
                            Type::string()
                        } else {
                            Type::Unknown
                        };
                        assert_eq!(
                            environment.function("relay").unwrap().params.as_slice(),
                            std::slice::from_ref(&expected),
                            "{source}\n{diagnostics:#?}"
                        );
                        let returned = &environment.function("produce").unwrap().return_type;
                        if contributes || caller == "none" {
                            assert_eq!(returned, &expected, "{source}\n{diagnostics:#?}");
                        } else {
                            assert!(
                                returned == &Type::Unknown || returned == &Type::string(),
                                "{source}\n{diagnostics:#?}"
                            );
                        }
                        assert!(
                            !diagnostics.iter().any(|d| d.id == "type.mismatch"),
                            "{source}\n{diagnostics:#?}"
                        );
                        assert!(
                            diagnostics.iter().any(|d| if rejected == "explicit" {
                                d.id == "name.unresolved"
                            } else {
                                d.id == "type.explicit_type_arguments"
                            }),
                            "{source}\n{diagnostics:#?}"
                        );
                        for owner in ["produce", "main"] {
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
fn clean_tail_and_mixed_join_remain_independent_of_rejected_selected_values() {
    for rejected in ["renamed", "renamed<Int, Missing>()"] {
        for wrapper in ["begin", "if", "match"] {
            for reverse in [false, true] {
                let bad = format!("{{bad: {rejected}}}.bad");
                let (first, second) = if reverse {
                    ("\"independent\"", bad.as_str())
                } else {
                    (bad.as_str(), "\"independent\"")
                };
                let mixed = match wrapper {
                    "begin" => format!("begin\n {bad}\n \"independent\"\n end"),
                    "if" => format!("if true\n {first}\n else\n {second}\n end"),
                    "match" => format!("match true\n true => {first}\n false => {second}\n end"),
                    _ => unreachable!(),
                };
                let source = format!(
                    "fn original<T, U, effect E>() -> Int effects [net]\n 42\nend\npub fn renamed = original\n\
                     fn produce()\n {mixed}\nend\nfn relay(value) -> ()\n ()\nend\npub fn main() -> ()\n relay(produce())\nend\n"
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
                assert!(
                    !diagnostics.iter().any(|d| [
                        "type.mismatch",
                        "type.private_inference_incomplete"
                    ]
                    .contains(&d.id.as_str())),
                    "{source}\n{diagnostics:#?}"
                );
                assert!(facts(&module, "produce").generic.is_empty());
                assert!(facts(&module, "produce").generic_values.is_empty());
                assert!(facts(&module, "produce").row_calls.is_empty());
                assert!(environment.function("produce").unwrap().effects.is_empty());
            }
        }
    }
}

#[test]
fn selecting_after_block_or_join_keeps_independent_record_fields() {
    for rejected in ["renamed", "renamed<Int, Missing>()"] {
        for wrapper in ["direct", "begin", "if", "match"] {
            for field in ["good", "bad"] {
                let record = format!("{{good: \"independent\", bad: {rejected}}}");
                let value = wrapped_selection(&record, wrapper);
                let source = format!(
                    "fn original<T, U, effect E>() -> Int effects [net]\n 42\nend\npub fn renamed = original\n\
                     fn produce()\n let record = {value}\n record.{field}\nend\n\
                     fn relay(value) -> ()\n ()\nend\npub fn main() -> ()\n relay(produce())\nend\n"
                );
                let (module, diagnostics) = analyze(&source);
                let environment = TypeEnvironment::from_module(&module);
                let expected = if field == "good" {
                    Type::string()
                } else {
                    Type::Unknown
                };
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
                assert!(
                    !diagnostics.iter().any(|d| d.id == "type.mismatch"),
                    "{source}\n{diagnostics:#?}"
                );
                if field == "good" {
                    let original_id = if rejected == "renamed" {
                        "type.explicit_type_arguments"
                    } else {
                        "name.unresolved"
                    };
                    assert_eq!(
                        diagnostics.len(),
                        if ["if", "match"].contains(&wrapper) {
                            2
                        } else {
                            1
                        },
                        "{source}\n{diagnostics:#?}"
                    );
                    assert!(
                        diagnostics.iter().all(|d| d.id == original_id),
                        "{source}\n{diagnostics:#?}"
                    );
                }
                assert!(facts(&module, "produce").generic.is_empty());
                assert!(facts(&module, "produce").generic_values.is_empty());
                assert!(environment.function("produce").unwrap().effects.is_empty());
            }
        }
    }
}

#[test]
fn clean_field_after_join_retains_its_constraint_with_independent_caller_context() {
    for rejected in ["renamed", "renamed<Int, Missing>()"] {
        for wrapper in ["direct", "begin", "if", "match"] {
            let record = wrapped_selection(
                &format!("{{good: \"independent\", bad: {rejected}}}"),
                wrapper,
            );
            for reverse in [false, true] {
                let calls = if reverse {
                    "relay(\"valid\")\n relay(produce())"
                } else {
                    "relay(produce())\n relay(\"valid\")"
                };
                let source = format!(
                    "fn original<T, U, effect E>() -> Int effects [net]\n 42\nend\npub fn renamed = original\n\
                     fn produce()\n let record = {record}\n record.good\nend\n\
                     fn relay(value) -> ()\n ()\nend\npub fn main() -> ()\n {calls}\nend\n"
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
                assert_eq!(
                    diagnostics.len(),
                    if ["if", "match"].contains(&wrapper) {
                        2
                    } else {
                        1
                    },
                    "{source}\n{diagnostics:#?}"
                );
                assert!(
                    diagnostics.iter().all(|d| d.id
                        == if rejected == "renamed" {
                            "type.explicit_type_arguments"
                        } else {
                            "name.unresolved"
                        }),
                    "{source}\n{diagnostics:#?}"
                );
                for owner in ["produce", "main"] {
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

#[test]
fn transported_selection_evidence_does_not_admit_a_joint_invocation_or_its_completion() {
    for wrapper in ["direct", "begin", "if", "match"] {
        for field in ["good", "bad"] {
            for after_join in [false, true] {
                let selected = if after_join {
                    format!(
                        "(begin\n let record = {}\n record\n end).{field}",
                        wrapped_selection("{good: argument(), bad: renamed}", wrapper)
                    )
                } else {
                    wrapped_selection(
                        &format!("{{good: argument(), bad: renamed}}.{field}"),
                        wrapper,
                    )
                };
                let source = format!(
                    "fn original<T, U, effect E>() -> String\n \"recovery\"\nend\npub fn renamed = original\n\
                 fn argument() -> String effects [fs]\n \"independent\"\nend\n\
                 fn consume<T, effect E>(xs: Vec<T>, value: String) -> () effects [net]\n ()\nend\npub fn sink = consume\n\
                 fn keep<T, effect E>(xs: Vec<T>) -> ()\n ()\nend\npub fn kept = keep\n\
                 fn wrapper() -> ()\n let xs = []\n sink<Int>(xs, {selected})\n kept<String>(xs)\n let fixed: Vec<String> = xs\n ()\nend\n\
                 pub fn main() -> () effects [fs]\n wrapper()\nend\n"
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
                        .any(|d| d.id == "type.mismatch" && d.message.contains("Vec")),
                    "{source}\n{diagnostics:#?}"
                );
                let environment = TypeEnvironment::from_module(&module);
                assert_eq!(
                    environment.function("wrapper").unwrap().effects,
                    ["fs"],
                    "{source}\n{diagnostics:#?}"
                );
                let checked = facts(&module, "wrapper");
                assert_eq!(checked.generic.len(), 1, "{source}\n{diagnostics:#?}");
                let instance = checked.generic.values().next().unwrap();
                assert_eq!(instance.target_name, "keep", "{source}");
                assert_eq!(instance.params, [Type::vec(Type::string())], "{source}");
                assert!(checked.generic_values.is_empty(), "{source}");
                assert!(checked.row_calls.is_empty(), "{source}");
            }
        }
    }
}
