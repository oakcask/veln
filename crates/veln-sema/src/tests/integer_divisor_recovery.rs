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
        let producer_call = "relay(bad(x))";
        let independent_call = "relay(true)";
        let calls = match (refused, independent_first) {
            (false, _) => producer_call.into(),
            (true, true) => format!("{independent_call}\n {producer_call}"),
            (true, false) => format!("{producer_call}\n {independent_call}"),
        };
        let source = format!(
            "fn bad({param})\n x {operator} {divisor}\nend\n\
             fn relay(value)\n value\nend\n\
             pub fn demo(x: Int) -> ()\n {calls}\n ()\nend\n"
        );
        let (fixture, diagnostics) = analyze(&source);
        let bad = fixture.environment.function("bad").unwrap();
        let relay = fixture.environment.function("relay").unwrap();
        let relay_type = if refused { Type::bool() } else { Type::int() };
        let actual = (
            bad.params.as_slice(),
            &bad.return_type,
            relay.params.as_slice(),
            &relay.return_type,
            diagnostics
                .iter()
                .map(|d| d.id.as_str())
                .collect::<Vec<_>>(),
        );
        let bad_type = if refused { Type::Unknown } else { Type::int() };
        let expected_ids = if refused {
            vec![divisor_diagnostic_id(operator)]
        } else {
            vec![]
        };
        let bad_param = Type::int();
        let expected = (
            std::slice::from_ref(&bad_param),
            &bad_type,
            std::slice::from_ref(&relay_type),
            &relay_type,
            expected_ids,
        );
        if actual != expected {
            mismatches.push(format!(
                "{case}: {source}\nexpected {expected:?}\nobserved {actual:?}\n{diagnostics:#?}"
            ));
        }
        #[cfg(feature = "typing-oracle")]
        {
            let bodies = crate::typing_oracle::observations::observe(&fixture);
            let body = &bodies[2];
            let mut decisions = body
                .decisions
                .values()
                .map(|decision| (decision.target.as_str(), decision.admitted))
                .collect::<Vec<_>>();
            decisions.sort_unstable();
            let expected = if refused {
                vec![("bad", false), ("relay", false), ("relay", true)]
            } else {
                vec![("bad", true), ("relay", true)]
            };
            if decisions != expected {
                mismatches.push(format!(
                    "{case}: {source}\nexpected {expected:?}\nobserved {decisions:?}"
                ));
            }
        }
    }
    assert!(mismatches.is_empty(), "{}", mismatches.join("\n\n"));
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
    let mut mismatches = Vec::new();
    for (case, annotation, initializer, admitted_type) in required_input_cases() {
        for operator in ["/", "%"] {
            for (divisor, follow_up) in [(0, "relay(true)"), (1, "")] {
                let operation = format!("x {operator} {divisor}");
                let case = format!("{case}, {operation}");
                eprintln!("{case}");
                let private_producer = initializer.contains("produce");
                let initializer = initializer.replace("{op}", &operation);
                let mut source = required_input_source(annotation, &initializer, follow_up);
                if private_producer {
                    source = format!("fn produce(x: Int)\n {operation}\nend\n{source}");
                }
                let expected = if divisor == 0 {
                    RequiredInputEvidence::refused(operator)
                } else {
                    RequiredInputEvidence::admitted(&admitted_type)
                };
                let observed = required_input_evidence(&source);
                if observed != expected {
                    mismatches.push(format!(
                        "{case}: {source}\nexpected {expected:?}\nobserved {observed:?}"
                    ));
                }
            }
        }
    }
    assert!(mismatches.is_empty(), "{}", mismatches.join("\n\n"));
}

