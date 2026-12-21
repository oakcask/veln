mod joined_payloads;

use super::analysis_fixture::{analyze, facts};
use crate::semantic_model::Type;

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
fn collection_equality_preserves_required_value_refusals() {
    let cases = [
        (
            "vector, refused call first",
            "[x / 0] == [1]",
            ["relay(bad)", "relay(1)"],
            Type::int(),
            [false, true],
            true,
        ),
        (
            "vector, refused call last",
            "[x / 0] == [1]",
            ["relay(1)", "relay(bad)"],
            Type::int(),
            [true, false],
            true,
        ),
        (
            "independent call in a clean vector member",
            "[x / 0, relay(1)] == [1]",
            ["relay(bad)", "relay(bad)"],
            Type::int(),
            [false, false],
            true,
        ),
        (
            "clean vector",
            "[x] == [1]",
            ["relay(bad)", "relay(true)"],
            Type::bool(),
            [true, true],
            false,
        ),
        (
            "dictionary key",
            "{(x / 0): 1} == {1: 1}",
            ["relay(bad)", "relay(1)"],
            Type::int(),
            [false, true],
            true,
        ),
        (
            "dictionary value alongside a clean entry",
            "{1: 1, 2: x / 0} == {1: 1, 2: 2}",
            ["relay(bad)", "relay(1)"],
            Type::int(),
            [false, true],
            true,
        ),
        (
            "selected sibling of a rejected vector",
            "{failed: [x / 0], kept: true}.kept",
            ["relay(bad)", "relay(true)"],
            Type::bool(),
            [true, true],
            true,
        ),
        (
            "if with a refused branch result",
            "if flag\n [x / 0] == [1]\n else\n true\n end",
            ["relay(bad)", "relay(1)"],
            Type::int(),
            [false, true],
            true,
        ),
        (
            "if with clean branch results",
            "if flag\n [x] == [1]\n else\n true\n end",
            ["relay(bad)", "relay(true)"],
            Type::bool(),
            [true, true],
            false,
        ),
        (
            "match testing the refused record field",
            "match {tested: x / 0, clean: true}\n {tested: 0} => false\n _ => true\n end",
            ["relay(bad)", "relay(1)"],
            Type::int(),
            [false, true],
            true,
        ),
        (
            "match testing a clean record field only",
            "match {tested: x / 0, clean: true}\n {clean: false} => false\n _ => true\n end",
            ["relay(bad)", "relay(true)"],
            Type::bool(),
            [true, true],
            true,
        ),
        (
            "match testing the refused constructor payload",
            "match Box(x / 0, true)\n Box(0, _) => false\n _ => true\n end",
            ["relay(bad)", "relay(1)"],
            Type::int(),
            [false, true],
            true,
        ),
        (
            "match testing a clean constructor payload only",
            "match Box(x / 0, true)\n Box(_, false) => false\n _ => true\n end",
            ["relay(bad)", "relay(true)"],
            Type::bool(),
            [true, true],
            true,
        ),
        (
            "match testing a refused field in a later arm",
            "match {tested: x / 0, clean: true}\n {clean: false} => false\n {tested: 0} => false\n _ => true\n end",
            ["relay(bad)", "relay(1)"],
            Type::int(),
            [false, true],
            true,
        ),
        (
            "conditional record with the refused field selected",
            "(if flag\n {tested: x / 0, clean: true}\n else\n {tested: 1, clean: false}\n end).tested == 1",
            ["relay(bad)", "relay(1)"],
            Type::int(),
            [false, true],
            true,
        ),
        (
            "conditional record with the clean sibling selected",
            "(if flag\n {tested: x / 0, clean: true}\n else\n {tested: 1, clean: false}\n end).clean",
            ["relay(bad)", "relay(true)"],
            Type::bool(),
            [true, true],
            true,
        ),
    ];
    let failures: Vec<_> = cases
        .into_iter()
        .filter_map(|(case, initializer, calls, expected, admitted, refused)| {
            check_required_value_refusal(case, initializer, calls, expected, admitted, refused)
        })
        .collect();
    assert!(failures.is_empty(), "{}", failures.join("\n\n"));
}

