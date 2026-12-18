use super::{Type, analyze, diagnostic_ids};

#[test]
fn constructor_completion_requires_payload_evaluation() {
    let mut mismatches = Vec::new();
    for (case, setup, payload, accepted) in [
        ("inline", "", "x / 0", false),
        ("refused binding", "let r: Int = x / 0", "r", false),
        (
            "read before an independent tail",
            "let r: Int = x / 0",
            "begin\n r\n x\n end",
            false,
        ),
        ("nonzero control", "let r: Int = x / 1", "r", true),
    ] {
        eprintln!("{case}");
        let source = format!(
            "type Pair\n Pair(xs: Vec<Int>, n: Int)\nend\n\
             fn use_bool(xs: Vec<Bool>) -> Bool\n true\nend\n\
             fn wrap(x: Int)\n {setup}\n let xs = []\n Pair(xs, {payload})\n use_bool(xs)\n xs\nend\n"
        );
        let (fixture, diagnostics) = analyze(&source);
        let result = &fixture.environment.function("wrap").unwrap().return_type;
        let expected = if accepted {
            (Type::vec(Type::int()), vec!["type.mismatch"])
        } else {
            (Type::vec(Type::bool()), vec!["type.division_by_zero"])
        };
        let observed = (result.clone(), diagnostic_ids(&diagnostics));
        if observed != expected {
            mismatches.push(format!(
                "{case}: {source}\nexpected {expected:?}\nobserved {observed:?}"
            ));
        }
        #[cfg(feature = "typing-oracle")]
        {
            let observed = later_use_bool_decision(&fixture);
            let expected = Some((
                !accepted,
                Some(if accepted { "Vec<Int>" } else { "Vec<Bool>" }.to_owned()),
            ));
            if observed != expected {
                mismatches.push(format!(
                    "{case}: {source}\nexpected later call {expected:?}\nobserved {observed:?}"
                ));
            }
        }
    }
    assert!(mismatches.is_empty(), "{}", mismatches.join("\n\n"));
}

#[cfg(feature = "typing-oracle")]
fn later_use_bool_decision(fixture: &super::Fixture) -> Option<(bool, Option<String>)> {
    let bodies = crate::typing_oracle::observations::observe(fixture);
    let body = bodies.last().unwrap();
    let decision = body.decisions.values().find(|d| d.target == "use_bool")?;
    let vector = body.expressions[&decision.arguments[0].0]
        .synthesized
        .as_ref()
        .map(|t| t.display_name());
    Some((decision.admitted, vector))
}

#[test]
fn only_admitted_handler_construction_supplies_declaration_effects() {
    let mut mismatches = Vec::new();
    for (case, divisor, argument, body, expected_effects) in [
        ("refused", 0, "x", "x", &[][..]),
        ("admitted", 1, "x", "x", &["stdio"][..]),
        (
            "argument effect survives refusal",
            0,
            "perform Input::read()",
            "x",
            &["Input"][..],
        ),
        (
            "refused handler cannot discharge body effect",
            0,
            "x",
            "begin\n let value = perform Ask::value()\n value\n end",
            &["Ask"][..],
        ),
        (
            "admitted handler discharges body effect",
            1,
            "x",
            "begin\n let value = perform Ask::value()\n value\n end",
            &["stdio"][..],
        ),
    ] {
        eprintln!("{case}");
        let source = format!(
            "effect Input\n read() -> Int\nend\n\
             effect Ask\n value() -> Int\nend\n\
             handler answer(offset: Int, input: Int) for Ask\n value() => begin\n\
              stdio::println(\"handler\")\n offset + input\n end\nend\n\
             pub fn demo(x: Int) -> Int\n handle {body} with answer(x / {divisor}, {argument})\nend\n"
        );
        let (fixture, diagnostics) = analyze(&source);
        let admitted = divisor != 0;
        let effects = &fixture.environment.function("demo").unwrap().effects;
        let ids = diagnostic_ids(&diagnostics);
        let mut expected_ids = Vec::new();
        if !admitted {
            expected_ids.push("type.division_by_zero");
        }
        if !expected_effects.is_empty() {
            expected_ids.push("effect.missing_public");
        }
        if effects != expected_effects || ids != expected_ids {
            mismatches.push(format!("{case}: {source}\nexpected {expected_effects:?}, {expected_ids:?}\nobserved {effects:?}, {diagnostics:#?}"));
        }
        #[cfg(feature = "typing-oracle")]
        if handler_admission(&fixture) != Some(admitted) {
            mismatches.push(format!(
                "{case}: {source}\nexpected handler admission {admitted}\nobserved {:?}",
                handler_admission(&fixture)
            ));
        }
    }
    assert!(mismatches.is_empty(), "{}", mismatches.join("\n\n"));
}

#[cfg(feature = "typing-oracle")]
fn handler_admission(fixture: &super::Fixture) -> Option<bool> {
    use crate::typing_oracle::observations::{HandlerEntryObservation, observe};

    let bodies = observe(fixture);
    match bodies.last()?.handler_entries.values().next()? {
        HandlerEntryObservation::Selected(entry) => Some(entry.admitted),
        _ => None,
    }
}
