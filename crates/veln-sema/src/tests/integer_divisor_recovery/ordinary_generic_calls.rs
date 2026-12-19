mod branch_evidence;
mod constructor_paths;
mod selected_results;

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
fn one() -> Int effects [time]
 1
end
fn fixed_callable<T>(seed: T, required: Int) -> {f: fn() -> Int effects [time]} effects [net]
 {f: one}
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
fn fixed_generic_callable_divisor_evidence_follows_the_field_and_local_call() {
    let declarations = "\
fn mono(required: Int) -> {f: fn() -> Int effects [time]} effects [net]
 {f: one}
end
fn yes() -> Bool
 true
end
fn fixed_bool<T>(seed: T, required: Int) -> {f: fn() -> Bool}
 {f: yes}
end
fn dependent<T>(seed: T, required: Int, f: fn() -> T) -> {f: fn() -> T}
 {f: f}
end
";
    let zero = "type.division_by_zero";
    let mismatch = "type.mismatch";
    let unresolved = "name.unresolved";
    let mut mismatches = Vec::new();
    for (case, binding, divisor, ids, generic, invocation_effects, admitted_calls) in [
        (
            "refused fixed callable field with zero divisor",
            "let f = fixed_callable(observe(), false).f",
            0,
            &[zero, mismatch][..],
            &[][..],
            &["fs"][..],
            &["observe"][..],
        ),
        (
            "refused fixed callable field with nonzero divisor",
            "let f = fixed_callable(observe(), false).f",
            1,
            &[mismatch],
            &[],
            &["fs"],
            &["observe"],
        ),
        (
            "monomorphic written callable field",
            "let f = mono(false).f",
            0,
            &[zero, mismatch],
            &[],
            &[],
            &["f"],
        ),
        (
            "admitted generic factory and callable with zero divisor",
            "let f = fixed_callable(observe(), 1).f",
            0,
            &[zero],
            &["fixed_callable"],
            &["fs", "net", "time"],
            &["f", "fixed_callable", "observe"],
        ),
        (
            "admitted generic factory and callable with nonzero divisor",
            "let f = fixed_callable(observe(), 1).f",
            1,
            &[],
            &["fixed_callable"],
            &["fs", "net", "time"],
            &["f", "fixed_callable", "observe"],
        ),
        (
            "refused fixed callable fields joined by if",
            "let f = (if observe()\n fixed_callable(true, false)\n else\n fixed_callable(true, false)\n end).f",
            0,
            &[zero, mismatch, mismatch],
            &[],
            &["fs"],
            &["observe"],
        ),
        (
            "refused fixed callable fields joined by if then destructured",
            "let {f: f} = if observe()\n fixed_callable(true, false)\n else\n fixed_callable(true, false)\n end",
            0,
            &[zero, mismatch, mismatch],
            &[],
            &["fs"],
            &["observe"],
        ),
        (
            "refused fixed callable fields joined by match",
            "let f = (match observe()\n true => fixed_callable(true, false)\n false => fixed_callable(true, false)\n end).f",
            0,
            &[zero, mismatch, mismatch],
            &[],
            &["fs"],
            &["observe"],
        ),
        (
            "refused fixed callable fields joined by match with nonzero divisor",
            "let f = (match observe()\n true => fixed_callable(true, false)\n false => fixed_callable(true, false)\n end).f",
            1,
            &[mismatch, mismatch],
            &[],
            &["fs"],
            &["observe"],
        ),
        (
            "admitted fixed callable fields joined by if",
            "let f = (if observe()\n fixed_callable(true, 1)\n else\n fixed_callable(true, 1)\n end).f",
            0,
            &[zero],
            &["fixed_callable", "fixed_callable"],
            &["fs", "net", "time"],
            &["f", "fixed_callable", "fixed_callable", "observe"],
        ),
        (
            "refused fixed Bool callable fields joined by if",
            "let f = (if observe()\n fixed_bool(true, false)\n else\n fixed_bool(true, false)\n end).f",
            0,
            &[unresolved, mismatch, mismatch],
            &[],
            &["fs"],
            &["observe"],
        ),
        (
            "refused fixed Bool result",
            "let f = fixed_bool(observe(), false).f",
            0,
            &[unresolved, mismatch],
            &[],
            &["fs"],
            &["observe"],
        ),
        (
            "wrong factory arity",
            "let f = fixed_callable(observe()).f",
            0,
            &["core.call_arity_mismatch", unresolved],
            &[],
            &["fs"],
            &["observe"],
        ),
        (
            "callable result depends on the factory type argument",
            "let f = dependent(1, false, pure_one).f",
            0,
            &[unresolved, mismatch],
            &[],
            &[],
            &[],
        ),
    ] {
        eprintln!("{case}");
        let source = format!(
            "{DECLARATIONS}{declarations}fn pure_one() -> Int\n 1\nend\n\
             fn caller() -> Int\n {binding}\n f() / {divisor}\nend\n"
        );
        let (fixture, diagnostics) = analyze(&source);
        let expected = (ids.to_vec(), generic.to_vec(), invocation_effects.to_vec());
        let observed = generic_call_observations(&fixture, &diagnostics, "caller");
        if observed != expected {
            mismatches.push(format!(
                "{case}: expected {expected:?}, got {observed:?}\n{source}\n{diagnostics:#?}"
            ));
        }
        #[cfg(feature = "typing-oracle")]
        {
            let bodies = crate::typing_oracle::observations::observe(&fixture);
            let admitted = call_decisions(&fixture, &bodies, "caller")
                .into_iter()
                .filter_map(|(target, admitted)| admitted.then_some(target))
                .collect::<Vec<_>>();
            if admitted != admitted_calls {
                mismatches.push(format!(
                    "{case}: expected admitted calls {admitted_calls:?}, got {admitted:?}\n{source}"
                ));
            }
        }
        #[cfg(not(feature = "typing-oracle"))]
        let _ = admitted_calls;
    }
    assert!(mismatches.is_empty(), "{}", mismatches.join("\n\n"));
}