fn check_required_value_refusal(
    case: &str,
    initializer: &str,
    calls: [&str; 2],
    expected: Type,
    admitted: [bool; 2],
    refused: bool,
) -> Option<String> {
    eprintln!("{case}");
    let [first, second] = calls;
    let source = format!(
        "type Box\n Box(bad: Int, good: Bool)\nend\n\
         fn relay(value)\n value\nend\n\
         fn caller(flag: Bool, x: Int) -> ()\n let bad: Bool = {initializer}\n {first}\n {second}\n ()\nend\n"
    );
    let (fixture, diagnostics) = analyze(&source);
    let relay = fixture.environment.function("relay").unwrap();
    let expected_diagnostics: &[_] = if refused {
        &["type.division_by_zero"]
    } else {
        &[]
    };
    let diagnostic_ids = diagnostics
        .iter()
        .map(|d| d.id.as_str())
        .collect::<Vec<_>>();
    let observed = observe_caller_admission(&fixture);

    if relay.params.as_slice() != std::slice::from_ref(&expected)
        || relay.return_type != expected
        || diagnostic_ids != expected_diagnostics
        || observed
            .as_ref()
            .is_some_and(|observed| *observed != admitted)
    {
        Some(format!(
            "{case}: expected {expected:?} -> {expected:?}, \
             diagnostics {expected_diagnostics:?}, call admission {admitted:?}; \
             got {:?} -> {:?}, diagnostics {diagnostic_ids:?}, call admission {observed:?}\n{source}",
            relay.params, relay.return_type,
        ))
    } else {
        None
    }
}

