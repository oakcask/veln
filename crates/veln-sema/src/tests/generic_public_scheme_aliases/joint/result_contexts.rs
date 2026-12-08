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

fn json_string_field_is(value: &JsonValue, field: &str, expected: &str) -> bool {
    matches!(value, JsonValue::Object(entries) if entries.iter().any(|(name, value)| {
        name == field && value.as_text() == Some(expected)
    }))
}
