use super::super::analysis_fixture::{Fixture, analyze, facts};
use super::divisor_diagnostic_id;
use crate::semantic_model::Type;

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
                    let mut evidence = RequiredInputEvidence::refused(operator);
                    if case.starts_with("handler argument,") {
                        evidence.effects.push("Ask".into());
                    }
                    evidence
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

#[test]
fn effect_arguments_require_admission_even_with_independent_type_evidence() {
    let mut mismatches = Vec::new();
    for (effect, declarations, invocation) in [
        (
            "construction",
            "effect Ask\n value() -> Int\nend\nhandler ask(offset: Int) for Ask\n value() => offset\nend\n",
            "handle x with ask({arg})",
        ),
        (
            "operation",
            "effect Ask\n value(offset: Int) -> Int\nend\nhandler ask() for Ask\n value(offset) => offset\nend\n",
            "handle perform Ask::value({arg}) with ask()",
        ),
    ] {
        for (case, argument, refused) in [
            ("direct refusal", "x / 0", true),
            ("independent block tail", "begin\n x / 0\n x\n end", true),
            (
                "independent branch",
                "if true\n x / 0\n else\n x\n end",
                true,
            ),
            ("nonzero control", "begin\n x / 1\n x\n end", false),
        ] {
            eprintln!("{effect}: {case}");
            let body = invocation.replace("{arg}", argument);
            let result = if refused { "Bool" } else { "Int" };
            let source = format!(
                "{declarations}fn wrap(x: Int)\n {body}\nend\npub fn demo(x: Int) -> {result}\n wrap(x)\nend\n"
            );
            let (fixture, diagnostics) = analyze(&source);
            if let Some(mismatch) =
                effect_argument_publication_mismatch(&fixture, &diagnostics, refused)
            {
                mismatches.push(format!("{effect}: {case}\n{source}\n{mismatch}"));
            }
            #[cfg(feature = "typing-oracle")]
            for mismatch in
                effect_argument_admission_mismatches(&fixture, effect == "construction", !refused)
            {
                mismatches.push(format!("{effect}: {case}\n{source}\n{mismatch}"));
            }
        }
    }
    assert!(mismatches.is_empty(), "{}", mismatches.join("\n\n"));
}

fn effect_argument_publication_mismatch(
    fixture: &Fixture,
    diagnostics: &[veln_diagnostics::Diagnostic],
    refused: bool,
) -> Option<String> {
    let wrap = fixture.environment.function("wrap").unwrap();
    let observed = (
        &wrap.return_type,
        wrap.refused_divisor_return,
        super::diagnostic_ids(diagnostics),
    );
    let expected = if refused {
        (&Type::Unknown, true, vec!["type.division_by_zero"])
    } else {
        (&Type::int(), false, vec![])
    };
    (observed != expected).then(|| format!("expected {expected:?}\nobserved {observed:?}"))
}

#[cfg(feature = "typing-oracle")]
fn effect_argument_admission_mismatches(
    fixture: &Fixture,
    construction: bool,
    admitted: bool,
) -> Vec<String> {
    use crate::typing_oracle::observations::{HandlerEntryObservation, observe};

    let bodies = observe(fixture);
    let mut mismatches = Vec::new();
    let dependent = bodies
        .last()
        .unwrap()
        .decisions
        .values()
        .find(|d| d.target == "wrap");
    if dependent.map(|d| d.admitted) != Some(admitted) {
        mismatches.push(format!(
            "expected dependent call admission {admitted}\nobserved {dependent:?}"
        ));
    }
    let wrap_body = &bodies[bodies.len() - 2];
    let selection = if construction {
        wrap_body
            .handler_entries
            .values()
            .find_map(|entry| match entry {
                HandlerEntryObservation::Selected(handler) => {
                    Some((&handler.parameters, handler.admitted))
                }
                _ => None,
            })
    } else {
        wrap_body
            .performed
            .values()
            .next()
            .map(|op| (&op.parameters, op.admitted))
    };
    let actual = selection.map(|(params, admitted)| {
        (
            params
                .iter()
                .map(|param| param.display_name())
                .collect::<Vec<_>>(),
            admitted,
        )
    });
    let expected = Some((vec!["Int".to_owned()], admitted));
    if actual != expected {
        mismatches.push(format!(
            "expected parameter context and admission {expected:?}\nobserved {actual:?}"
        ));
    }
    mismatches
}

