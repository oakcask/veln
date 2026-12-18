use super::*;

const DECLARATIONS: &str = "\
fn observe() -> Bool effects [fs]
 true
end
fn fixed<T>(seed: T, required: Int) -> Int effects [net]
 required
end
fn fixed_record<T>(seed: T, required: Int) -> {n: Int} effects [net]
 {n: required}
end
type Box
 Box(Int)
end
fn fixed_box<T>(seed: T, required: Int) -> Box effects [net]
 Box(required)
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
    for (dividend, after_operation, failed_arguments) in [
        ("fixed(observe(), false)", "", 1),
        ("fixed<Bool>(observe(), false)", "", 1),
        ("(observe() |> fixed(false))", "", 1),
        ("conflict(true, 1, observe())", "", 1),
        ("fixed_record(observe(), false).n", "", 1),
        (
            "(match fixed_box(observe(), false)\n Box::Box(n) => n",
            "\n end)",
            1,
        ),
        (
            "(if observe()\n fixed(true, false)\n else\n fixed(false, true)\n end)",
            "",
            2,
        ),
        ("fixed(observe(), 1)", "", 0),
    ] {
        for divisor in [0, 1] {
            let expr = format!("{dividend} / {divisor}{after_operation}");
            eprintln!("checking {expr}");
            let source = format!(
                "{DECLARATIONS}fn producer()\n {expr}\nend\n\
                 fn consumer() -> ()\n keep({expr})\n ()\nend\n\
                 fn saved() -> ()\n let value = {expr}\n keep(value)\n ()\nend\n"
            );
            let (fixture, diagnostics) = analyze(&source);
            let mut expected = CallOutcome::expected(failed_arguments, divisor == 0);
            if !after_operation.is_empty() && divisor == 0 {
                // In the match, the result depends on selecting an arm of a
                // rejected scrutinee, not just the type of a direct operand.
                expected
                    .diagnostic_ids
                    .push("type.private_inference_incomplete");
                expected.diagnostic_ids.sort_unstable();
            }
            let observed = CallOutcome::observe(&fixture, &diagnostics);
            if observed != expected {
                mismatches.push(format!(
                    "{expr}: expected {expected:?}, got {observed:?}\n{diagnostics:#?}"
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
    checked_pattern_bindings: [usize; 3],
    #[cfg(feature = "typing-oracle")]
    selected_patterns: [usize; 3],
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
            checked_pattern_bindings: CALLERS
                .map(|caller| facts(fixture, caller).pattern_bindings.len()),
            #[cfg(feature = "typing-oracle")]
            selected_patterns: CALLERS.map(|caller| facts(fixture, caller).selected_patterns.len()),
        }
    }

    fn expected(failed_arguments: usize, zero: bool) -> Self {
        let succeeds = failed_arguments == 0;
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
                    vec!["type.mismatch"; failed_arguments * CALLERS.len()],
                    vec!["type.division_by_zero"; if zero { CALLERS.len() } else { 0 }],
                ]
                .concat(),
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
            checked_pattern_bindings: [0; 3],
            #[cfg(feature = "typing-oracle")]
            selected_patterns: [0; 3],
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
    let mut mismatches = Vec::new();
    for (prefix, call, suffix) in [
        ("", "fixed", ""),
        ("", "fixed_record", ".n"),
        ("(", "fixed_result", "?).n"),
        ("(match ", "fixed_box", "\n Box::Box(n) => n\n end)"),
    ] {
        for (op, divisor) in [("/", 1), ("/", 0), ("%", 0)] {
            let case = format!("{call}(){suffix} {op} {divisor}");
            let source = format!(
                "{DECLARATIONS}fn empty<T>() -> Vec<T>
 []
end
\
                 fn fixed_result<T>(seed: T, required: Int) -> Result<{{n: Int}}, String> effects [net]
 Ok({{n: required}})
end
\
                 fn caller() -> Result<Int, String>
 let xs = empty()
\
                 {prefix}{call}(begin
 let speculative: Vec<Int> = xs
 observe()
 end, false){suffix} {op} {divisor}
\
                 let actual: Vec<Bool> = xs
 Ok(keep(2))
end
"
            );
            let (fixture, diagnostics) = analyze(&source);
            let mut expected = vec!["type.mismatch"];
            if divisor == 0 {
                expected.push(if op == "/" {
                    "type.division_by_zero"
                } else {
                    "type.remainder_by_zero"
                });
            }
            let instances = &facts(&fixture, "caller").generic;
            let mut observed_instances = instances
                .values()
                .map(|instance| {
                    (
                        instance.target_name.as_str(),
                        instance.ordinary_arguments[0].clone(),
                    )
                })
                .collect::<Vec<_>>();
            observed_instances.sort_by_key(|(name, _)| *name);
            let expected_instances = [("empty", Type::bool()), ("keep", Type::int())];
            let observed_effects = sorted(effects(&fixture, "caller"));
            if sorted(diagnostic_ids(&diagnostics)) != sorted(expected.clone())
                || observed_instances != expected_instances
                || observed_effects != ["fs", "time"]
            {
                mismatches.push(format!("{case}: expected {expected:?}, {expected_instances:?}, and effects [fs, time]; \
                    got {diagnostics:#?}, {observed_instances:?}, and {observed_effects:?}"));
            }
        }
    }
    assert!(mismatches.is_empty(), "{}", mismatches.join("\n\n"));
}
