use super::*;

#[test]
fn unprobed_arguments_widen_probed_lower_bounds_before_completion() {
    for (declarations, input, broad, narrow, wrapped) in [
        (
            STATE,
            "State::Closed",
            "State",
            "State::Closed",
            "{value: T}",
        ),
        (
            "",
            "{x: Int, y: String}",
            "{x: Int}",
            "{x: Int, y: String}",
            "Vec<T>",
        ),
    ] {
        let hint_result = wrapped.replace('T', broad);
        for reverse in [false, true] {
            let (params, args) = if reverse {
                (format!("b: {wrapped}, a: T"), "hint()?, value")
            } else {
                (format!("a: T, b: {wrapped}"), "value, hint()?")
            };
            for (call, annotation) in [
                ("choose".to_string(), "".to_string()),
                (format!("choose<{broad}>"), "".to_string()),
                ("choose".to_string(), format!(": {broad}")),
            ] {
                let text = format!(
                    "{declarations}fn hint() -> Result<{hint_result}, String>\n hint()\nend\nfn choose<T>({params}) -> T\n a\nend\nfn caller(value: {input}) -> Result<(), String>\n let result{annotation} = {call}({args})\n Ok(())\nend\n"
                );
                assert_eq!(checked_types(&text, 1)[0].render(), broad);
                if call == "choose" {
                    assert_instance_layers(&text, &["choose"]);
                }
            }
            for (call, annotation) in [
                (format!("choose<{narrow}>"), "".to_string()),
                ("choose".to_string(), format!(": {narrow}")),
            ] {
                let text = format!(
                    "{declarations}fn hint() -> Result<{hint_result}, String>\n hint()\nend\nfn choose<T>({params}) -> T\n a\nend\nfn caller(value: {input}) -> Result<(), String>\n let result{annotation} = {call}({args})\n Ok(())\nend\n"
                );
                let (_, diagnostics) = analyze(&text);
                assert_eq!(diagnostics.len(), 1, "{diagnostics:#?}");
                assert_eq!(diagnostics[0].id, "type.mismatch");
            }
        }
    }
}

#[test]
fn rejected_widening_restores_aliases_and_discards_nested_checked_facts() {
    for (failed, annotation, errors) in [
        (
            "choose(value, {value: identity(hint()?), items: alias}, 7)",
            "",
            1,
        ),
        (
            "choose(value, {value: identity(hint()?), items: alias}, 7)",
            ": State::Closed",
            2,
        ),
        (
            "choose(value, {value: identity(hint()?), items: alias}, true)",
            ": State::Closed",
            1,
        ),
    ] {
        let text = format!(
            "{STATE}{IDENTITY}fn hint() -> Result<State, String>\n Ok(Ready)\nend\nfn choose<T>(a: T, b: {{value: T, items: Vec<Int>}}, fixed: Bool) -> T\n b.value\nend\nfn caller(value: State::Closed) -> Result<(), String>\n let xs = []\n let alias = xs\n let bad{annotation} = {failed}\n let good: Vec<String> = alias\n let original: Vec<String> = xs\n let retry = identity(\"ok\")\n Ok(())\nend\n"
        );
        let (module, diagnostics) = analyze(&text);
        assert_eq!(diagnostics.len(), errors, "{diagnostics:#?}");
        assert!(diagnostics.iter().all(|d| d.id == "type.mismatch"));
        if !annotation.is_empty() {
            assert!(
                diagnostics
                    .iter()
                    .any(|d| d.message.contains("State::Closed")
                        && d.message.contains("Result<State, String>")),
                "{diagnostics:#?}"
            );
        }
        if failed.ends_with("7)") {
            assert!(
                diagnostics
                    .iter()
                    .any(|d| d.message == "expected `Bool`, but found `Int`")
            );
        }
        let environment = TypeEnvironment::from_module(&module);
        let caller = module
            .functions
            .iter()
            .find(|f| f.name.as_deref() == Some("caller"))
            .unwrap();
        let facts = crate::analysis::check_function_body_with_facts(
            caller,
            &environment,
            &mut Default::default(),
        );
        assert_instance_targets(&facts.checked_call_types, &["identity"]);
        let retry = let_call_callee(&caller.body[5]);
        assert_eq!(
            facts.checked_call_types.generic[&retry.node_id].result,
            Type::string()
        );
    }
}

