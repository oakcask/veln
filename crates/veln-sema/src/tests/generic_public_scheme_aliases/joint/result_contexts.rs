use super::*;
use veln_diagnostics::JsonValue;

#[test]
fn joint_non_tail_calls_discard_results_without_a_return_constraint() {
    for binders in ["<T, effect E>", "<T>"] {
        for callee in ["identity", "exported", "local"] {
            for reverse in [false, true] {
                let calls = [
                    format!(" {callee}<Int>(42)\n"),
                    format!(" {callee}<String>(\"discarded\")\n"),
                ];
                let calls = if reverse {
                    [&calls[1], &calls[0]]
                } else {
                    [&calls[0], &calls[1]]
                };
                let (module, diagnostics) = analyze(&format!(
                    "fn identity{binders}(x: T) -> T\n x\nend\npub fn exported = chained\npub fn chained = identity\n\
                     fn caller() -> ()\n let local = ((exported))\n{}{} ()\nend\n",
                    calls[0], calls[1]
                ));
                assert!(
                    diagnostics.is_empty(),
                    "{binders}/{callee}/{reverse}: {diagnostics:#?}"
                );
                let checked = facts(&module, "caller");
                let records_instances = binders.contains("effect") || callee == "local";
                assert_eq!(checked.generic.len(), if records_instances { 2 } else { 0 });
                if records_instances {
                    let mut results = checked
                        .generic
                        .values()
                        .map(|instance| {
                            assert_eq!(instance.target_name, "identity");
                            assert_eq!(
                                instance.params.as_slice(),
                                std::slice::from_ref(&instance.result)
                            );
                            instance.result.render()
                        })
                        .collect::<Vec<_>>();
                    results.sort();
                    assert_eq!(results, ["Int", "String"]);
                }
                assert!(checked.row_calls.is_empty());
                assert!(
                    TypeEnvironment::from_module(&module)
                        .function("caller")
                        .unwrap()
                        .effects
                        .is_empty()
                );
                let lowered = lower_checked_surface_module(&module);
                assert!(lowered.diagnostics.is_empty(), "{:#?}", lowered.diagnostics);
                assert!(lowered.core.is_some());
                assert!(lowered.ir.is_some());
            }
        }
    }
}

#[test]
fn joint_non_tail_calls_keep_selected_rows_and_private_wrapper_invocation_effects() {
    for callee in ["apply", "chained", "local"] {
        let (module, diagnostics) = analyze(&format!(
            "{APPLY}{CALLBACKS}fn wrapper() -> ()\n let local = chained\n\
             {callee}<Int, String>(text, 42)\n {callee}<String, Int>(count, \"discarded\")\n ()\nend\n\
             pub fn caller() -> ()\n wrapper()\nend\n"
        ));
        assert_eq!(diagnostics.len(), 1, "{callee}: {diagnostics:#?}");
        assert_eq!(diagnostics[0].id, "effect.missing_public");
        assert!(diagnostics[0].message.contains("`stdio`"));
        let env = TypeEnvironment::from_module(&module);
        assert_eq!(env.function("wrapper").unwrap().effects, ["stdio"]);
        assert_eq!(env.function("wrapper").unwrap().return_type, Type::unit());
        let checked = facts(&module, "wrapper");
        assert_eq!(checked.generic.len(), 2);
        for instance in checked.generic.values() {
            assert_eq!(instance.target_name, "apply");
            let Type::Function {
                params,
                return_type,
                effects,
                ..
            } = &instance.params[0]
            else {
                panic!()
            };
            assert_eq!(params, &[instance.params[1].clone()]);
            assert_eq!(return_type.as_ref(), &instance.result);
            assert_eq!(
                effects,
                &if instance.result == Type::int() {
                    vec!["stdio".to_owned()]
                } else {
                    vec![]
                }
            );
        }
    }
}

const RESULT_CALL: &str =
    "call<Int>(noisy, begin\n argument()\n let alias = xs\n identity<Vec<Int>>(alias)\n end)";
