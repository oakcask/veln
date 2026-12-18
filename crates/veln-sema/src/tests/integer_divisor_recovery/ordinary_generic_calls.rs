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
            let source = format!(
                "{DECLARATIONS}fn producer()\n {call} / {divisor}\nend\n\
                 fn consumer() -> ()\n keep({call} / {divisor})\n ()\nend\n\
                 fn saved() -> ()\n let value = {call} / {divisor}\n keep(value)\n ()\nend\n"
            );
            let (fixture, diagnostics) = analyze(&source);
            let admitted = succeeds && divisor != 0;
            let mut expected_ids = Vec::new();
            for _ in 0..3 {
                if !succeeds {
                    expected_ids.push("type.mismatch");
                }
                if divisor == 0 {
                    expected_ids.push("type.division_by_zero");
                }
            }
            expected_ids.sort_unstable();
            let producer = fixture.environment.function("producer").unwrap();
            let mut expected_effects = vec!["fs"];
            if succeeds {
                expected_effects.push("net");
            }
            let mut consumer_effects = expected_effects.clone();
            if admitted {
                consumer_effects.push("time");
            }
            let mut observed_ids = diagnostic_ids(&diagnostics);
            observed_ids.sort_unstable();
            let mut producer_calls = generic_targets(&fixture, "producer");
            producer_calls.sort_unstable();
            let mut consumer_calls = generic_targets(&fixture, "consumer");
            consumer_calls.sort_unstable();
            let mut saved_calls = generic_targets(&fixture, "saved");
            saved_calls.sort_unstable();
            let expected = (
                expected_ids,
                if admitted { Type::int() } else { Type::Unknown },
                expected_effects,
                consumer_effects.clone(),
                consumer_effects,
                if succeeds { vec!["fixed"] } else { vec![] },
                if admitted {
                    vec!["fixed", "keep"]
                } else {
                    vec![]
                },
                match (admitted, succeeds) {
                    (true, _) => vec!["fixed", "keep"],
                    (false, true) => vec!["fixed"],
                    _ => vec![],
                },
            );
            let observed = (
                observed_ids,
                producer.return_type.clone(),
                effects(&fixture, "producer"),
                effects(&fixture, "consumer"),
                effects(&fixture, "saved"),
                producer_calls,
                consumer_calls,
                saved_calls,
            );
            if observed != expected {
                mismatches.push(format!(
                    "{call} / {divisor}: expected {expected:?}, got {observed:?}\n{diagnostics:#?}"
                ));
            }
        }
    }
    assert!(mismatches.is_empty(), "{}", mismatches.join("\n\n"));
}

fn effects<'a>(fixture: &'a Fixture, caller: &str) -> Vec<&'a str> {
    let mut effects = fixture
        .environment
        .function(caller)
        .unwrap()
        .effects
        .iter()
        .map(String::as_str)
        .collect::<Vec<_>>();
    effects.sort_unstable();
    effects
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