#[test]
fn provisional_bounds_agree_for_local_constructor_and_private_result_readers() {
    for first in ["value", "begin\n let local = value\n local\nend", "Closed"] {
        let text = format!(
            "{STATE}fn hint() -> Result<{{value: State}}, String>\n Ok({{value: Ready}})\nend\nfn choose<T>(a: T, b: {{value: T}}) -> T\n b.value\nend\nfn caller(value: State::Closed) -> Result<(), String>\n let result = choose({first}, hint()?)\n Ok(())\nend\n"
        );
        assert_eq!(checked_types(&text, 1)[0].render(), "State");
        let (module, _) = analyze(&text);
        let environment = TypeEnvironment::from_module(&module);
        let caller = module
            .functions
            .iter()
            .find(|f| f.name.as_deref() == Some("caller"))
            .unwrap();
        let facts = crate::analysis::check_function_body_with_facts(
            caller,
            &environment,
            &mut Default::default(),
        );
        let instance = &facts.checked_call_types.generic[&let_call_callee(&caller.body[0]).node_id];
        assert_eq!(
            instance.params.iter().map(Type::render).collect::<Vec<_>>(),
            ["State", "{value: State}"]
        );
        assert_instance_layers(&text, &["choose"]);
    }
    let text = format!(
        "{STATE}fn hint() -> Result<{{value: State}}, String>\n Ok({{value: Ready}})\nend\nfn choose<T>(a: T, b: {{value: T}}) -> T\n b.value\nend\nfn result<T>(value: T) -> Result<T, String>\n Ok(value)\nend\nfn private_result(value: State::Closed)\n result(choose(value, hint()?))\nend\nfn caller() -> ()\n let result = private_result(Closed)\n ()\nend\n"
    );
    let (module, diagnostics) = analyze(&text);
    assert!(diagnostics.is_empty(), "{diagnostics:#?}");
    let environment = TypeEnvironment::from_module(&module);
    assert_eq!(
        environment
            .function("private_result")
            .unwrap()
            .return_type
            .render(),
        "Result<State, String>"
    );
    let lowered = lower_checked_surface_module(&module);
    assert!(lowered.diagnostics.is_empty(), "{:#?}", lowered.diagnostics);
}

#[test]
fn nested_unprobed_widening_has_bounded_analysis_work() {
    for private_result in [false, true] {
        for explicit in [false, true] {
            let mut measurements: Vec<[usize; 3]> = Vec::new();
            for depth in [6, 8, 10, 12, 14, 16, 18, 20] {
                let call = if explicit { "choose<State>" } else { "choose" };
                let mut expr = "hint()?".to_string();
                for _ in 0..depth {
                    expr = format!("{call}(closed, {{value: {expr}, marker: hint()?}})");
                }
                let wrapper = if private_result {
                    format!(
                        "fn wrapper(closed: State::Closed)\n result({expr})\nend\nfn caller() -> Result<(), String>\n let value = wrapper(Closed)?\n Ok(())\nend\n"
                    )
                } else {
                    format!(
                        "fn caller(closed: State::Closed) -> Result<(), String>\n let value = {expr}\n Ok(())\nend\n"
                    )
                };
                let text = format!(
                    "{STATE}fn hint() -> Result<State, String>\n Ok(Ready)\nend\nfn result<T>(value: T) -> Result<T, String>\n Ok(value)\nend\nfn choose<T>(a: T, b: {{value: T, marker: State}}) -> T\n b.value\nend\n{wrapper}"
                );
                let started = std::time::Instant::now();
                let parsed = parse(&SourceFile::new("main.veln", text));
                let parse_time = started.elapsed();
                assert!(parsed.diagnostics.is_empty());
                let started = std::time::Instant::now();
                let module = lower_surface_ast(&parsed.tree);
                let lower_time = started.elapsed();
                crate::call_resolution::generic::inference_work::take();
                crate::aggregate_type_join::reset_work();
                crate::aggregate_type_join::reset_bounded_frames();
                let started = std::time::Instant::now();
                let (diagnostics, clones) = crate::semantic_model::measure_type_clone_nodes(|| {
                    analyze_surface_module(&module)
                });
                assert!(diagnostics.is_empty(), "{diagnostics:#?}");
                let work = clones
                    + crate::aggregate_type_join::take_work()
                    + crate::aggregate_type_join::take_bounded_frames();
                let visits = crate::call_resolution::generic::inference_work::take();
                if !explicit && !private_result {
                    assert!(visits.probe_misses > 0, "{visits:?}");
                }
                let next = [work, visits.checker_visits, visits.instance_queries];
                if let Some(previous) = measurements.last() {
                    for metric in 0..3 {
                        assert!(
                            next[metric] <= previous[metric] * 2,
                            "private_result={private_result} explicit={explicit}: {measurements:?}, next={next:?}"
                        );
                    }
                }
                eprintln!(
                    "nested widening private_result={private_result} explicit={explicit} depth={depth}: parse={parse_time:?}, lower={lower_time:?}, analyze={:?}, work={work}, visits={visits:?}",
                    started.elapsed()
                );
                measurements.push(next);
            }
        }
    }
}
