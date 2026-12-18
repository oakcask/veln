mod dependent_calls;
mod required_inputs;

use super::analysis_fixture::{Fixture, analyze, facts};
use crate::semantic_model::Type;
use veln_diagnostics::Diagnostic;

#[test]
fn rejected_divisor_arguments_do_not_commit_generic_instances_or_effects() {
    for (case, setup, call, diagnostic) in [
        (
            "direct division",
            "",
            "keep(x / (1 - 1))",
            "type.division_by_zero",
        ),
        (
            "saved remainder",
            "let bad = x % 0",
            "keep(bad)",
            "type.remainder_by_zero",
        ),
        (
            "saved division with explicit arguments",
            "let bad = x / (1 - 1)",
            "keep<Int>(bad)",
            "type.division_by_zero",
        ),
    ] {
        let source = format!(
            "fn keep<T>(value: T) -> T effects [net]\n value\nend\n\
             fn rejected_only(x: Int) -> ()\n {setup}\n {call}\n ()\nend\n\
             fn with_independent(x: Int) -> ()\n {setup}\n {call}\n keep(true)\n ()\nend\n"
        );
        let (fixture, diagnostics) = analyze(&source);
        assert_eq!(
            diagnostics
                .iter()
                .map(|d| d.id.as_str())
                .collect::<Vec<_>>(),
            [diagnostic, diagnostic],
            "{case}: {diagnostics:#?}"
        );
        assert!(
            facts(&fixture, "rejected_only").generic.is_empty(),
            "{case}"
        );
        assert!(
            fixture
                .environment
                .function("rejected_only")
                .unwrap()
                .effects
                .is_empty(),
            "{case}"
        );
        let valid = facts(&fixture, "with_independent")
            .generic
            .values()
            .collect::<Vec<_>>();
        assert_eq!(valid.len(), 1, "{case}");
        assert_eq!(valid[0].ordinary_arguments, [Type::bool()], "{case}");
        assert_eq!(
            fixture
                .environment
                .function("with_independent")
                .unwrap()
                .effects,
            ["net"],
            "{case}"
        );
    }
}

#[test]
fn rejected_divisor_values_do_not_constrain_omitted_private_parameters() {
    for (case, binding, calls, expected) in [
        ("rejected only", "bad", "relay(bad)", Type::Unknown),
        (
            "rejected first",
            "bad",
            "relay(bad)\n relay(true)",
            Type::bool(),
        ),
        (
            "rejected last",
            "bad",
            "relay(true)\n relay(bad)",
            Type::bool(),
        ),
        (
            "written annotation",
            "bad: Int",
            "relay(bad)\n relay(true)",
            Type::bool(),
        ),
    ] {
        let source = format!(
            "fn relay(value)\n value\nend\n\
             fn caller(x: Int) -> ()\n let {binding} = x / (1 - 1)\n {calls}\n ()\nend\n"
        );
        let (fixture, diagnostics) = analyze(&source);
        let relay = fixture.environment.function("relay").unwrap();
        assert_eq!(
            relay.params.as_slice(),
            std::slice::from_ref(&expected),
            "{case}: {diagnostics:#?}"
        );
        assert_eq!(relay.return_type, expected, "{case}: {diagnostics:#?}");
        assert_eq!(
            diagnostics
                .iter()
                .filter(|d| d.id == "type.division_by_zero")
                .count(),
            1,
            "{case}: {diagnostics:#?}"
        );
    }
}

#[test]
fn static_divisor_rejection_follows_private_tail_values_not_body_admission() {
    for (case, body, expected) in [
        ("direct", "x / (1 - 1)", Type::Unknown),
        ("negated", "-(x / (1 - 1))", Type::Unknown),
        (
            "annotated",
            "let bad: Int = x / (1 - 1)\n bad",
            Type::Unknown,
        ),
        (
            "computed from a saved result",
            "let bad = x / (1 - 1)\n bad + 1",
            Type::Unknown,
        ),
        (
            "independent catch-all result",
            "match x / (1 - 1)\n _ => true\n end",
            Type::bool(),
        ),
        (
            "independent tail",
            "let _bad = x / (1 - 1)\n true",
            Type::bool(),
        ),
    ] {
        let source = format!("fn producer(x: Int)\n {body}\nend\n");
        let (fixture, diagnostics) = analyze(&source);
        assert_eq!(
            fixture
                .environment
                .function("producer")
                .unwrap()
                .return_type,
            expected,
            "{case}: {diagnostics:#?}"
        );
        assert_eq!(
            diagnostics
                .iter()
                .filter(|d| d.id == "type.division_by_zero")
                .count(),
            1,
            "{case}: {diagnostics:#?}"
        );
    }
}

