use super::super::analysis_fixture::{Fixture, analyze, facts};
use super::{assert_divisor_without_mismatch, diagnostic_ids};
use crate::semantic_model::Type;
use veln_diagnostics::Diagnostic;

#[test]
fn rejected_fixed_call_result_cannot_supply_an_annotated_binding_constraint() {
    for (case, call, divisor, independent, expected) in [
        (
            "declared callee",
            "fixed(x / (1 - 1))",
            true,
            "relay(true)",
            Type::bool(),
        ),
        (
            "lexical callee",
            "local_fixed(x / (1 - 1))",
            true,
            "relay(true)",
            Type::bool(),
        ),
        (
            "ordinary inferred callee",
            "generic(true, x / (1 - 1))",
            true,
            "relay(true)",
            Type::bool(),
        ),
        (
            "explicit callee",
            "generic<Bool>(true, x / (1 - 1))",
            true,
            "relay(true)",
            Type::bool(),
        ),
        (
            "row callee",
            "row(callback, x / (1 - 1))",
            true,
            "relay(true)",
            Type::bool(),
        ),
        (
            "effect operation",
            "perform Supply::produce(x / (1 - 1))",
            true,
            "relay(true)",
            Type::bool(),
        ),
        (
            "rejected result only",
            "fixed(x / (1 - 1))",
            true,
            "",
            Type::Unknown,
        ),
        (
            "admitted fixed result",
            "fixed(x / (2 - 1))",
            false,
            "",
            Type::int(),
        ),
    ] {
        let source = format!(
            "effect Supply\n produce(value: Int) -> Int\nend\n\
             fn fixed(value: Int) -> Int\n value\nend\n\
             fn generic<T>(tag: T, value: Int) -> Int\n value\nend\n\
             fn row<effect E>(callback: fn() -> Int effects [...E], value: Int) -> Int effects [...E]\n value\nend\n\
             fn callback() -> Int effects [fs]\n 1\nend\n\
             fn keep<T>(value: T) -> T effects [net]\n value\nend\n\
             fn relay(value)\n value\nend\n\
             fn caller(x: Int) -> ()\n let local_fixed: fn(Int) -> Int = fixed\n\
             let bad: Int = {call}\n keep(bad)\n relay(bad)\n {independent}\n ()\nend\n"
        );
        let (fixture, diagnostics) = analyze(&source);
        let relay = fixture.environment.function("relay").unwrap();
        let caller = fixture.environment.function("caller").unwrap();
        assert_eq!(
            relay.params.as_slice(),
            std::slice::from_ref(&expected),
            "{case}: {diagnostics:#?}"
        );
        assert_eq!(relay.return_type, expected, "{case}: {diagnostics:#?}");
        let instances = &facts(&fixture, "caller").generic;
        if divisor {
            assert_eq!(
                instances.len(),
                0,
                "{case}: unexpected generic call instances"
            );
            assert!(
                !caller.effects.iter().any(|effect| effect == "net"),
                "{case}: {:?}",
                caller.effects
            );
            assert_divisor_without_mismatch(&diagnostics, case);
        } else {
            assert_eq!(
                instances.len(),
                1,
                "{case}: expected one generic call instance"
            );
            assert_eq!(
                instances.values().next().unwrap().ordinary_arguments,
                [Type::int()]
            );
            assert_eq!(caller.effects, ["net"], "{case}");
            assert!(diagnostics.is_empty(), "{case}: {diagnostics:#?}");
        }
    }
}