const RESULT_SETUP: &str = "fn noisy(x: Int) -> Int effects [stdio]\n x\nend\n\
    fn quiet(x: String) -> Int\n 42\nend\n\
    fn argument() -> () effects [fs]\n ()\nend\n\
    fn identity<T>(x: T) -> T\n x\nend\n\
    fn choose<T, effect E>(f: fn(T) -> Int effects [...E], xs: Vec<T>) -> Int effects [...E]\n 42\nend\n\
    pub fn exported = choose\npub fn chained = exported\n\
    fn consume(x: String) -> ()\n ()\nend\n";

#[test]
fn joint_real_result_contexts_still_reject_and_roll_back_instances_effects_and_completion() {
    for callee in ["choose", "chained", "local"] {
        for rejected in [
            format!("let bad: String = {RESULT_CALL}"),
            format!("consume({RESULT_CALL})"),
            format!("let bad: String = begin\n {RESULT_CALL}\n end"),
        ] {
            let rejected = rejected.replace("call<Int>", &format!("{callee}<Int>"));
            let (module, diagnostics) = analyze(&format!(
                "{RESULT_SETUP}fn wrapper() -> ()\n let local = chained\n let xs = []\n {rejected}\n\
                 {callee}<String>(quiet, xs)\n let fixed: Vec<String> = xs\n ()\nend\n\
                 pub fn caller() -> ()\n wrapper()\nend\n"
            ));
            assert_eq!(
                diagnostics.len(),
                2,
                "{callee}/{rejected}: {diagnostics:#?}"
            );
            assert!(
                diagnostics.iter().any(|d| d.id == "type.mismatch"
                    && json_string_field_is(&d.details, "constraint", "call_result")),
                "{diagnostics:#?}"
            );
            assert!(
                diagnostics
                    .iter()
                    .any(|d| d.id == "effect.missing_public" && d.message.contains("`fs`")),
                "{diagnostics:#?}"
            );
            assert_eq!(
                TypeEnvironment::from_module(&module)
                    .function("wrapper")
                    .unwrap()
                    .effects,
                ["fs"]
            );
            let checked = facts(&module, "wrapper");
            assert_eq!(checked.generic.len(), 1);
            let instance = checked.generic.values().next().unwrap();
            assert_eq!(instance.target_name, "choose");
            assert_eq!(instance.params[1], Type::vec(Type::string()));
            assert_eq!(instance.result, Type::int());
        }
    }
}

#[test]
fn joint_tail_result_mismatch_keeps_argument_effects_but_no_invocation_instance() {
    for callee in ["choose", "chained", "local"] {
        let call = RESULT_CALL.replace("call<Int>", &format!("{callee}<Int>"));
        let (module, diagnostics) = analyze(&format!(
            "{RESULT_SETUP}fn wrapper() -> String\n let local = chained\n let xs = []\n {call}\nend\n\
             pub fn caller() -> String\n wrapper()\nend\n"
        ));
        assert_eq!(diagnostics.len(), 3, "{callee}: {diagnostics:#?}");
        assert!(
            diagnostics
                .iter()
                .any(|d| d.id == "type.local_inference_incomplete")
        );
        assert!(
            diagnostics.iter().any(|d| d.id == "type.mismatch"
                && json_string_field_is(&d.details, "constraint", "call_result")
                && json_string_field_is(&d.details, "expected_type_source", "declared_return")),
            "{diagnostics:#?}"
        );
        assert!(
            diagnostics
                .iter()
                .any(|d| d.id == "effect.missing_public" && d.message.contains("`fs`"))
        );
        assert_eq!(
            TypeEnvironment::from_module(&module)
                .function("wrapper")
                .unwrap()
                .effects,
            ["fs"]
        );
        assert!(facts(&module, "wrapper").generic.is_empty());
    }
}