fn required_input_cases() -> [(&'static str, &'static str, &'static str, Type); 17] {
    [
        (
            "first condition",
            "Int",
            "if {op} == 0\n 7\n else\n 8\n end",
            Type::int(),
        ),
        (
            "later condition",
            "Int",
            "if false\n 7\n else if {op} == 0\n 8\n else\n 9\n end",
            Type::int(),
        ),
        (
            "scalar scrutinee",
            "Int",
            "match {op}\n 0 => 7\n _ => 8\n end",
            Type::int(),
        ),
        (
            "handler argument",
            "Int",
            "handle perform Ask::value() with ask({op})",
            Type::int(),
        ),
        (
            "vector element",
            "Vec<Int>",
            "[7, {op}]",
            Type::vec(Type::int()),
        ),
        (
            "vector element from a match result",
            "Vec<Int>",
            "[7, match true\n _ => {op}\n end]",
            Type::vec(Type::int()),
        ),
        (
            "dictionary value",
            "Dict<String, Int>",
            r#"{"value": {op}}"#,
            Type::dict(Type::string(), Type::int()),
        ),
        (
            "dictionary key",
            "Dict<Int, String>",
            r#"{{op}: "value"}"#,
            Type::dict(Type::int(), Type::string()),
        ),
        (
            "tested record field before fallback",
            "Int",
            "begin\n let pair = {bad: {op}, good: 7}\n match pair\n \
             {bad: 0, good: good} => good\n _ => pair.bad\n end\n end",
            Type::int(),
        ),
        (
            "tested nested field in a later arm",
            "Int",
            "begin\n let pair = {tag: false, nested: {bad: {op}}, good: 7}\n match pair\n \
             {tag: true, good: good} => good\n {nested: {bad: 0}} => 8\n _ => 9\n end\n end",
            Type::int(),
        ),
        (
            "tested constructor payload",
            "Int",
            "match Box({op}, 7)\n Box(0, good) => good\n _ => 8\n end",
            Type::int(),
        ),
        (
            "dictionary value with a rejected constructor payload",
            "Dict<String, Box>",
            r#"{"value": Box({op}, 7)}"#,
            Type::dict(Type::string(), Type::named("Box", vec![])),
        ),
        (
            "schema encode argument",
            "Int",
            "if (encode Packet from {value: {op}}) == (encode Packet from {value: 7})\n \
             7\n else\n 8\n end",
            Type::int(),
        ),
        (
            "schema encode argument through Result propagation",
            "ByteChunk",
            "(encode Packet from {value: {op}})?",
            Type::named("ByteChunk", vec![]),
        ),
        (
            "annotated result of an omitted private return",
            "Int",
            "produce(x)",
            Type::int(),
        ),
        (
            "locally aliased callable with an omitted private return",
            "Int",
            "begin\n let alias = produce\n alias(x)\n end",
            Type::int(),
        ),
        (
            "schema Result propagation with an omitted private return",
            "ByteChunk",
            "(encode Packet from {value: produce(x)})?",
            Type::named("ByteChunk", vec![]),
        ),
    ]
}

fn required_input_source(annotation: &str, initializer: &str, follow_up: &str) -> String {
    let (result_type, tail) = if annotation == "ByteChunk" {
        ("Result<(), EncodeError>", "Ok(())")
    } else {
        ("()", "()")
    };
    format!(
        "effect Ask\n value() -> Int\nend\n\
         handler ask(offset: Int) for Ask\n value() => offset\nend\n\
         schema Packet\n format binary\n value: UInt8\nend\n\
         type Box\n Box(bad: Int, good: Int)\n Empty\nend\n\
         fn keep<T>(value: T) -> T effects [net]\n value\nend\n\
         fn relay(value)\n value\nend\n\
         fn caller(x: Int) -> {result_type}\n let value: {annotation} = {initializer}\n \
         keep(value)\n relay(value)\n {follow_up}\n {tail}\nend\n"
    )
}

#[derive(Debug, PartialEq, Eq)]
struct RequiredInputEvidence {
    parameters: Vec<String>,
    result: String,
    generic_arguments: Vec<Vec<String>>,
    effects: Vec<String>,
    diagnostic_ids: Vec<String>,
}

impl RequiredInputEvidence {
    fn refused(operator: &str) -> Self {
        let result = Type::bool().render();
        Self {
            parameters: vec![result.clone()],
            result,
            generic_arguments: vec![],
            effects: vec![],
            diagnostic_ids: vec![divisor_diagnostic_id(operator).into()],
        }
    }

    fn admitted(ty: &Type) -> Self {
        let result = ty.render();
        Self {
            parameters: vec![result.clone()],
            generic_arguments: vec![vec![result.clone()]],
            result,
            effects: vec!["net".into()],
            diagnostic_ids: vec![],
        }
    }
}

fn required_input_evidence(source: &str) -> RequiredInputEvidence {
    let (fixture, diagnostics) = analyze(source);
    let relay = fixture.environment.function("relay").unwrap();
    let caller = fixture.environment.function("caller").unwrap();
    RequiredInputEvidence {
        parameters: relay.params.iter().map(Type::render).collect(),
        result: relay.return_type.render(),
        generic_arguments: facts(&fixture, "caller")
            .generic
            .values()
            .map(|instance| {
                instance
                    .ordinary_arguments
                    .iter()
                    .map(Type::render)
                    .collect()
            })
            .collect(),
        effects: caller.effects.clone(),
        diagnostic_ids: diagnostics.into_iter().map(|d| d.id).collect(),
    }
}

#[test]
fn unrelated_rejected_values_do_not_erase_selected_result_evidence() {
    for (case, initializer) in [
        (
            "ignored field",
            "begin\n let pair = {bad: x / 0, good: 7}\n match pair\n \
             {bad: _, good: good} => good\n end\n end",
        ),
        (
            "tested independent field",
            "begin\n let pair = {bad: x / 0, tag: false, good: 7}\n match pair\n \
             {bad: ignored, tag: true, good: good} => good\n _ => 8\n end\n end",
        ),
        (
            "catch-all before a test of the rejected field",
            "begin\n let pair = {bad: x / 0, good: 7}\n match pair\n \
             rest => rest.good\n {bad: 0} => 8\n end\n end",
        ),
        (
            "independent block tail",
            "begin\n let discarded = x / 0\n 7\n end",
        ),
    ] {
        let source = format!(
            "fn relay(value)\n value\nend\n\
             fn caller(x: Int) -> ()\n let selected: Int = {initializer}\n relay(selected)\n ()\nend\n"
        );
        let (fixture, diagnostics) = analyze(&source);
        assert_required_input_divisor_diagnostic(&source, &diagnostics, "/", case);
        let relay = fixture.environment.function("relay").unwrap();
        assert_eq!(relay.params, [Type::int()], "{case}");
        assert_eq!(relay.return_type, Type::int(), "{case}");
    }
}

#[test]
fn rejected_condition_blocks_a_direct_call_argument() {
    let source = "fn keep<T>(value: T) -> T effects [net]\n value\nend\n\
                  fn caller(x: Int) -> ()\n keep(if x / 0 == 0\n 7\n else\n 8\n end)\n ()\nend\n";
    let (fixture, diagnostics) = analyze(source);
    assert_required_input_divisor_diagnostic(source, &diagnostics, "/", "direct argument");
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
    operator: &str,
    case: &str,
) {
    assert_eq!(diagnostics.len(), 1, "{case}: {diagnostics:#?}");
    assert_eq!(diagnostics[0].id, divisor_diagnostic_id(operator), "{case}");
    let operation = format!("x {operator} 0");
    let operation_end = source.find(&operation).unwrap() + operation.len();
    let divisor = diagnostics[0].span.as_ref().unwrap();
    assert_eq!(divisor.start.offset, operation_end - 1, "{case}");
    assert_eq!(divisor.end.offset, operation_end, "{case}");
}

fn divisor_diagnostic_id(operator: &str) -> &'static str {
    match operator {
        "/" => "type.division_by_zero",
        "%" => "type.remainder_by_zero",
        _ => panic!("unexpected operator: {operator}"),
    }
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