#[test]
fn rejected_branch_argument_cannot_supply_a_fixed_call_result_to_generic_inference() {
    let mut mismatches = Vec::new();
    for (branch, argument, cases) in [
        ("direct", "bad(x)", &[(0, "x", Type::int(), false)][..]),
        (
            "if",
            "if flag\n bad(x)\n else\n x\n end",
            &[
                (0, "x", Type::int(), false),
                (1, "true", Type::bool(), true),
            ],
        ),
        (
            "match",
            "match flag\n true => bad(x)\n _ => x\n end",
            &[
                (0, "x", Type::int(), false),
                (1, "true", Type::bool(), true),
            ],
        ),
    ] {
        for (divisor, second, item, admitted) in cases {
            let case = format!("{branch}, divisor {divisor}");
            eprintln!("{case}");
            let source = format!(
                "fn bad(x: Int)\n x / {divisor}\nend\n\
                 fn fixed(value: Int) -> Int\n value\nend\n\
                 fn take<T>(first: T, second: T, rest: Vec<T>) -> ()\n ()\nend\n\
                 pub fn demo(flag: Bool, x: Int) -> ()\n take(fixed({argument}) == x, {second}, [])\nend\n"
            );
            let (fixture, diagnostics) = analyze(&source);
            if let Some(mismatch) =
                fixed_call_publication_mismatch(&fixture, &diagnostics, item, *admitted)
            {
                mismatches.push(format!("{case}: {source}\n{mismatch}"));
            }
            #[cfg(feature = "typing-oracle")]
            if let Some(mismatch) = fixed_call_argument_evidence_mismatch(&fixture, item, *admitted)
            {
                mismatches.push(format!("{case}: {source}\n{mismatch}"));
            }
        }
    }
    assert!(mismatches.is_empty(), "{}", mismatches.join("\n\n"));
}

fn fixed_call_publication_mismatch(
    fixture: &Fixture,
    diagnostics: &[Diagnostic],
    item: &Type,
    admitted: bool,
) -> Option<String> {
    let expected = if admitted {
        (vec![], vec![("take", vec![item.clone()])])
    } else {
        (vec!["type.division_by_zero"], vec![])
    };
    let observed = (
        diagnostic_ids(diagnostics),
        facts(fixture, "demo")
            .generic
            .values()
            .map(|instance| {
                (
                    instance.target_name.as_str(),
                    instance.ordinary_arguments.as_slice().to_vec(),
                )
            })
            .collect::<Vec<_>>(),
    );
    (observed != expected).then(|| {
        format!("expected diagnostics and instances {expected:?}\nobserved {observed:?}\n{diagnostics:#?}")
    })
}

#[cfg(feature = "typing-oracle")]
fn fixed_call_argument_evidence_mismatch(
    fixture: &Fixture,
    item: &Type,
    admitted: bool,
) -> Option<String> {
    let bodies = crate::typing_oracle::observations::observe(fixture);
    let demo = bodies.last().unwrap();
    let mut decisions = demo
        .decisions
        .values()
        .map(|d| (d.target.as_str(), d.admitted))
        .collect::<Vec<_>>();
    decisions.sort_unstable();
    let vector = demo
        .decisions
        .values()
        .find(|d| d.target == "take")
        .and_then(|d| d.arguments.get(2))
        .and_then(|arg| demo.expressions.get(&arg.0))
        .and_then(|expr| expr.synthesized.as_ref())
        .map(|ty| ty.display_name());
    let expected = (
        vec![("bad", admitted), ("fixed", admitted), ("take", admitted)],
        Some(Type::vec(item.clone()).render()),
    );
    let observed = (decisions, vector);
    (observed != expected).then(|| {
        format!("expected call decisions and vector type {expected:?}\nobserved {observed:?}")
    })
}

#[test]
fn lexical_refusal_rejects_argument_evaluation_with_an_independent_value() {
    let mut mismatches = Vec::new();
    for (target, call) in [("fixed", "fixed"), ("forward", "forward<Int>")] {
        for (case, argument, admitted) in [
            (
                "discarded read",
                "begin\n evaluate()\n refused\n x\n end",
                false,
            ),
            (
                "one branch",
                "if flag\n evaluate()\n refused\n else\n x\n end",
                false,
            ),
            ("unrelated read", "begin\n evaluate()\n x\n x\n end", true),
        ] {
            eprintln!("{target}: {case}");
            let source = format!(
                "fn evaluate() -> () effects [fs]\n ()\nend\n\
                 fn fixed(value: Int) -> Int effects [stdio]\n value\nend\n\
                 fn forward<T>(value: T) -> T effects [stdio]\n value\nend\n\
                 fn caller(flag: Bool, x: Int) -> Int\n let refused: Int = x / 0\n {call}({argument})\nend\n"
            );
            let (fixture, diagnostics) = analyze(&source);
            if let Some(mismatch) =
                lexical_refusal_publication_mismatch(&fixture, &diagnostics, target, admitted)
            {
                mismatches.push(format!("{target}: {case}\n{source}\n{mismatch}"));
            }
            #[cfg(feature = "typing-oracle")]
            if let Some(mismatch) =
                lexical_refusal_argument_evidence_mismatch(&fixture, target, admitted)
            {
                mismatches.push(format!("{target}: {case}\n{source}\n{mismatch}"));
            }
        }
    }
    assert!(mismatches.is_empty(), "{}", mismatches.join("\n\n"));
}

