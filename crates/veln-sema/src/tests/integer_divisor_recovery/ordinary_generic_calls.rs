use super::*;

const DECLARATIONS: &str = "\
fn observe() -> Bool effects [fs]
 true
end
fn fixed<T>(seed: T, required: Int) -> Int effects [net]
 required
end
fn conflict<T>(left: T, right: T, independent: Bool) -> Int effects [net]
 1
end
fn keep<T>(value: T) -> T effects [time]
 value
end
";

#[test]
fn fixed_generic_divisor_evidence_does_not_admit_the_failed_value() {
    let mut mismatches = Vec::new();
    for (call, succeeds) in [
        ("fixed(observe(), false)", false),
        ("fixed<Bool>(observe(), false)", false),
        ("(observe() |> fixed(false))", false),
        ("conflict(true, 1, observe())", false),
        ("fixed(observe(), 1)", true),
    ] {
        for divisor in [0, 1] {
            eprintln!("checking {call} / {divisor}");
            let source = format!(
                "{DECLARATIONS}fn producer()\n {call} / {divisor}\nend\n\
                 fn consumer() -> ()\n keep({call} / {divisor})\n ()\nend\n\
                 fn saved() -> ()\n let value = {call} / {divisor}\n keep(value)\n ()\nend\n"
            );
            let (fixture, diagnostics) = analyze(&source);
            let expected = CallOutcome::expected(succeeds, divisor == 0);
            let observed = CallOutcome::observe(&fixture, &diagnostics);
            if observed != expected {
                mismatches.push(format!(
                    "{call} / {divisor}: expected {expected:?}, got {observed:?}\n{diagnostics:#?}"
                ));
            }
        }
    }
    assert!(mismatches.is_empty(), "{}", mismatches.join("\n\n"));
}

#[derive(Debug, PartialEq)]
struct CallOutcome<'a> {
    diagnostic_ids: Vec<&'a str>,
    inferred_result: Type,
    // Producer, inline consumer, consumer of a local binding.
    effects: [Vec<&'a str>; 3],
    generic_instances: [Vec<&'a str>; 3],
}

const CALLERS: [&str; 3] = ["producer", "consumer", "saved"];

impl<'a> CallOutcome<'a> {
    fn observe(fixture: &'a Fixture, diagnostics: &'a [Diagnostic]) -> Self {
        Self {
            diagnostic_ids: sorted(diagnostic_ids(diagnostics)),
            inferred_result: fixture
                .environment
                .function(CALLERS[0])
                .unwrap()
                .return_type
                .clone(),
            effects: CALLERS.map(|caller| sorted(effects(fixture, caller))),
            generic_instances: CALLERS.map(|caller| sorted(generic_targets(fixture, caller))),
        }
    }

    fn expected(succeeds: bool, zero: bool) -> Self {
        let admitted = succeeds && !zero;
        let producer_effects = if succeeds {
            vec!["fs", "net"]
        } else {
            vec!["fs"]
        };
        let consuming_effects = if admitted {
            vec!["fs", "net", "time"]
        } else {
            producer_effects.clone()
        };
        Self {
            diagnostic_ids: sorted(
                [
                    (!succeeds).then_some(["type.mismatch"; 3]),
                    zero.then_some(["type.division_by_zero"; 3]),
                ]
                .into_iter()
                .flatten()
                .flatten()
                .collect(),
            ),
            inferred_result: if admitted { Type::int() } else { Type::Unknown },
            effects: [
                producer_effects,
                consuming_effects.clone(),
                consuming_effects,
            ],
            generic_instances: match (succeeds, zero) {
                (true, false) => [vec!["fixed"], vec!["fixed", "keep"], vec!["fixed", "keep"]],
                (true, true) => [vec!["fixed"], vec![], vec!["fixed"]],
                (false, _) => [vec![], vec![], vec![]],
            },
        }
    }
}

fn sorted<T: Ord>(mut values: Vec<T>) -> Vec<T> {
    values.sort_unstable();
    values
}

fn effects<'a>(fixture: &'a Fixture, caller: &str) -> Vec<&'a str> {
    fixture
        .environment
        .function(caller)
        .unwrap()
        .effects
        .iter()
        .map(String::as_str)
        .collect()
}

fn generic_targets<'a>(fixture: &'a Fixture, caller: &str) -> Vec<&'a str> {
    facts(fixture, caller)
        .generic
        .values()
        .map(|instance| instance.target_name.as_str())
        .collect()
}

#[test]
fn fixed_generic_divisor_evidence_does_not_publish_tentative_binding_completion() {
    let source = format!(
        "{DECLARATIONS}fn empty<T>() -> Vec<T>\n []\nend\n\
         fn caller() -> ()\n let xs = empty()\n\
         fixed(begin\n let speculative: Vec<Int> = xs\n observe()\n end, false) / 1\n\
         let actual: Vec<Bool> = xs\n ()\nend\n"
    );
    let (fixture, diagnostics) = analyze(&source);
    assert_eq!(
        diagnostic_ids(&diagnostics),
        ["type.mismatch"],
        "{diagnostics:#?}"
    );
    let instances = &facts(&fixture, "caller").generic;
    assert_eq!(instances.len(), 1);
    let instance = instances.values().next().unwrap();
    assert_eq!(instance.target_name, "empty");
    assert_eq!(instance.ordinary_arguments, [Type::bool()]);
    assert_eq!(
        fixture.environment.function("caller").unwrap().effects,
        ["fs"]
    );
}