// Parameter context is independent of the consumer's admission and effects.
// Blocks exercise lexical-region traversal; bare/parenthesized calls exercise
// the expression collector. Neither may re-admit a rejected inner instance.
#[test]
fn joint_rejected_consumers_keep_known_parameter_contexts() {
    for callee in ["identity", "chained", "local"] {
        for consumer_effects in ["", " effects [fs]"] {
            for shape in ["bare", "parenthesized", "block"] {
                for argument in ["42", "argument()"] {
                    for accepted in [false, true] {
                        let call = format!("{callee}<Int>({argument})");
                        let wrapped = wrap_argument(&call, shape);
                        let source = format!(
                            "fn identity<T, effect E>(x: T) -> T effects [stdio]\n x\nend\n\
                             pub fn exported = identity\npub fn chained = exported\n\
                             fn argument() -> Int effects [fs]\n 42\nend\n\
                             fn consume(x: {}) -> (){consumer_effects}\n ()\nend\n\
                             fn wrapper() -> ()\n let local = ((chained))\n consume({wrapped})\n ()\nend\n\
                             pub fn caller() -> ()\n wrapper()\nend\n",
                            if accepted { "Int" } else { "String" }
                        );
                        let (module, diagnostics) = analyze(&source);
                        let mut expected_effects = Vec::new();
                        if argument == "argument()" || (accepted && !consumer_effects.is_empty()) {
                            expected_effects.push("fs");
                        }
                        if accepted {
                            expected_effects.push("stdio");
                        }
                        let mut effects = TypeEnvironment::from_module(&module)
                            .function("wrapper")
                            .unwrap()
                            .effects
                            .clone();
                        effects.sort();
                        assert_eq!(effects, expected_effects, "{source}\n{diagnostics:#?}");
                        assert_eq!(
                            diagnostics.len(),
                            expected_effects.len() + usize::from(!accepted),
                            "{diagnostics:#?}"
                        );
                        let checked = facts(&module, "wrapper");
                        assert_eq!(checked.generic.len(), usize::from(accepted));
                        if accepted {
                            let instance = checked.generic.values().next().unwrap();
                            assert_eq!(instance.target_name, "identity");
                            assert_eq!(instance.result, Type::int());
                        } else {
                            assert_parameter_result_rejection(
                                &source,
                                if shape == "parenthesized" {
                                    &wrapped
                                } else {
                                    &call
                                },
                                &diagnostics,
                            );
                        }
                    }
                }
            }
        }
    }
}

#[test]
fn joint_rejected_consumers_do_not_commit_rows_or_local_completion() {
    for callee in ["choose", "chained", "local"] {
        for consumer_effects in ["", " effects [fs]"] {
            for shape in ["bare", "parenthesized", "block"] {
                for argument_effects in [false, true] {
                    let call = RESULT_CALL.replace("call<Int>", &format!("{callee}<Int>"));
                    let call = if argument_effects {
                        call
                    } else {
                        call.replace(" argument()\n", "")
                    };
                    let wrapped = wrap_argument(&call, shape);
                    let setup = RESULT_SETUP.replace(
                        "fn consume(x: String) -> ()",
                        &format!("fn consume(x: String) -> (){consumer_effects}"),
                    );
                    let source = format!(
                        "{setup}fn wrapper() -> ()\n let local = chained\n let xs = []\n consume({wrapped})\n\
                         {callee}<String>(quiet, xs)\n let fixed: Vec<String> = xs\n ()\nend\n\
                         pub fn caller() -> ()\n wrapper()\nend\n"
                    );
                    let (module, diagnostics) = analyze(&source);
                    assert_eq!(
                        diagnostics.len(),
                        1 + usize::from(argument_effects),
                        "{source}\n{diagnostics:#?}"
                    );
                    assert_parameter_result_rejection(
                        &source,
                        if shape == "parenthesized" {
                            &wrapped
                        } else {
                            &call
                        },
                        &diagnostics,
                    );
                    assert_eq!(
                        TypeEnvironment::from_module(&module)
                            .function("wrapper")
                            .unwrap()
                            .effects,
                        if argument_effects { vec!["fs"] } else { vec![] }
                    );
                    let checked = facts(&module, "wrapper");
                    assert_eq!(checked.generic.len(), 1);
                    let instance = checked.generic.values().next().unwrap();
                    assert_eq!(instance.target_name, "choose");
                    assert_eq!(instance.params[1], Type::vec(Type::string()));
                    assert!(checked.row_calls.is_empty());
                }
            }
        }
    }
}

