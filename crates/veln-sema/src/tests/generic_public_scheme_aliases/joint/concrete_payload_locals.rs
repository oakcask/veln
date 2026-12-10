use super::*;

const DECLARATIONS: &str = "fn original<T, U, effect E>() -> Int effects [net]\n 42\nend\npub fn renamed = original\ntype Callbacks\n Callbacks(bad: fn() -> Int effects [net], good: fn() -> Int effects [db])\nend\nfn clean() -> Int effects [db]\n 1\nend\nfn evaluate() -> ()\n fs::exists(fs::path(\"unused\"))\n ()\nend\n";

fn selected_body(transport: &str, selected: &str, evaluate: bool) -> String {
    let bad = if evaluate {
        "begin\n evaluate()\n {bad: renamed}.bad\n end"
    } else {
        "{bad: renamed}.bad"
    };
    let value = format!("Callbacks({bad}, clean)");
    match transport {
        "local" => format!(
            "let value = {value}\n match value\n Callbacks(bad, good) => {selected}()\n end"
        ),
        "annotated" => format!(
            "let value: Callbacks = {value}\n match value\n Callbacks(bad, good) => {selected}()\n end"
        ),
        "alias" => format!(
            "let value = {value}\n let alias = value\n match alias\n Callbacks(bad, good) => {selected}()\n end"
        ),
        "projection" => format!(
            "let value = {{payload: {value}, independent: 1}}\n let alias = value.payload\n match alias\n Callbacks(bad, good) => {selected}()\n end"
        ),
        "destructure" => {
            format!("let value = {value}\n let Callbacks(bad, good) = value\n {selected}()")
        }
        "match_alias" => format!(
            "let value = {value}\n match value\n copy => match copy\n Callbacks(bad, good) => {selected}()\n end\n end"
        ),
        "region" => format!(
            "let value = {value}\n match value\n Callbacks(bad, good) => begin\n let callback = {selected}\n callback()\n end\n end"
        ),
        _ => unreachable!(),
    }
}

#[test]
fn concrete_payload_locals_preserve_negative_facts_without_discarding_clean_effects() {
    for transport in [
        "local",
        "annotated",
        "alias",
        "projection",
        "destructure",
        "match_alias",
        "region",
    ] {
        for selected in ["bad", "good"] {
            for evaluation in [false, true] {
                let body = selected_body(transport, selected, evaluation);
                let source = format!(
                    "{DECLARATIONS}fn produce()\n {body}\nend\npub fn main() -> ()\n produce()\n ()\nend\n"
                );
                let (module, diagnostics) = analyze(&source);
                assert!(
                    diagnostics
                        .iter()
                        .any(|d| d.id == "type.explicit_type_arguments"),
                    "{source}\n{diagnostics:#?}"
                );
                let environment = TypeEnvironment::from_module(&module);
                let mut expected = Vec::new();
                if evaluation {
                    expected.push("fs".to_owned());
                }
                if selected == "good" {
                    expected.push("db".to_owned());
                }
                expected.sort();
                for owner in ["produce", "main"] {
                    let mut effects = environment.function(owner).unwrap().effects.clone();
                    effects.sort();
                    assert_eq!(
                        effects, expected,
                        "{transport}, {selected}, evaluation={evaluation}, {owner}\n{source}\n{diagnostics:#?}"
                    );
                }
                assert_eq!(
                    diagnostics
                        .iter()
                        .filter(|d| d.id == "effect.missing_public")
                        .count(),
                    expected.len(),
                    "{source}\n{diagnostics:#?}"
                );
                assert!(
                    diagnostics.iter().all(|d| [
                        "type.explicit_type_arguments",
                        "type.private_inference_incomplete",
                        "type.local_inference_incomplete",
                        "effect.missing_public"
                    ]
                    .contains(&d.id.as_str())),
                    "{source}\n{diagnostics:#?}"
                );
                assert!(facts(&module, "produce").generic.is_empty(), "{source}");
            }
        }
    }
}

#[test]
fn concrete_payload_rejection_keeps_later_accepted_explicit_instance() {
    for transport in [
        "local",
        "annotated",
        "alias",
        "projection",
        "destructure",
        "match_alias",
        "region",
    ] {
        let body = selected_body(transport, "bad", true);
        let source = format!(
            "{DECLARATIONS}fn produce()\n {body}\n renamed<Int, String>()\nend\npub fn main() -> () effects [fs, net]\n produce()\n ()\nend\n"
        );
        let (module, diagnostics) = analyze(&source);
        assert!(
            diagnostics
                .iter()
                .any(|d| d.id == "type.explicit_type_arguments"),
            "{source}\n{diagnostics:#?}"
        );
        assert!(
            diagnostics
                .iter()
                .all(|d| d.id == "type.explicit_type_arguments"),
            "{source}\n{diagnostics:#?}"
        );
        let environment = TypeEnvironment::from_module(&module);
        let mut effects = environment.function("produce").unwrap().effects.clone();
        effects.sort();
        assert_eq!(effects, ["fs", "net"], "{source}");
        assert_eq!(
            environment.function("produce").unwrap().return_type,
            Type::int(),
            "{source}"
        );
        let checked = facts(&module, "produce");
        assert_eq!(checked.generic.len(), 1, "{source}");
        assert_eq!(
            checked.generic.values().next().unwrap().target_name,
            "original",
            "{source}"
        );
        assert!(checked.generic_values.is_empty(), "{source}");
    }
}

