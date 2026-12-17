use super::super::analysis_fixture::{analyze, facts};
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