fn observe_caller_admission(fixture: &super::analysis_fixture::Fixture) -> Option<Vec<bool>> {
    #[cfg(feature = "typing-oracle")]
    {
        let (_, bodies) = crate::typing_oracle::observations::observe_module(fixture);
        let caller = &fixture.functions[1];
        Some(
            caller
                .body
                .iter()
                .filter_map(|line| {
                    let veln_ast::BodyLineKind::Expr { expr } = &line.kind else {
                        return None;
                    };
                    bodies[1].decisions.get(&expr.node_id).map(|d| d.admitted)
                })
                .collect(),
        )
    }
    #[cfg(not(feature = "typing-oracle"))]
    {
        let _ = fixture;
        None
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
fn required_inputs_control_result_evidence_after_binding() {
    for (case, initializer) in [
        (
            "first condition",
            "if x / {divisor} == 0\n 7\n else\n 8\n end",
        ),
        (
            "later condition",
            "if false\n 7\n else if x / {divisor} == 0\n 8\n else\n 9\n end",
        ),
        (
            "scalar scrutinee",
            "match x / {divisor}\n 0 => 7\n _ => 8\n end",
        ),
        (
            "handler argument",
            "handle perform Ask::value() with ask(x / {divisor})",
        ),
    ] {
        for (divisor, follow_up, expected) in
            [("0", "relay(true)", Type::bool()), ("1", "", Type::int())]
        {
            let case = format!("{case}, divisor {divisor}");
            eprintln!("{case}");
            let initializer = initializer.replace("{divisor}", divisor);
            let source = format!(
                "effect Ask\n value() -> Int\nend\n\
                 handler ask(offset: Int) for Ask\n value() => offset\nend\n\
                 fn keep<T>(value: T) -> T effects [net]\n value\nend\n\
                 fn relay(value)\n value\nend\n\
                 fn caller(x: Int) -> ()\n let value: Int = {initializer}\n \
                 keep(value)\n relay(value)\n {follow_up}\n ()\nend\n"
            );
            let (fixture, diagnostics) = analyze(&source);
            let relay = fixture.environment.function("relay").unwrap();
            let caller = fixture.environment.function("caller").unwrap();
            assert_eq!(
                relay.params.as_slice(),
                std::slice::from_ref(&expected),
                "{case}: {diagnostics:#?}"
            );
            assert_eq!(relay.return_type, expected, "{case}");
            let generic_args = facts(&fixture, "caller")
                .generic
                .values()
                .map(|instance| instance.ordinary_arguments.to_vec())
                .collect::<Vec<_>>();
            if divisor == "0" {
                assert_required_input_divisor_diagnostic(&source, &diagnostics, &case);
                assert!(generic_args.is_empty(), "{case}: {generic_args:?}");
                assert!(caller.effects.is_empty(), "{case}: {:?}", caller.effects);
            } else {
                assert!(diagnostics.is_empty(), "{case}: {diagnostics:#?}");
                assert_eq!(generic_args, [vec![Type::int()]], "{case}");
                assert_eq!(caller.effects, ["net"], "{case}");
            }
        }
    }
}

#[test]
fn rejected_condition_blocks_a_direct_call_argument() {
    let source = "fn keep<T>(value: T) -> T effects [net]\n value\nend\n\
                  fn caller(x: Int) -> ()\n keep(if x / 0 == 0\n 7\n else\n 8\n end)\n ()\nend\n";
    let (fixture, diagnostics) = analyze(source);
    assert_required_input_divisor_diagnostic(source, &diagnostics, "direct argument");
    assert!(facts(&fixture, "caller").generic.is_empty());
    assert!(
        fixture
            .environment
            .function("caller")
            .unwrap()
            .effects
            .is_empty()
    );
}

fn assert_required_input_divisor_diagnostic(
    source: &str,
    diagnostics: &[veln_diagnostics::Diagnostic],
    case: &str,
) {
    assert_eq!(diagnostics.len(), 1, "{case}: {diagnostics:#?}");
    assert_eq!(diagnostics[0].id, "type.division_by_zero", "{case}");
    let operation_start = source.find("x / 0").unwrap();
    let divisor = diagnostics[0].span.as_ref().unwrap();
    assert_eq!(
        divisor.start.offset,
        operation_start + "x / ".len(),
        "{case}"
    );
    assert_eq!(
        divisor.end.offset,
        operation_start + "x / 0".len(),
        "{case}"
    );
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
fn refused_application_cannot_supply_a_private_result_expectation() {
    for (case, setup, application, independent, result, admitted) in [
        (
            "refused direct",
            "",
            "make(x / 0)",
            true,
            Type::bool(),
            false,
        ),
        (
            "refused saved argument",
            "let bad: Int = x / 0",
            "make(bad)",
            true,
            Type::bool(),
            false,
        ),
        (
            "refused prefix with an independent nested call",
            "",
            "make(begin\n x / 0\n let checked_nested: Vec<Bool> = nested(1)\n 1\n end)",
            true,
            Type::bool(),
            false,
        ),
        (
            "refused pipeline",
            "",
            "(x / 0) |> make()",
            true,
            Type::bool(),
            false,
        ),
        ("independent only", "", "", true, Type::bool(), false),
        ("clean direct", "", "make(x)", false, Type::int(), true),
        (
            "clean pipeline",
            "",
            "x |> make()",
            false,
            Type::int(),
            true,
        ),
    ] {
        let caller = if application.is_empty() {
            String::new()
        } else {
            format!(
                "fn caller(x: Int) -> ()\n {setup}\n let result: Vec<Int> = {application}\n ()\nend\n"
            )
        };
        let independent = if independent {
            "fn independent() -> Vec<Bool>\n make(1)\nend\n"
        } else {
            ""
        };
        let nested = if application.contains("nested(1)") {
            "fn nested(value: Int)\n []\nend\n"
        } else {
            ""
        };
        let source = format!("fn make(value: Int)\n []\nend\n{nested}{caller}{independent}");
        let (fixture, diagnostics) = analyze(&source);
        assert_eq!(
            diagnostics
                .iter()
                .map(|d| d.id.as_str())
                .collect::<Vec<_>>(),
            if !application.is_empty() && !admitted {
                vec!["type.division_by_zero"]
            } else {
                vec![]
            },
            "{case}: {diagnostics:#?}",
        );
        assert_eq!(
            fixture.environment.function("make").unwrap().return_type,
            Type::vec(result),
            "{case}"
        );
        if !nested.is_empty() {
            assert_eq!(
                fixture.environment.function("nested").unwrap().return_type,
                Type::vec(Type::bool()),
                "{case}"
            );
        }
        #[cfg(feature = "typing-oracle")]
        {
            let (_, bodies) = crate::typing_oracle::observations::observe_module(&fixture);
            for (index, function) in fixture.functions.iter().enumerate() {
                let (initializer, expected) = match function.name.as_deref() {
                    Some("caller") => (true, admitted),
                    Some("independent") => (false, true),
                    _ => continue,
                };
                let (veln_ast::BodyLineKind::Let { expr, .. }
                | veln_ast::BodyLineKind::Expr { expr }) =
                    &function.body[function.body.len() - 1 - usize::from(initializer)].kind
                else {
                    panic!("{case}: expected a call line");
                };
                let call = match &expr.kind {
                    veln_ast::ExprKind::Binary {
                        op: veln_ast::BinaryOp::PipeGreater,
                        right,
                        ..
                    } => right,
                    _ => expr,
                };
                assert_eq!(
                    bodies[index]
                        .decisions
                        .get(&call.node_id)
                        .map(|d| d.admitted),
                    Some(expected),
                    "{case}: {:?}",
                    function.name
                );
            }
        }
    }
}