#[test]
fn schema_helper_result_requires_operand_evaluation_not_just_its_selected_type() {
    let mut mismatches = Vec::new();
    for (operation, schema, invocation, clean, result) in [
        (
            "encode record",
            "format binary\n value: UInt8",
            "encode Packet from {arg}",
            "{value: x}",
            "Result<ByteChunk, EncodeError>",
        ),
        (
            "decode view",
            "format binary\n value: UInt8",
            "decode Packet from {arg} at offset",
            "view",
            "DecodeStep<{value: Int}>",
        ),
        (
            "validate offset",
            "value: Int where value > 0",
            "validate Packet from {value: x} at {arg}",
            "offset",
            "Result<{value: Int}, DecodeError>",
        ),
    ] {
        for (case, shape, divisor, refused) in [
            (
                "statement",
                "begin\n x / {divisor}\n {clean}\n end",
                0,
                true,
            ),
            (
                "branch",
                "if flag\n x / {divisor}\n {clean}\n else\n {clean}\n end",
                0,
                true,
            ),
            (
                "nonzero control",
                "begin\n x / {divisor}\n {clean}\n end",
                1,
                false,
            ),
        ] {
            let argument = shape
                .replace("{divisor}", &divisor.to_string())
                .replace("{clean}", clean);
            let body = invocation.replace("{arg}", &argument);
            let caller_type = if refused { "Bool" } else { result };
            let source = format!(
                "schema Packet\n {schema}\nend\n\
                 fn wrap(flag: Bool, x: Int, view: ByteView, offset: ByteOffset)\n {body}\nend\n\
                 pub fn demo(flag: Bool, x: Int, view: ByteView, offset: ByteOffset) -> {caller_type}\n wrap(flag, x, view, offset)\nend\n"
            );
            let (fixture, diagnostics) = analyze(&source);
            let wrap = fixture.environment.function("wrap").unwrap();
            let result_type = crate::type_syntax::parse_type_annotation(result).unwrap();
            let expected_type = if refused {
                &Type::Unknown
            } else {
                &result_type
            };
            let observed = (
                &wrap.return_type,
                wrap.refused_divisor_return,
                matches!(
                    crate::types::FunctionPublication::from(wrap),
                    crate::types::FunctionPublication::Accepted(_)
                ),
                super::diagnostic_ids(&diagnostics),
            );
            let expected = (
                expected_type,
                refused,
                !refused,
                if refused {
                    vec!["type.division_by_zero"]
                } else {
                    vec![]
                },
            );
            if observed != expected {
                mismatches.push(format!("{operation}: {case}: expected {expected:?}, observed {observed:?}\n{diagnostics:#?}"));
            }
            #[cfg(feature = "typing-oracle")]
            {
                let decisions = super::observe_demo_call_decisions(&fixture);
                if decisions != [("wrap".into(), !refused)] {
                    mismatches.push(format!(
                        "{operation}: {case}: unexpected dependent decisions {decisions:?}"
                    ));
                }
            }
        }
    }
    assert!(mismatches.is_empty(), "{}", mismatches.join("\n"));
}

#[test]
fn private_match_result_requires_a_testable_scrutinee() {
    let mut mismatches = Vec::new();
    for (case, scrutinee, pattern, result, expected_ids) in [
        (
            "scalar tail with refused prefix",
            "begin\n x / 0\n x\n end",
            "0",
            Type::Unknown,
            &["type.division_by_zero"][..],
        ),
        (
            "scalar tail with admitted prefix",
            "begin\n x / 1\n x\n end",
            "0",
            Type::int(),
            &["type.mismatch"],
        ),
        (
            "independent field beside a refused field",
            "{bad: x / 0, field: x}",
            "{bad: _, field: 0}",
            Type::int(),
            &["type.division_by_zero", "type.mismatch"],
        ),
        (
            "independent field after both a refused prefix and a refused field",
            "begin\n x / 0\n {bad: x / 0, field: x}\n end",
            "{bad: _, field: 0}",
            Type::Unknown,
            &["type.division_by_zero", "type.division_by_zero"],
        ),
        (
            "independent field after an admitted prefix",
            "begin\n x / 1\n {bad: x / 0, field: x}\n end",
            "{bad: _, field: 0}",
            Type::int(),
            &["type.division_by_zero", "type.mismatch"],
        ),
        (
            "prefix inside the tested field",
            "{bad: x / 0, field: begin\n x / 0\n x\n end}",
            "{bad: _, field: 0}",
            Type::Unknown,
            &["type.division_by_zero", "type.division_by_zero"],
        ),
        (
            "prefix inside an untested field",
            "{bad: begin\n x / 0\n x\n end, field: x}",
            "{bad: _, field: 0}",
            Type::int(),
            &["type.division_by_zero", "type.mismatch"],
        ),
        (
            "admitted prefix and fields",
            "begin\n x / 1\n {bad: x / 1, field: x}\n end",
            "{bad: _, field: 0}",
            Type::int(),
            &["type.mismatch"],
        ),
    ] {
        for (transport, setup, input) in [
            ("direct", String::new(), scrutinee),
            ("saved", format!("let value = {scrutinee}\n "), "value"),
        ] {
            eprintln!("{case}: {transport}");
            let source = format!(
                "fn producer(x: Int)\n {setup}match {input}\n \
                 {pattern} => 1\n _ => 2\n end\nend\n\
                 pub fn demo(x: Int) -> Bool\n producer(x)\nend\n"
            );
            let (fixture, diagnostics) = analyze(&source);
            let producer = fixture.environment.function("producer").unwrap();
            let ids = super::diagnostic_ids(&diagnostics);
            if (&producer.return_type, ids.as_slice()) != (&result, expected_ids) {
                mismatches.push(format!(
                    "{case}: {transport}: {source}\nexpected {result:?}, {expected_ids:?}\nobserved {:?}, {ids:?}\n{diagnostics:#?}",
                    producer.return_type,
                ));
            }
            #[cfg(feature = "typing-oracle")]
            {
                let observed = super::observe_demo_call_decisions(&fixture);
                let expected = vec![("producer".into(), result != Type::Unknown)];
                if observed != expected {
                    mismatches.push(format!(
                        "{case}: {transport}: {source}\nexpected call decisions {expected:?}\nobserved {observed:?}",
                    ));
                }
            }
        }
    }
    assert!(mismatches.is_empty(), "{}", mismatches.join("\n\n"));
}

