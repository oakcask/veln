use super::{analyze, diagnostic_ids, facts};

#[test]
fn handler_arity_and_required_divisor_refusal_preserve_ordered_argument_effects() {
    let mut mismatches = Vec::new();
    for (case, args, visibility, arity_error, effects) in [
        (
            "private wrong arity with a refused required input",
            "xs, noisy(xs), 1 / 0, 1",
            "",
            true,
            ["Ask", "stdio"],
        ),
        (
            "too few inputs with a refused required block",
            "xs, begin\n noisy(xs)\n 1 / 0\n end",
            "",
            true,
            ["Ask", "stdio"],
        ),
        (
            "surplus argument uses an earlier completion after a required refusal",
            "xs, 1, 1 / 0, noisy(xs)",
            "",
            true,
            ["Ask", "stdio"],
        ),
        (
            "private exact arity with a refused required input",
            "xs, noisy(xs), 1 / 0",
            "",
            false,
            ["Ask", "stdio"],
        ),
        (
            "public wrong arity with a refused required input",
            "xs, noisy(xs), 1 / 0, 1",
            "pub ",
            true,
            ["Ask", "stdio"],
        ),
        (
            "private wrong arity with only the surplus input refused",
            "xs, noisy([1]), 1, 1 / 0",
            "",
            true,
            ["net", "stdio"],
        ),
    ] {
        let caller = if visibility.is_empty() {
            "pub fn caller() -> Int\n helper()\nend\n"
        } else {
            ""
        };
        let source = format!(
            "effect Ask\n value() -> Int\nend\n\
             pub handler answer(xs: Vec<Int>, y: Int, z: Int) for Ask effects [net]\n value() => z\nend\n\
             fn noisy<T>(xs: Vec<T>) -> Int effects [stdio]\n 1\nend\n\
             fn discard(xs: Vec<Bool>) -> ()\n ()\nend\n\
             {visibility}fn helper() -> Int\n let xs = []\n\
              let result = handle perform Ask::value() with answer({args})\n\
              discard(xs)\n result\nend\n{caller}"
        );
        eprintln!("{case}");
        let (fixture, diagnostics) = analyze(&source);
        check_effect_rows(&fixture, (case, &source), caller, &effects, &mut mismatches);
        if let Some(mismatch) = diagnostic_mismatch(&diagnostics, arity_error) {
            mismatches.push(format!("{case}: {mismatch}\n{source}"));
        }
        let published = &facts(&fixture, "helper").generic;
        if !published.is_empty() {
            mismatches.push(format!(
                "{case}: refused construction published {} generic instance(s)\n{source}",
                published.len()
            ));
        }
        #[cfg(feature = "typing-oracle")]
        if let Some(mismatch) = handler_admission_mismatch(&fixture) {
            mismatches.push(format!("{case}: {mismatch}\n{source}"));
        }
    }
    assert!(mismatches.is_empty(), "{}", mismatches.join("\n\n"));
}

fn diagnostic_mismatch(
    diagnostics: &[veln_diagnostics::Diagnostic],
    arity_error: bool,
) -> Option<String> {
    let mut expected_ids = vec![
        "effect.missing_public",
        "effect.missing_public",
        "type.division_by_zero",
    ];
    if arity_error {
        expected_ids.insert(0, "core.call_arity_mismatch");
    }
    let mut actual_ids = diagnostic_ids(diagnostics);
    actual_ids.sort_unstable();
    (actual_ids != expected_ids)
        .then(|| format!("expected diagnostics {expected_ids:?}, got {diagnostics:#?}"))
}

fn check_effect_rows(
    fixture: &super::Fixture,
    (case, source): (&str, &str),
    caller: &str,
    effects: &[&str],
    mismatches: &mut Vec<String>,
) {
    for name in std::iter::once("helper").chain((!caller.is_empty()).then_some("caller")) {
        let mut actual = fixture.environment.function(name).unwrap().effects.clone();
        actual.sort_unstable();
        if actual != effects {
            mismatches.push(format!(
                "{case}: {name} expected row {effects:?}, got {actual:?}\n{source}"
            ));
        }
    }
}

#[cfg(feature = "typing-oracle")]
fn handler_admission_mismatch(fixture: &super::Fixture) -> Option<String> {
    use crate::typing_oracle::observations::{HandlerEntryObservation, observe};

    let bodies = observe(fixture);
    let index = fixture
        .functions
        .iter()
        .position(|f| f.name.as_deref() == Some("helper"))
        .expect("helper in fixture");
    let body = &bodies[index];
    let entries = body
        .handler_entries
        .values()
        .map(|entry| match entry {
            HandlerEntryObservation::Selected(entry) => Some(entry.admitted),
            _ => None,
        })
        .collect::<Vec<_>>();
    let noisy = argument_observation(body, "noisy");
    let discard = argument_observation(body, "discard");
    (entries != [Some(false)]
        || noisy != Some((true, Some("Vec<Int>".into())))
        || discard != Some((true, Some("Vec<Bool>".into()))))
    .then(|| {
        format!(
            "expected refused handler, admitted noisy(Vec<Int>) and discard(Vec<Bool>); \
             got {entries:?}, {noisy:?}, {discard:?}"
        )
    })
}