#[test]
fn only_independent_calls_constrain_a_private_divisor_producer_and_consumer() {
    let mut mismatches = Vec::new();
    for (case, param, operator, divisor, independent_first, refused) in [
        (
            "late computed division, first",
            "x",
            "/",
            "(1 - 1)",
            false,
            true,
        ),
        (
            "late computed division, last",
            "x",
            "/",
            "(1 - 1)",
            true,
            true,
        ),
        ("late literal division", "x", "/", "0", false, true),
        ("late computed remainder", "x", "%", "(1 - 1)", false, true),
        ("late literal remainder", "x", "%", "0", true, true),
        (
            "known dividend, literal remainder",
            "x: Int",
            "%",
            "0",
            false,
            true,
        ),
        (
            "known dividend, computed division",
            "x: Int",
            "/",
            "(1 - 1)",
            true,
            true,
        ),
        ("nonzero division", "x", "/", "(2 - 1)", false, false),
        ("nonzero remainder", "x", "%", "(2 - 1)", false, false),
    ] {
        eprintln!("{case}");
        let source = private_divisor_source(param, operator, divisor, independent_first, refused);
        let (fixture, diagnostics) = analyze(&source);
        let observed = PrivateDivisorEvidence::observe(&fixture, &diagnostics);
        let expected = PrivateDivisorEvidence::expected(operator, refused);
        if observed != expected {
            mismatches.push(format!(
                "{case}: {source}\nexpected {expected:?}\nobserved {observed:?}\n{diagnostics:#?}"
            ));
        }
    }
    assert!(mismatches.is_empty(), "{}", mismatches.join("\n\n"));
}

fn private_divisor_source(
    param: &str,
    operator: &str,
    divisor: &str,
    independent_first: bool,
    refused: bool,
) -> String {
    let producer_call = "relay(bad(x))";
    let independent_call = "relay(true)";
    let calls = match (refused, independent_first) {
        (false, _) => producer_call.into(),
        (true, true) => format!("{independent_call}\n {producer_call}"),
        (true, false) => format!("{producer_call}\n {independent_call}"),
    };
    format!(
        "fn bad({param})\n x {operator} {divisor}\nend\n\
         fn relay(value)\n value\nend\n\
         pub fn demo(x: Int) -> ()\n {calls}\n ()\nend\n"
    )
}

#[derive(Debug, PartialEq, Eq)]
struct PrivateDivisorEvidence {
    producer_parameters: Vec<Type>,
    producer_result: Type,
    consumer_parameters: Vec<Type>,
    consumer_result: Type,
    diagnostic_ids: Vec<String>,
    #[cfg(feature = "typing-oracle")]
    call_decisions: Vec<(String, bool)>,
}

impl PrivateDivisorEvidence {
    fn observe(fixture: &Fixture, diagnostics: &[Diagnostic]) -> Self {
        let bad = fixture.environment.function("bad").unwrap();
        let relay = fixture.environment.function("relay").unwrap();
        Self {
            producer_parameters: bad.params.as_slice().to_vec(),
            producer_result: bad.return_type.clone(),
            consumer_parameters: relay.params.as_slice().to_vec(),
            consumer_result: relay.return_type.clone(),
            diagnostic_ids: diagnostics.iter().map(|d| d.id.clone()).collect(),
            #[cfg(feature = "typing-oracle")]
            call_decisions: observe_demo_call_decisions(fixture),
        }
    }