fn lexical_refusal_publication_mismatch(
    fixture: &Fixture,
    diagnostics: &[Diagnostic],
    target: &str,
    admitted: bool,
) -> Option<String> {
    let expected_effects = if admitted {
        vec!["fs", "stdio"]
    } else {
        vec!["fs"]
    };
    let expected_instances = if admitted && target == "forward" {
        vec![vec![Type::int()]]
    } else {
        vec![]
    };
    let mut effects = fixture
        .environment
        .function("caller")
        .unwrap()
        .effects
        .clone();
    effects.sort_unstable();
    let observed = (
        diagnostic_ids(diagnostics),
        effects.iter().map(String::as_str).collect::<Vec<_>>(),
        facts(fixture, "caller")
            .generic
            .values()
            .map(|instance| instance.ordinary_arguments.to_vec())
            .collect::<Vec<_>>(),
    );
    let expected = (
        vec!["type.division_by_zero"],
        expected_effects,
        expected_instances,
    );
    (observed != expected).then(|| format!("expected {expected:?}, observed {observed:?}"))
}

#[cfg(feature = "typing-oracle")]
fn lexical_refusal_argument_evidence_mismatch(
    fixture: &Fixture,
    target: &str,
    admitted: bool,
) -> Option<String> {
    use crate::typing_oracle::observations::{Evidence, observe};

    let bodies = observe(fixture);
    let decision = bodies
        .last()
        .unwrap()
        .decisions
        .values()
        .find(|d| d.target == target)
        .unwrap();
    let slot = if admitted {
        Evidence::Accepted
    } else {
        Evidence::Rejected
    };
    (decision.admitted != admitted
        || decision.arguments.len() != 1
        || decision.arguments[0].1 != slot)
        .then(|| format!("expected admission {admitted}, slot {slot:?}; observed {decision:?}"))
}

#[test]
fn refused_local_callable_does_not_complete_its_arguments() {
    let mut mismatches = Vec::new();
    for operator in ["/", "%"] {
        for divisor in [0, 1] {
            eprintln!("{operator} {divisor}");
            let source = format!(
                "fn ints(xs: Vec<Int>) -> Int effects [fs]\n 1\nend\n\
                 fn make(n: Int) -> fn(Vec<Int>) -> Int effects [fs]\n ints\nend\n\
                 fn bools(xs: Vec<Bool>) -> Int\n 1\nend\n\
                 fn wrapper(x: Int)\n let xs = []\n\
                   let f: fn(Vec<Int>) -> Int effects [fs] = make(x {operator} {divisor})\n\
                   f(xs)\n bools(xs)\n xs\nend\n\
                 pub fn caller(x: Int) -> Vec<Bool> effects [fs]\n wrapper(x)\nend\n"
            );
            let (fixture, diagnostics) = analyze(&source);
            let wrapper = fixture.environment.function("wrapper").unwrap();
            let observed = (
                &wrapper.return_type,
                completed_vector_locals(&fixture, "wrapper"),
                wrapper
                    .effects
                    .iter()
                    .map(String::as_str)
                    .collect::<Vec<_>>(),
                super::diagnostic_ids(&diagnostics),
            );
            let expected_type = Type::vec(if divisor == 0 {
                Type::bool()
            } else {
                Type::int()
            });
            let expected = if divisor == 0 {
                (
                    &expected_type,
                    vec![expected_type.clone()],
                    vec![],
                    vec![super::divisor_diagnostic_id(operator)],
                )
            } else {
                (
                    &expected_type,
                    vec![expected_type.clone()],
                    vec!["fs"],
                    vec!["type.mismatch", "type.mismatch"],
                )
            };
            if observed != expected {
                mismatches.push(format!("{source}\nexpected {expected:?}, got {observed:?}"));
            }
        }
    }
    assert!(mismatches.is_empty(), "{}", mismatches.join("\n\n"));
}

fn completed_vector_locals(fixture: &Fixture, caller: &str) -> Vec<Type> {
    facts(fixture, caller)
        .completed_locals
        .values()
        .filter(|ty| ty.as_type().vec_part().is_some())
        .map(|ty| ty.as_type().clone())
        .collect()
}
