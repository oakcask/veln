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