#[cfg(feature = "typing-oracle")]
fn argument_observation(
    body: &crate::typing_oracle::observations::Body,
    target: &str,
) -> Option<(bool, Option<String>)> {
    let call = body.decisions.values().find(|d| d.target == target)?;
    let ty = body.expressions[&call.arguments.first()?.0]
        .synthesized
        .as_ref()
        .map(|ty| ty.display_name());
    Some((call.admitted, ty))
}

const REJECTED_CALL_HANDLER: &str = "\
    effect Ask\n ask() -> Int\nend\n\
    pub handler answer(n: Int) for Ask effects [time]\n ask() => n\nend\n";
const JOINT_CALL: &str = "fn joint<T, effect E>(x: T) -> Int effects [net]\n 1\nend\n";

#[test]
fn refused_inner_calls_preserve_required_only_handler_effect_recovery() {
    let mut mismatches = Vec::new();
    for (callee, declaration, call_error) in [
        ("unknown", "", "name.unresolved"),
        ("unknown<Int>", "", "name.unresolved"),
        ("joint", JOINT_CALL, "type.explicit_type_arguments"),
    ] {
        for (position, prefix, divisor, extra_diagnostics, effect) in [
            (
                "required zero",
                "",
                "0",
                &["type.division_by_zero"][..],
                "Ask",
            ),
            ("required nonzero", "", "1", &[][..], "time"),
            (
                "surplus zero",
                "x, ",
                "0",
                &["core.call_arity_mismatch", "type.division_by_zero"][..],
                "time",
            ),
        ] {
            let case = format!("{callee}: {position}");
            eprintln!("{case}");
            let body =
                format!("handle perform Ask::ask() with answer({prefix}{callee}(x / {divisor}))");
            let source = format!(
                "{REJECTED_CALL_HANDLER}{declaration}\
                 fn helper(x: Int) -> Int\n {body}\nend\n\
                 pub fn caller(x: Int) -> Int\n helper(x)\nend\n\
                 pub fn direct(x: Int) -> Int\n {body}\nend\n"
            );
            let (fixture, diagnostics) = analyze(&source);
            let effects = ["helper", "caller", "direct"].map(|name| {
                fixture
                    .environment
                    .function(name)
                    .unwrap()
                    .effects
                    .as_slice()
            });
            let mut ids = diagnostic_ids(&diagnostics);
            ids.sort_unstable();
            let mut expected_ids = [call_error, "effect.missing_public"]
                .into_iter()
                .chain(extra_diagnostics.iter().copied())
                .flat_map(|id| [id, id])
                .collect::<Vec<_>>();
            expected_ids.sort_unstable();
            if effects != [[effect].as_slice(); 3] || ids != expected_ids {
                mismatches.push(format!(
                    "{case}: {source}\nexpected helper/caller/direct effects [{effect}] and diagnostics {expected_ids:?}\n\
                     got {effects:?} and {diagnostics:#?}"
                ));
            }
        }
    }
    assert!(mismatches.is_empty(), "{}", mismatches.join("\n\n"));
}

#[test]
fn refused_inner_call_keeps_argument_effect_without_publishing_completion_or_instance() {
    let mut mismatches = Vec::new();
    for (callee, declaration, call_error) in [
        ("unknown", "", "name.unresolved"),
        ("unknown<Int>", "", "name.unresolved"),
        ("joint", JOINT_CALL, "type.explicit_type_arguments"),
    ] {
        eprintln!("{callee}");
        let source = format!(
            "{REJECTED_CALL_HANDLER}{declaration}\
             fn noisy<T>(xs: Vec<T>) -> Int effects [stdio]\n 1\nend\n\
             fn discard(xs: Vec<Bool>) -> ()\n ()\nend\n\
             fn helper(x: Int) -> Int\n let xs = []\n\
              let result = handle perform Ask::ask() with answer({callee}(noisy<Int>(xs), x / 0))\n\
              discard(xs)\n result\nend\n\
             pub fn caller(x: Int) -> Int\n helper(x)\nend\n"
        );
        let (fixture, diagnostics) = analyze(&source);
        let mut effects = fixture
            .environment
            .function("caller")
            .unwrap()
            .effects
            .clone();
        effects.sort_unstable();
        let checked = facts(&fixture, "helper");
        let completed = checked
            .completed_locals
            .values()
            .map(|ty| ty.as_type())
            .collect::<Vec<_>>();
        let mut ids = diagnostic_ids(&diagnostics);
        ids.sort_unstable();
        let mut expected_ids = [
            call_error,
            "effect.missing_public",
            "effect.missing_public",
            "type.division_by_zero",
        ];
        expected_ids.sort_unstable();
        if effects != ["Ask", "stdio"]
            || completed != [&super::Type::vec(super::Type::bool())]
            || !checked.generic.is_empty()
            || !checked.row_calls.is_empty()
            || ids != expected_ids
        {
            mismatches.push(format!(
                "{callee}: {source}\nexpected Ask and stdio, only the independent Vec<Bool> completion, \
                 no generic or row call instances, and diagnostics {expected_ids:?}\n\
                 got {effects:?}, {completed:?}, {} generic and {} row call instances, and {diagnostics:#?}",
                checked.generic.len(),
                checked.row_calls.len(),
            ));
        }
    }
    assert!(mismatches.is_empty(), "{}", mismatches.join("\n\n"));
}
