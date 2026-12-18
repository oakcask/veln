use super::{Fixture, Type, analyze, facts};

#[cfg(feature = "typing-oracle")]
use crate::typing_oracle::observations::{Body, HandlerEntryObservation, observe};

const VECTOR_NOISY: &str = "fn noisy<T>(xs: Vec<T>) -> Vec<T> effects [stdio]\n xs\nend\n";
const ZERO_DIVISOR: &str = "type.division_by_zero";

#[test]
fn refused_handler_keeps_argument_effects_without_exporting_local_completion() {
    let source = "\
        effect Ask\n get() -> Int\nend\n\
        handler answer(xs: Vec<Int>, m: Int, n: Int) for Ask\n get() => n\nend\n\
        handler bool_answer(xs: Vec<Bool>) for Ask\n get() => 1\nend\n\
        fn noisy<T>(xs: Vec<T>) -> Int effects [stdio]\n 1\nend\n\
        fn helper() -> Int\n let xs = []\n handle\n  1\n with\n\
          answer(xs, noisy(xs), 1 / 0),\n  bool_answer(xs)\n end\nend\n\
        pub fn main() -> Int\n helper()\nend\n";
    let mut failures = Vec::new();
    let fixture = check_effects(source, &["stdio"], &[ZERO_DIVISOR], &mut failures);
    let checked = facts(&fixture, "helper");
    record(
        &mut failures,
        "published generic instances",
        checked.generic.len(),
        0,
    );
    record(
        &mut failures,
        "completed xs type",
        checked
            .completed_locals
            .values()
            .map(|ty| ty.as_type().clone())
            .collect::<Vec<_>>(),
        vec![Type::vec(Type::bool())],
    );
    #[cfg(feature = "typing-oracle")]
    {
        let helper = observe_helper(&fixture);
        check_noisy(&helper, true, &mut failures);
        let mut entries: Vec<_> = helper
            .handler_entries
            .iter()
            .filter_map(|((_, position), entry)| match entry {
                HandlerEntryObservation::Selected(entry) => {
                    Some((*position, entry.target.as_str(), entry.admitted))
                }
                _ => None,
            })
            .collect();
        entries.sort_unstable();
        record(
            &mut failures,
            "handler entries",
            entries,
            vec![(0, "answer", false), (1, "bool_answer", true)],
        );
    }
    assert!(failures.is_empty(), "{source}\n{}", failures.join("\n"));
}

#[test]
fn later_argument_completion_does_not_admit_an_earlier_refused_argument() {
    let mut mismatches = Vec::new();
    for (case, early) in [
        ("direct", "noisy(xs)"),
        ("lexical region", "begin\n let _ = noisy(xs)\n 1\n end"),
    ] {
        eprintln!("{case}");
        let source = format!(
            "effect Ask\n get() -> Int\nend\n\
             handler answer(m: Int, xs: Vec<Int>, n: Int) for Ask\n get() => n\nend\n\
             handler bool_answer(xs: Vec<Bool>) for Ask\n get() => 1\nend\n\
             fn noisy<T>(xs: Vec<T>) -> Int effects [stdio]\n 1\nend\n\
             fn helper() -> Int\n let xs = []\n handle\n 1\n with\n \
             answer({early}, xs, 1 / 0),\n bool_answer(xs)\n end\nend\n\
             pub fn main() -> Int\n helper()\nend\n"
        );
        let mut failures = Vec::new();
        let fixture = check_effects(
            &source,
            &[],
            &["type.generic_ambiguity", ZERO_DIVISOR],
            &mut failures,
        );
        #[cfg(feature = "typing-oracle")]
        check_noisy(&observe_helper(&fixture), false, &mut failures);
        record(
            &mut failures,
            "completed xs type",
            facts(&fixture, "helper")
                .completed_locals
                .values()
                .map(|ty| ty.as_type().clone())
                .collect::<Vec<_>>(),
            vec![Type::vec(Type::bool())],
        );
        if !failures.is_empty() {
            mismatches.push(format!("{case}:\n{source}\n{}", failures.join("\n")));
        }
    }
    assert!(mismatches.is_empty(), "{}", mismatches.join("\n\n"));
}