#[test]
fn fixed_generic_divisor_evidence_does_not_publish_tentative_binding_completion() {
    let mut mismatches = Vec::new();
    for (prefix, call, suffix, dividend, mismatch_count) in [
        ("", "fixed", "", "", 1),
        ("", "fixed_record", ".n", "", 1),
        ("(", "fixed_result", "?).n", "", 1),
        ("(match ", "fixed_box", "\n Box::Box(n) => n\n end)", "", 1),
        ("let f = ", "fixed_callable", ".f", "\n f()", 1),
        (
            "let f = (if true\n ",
            "fixed_callable",
            "\n else\n fixed_callable(true, false)\n end).f",
            "\n f()",
            2,
        ),
    ] {
        for (op, divisor) in [("/", 1), ("/", 0), ("%", 0)] {
            let case = format!("{prefix}{call}(){suffix}{dividend} {op} {divisor}");
            eprintln!("{case}");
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
 end, false){suffix}{dividend} {op} {divisor}
\
                 let actual: Vec<Bool> = xs
 Ok(keep(2))
end
"
            );
            let (fixture, diagnostics) = analyze(&source);
            let mut expected = vec!["type.mismatch"; mismatch_count];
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

fn generic_call_observations<'a>(
    fixture: &'a Fixture,
    diagnostics: &'a [Diagnostic],
    caller: &str,
) -> (Vec<&'a str>, Vec<&'a str>, Vec<&'a str>) {
    (
        sorted(diagnostic_ids(diagnostics)),
        sorted(generic_targets(fixture, caller)),
        sorted(effects(fixture, caller)),
    )
}