#[test]
fn bound_block_prefix_controls_dependent_call_admission() {
    let mut mismatches = Vec::new();
    let block = "begin\n x / DIVISOR\n x\n end";
    for (case, parameter, pattern, initializer, divisor, admitted) in [
        ("refused fixed call", "x: Int", "value", block, 0, false),
        ("admitted fixed call", "x: Int", "value", block, 1, true),
        (
            "refused generic call",
            "x: T",
            "value: Int",
            block,
            0,
            false,
        ),
        (
            "admitted generic call",
            "x: T",
            "value: Int",
            block,
            1,
            true,
        ),
        (
            "refused prefix through destructuring",
            "x: T",
            "{field: value}",
            "begin\n x / DIVISOR\n {field: x}\n end",
            0,
            false,
        ),
        (
            "refused evaluation before a catch-all selection",
            "x: Int",
            "value",
            "match begin\n x / DIVISOR\n x\n end\n _ => x\n end",
            0,
            false,
        ),
    ] {
        eprintln!("{case}");
        let initializer = initializer.replace("DIVISOR", &divisor.to_string());
        let generic = if parameter == "x: T" { "<T>" } else { "" };
        let (result_type, application) = if generic.is_empty() {
            ("Int", "")
        } else {
            ("T", "<Int>")
        };
        let source = format!(
            "fn keep{generic}({parameter}) -> {result_type}\n x\nend\n\
             fn producer(x: Int)\n let {pattern} = {initializer}\n keep{application}(value)\nend\n\
             pub fn demo(x: Int) -> Bool\n producer(x)\nend\n"
        );
        let (fixture, diagnostics) = analyze(&source);
        let producer = fixture.environment.function("producer").unwrap();
        let observed = (
            producer.return_type.clone(),
            producer.refused_divisor_return,
            matches!(
                crate::types::FunctionPublication::from(producer),
                crate::types::FunctionPublication::Accepted(_)
            ),
            super::facts(&fixture, "producer")
                .generic
                .values()
                .map(|instance| instance.ordinary_arguments.to_vec())
                .collect::<Vec<_>>(),
            super::diagnostic_ids(&diagnostics),
        );
        let expected = if admitted {
            (
                Type::int(),
                false,
                true,
                if generic.is_empty() {
                    vec![]
                } else {
                    vec![vec![Type::int()]]
                },
                vec!["type.mismatch"],
            )
        } else {
            (
                Type::Unknown,
                true,
                false,
                vec![],
                vec!["type.division_by_zero"],
            )
        };
        if observed != expected {
            mismatches.push(format!(
                "{case}: {source}\nexpected {expected:?}\nobserved {observed:?}\n{diagnostics:#?}"
            ));
        }
        #[cfg(feature = "typing-oracle")]
        {
            let bodies = crate::typing_oracle::observations::observe(&fixture);
            for (owner, callee) in [("producer", "keep"), ("demo", "producer")] {
                let calls = super::call_decisions(&fixture, &bodies, owner);
                if calls != [(callee.to_owned(), admitted)] {
                    mismatches.push(format!(
                        "{case}: {owner} should observe {callee} with admission {admitted}, observed {calls:?}"
                    ));
                }
            }
        }
    }
    assert!(mismatches.is_empty(), "{}", mismatches.join("\n\n"));
}