#[test]
fn fixed_payload_context_survives_divisor_refusal_in_perform_and_constructor() {
    let mut mismatches = Vec::new();
    for (case, payload, operation, divisor) in [
        ("perform, refused", "noisy([])", true, 0),
        ("perform, admitted", "noisy([])", true, 1),
        (
            "perform with block argument, refused",
            "begin\n noisy([])\n end",
            true,
            0,
        ),
        ("constructor, refused", "noisy([])", false, 0),
        ("constructor, admitted", "noisy([])", false, 1),
    ] {
        eprintln!("{case}");
        let (declaration, body, public_row, effects) = if operation {
            (
                "effect Ask\n get(xs: Vec<Int>, n: Int) -> Int\nend\n",
                format!("perform Ask::get({payload}, 1 / {divisor})"),
                " effects [Ask]",
                &["Ask", "stdio"][..],
            )
        } else {
            (
                "type Wrap\n Box(xs: Vec<Int>, n: Int)\nend\n",
                format!("let _ = Box({payload}, 1 / {divisor})\n 1"),
                "",
                &["stdio"][..],
            )
        };
        let source = format!(
            "{VECTOR_NOISY}{declaration}\
            fn helper() -> Int\n {body}\nend\n\
            pub fn main() -> Int{public_row}\n helper()\nend\n"
        );
        let admitted = divisor != 0;
        let errors = if admitted {
            &[][..]
        } else {
            &[ZERO_DIVISOR][..]
        };
        let mut failures = Vec::new();
        let _fixture = check_effects(&source, effects, errors, &mut failures);
        #[cfg(feature = "typing-oracle")]
        {
            let helper = observe_helper(&_fixture);
            check_noisy(&helper, true, &mut failures);
            if operation {
                let performed = helper
                    .performed
                    .values()
                    .find(|op| op.effect == "Ask" && op.name == "get");
                record(
                    &mut failures,
                    "Ask::get admission",
                    performed.map(|op| op.admitted),
                    Some(admitted),
                );
            } else {
                // A fixed declaration is selected even if the construction is
                // refused. Unlike projected constructors, it has no admission fact.
                let selected = helper
                    .constructors
                    .values()
                    .any(|ctor| ctor.variant == "Box" && ctor.type_name == "Wrap");
                record(&mut failures, "Box selection", selected, true);
            }
        }
        if !failures.is_empty() {
            mismatches.push(format!("{case}:\n{source}\n{}", failures.join("\n")));
        }
    }
    assert!(mismatches.is_empty(), "{}", mismatches.join("\n\n"));
}