#[test]
fn joint_accepted_consumers_keep_inferred_rows_and_invocation_effects() {
    for callee in ["choose", "chained", "local"] {
        for consumer_effects in ["", " effects [fs]"] {
            for shape in ["bare", "parenthesized", "block"] {
                let call = format!("{callee}<Int>(noisy, [])");
                let wrapped = wrap_argument(&call, shape);
                let setup = RESULT_SETUP.replace(
                    "fn consume(x: String) -> ()",
                    &format!("fn consume(x: Int) -> (){consumer_effects}"),
                );
                let (module, diagnostics) = analyze(&format!(
                    "{setup}fn wrapper() -> ()\n let local = chained\n consume({wrapped})\n ()\nend\n\
                     pub fn caller() -> ()\n wrapper()\nend\n"
                ));
                let mut effects = TypeEnvironment::from_module(&module)
                    .function("wrapper")
                    .unwrap()
                    .effects
                    .clone();
                effects.sort();
                assert_eq!(
                    effects,
                    if consumer_effects.is_empty() {
                        vec!["stdio"]
                    } else {
                        vec!["fs", "stdio"]
                    }
                );
                assert_eq!(diagnostics.len(), effects.len(), "{diagnostics:#?}");
                assert!(diagnostics.iter().all(|d| d.id == "effect.missing_public"));
                let checked = facts(&module, "wrapper");
                assert_eq!(checked.generic.len(), 1);
                let instance = checked.generic.values().next().unwrap();
                assert_eq!(instance.target_name, "choose");
                assert_eq!(instance.params[1], Type::vec(Type::int()));
                assert_eq!(instance.result, Type::int());
            }
        }
    }
}

#[test]
fn rejected_row_consumers_keep_only_independent_parameter_structure() {
    for (parameters, arguments) in [("", ""), ("", ", 1"), (", y: Int", "")] {
        for shape in ["bare", "parenthesized", "block"] {
            let call = "chained<Int>(42)";
            let wrapped = wrap_argument(call, shape);
            let (module, diagnostics) = analyze(&format!(
                "fn identity<T, effect E>(x: T) -> T effects [time]\n x\nend\n\
             pub fn chained = identity\n\
             fn callback() -> Int effects [net]\n 42\nend\n\
             fn transport<T, effect E>(f: fn() -> T effects [...E]) -> fn() -> T effects [...E] effects [stdio]\n f\nend\n\
             pub fn carried = transport\n\
             fn consume<effect F>(f: fn() -> Int effects [...F], x: String{parameters}) -> () effects [fs, ...F]\n ()\nend\n\
             fn wrapper() -> ()\n consume(carried<Int>(callback), {wrapped}{arguments})\n ()\nend\n\
             pub fn caller() -> ()\n wrapper()\nend\n"
            ));
            assert_eq!(diagnostics.len(), 2, "{diagnostics:#?}");
            assert!(diagnostics.iter().any(|d| d.id == "type.mismatch"));
            assert_eq!(
                TypeEnvironment::from_module(&module)
                    .function("wrapper")
                    .unwrap()
                    .effects,
                ["stdio"]
            );
            let checked = facts(&module, "wrapper");
            // The rejected consumer commits no nested instance facts, but the
            // independent transport evaluation still requires stdio, not net.
            assert!(checked.generic.is_empty());
            assert!(checked.row_calls.is_empty());
        }
    }
}

fn wrap_argument(call: &str, shape: &str) -> String {
    match shape {
        "bare" => call.to_owned(),
        "parenthesized" => format!("(({call}))"),
        "block" => format!("begin\n {call}\n end"),
        _ => unreachable!(),
    }
}

fn assert_parameter_result_rejection(source: &str, call: &str, diagnostics: &[Diagnostic]) {
    let mismatch = diagnostics
        .iter()
        .find(|d| d.id == "type.mismatch")
        .unwrap();
    assert!(
        json_string_field_is(&mismatch.details, "constraint", "call_result"),
        "{mismatch:#?}"
    );
    assert!(
        json_string_field_is(
            &mismatch.details,
            "expected_type_source",
            "declared_parameter"
        ),
        "{mismatch:#?}"
    );
    let span = mismatch.span.as_ref().unwrap();
    assert_eq!(&source[span.start.offset..span.end.offset], call);
}

fn json_string_field_is(value: &JsonValue, field: &str, expected: &str) -> bool {
    matches!(value, JsonValue::Object(entries) if entries.iter().any(|(name, value)| {
        name == field && value.as_text() == Some(expected)
    }))
}

mod consumer_dispatch;

mod unresolved_explicit;

mod synthetic_unresolved;