    fn expected(operator: &str, refused: bool) -> Self {
        let (producer_result, consumer_type, diagnostic_ids) = if refused {
            (
                Type::Unknown,
                Type::bool(),
                vec![divisor_diagnostic_id(operator).into()],
            )
        } else {
            (Type::int(), Type::int(), vec![])
        };
        Self {
            producer_parameters: vec![Type::int()],
            producer_result,
            consumer_parameters: vec![consumer_type.clone()],
            consumer_result: consumer_type,
            diagnostic_ids,
            #[cfg(feature = "typing-oracle")]
            call_decisions: if refused {
                vec![
                    ("bad".into(), false),
                    ("relay".into(), false),
                    ("relay".into(), true),
                ]
            } else {
                vec![("bad".into(), true), ("relay".into(), true)]
            },
        }
    }
}

#[cfg(feature = "typing-oracle")]
fn observe_demo_call_decisions(fixture: &Fixture) -> Vec<(String, bool)> {
    let bodies = crate::typing_oracle::observations::observe(fixture);
    let index = fixture
        .functions
        .iter()
        .position(|f| f.name.as_deref() == Some("demo"))
        .unwrap();
    let mut decisions = bodies[index]
        .decisions
        .values()
        .map(|decision| (decision.target.clone(), decision.admitted))
        .collect::<Vec<_>>();
    decisions.sort_unstable();
    decisions
}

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