#[test]
fn generic_argument_effect_context_requires_independent_type_evidence() {
    let mut mismatches = Vec::new();
    for (case, arguments, effects, errors, admitted, _arity_matches) in [
        (
            "later seed, refused",
            "noisy([]), 1 / 0, 1",
            &["stdio"][..],
            &[ZERO_DIVISOR][..],
            false,
            true,
        ),
        (
            "later seed, admitted",
            "noisy([]), 1 / 1, 1",
            &["net", "stdio"][..],
            &[][..],
            true,
            true,
        ),
        (
            "only a refused seed",
            "noisy([]), 1, 1 / 0",
            &[][..],
            &[ZERO_DIVISOR, "type.inference_ambiguous"][..],
            false,
            true,
        ),
        (
            "arity recovery",
            "noisy([1]), 1, 1, 2",
            &["stdio"][..],
            &["core.call_arity_mismatch"][..],
            false,
            false,
        ),
        (
            "type recovery",
            "noisy([1]), false, 1",
            &["stdio"][..],
            &["type.mismatch"][..],
            false,
            true,
        ),
    ] {
        eprintln!("{case}");
        let source = format!(
            "{VECTOR_NOISY}\
            fn take<T>(xs: Vec<T>, n: Int, seed: T) -> Int effects [net]\n n\nend\n\
            fn helper() -> Int\n take({arguments})\nend\n\
            pub fn main() -> Int effects [net]\n helper()\nend\n"
        );
        let mut failures = Vec::new();
        let fixture = check_effects(&source, effects, errors, &mut failures);
        let take_instances: Vec<_> = facts(&fixture, "helper")
            .generic
            .values()
            .filter(|instance| instance.target_name == "take")
            .map(|instance| instance.ordinary_arguments.to_vec())
            .collect();
        record(
            &mut failures,
            "published take instances",
            take_instances,
            if admitted {
                vec![vec![Type::int()]]
            } else {
                vec![]
            },
        );
        #[cfg(feature = "typing-oracle")]
        {
            let helper = observe_helper(&fixture);
            let noisy_admitted = effects.contains(&"stdio");
            check_noisy(&helper, noisy_admitted, &mut failures);
            let take = helper.decisions.values().find(|call| call.target == "take");
            // With no ground T, the oracle may not expose a decision at all.
            if noisy_admitted {
                record(
                    &mut failures,
                    "take arity and admission",
                    take.map(|call| (call.arity_matches, call.admitted)),
                    Some((_arity_matches, admitted)),
                );
            } else {
                record(
                    &mut failures,
                    "take admission without ground T",
                    take.is_some_and(|call| call.admitted),
                    false,
                );
            }
        }
        if !failures.is_empty() {
            mismatches.push(format!("{case}:\n{source}\n{}", failures.join("\n")));
        }
    }
    assert!(mismatches.is_empty(), "{}", mismatches.join("\n\n"));
}

#[test]
fn refused_generic_argument_context_respects_lexical_completion_order() {
    let mut mismatches = Vec::new();
    for (name, parameters, arguments, type_args, admit_noisy) in [
        (
            "completion before read",
            "xs: Vec<Int>, first: T",
            "xs, noisy(xs)",
            "",
            true,
        ),
        (
            "completion after read",
            "first: T, xs: Vec<Int>",
            "noisy(xs), xs",
            "",
            false,
        ),
        (
            "explicit context, completion after read",
            "first: T, xs: Vec<Int>",
            "noisy(xs), xs",
            "<Int>",
            false,
        ),
    ] {
        eprintln!("{name}");
        let source = format!(
            "fn noisy<T>(xs: Vec<T>) -> Int effects [stdio]\n 1\nend\n\
             fn take<T>({parameters}, seed: T, n: Int) -> Int effects [net]\n n\nend\n\
             fn keep(xs: Vec<Bool>) -> Int\n 1\nend\n\
             fn helper() -> Int\n let xs = []\n let _ = take{type_args}({arguments}, 1, 1 / 0)\n keep(xs)\nend\n\
             pub fn main() -> Int\n helper()\nend\n"
        );
        let (effects, errors) = if admit_noisy {
            (&["stdio"][..], &[ZERO_DIVISOR][..])
        } else {
            (&[][..], &[ZERO_DIVISOR, "type.generic_ambiguity"][..])
        };
        let mut failures = Vec::new();
        let fixture = check_effects(&source, effects, errors, &mut failures);
        let checked = facts(&fixture, "helper");
        record(
            &mut failures,
            "published outer instance",
            checked.generic.values().any(|i| i.target_name == "take"),
            false,
        );
        record(
            &mut failures,
            "completed xs type",
            checked
                .completed_locals
                .values()
                .map(|ty| ty.as_type().clone())
                .collect::<Vec<_>>(),
            vec![Type::vec(Type::bool())],
        );
        #[cfg(feature = "typing-oracle")]
        {
            let helper = observe_helper(&fixture);
            check_noisy(&helper, admit_noisy, &mut failures);
            for (target, admitted) in [("take", false), ("keep", true)] {
                record(
                    &mut failures,
                    target,
                    helper
                        .decisions
                        .values()
                        .find(|call| call.target == target)
                        .map(|call| call.admitted),
                    Some(admitted),
                );
            }
        }
        if !failures.is_empty() {
            mismatches.push(format!("{name}:\n{source}\n{}", failures.join("\n")));
        }
    }
    assert!(mismatches.is_empty(), "{}", mismatches.join("\n\n"));
}