#[test]
fn concrete_payload_local_argument_cannot_admit_an_enclosing_invocation() {
    for selected in ["bad", "good"] {
        let bound = if selected == "bad" { "net" } else { "db" };
        let source = format!(
            "{DECLARATIONS}fn consume<T, effect E>(callback: T) -> () effects [time]\n ()\nend\npub fn accept = consume\nfn produce() -> ()\n let value = Callbacks({{bad: renamed}}.bad, clean)\n match value\n Callbacks(bad, good) => accept<fn() -> Int effects [{bound}]>({selected})\n end\nend\npub fn main() -> ()\n produce()\nend\n"
        );
        let (module, diagnostics) = analyze(&source);
        let environment = TypeEnvironment::from_module(&module);
        let expected = if selected == "bad" {
            vec![]
        } else {
            vec!["time"]
        };
        assert_eq!(
            environment.function("produce").unwrap().effects,
            expected,
            "{source}\n{diagnostics:#?}"
        );
        let checked = facts(&module, "produce");
        assert_eq!(
            checked.generic.len(),
            usize::from(selected == "good"),
            "{source}"
        );
        assert!(
            diagnostics
                .iter()
                .any(|d| d.id == "type.explicit_type_arguments"),
            "{source}"
        );
    }
}

#[test]
fn concrete_payload_body_instances_follow_selected_value_not_whole_constructor() {
    for transport in [
        "local",
        "annotated",
        "alias",
        "projection",
        "destructure",
        "match_alias",
        "region",
    ] {
        for selected in ["bad", "good"] {
            for callee in ["consume", "accept", "local_accept"] {
                for evaluation in [false, true] {
                    for row_call in [false, true] {
                        let bound = if selected == "bad" { "net" } else { "db" };
                        let (parameter, effects, ordinary) = if row_call {
                            (
                                "fn() -> T effects [...E]",
                                "time, ...E".to_owned(),
                                "Int".to_owned(),
                            )
                        } else {
                            (
                                "T",
                                "time".to_owned(),
                                format!("fn() -> Int effects [{bound}]"),
                            )
                        };
                        let invoke = |name: &str| format!("{callee}<{ordinary}>({name})");
                        let body = selected_body(transport, selected, evaluation)
                            .replace(&format!("{selected}()"), &invoke(selected))
                            .replace("callback()", &invoke("callback"));
                        let source = format!(
                            "{DECLARATIONS}fn consume<T, effect E>(callback: {parameter}) -> () effects [{effects}]\n ()\nend\npub fn accept = consume\nfn produce() -> ()\n let local_accept = ((accept))\n {body}\nend\npub fn main() -> () effects [fs, db, time]\n produce()\nend\n"
                        );
                        let (module, diagnostics) = analyze(&source);
                        assert_eq!(
                            diagnostics
                                .iter()
                                .filter(|d| d.id == "type.explicit_type_arguments")
                                .count(),
                            1,
                            "{transport}/{selected}/{callee}/{evaluation}/{row_call}\n{source}\n{diagnostics:#?}"
                        );
                        assert!(
                            diagnostics
                                .iter()
                                .all(|d| d.id == "type.explicit_type_arguments"),
                            "{source}\n{diagnostics:#?}"
                        );
                        let checked = facts(&module, "produce");
                        assert_eq!(
                            checked.generic.len(),
                            usize::from(selected == "good"),
                            "{source}"
                        );
                        assert!(checked.row_calls.is_empty(), "{source}");
                        if let Some(instance) = checked.generic.values().next() {
                            assert_eq!(instance.target_name, "consume");
                            let Type::Function { effects, .. } = &instance.params[0] else {
                                panic!()
                            };
                            assert_eq!(effects, &["db"], "{source}");
                        }
                        let env = TypeEnvironment::from_module(&module);
                        let mut expected = Vec::new();
                        if selected == "good" {
                            expected.push("time");
                            if row_call {
                                expected.push("db");
                            }
                        }
                        if evaluation {
                            expected.push("fs");
                        }
                        expected.sort();
                        let mut actual = env.function("produce").unwrap().effects.clone();
                        actual.sort();
                        assert_eq!(actual, expected, "{source}");
                    }
                }
            }
        }
    }
}

#[test]
fn concrete_payload_body_rejection_rolls_back_completion_before_later_instance() {
    for callee in ["consume", "accept", "local_accept"] {
        let source = format!(
            "{DECLARATIONS}fn consume<T, effect E>(callback: fn() -> Int effects [net], xs: Vec<T>) -> () effects [time]\n ()\nend\npub fn accept = consume\nfn keep<T, effect E>(xs: Vec<T>) -> Vec<T>\n xs\nend\npub fn kept = keep\nfn produce() -> ()\n let local_accept = accept\n let xs = []\n let value = Callbacks(begin\n evaluate()\n {{bad: renamed}}.bad\n end, clean)\n match value\n Callbacks(bad, good) => {callee}<Int>(bad, xs)\n end\n kept<String>(xs)\n let fixed: Vec<String> = xs\n renamed<Int, String>()\n ()\nend\npub fn main() -> () effects [fs, net]\n produce()\nend\n"
        );
        let (module, diagnostics) = analyze(&source);
        assert_eq!(diagnostics.len(), 1, "{source}\n{diagnostics:#?}");
        assert_eq!(diagnostics[0].id, "type.explicit_type_arguments");
        let checked = facts(&module, "produce");
        assert_eq!(checked.generic.len(), 2, "{source}");
        assert!(!checked.generic.values().any(|i| i.target_name == "consume"));
        let keep = checked
            .generic
            .values()
            .find(|i| i.target_name == "keep")
            .unwrap();
        assert_eq!(keep.params.as_slice(), &[Type::vec(Type::string())]);
        assert!(
            checked
                .generic
                .values()
                .any(|i| i.target_name == "original")
        );
        let env = TypeEnvironment::from_module(&module);
        let mut effects = env.function("produce").unwrap().effects.clone();
        effects.sort();
        assert_eq!(effects, ["fs", "net"]);
    }
}