#[test]
fn ordinary_generic_arity_does_not_hide_a_required_divisor_refusal() {
    let mut mismatches = Vec::new();
    for (case, extra_param, args, required_refusal) in [
        ("exact arity", "", "{op}", true),
        ("surplus input", "", "{op}, x", true),
        ("missing input", ", missing: Bool", "{op}", true),
        ("refusal only in surplus input", "", "x, {op}", false),
    ] {
        for operator in ["/", "%"] {
            for divisor in [0, 1] {
                eprintln!("{case}, {operator} {divisor}");
                let args = args.replace("{op}", &format!("x {operator} {divisor}"));
                let source = format!(
                    "fn id<T>(v: T{extra_param}) -> T effects [net]\n v\nend\n\
                     fn fixed(n: Int) -> Int effects [fs]\n n\nend\n\
                     fn producer(x: Int)\n fixed(id({args}))\nend\n\
                     pub fn caller(x: Int) -> Bool effects [fs, net]\n producer(x)\nend\n"
                );
                let (fixture, diagnostics) = analyze(&source);
                let signature = fixture.environment.function("producer").unwrap();
                let admitted = case == "exact arity" && divisor != 0;
                let refused = required_refusal && divisor == 0;
                let mut expected_ids = Vec::new();
                if case != "exact arity" {
                    expected_ids.push("core.call_arity_mismatch");
                }
                if divisor == 0 {
                    expected_ids.push(divisor_diagnostic_id(operator));
                }
                if !refused {
                    expected_ids.push("type.mismatch");
                }
                expected_ids.sort_unstable();
                let expected = (
                    if refused { Type::Unknown } else { Type::int() },
                    expected_ids,
                    if admitted { vec!["id"] } else { vec![] },
                    if admitted { vec!["fs", "net"] } else { vec![] },
                );
                let (ids, targets, effects) =
                    generic_call_observations(&fixture, &diagnostics, "producer");
                let observed = (signature.return_type.clone(), ids, targets, effects);
                if observed != expected {
                    mismatches.push(format!(
                        "{case}: expected {expected:?}, got {observed:?}\n{source}"
                    ));
                }
            }
        }
    }
    assert!(mismatches.is_empty(), "{}", mismatches.join("\n\n"));
}

#[test]
fn wrong_arity_does_not_publish_required_arguments_local_completions() {
    let mut mismatches = Vec::new();
    for (case, divisor, extra, completed_as_bool, ids) in [
        (
            "extra input after divisor refusal",
            0,
            ", x",
            true,
            &["core.call_arity_mismatch", "type.division_by_zero"][..],
        ),
        (
            "extra input after clean evaluation",
            1,
            ", x",
            true,
            &["core.call_arity_mismatch"][..],
        ),
        ("accepted invocation", 1, "", false, &["type.mismatch"][..]),
    ] {
        eprintln!("{case}");
        let source = format!(
            "fn ints(xs: Vec<Int>) -> Int\n 1\nend\n\
             fn bools(xs: Vec<Bool>) -> Int\n 1\nend\n\
             fn id<T>(v: T) -> T effects [net]\n v\nend\n\
             fn wrapper(x: Int)\n let xs = []\n id(begin\n ints(xs)\n x / {divisor}\n end{extra})\n bools(xs)\n xs\nend\n"
        );
        let (fixture, diagnostics) = analyze(&source);
        let signature = fixture.environment.function("wrapper").unwrap();
        let completed = facts(&fixture, "wrapper")
            .completed_locals
            .values()
            .map(|ty| ty.as_type().clone())
            .collect::<Vec<_>>();
        let expected_type = Type::vec(if completed_as_bool {
            Type::bool()
        } else {
            Type::int()
        });
        let expected = (
            &expected_type,
            vec![expected_type.clone()],
            ids.to_vec(),
            if completed_as_bool {
                vec![]
            } else {
                vec!["id"]
            },
            if completed_as_bool {
                vec![]
            } else {
                vec!["net"]
            },
        );
        let (ids, targets, effects) = generic_call_observations(&fixture, &diagnostics, "wrapper");
        let observed = (&signature.return_type, completed, ids, targets, effects);
        if observed != expected {
            mismatches.push(format!(
                "{case}: expected {expected:?}, got {observed:?}\n{source}"
            ));
        }
    }
    assert!(mismatches.is_empty(), "{}", mismatches.join("\n\n"));
}