#[test]
fn mismatched_slot_does_not_erase_an_independent_generic_effect_context() {
    let mut mismatches = Vec::new();
    for (case, other, errors) in [
        ("matching slot", "true", &[ZERO_DIVISOR][..]),
        ("mismatched slot", "1", &[ZERO_DIVISOR, "type.mismatch"][..]),
    ] {
        eprintln!("{case}");
        let source = format!(
            "{VECTOR_NOISY}\
             fn take<T>(xs: Vec<T>, n: Int, seed: T, other: Bool) -> Int effects [net]\n n\nend\n\
             fn helper() -> Int\n take(noisy([]), 1 / 0, 1, {other})\nend\n\
             pub fn main() -> Int\n helper()\nend\n"
        );
        let mut failures = Vec::new();
        let fixture = check_effects(&source, &["stdio"], errors, &mut failures);
        record(
            &mut failures,
            "published outer instance",
            facts(&fixture, "helper")
                .generic
                .values()
                .any(|i| i.target_name == "take"),
            false,
        );
        #[cfg(feature = "typing-oracle")]
        {
            let helper = observe_helper(&fixture);
            check_noisy(&helper, true, &mut failures);
            record(
                &mut failures,
                "take admission",
                helper
                    .decisions
                    .values()
                    .find(|call| call.target == "take")
                    .map(|call| call.admitted),
                Some(false),
            );
        }
        if !failures.is_empty() {
            mismatches.push(format!("{case}:\n{source}\n{}", failures.join("\n")));
        }
    }
    assert!(mismatches.is_empty(), "{}", mismatches.join("\n\n"));
}

fn check_effects(
    source: &str,
    effects: &[&str],
    errors: &[&str],
    failures: &mut Vec<String>,
) -> Fixture {
    let (fixture, diagnostics) = analyze(source);
    let helper = fixture.environment.function("helper").unwrap();
    let observed: Vec<_> = helper.effects.iter().map(String::as_str).collect();
    record(failures, "helper effect row", observed.as_slice(), effects);

    let mut expected: Vec<_> = errors.iter().map(|id| (*id, None)).collect();
    if effects.contains(&"stdio") {
        expected.push(("effect.missing_public", Some("stdio")));
    }
    let mut observed: Vec<_> = diagnostics
        .iter()
        .map(|diagnostic| {
            let id = diagnostic.id.as_str();
            let effect = (id == "effect.missing_public")
                .then(|| {
                    diagnostic
                        .details
                        .as_object()?
                        .iter()
                        .find(|(key, _)| key == "effect")?
                        .1
                        .as_text()
                })
                .flatten();
            (id, effect)
        })
        .collect();
    expected.sort_unstable();
    observed.sort_unstable();
    record(
        failures,
        "diagnostics (including main's missing effect)",
        observed,
        expected,
    );
    fixture
}

fn record<T: std::fmt::Debug + PartialEq>(
    failures: &mut Vec<String>,
    fact: &str,
    observed: T,
    expected: T,
) {
    if observed != expected {
        failures.push(format!(
            "{fact}: expected {expected:?}, observed {observed:?}"
        ));
    }
}

#[cfg(feature = "typing-oracle")]
fn observe_helper(fixture: &Fixture) -> Body {
    let index = fixture
        .functions
        .iter()
        .position(|f| f.name.as_deref() == Some("helper"))
        .unwrap();
    observe(fixture).swap_remove(index)
}

#[cfg(feature = "typing-oracle")]
fn check_noisy(helper: &Body, admitted: bool, failures: &mut Vec<String>) {
    let noisy = helper
        .decisions
        .iter()
        .find(|(_, call)| call.target == "noisy");
    record(
        failures,
        "noisy admission",
        noisy.is_some_and(|(_, call)| call.admitted),
        admitted,
    );
    if admitted {
        let effects = noisy
            .and_then(|(id, _)| helper.effects.get(id))
            .map(|row| row.iter().map(String::as_str).collect::<Vec<_>>());
        record(
            failures,
            "noisy expression effects",
            effects,
            Some(vec!["stdio"]),
        );
    }
}
