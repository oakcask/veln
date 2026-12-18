use super::{Diagnostic, Fixture, Type, analyze, diagnostic_ids, facts};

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
fn divisor_refusal_disables_handler_declaration_effects() {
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

#[test]
fn handler_arity_recovery_only_considers_required_divisors() {
    let mut mismatches = Vec::new();
    for (case, args, effects, zero_divisor) in [
        (
            "nonzero surplus keeps the mask and declaration row",
            "x, perform Input::read() / 1",
            ["Input", "stdio"],
            false,
        ),
        (
            "refused surplus keeps the mask and declaration row",
            "x, perform Input::read() / 0",
            ["Input", "stdio"],
            true,
        ),
        (
            "refused required slot drops the mask and declaration row",
            "x / 0, perform Input::read()",
            ["Ask", "Input"],
            true,
        ),
    ] {
        eprintln!("{case}");
        let source = format!(
            "effect Input\n read() -> Int\nend\n\
             effect Ask\n value() -> Int\nend\n\
             handler answer(n: Int) for Ask\n value() => begin\n\
              stdio::println(\"handler\")\n n\n end\nend\n\
             pub fn demo(x: Int) -> Int\n handle perform Ask::value() with answer({args})\nend\n"
        );
        let (fixture, diagnostics) = analyze(&source);
        let mut actual_effects = fixture
            .environment
            .function("demo")
            .unwrap()
            .effects
            .clone();
        actual_effects.sort();
        let mut ids = diagnostic_ids(&diagnostics);
        ids.sort_unstable();
        let mut expected_ids = vec![
            "core.call_arity_mismatch",
            "effect.missing_public",
            "effect.missing_public",
        ];
        if zero_divisor {
            expected_ids.push("type.division_by_zero");
        }
        if actual_effects != effects || ids != expected_ids {
            mismatches.push(format!("{case}: {source}\nexpected {effects:?}, {expected_ids:?}\nobserved {actual_effects:?}, {diagnostics:#?}"));
        }
        // Retaining the old mask for recovery must not admit the invalid entry.
        #[cfg(feature = "typing-oracle")]
        if handler_admission(&fixture) != Some(false) {
            mismatches.push(format!(
                "{case}: {source}\nexpected selected but unadmitted handler, observed {:?}",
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

#[test]
fn refused_handler_preserves_contextual_argument_effects() {
    let mut mismatches = Vec::new();
    for (case, argument, divisor, body, effects) in [
        ("inferred, refused", "noisy([])", 0, "1", &["stdio"][..]),
        (
            "explicit, refused",
            "noisy<Int>([])",
            0,
            "1",
            &["stdio"][..],
        ),
        ("inferred, admitted", "noisy([])", 1, "1", &["stdio"][..]),
        (
            "block, refused without discharging the body",
            "begin\n noisy([])\n end",
            0,
            "perform Ask::value()",
            &["Ask", "stdio"][..],
        ),
    ] {
        eprintln!("{case}");
        let source = format!(
            "effect Ask\n value() -> Int\nend\n\
             handler answer(xs: Vec<Int>, n: Int) for Ask\n value() => n\nend\n\
             fn noisy<T>(xs: Vec<T>) -> Vec<T> effects [stdio]\n xs\nend\n\
             fn helper() -> Int\n handle {body} with answer({argument}, 1 / {divisor})\nend\n\
             pub fn main() -> Int\n helper()\nend\n"
        );
        let (fixture, diagnostics) = analyze(&source);
        let admitted = divisor != 0;
        let mut actual_effects = fixture
            .environment
            .function("helper")
            .unwrap()
            .effects
            .clone();
        actual_effects.sort();
        let mut expected_ids = vec!["effect.missing_public"; effects.len()];
        if !admitted {
            expected_ids.push("type.division_by_zero");
        }
        let mut ids = diagnostic_ids(&diagnostics);
        ids.sort_unstable();
        if actual_effects != effects || ids != expected_ids {
            mismatches.push(format!("{case}: expected {effects:?} and {expected_ids:?}, got {actual_effects:?} and {diagnostics:#?}\n{source}"));
        }

        // The argument is independently admitted, but the enclosing construction
        // publishes its contextual instance to Core only if the entry is admitted.
        let expected_instances = if admitted {
            vec![vec![Type::int()]]
        } else {
            vec![]
        };
        let instances: Vec<_> = facts(&fixture, "helper")
            .generic
            .values()
            .map(|instance| instance.ordinary_arguments.to_vec())
            .collect();
        if instances != expected_instances {
            mismatches.push(format!("{case}: expected published instances {expected_instances:?}, got {instances:?}\n{source}"));
        }
        #[cfg(feature = "typing-oracle")]
        check_contextual_handler_admission(&fixture, case, &source, admitted, &mut mismatches);
    }
    assert!(mismatches.is_empty(), "{}", mismatches.join("\n\n"));
}

#[cfg(feature = "typing-oracle")]
fn check_contextual_handler_admission(
    fixture: &super::Fixture,
    case: &str,
    source: &str,
    admitted: bool,
    mismatches: &mut Vec<String>,
) {
    let bodies = crate::typing_oracle::observations::observe(fixture);
    let helper = &bodies[1];
    let entries = handler_entry_admissions(helper);
    let noisy = helper
        .decisions
        .iter()
        .find(|(_, call)| call.target == "noisy");
    let argument = noisy.map(|(id, call)| (call.admitted, helper.effects.get(id)));
    let expected = ["stdio".to_owned()];
    if entries != [(0, Some(admitted))]
        || argument.map(|(admitted, effects)| (admitted, effects.map(Vec::as_slice)))
            != Some((true, Some(expected.as_slice())))
    {
        mismatches.push(format!("{case}: expected handler admission {admitted} and admitted noisy call with [stdio], got {entries:?} and {argument:?}\n{source}"));
    }
}

#[test]
fn handler_eligibility_uses_invocation_admission_not_the_call_result_type() {
    let mut mismatches = Vec::new();
    for (case, parameter, argument, setup, body, outer, effectful, admitted, effects) in [
        (
            "typed concurrency discharges Ask",
            "Task<Int>",
            "task::spawn_with<Int, Int>(id, 1)",
            "",
            "perform Ask::value()",
            "",
            false,
            true,
            &["concurrency"][..],
        ),
        (
            "typed concurrency with pure body retains handler effects",
            "Task<Int>",
            "task::spawn_with<Int, Int>(id, 1)",
            "",
            "1",
            "",
            true,
            true,
            &["concurrency", "stdio"][..],
        ),
        (
            "typed concurrency with refused context argument",
            "Task<Int>",
            "task::spawn_with<Int, Int>(id, x / 0)",
            "",
            "perform Ask::value()",
            "",
            true,
            false,
            &["Ask", "concurrency"][..],
        ),
        (
            "inferred task discharges Ask",
            "Task<Int>",
            "task::spawn_with(id, 1)",
            "",
            "perform Ask::value()",
            "",
            false,
            true,
            &["concurrency"][..],
        ),
        (
            "inferred task retains declaration effects in a pure body",
            "Task<Int>",
            "task::spawn_with(id, 1)",
            "",
            "1",
            "",
            true,
            true,
            &["concurrency", "stdio"][..],
        ),
        (
            "inferred task cannot use a refused input",
            "Task<Int>",
            "task::spawn_with(id, x / 0)",
            "",
            "perform Ask::value()",
            "",
            true,
            false,
            &["Ask", "concurrency"][..],
        ),
        (
            "receive result discharges Ask",
            "Option<Int>",
            "channel::recv(rx)",
            "",
            "perform Ask::value()",
            "",
            false,
            true,
            &["concurrency"][..],
        ),
        (
            "receive result retains declaration effects in a pure body",
            "Option<Int>",
            "channel::recv(rx)",
            "",
            "1",
            "",
            true,
            true,
            &["concurrency", "stdio"][..],
        ),
        (
            "recovery callable cannot discharge Ask or contribute stdio",
            "Int",
            "fun(x)",
            "let fun: fn(Int) -> Int = maker(x / 0)",
            "perform Ask::value()",
            "",
            true,
            false,
            &["Ask"][..],
        ),
        (
            "admitted callable discharges Ask and contributes stdio",
            "Int",
            "fun(x)",
            "let fun: fn(Int) -> Int = maker(x / 1)",
            "perform Ask::value()",
            "",
            true,
            true,
            &["stdio"][..],
        ),
        (
            "earlier handler still discharges Ask in a refused entry's argument and body",
            "Int",
            "fun(perform Ask::value() + time::monotonic_ms())",
            "let fun: fn(Int) -> Int = maker(x / 0)",
            "perform Ask::value()",
            "fallback(),\n ",
            true,
            false,
            &["time"][..],
        ),
    ] {
        eprintln!("{case}");
        let source = handler_invocation_source(
            parameter,
            argument,
            setup,
            body,
            outer,
            effectful,
            effects.contains(&"concurrency"),
        );
        let (fixture, diagnostics) = analyze(&source);
        check_handler_effect_publication(
            &fixture,
            &diagnostics,
            case,
            &source,
            admitted,
            effects,
            &mut mismatches,
        );
        #[cfg(feature = "typing-oracle")]
        check_handler_invocation_admission(
            &fixture,
            case,
            &source,
            argument.starts_with("fun("),
            !outer.is_empty(),
            admitted,
            &mut mismatches,
        );
    }
    assert!(mismatches.is_empty(), "{}", mismatches.join("\n\n"));
}

fn handler_invocation_source(
    parameter: &str,
    argument: &str,
    setup: &str,
    body: &str,
    outer: &str,
    effectful: bool,
    declares_concurrency: bool,
) -> String {
    let clause = if effectful {
        "begin\n stdio::println(\"handler\")\n 1\n end"
    } else {
        "1"
    };
    let handle = if outer.is_empty() {
        format!("handle {body} with answer({argument})")
    } else {
        format!("handle {body} with\n {outer}answer({argument})\nend")
    };
    let declared = if declares_concurrency {
        " effects [concurrency]"
    } else {
        ""
    };
    format!(
        "effect Ask\n value() -> Int\nend\n\
         handler answer(arg: {parameter}) for Ask\n value() => {clause}\nend\n\
         handler fallback() for Ask\n value() => 0\nend\n\
         fn id(x: Int) -> Int\n x\nend\n\
         fn maker(x: Int) -> fn(Int) -> Int\n id\nend\n\
         fn helper(x: Int, rx: Receiver<Int>) -> Int\n {setup}\n {handle}\nend\n\
         pub fn demo(x: Int, rx: Receiver<Int>) -> Int{declared}\n helper(x, rx)\nend\n\
         pub fn direct(x: Int, rx: Receiver<Int>) -> Int{declared}\n {setup}\n {handle}\nend\n"
    )
}

fn check_handler_effect_publication(
    fixture: &Fixture,
    diagnostics: &[Diagnostic],
    case: &str,
    source: &str,
    admitted: bool,
    effects: &[&str],
    mismatches: &mut Vec<String>,
) {
    for function in ["helper", "demo", "direct"] {
        let mut actual = fixture
            .environment
            .function(function)
            .unwrap()
            .effects
            .clone();
        actual.sort();
        if actual != effects {
            mismatches.push(format!("{case}: {function} expected {effects:?}, got {actual:?}\n{source}\n{diagnostics:#?}"));
        }
    }
    let mut expected_ids = Vec::new();
    if !admitted {
        expected_ids.extend(["type.division_by_zero"; 2]);
    }
    if effects.iter().any(|effect| *effect != "concurrency") {
        expected_ids.extend(["effect.missing_public"; 2]);
    }
    expected_ids.sort_unstable();
    let mut ids = diagnostic_ids(diagnostics);
    ids.sort_unstable();
    if ids != expected_ids {
        mismatches.push(format!(
            "{case}: expected {expected_ids:?}\n{source}\n{diagnostics:#?}"
        ));
    }
}

#[cfg(feature = "typing-oracle")]
fn check_handler_invocation_admission(
    fixture: &Fixture,
    case: &str,
    source: &str,
    invokes_local: bool,
    has_fallback: bool,
    admitted: bool,
    mismatches: &mut Vec<String>,
) {
    use crate::typing_oracle::observations::observe;

    let bodies = observe(fixture);
    let expected = if has_fallback {
        vec![(0, Some(true)), (1, Some(admitted))]
    } else {
        vec![(0, Some(admitted))]
    };
    for (idx, function) in [(2, "helper"), (4, "direct")] {
        let body = &bodies[idx];
        if invokes_local {
            let decision = body.decisions.values().find(|call| call.target == "fun");
            if decision.map(|call| call.admitted) != Some(admitted) {
                mismatches.push(format!(
                    "{case}: {function} expected local invocation admission {admitted}\n{source}"
                ));
            }
        }
        let entries = handler_entry_admissions(body);
        if entries != expected {
            mismatches.push(format!("{case}: {function} expected handler entries {expected:?}, got {entries:?}\n{source}"));
        }
    }
}

#[cfg(feature = "typing-oracle")]
fn handler_entry_admissions(
    body: &crate::typing_oracle::observations::Body,
) -> Vec<(usize, Option<bool>)> {
    use crate::typing_oracle::observations::HandlerEntryObservation;

    let mut entries: Vec<_> = body
        .handler_entries
        .iter()
        .map(|((_, position), entry)| {
            let admitted = match entry {
                HandlerEntryObservation::Selected(entry) => Some(entry.admitted),
                _ => None,
            };
            (*position, admitted)
        })
        .collect();
    entries.sort_unstable();
    entries
}

#[test]
fn handler_construction_commits_completion_only_after_argument_admission() {
    let mut mismatches = Vec::new();
    for (operand, diagnostic, admissions) in [
        ("/ 0", "type.division_by_zero", [false, true]),
        ("% 0", "type.remainder_by_zero", [false, true]),
        ("/ 1", "type.mismatch", [true, false]),
    ] {
        let source = format!(
            "effect Foo\n value() -> Int\nend\n\
             effect Bar\n value() -> Int\nend\n\
             handler foo(a: Int, b: Int) for Foo\n value() => a + b\nend\n\
             handler bar(xs: Vec<String>) for Bar\n value() => 1\nend\n\
             fn use_ints(xs: Vec<Int>) -> Int\n 1\nend\n\
             fn helper(x: Int) -> Int\n let xs = []\n handle\n perform Bar::value()\n with\n\
             foo(begin\n time::monotonic_ms()\n use_ints(xs)\n end, x {operand}),\n bar(xs)\n end\nend\n\
             pub fn demo(x: Int) -> Int effects [time]\n helper(x)\nend\n"
        );
        let (fixture, diagnostics) = analyze(&source);
        let ids = diagnostic_ids(&diagnostics);
        let effects = &fixture.environment.function("helper").unwrap().effects;
        if ids != [diagnostic] || effects != &["time"] {
            mismatches.push(format!(
                "{operand}: expected {diagnostic} and [time], got {diagnostics:#?} and {effects:?}"
            ));
        }
        #[cfg(not(feature = "typing-oracle"))]
        let _ = admissions;
        #[cfg(feature = "typing-oracle")]
        {
            let bodies = crate::typing_oracle::observations::observe(&fixture);
            let body = &bodies[1];
            let observed = handler_entry_admissions(body);
            let expected: Vec<_> = admissions.into_iter().map(Some).enumerate().collect();
            let bar_remaining = body.effects.values().flatten().any(|label| label == "Bar");
            if observed != expected || bar_remaining {
                mismatches.push(format!(
                    "{operand}: expected {expected:?} and no retained Bar, got {observed:?} and {:?}", body.effects
                ));
            }
        }
    }
    assert!(mismatches.is_empty(), "{}", mismatches.join("\n\n"));
}