fn divisor_diagnostic_id(operator: &str) -> &'static str {
    match operator {
        "/" => "type.division_by_zero",
        "%" => "type.remainder_by_zero",
        _ => panic!("unexpected operator: {operator}"),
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

fn diagnostic_ids(diagnostics: &[Diagnostic]) -> Vec<&str> {
    diagnostics.iter().map(|d| d.id.as_str()).collect()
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
fn explicit_compiler_known_divisor_refusal_blocks_private_return_completion() {
    let mut mismatches = Vec::new();
    for (case, operation, expected_result, wrapper_result, diagnostic, _admitted) in [
        (
            "zero division",
            "x / 0",
            "Int",
            Type::Unknown.render(),
            Some("type.division_by_zero"),
            false,
        ),
        (
            "zero remainder",
            "x % 0",
            "Int",
            Type::Unknown.render(),
            Some("type.remainder_by_zero"),
            false,
        ),
        (
            "nonzero with matching expectation",
            "x / 1",
            "Task<Int>",
            "Task<Int>".into(),
            None,
            true,
        ),
        // A mismatched result annotation does not reject valid call arguments.
        (
            "nonzero with mismatched expectation",
            "x / 1",
            "Int",
            "Task<Int>".into(),
            Some("type.mismatch"),
            true,
        ),
    ] {
        eprintln!("{case}");
        let source = format!(
            "fn entry(value: Int) -> Int\n value\nend\n\
             fn wrapper(x: Int)\n task::spawn_with<Int, Int>(entry, {operation})\nend\n\
             pub fn demo(x: Int) -> {expected_result} effects [concurrency]\n wrapper(x)\nend\n"
        );
        let (fixture, diagnostics) = analyze(&source);
        if let Some(mismatch) =
            spawn_wrapper_publication_mismatch(&fixture, &diagnostics, wrapper_result, diagnostic)
        {
            mismatches.push(format!("{case}: {source}\n{mismatch}"));
        }
        #[cfg(feature = "typing-oracle")]
        if let Some(mismatch) = spawn_wrapper_admission_mismatch(&fixture, _admitted) {
            mismatches.push(format!("{case}: {source}\n{mismatch}"));
        }
    }
    assert!(mismatches.is_empty(), "{}", mismatches.join("\n\n"));
}

fn spawn_wrapper_publication_mismatch(
    fixture: &Fixture,
    diagnostics: &[Diagnostic],
    wrapper_result: String,
    diagnostic: Option<&str>,
) -> Option<String> {
    let wrapper = fixture.environment.function("wrapper").unwrap();
    let observed = (
        wrapper.params.as_slice(),
        wrapper.return_type.render(),
        diagnostic_ids(diagnostics),
    );
    let expected = (
        &[Type::int()][..],
        wrapper_result,
        diagnostic.into_iter().collect::<Vec<_>>(),
    );
    (observed != expected).then(|| {
        format!("expected private signature and diagnostics {expected:?}\nobserved {observed:?}\n{diagnostics:#?}")
    })
}

#[cfg(feature = "typing-oracle")]
fn spawn_wrapper_admission_mismatch(fixture: &Fixture, admitted: bool) -> Option<String> {
    let bodies = crate::typing_oracle::observations::observe(fixture);
    let decision = |index: usize, target: &str| {
        bodies[index]
            .decisions
            .values()
            .find(|d| d.target == target)
            .map(|d| d.admitted)
    };
    let observed = (decision(1, "task::spawn_with"), decision(2, "wrapper"));
    let expected = (Some(admitted), Some(admitted));
    (observed != expected).then(|| {
        format!("expected spawn and wrapper admission {expected:?}\nobserved {observed:?}")
    })
}

#[test]
fn source_constructor_pattern_preserves_each_divisor_payloads_evidence() {
    for (case, argument, follow_up, expected) in [
        ("rejected payload", "bad", "", Type::Unknown),
        ("independent later call", "bad", "relay(true)", Type::bool()),
        ("independent payload", "good", "", Type::bool()),
    ] {
        for saved in [false, true] {
            let (prefix, suffix) = if saved {
                (
                    "begin\n let box_value: Box = Box(1 / (1 / 0), true)\n match box_value",
                    "\n end",
                )
            } else {
                ("match Box(1 / (1 / 0), true)", "")
            };
            let source = format!(
                "type Box\n Box(bad: Int, good: Bool)\nend\n\
                 fn relay(value)\n value\nend\n\
                 fn caller() -> ()\n relay({prefix}\n\
                 Box(bad, good) => {argument}\n end{suffix})\n {follow_up}\n ()\nend\n"
            );
            let case = format!("{case}, saved: {saved}");
            let (fixture, diagnostics) = analyze(&source);
            let relay = fixture.environment.function("relay").unwrap();
            assert_eq!(
                relay.params.as_slice(),
                std::slice::from_ref(&expected),
                "{case}: {diagnostics:#?}"
            );
            assert_eq!(relay.return_type, expected, "{case}: {diagnostics:#?}");
            assert_divisor_without_mismatch(&diagnostics, &case);
        }
    }
}

fn assert_divisor_without_mismatch(diagnostics: &[super::Diagnostic], case: &str) {
    assert_eq!(
        diagnostics
            .iter()
            .filter(|d| d.id == "type.division_by_zero")
            .count(),
        1,
        "{case}: {diagnostics:#?}"
    );
    assert!(
        diagnostics.iter().all(|d| d.id != "type.mismatch"),
        "{case}: {diagnostics:#?}"
    );
}

#[test]
fn lexical_divisor_recovery_tracks_the_visible_binding_across_scope_exit() {
    let source = concat!(
        "fn keep<T>(value: T) -> T\n value\nend\n",
        "fn caller(x: Int) -> ()\n",
        " let value: Int = x / 0\n",
        " keep<Int>(value)\n",
        " begin\n",
        "  defer\n   value\n   ()\n  end\n",
        "  let value: Bool = true\n",
        "  keep<Bool>(value)\n",
        "  ()\n",
        " end\n",
        " keep<Int>(value)\n",
        " begin\n  let scoped: Int = x % 0\n  keep<Int>(scoped)\n  ()\n end\n",
        " let scoped: String = \"clean\"\n",
        " keep<String>(scoped)\n ()\nend\n",
    );
    let (fixture, diagnostics) = analyze(source);
    let ids = diagnostics
        .iter()
        .map(|d| d.id.as_str())
        .collect::<Vec<_>>();
    assert_eq!(
        ids,
        ["type.division_by_zero", "type.remainder_by_zero"],
        "{diagnostics:#?}"
    );
    let mut arguments = facts(&fixture, "caller")
        .generic
        .values()
        .map(|instance| instance.ordinary_arguments[0].render())
        .collect::<Vec<_>>();
    arguments.sort();
    assert_eq!(arguments, ["Bool", "String"]);
}
