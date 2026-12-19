use super::*;
use veln_diagnostics::{JsonValue, source_span_to_json};
use veln_source::{SourceFile, TextRange};

#[test]
fn refused_fixed_adt_keeps_divisor_evidence_through_saved_and_wrapped_values() {
    let mut failures = Vec::new();
    for (case, setup, scrutinee, pattern) in [
        (
            "implicit saved",
            "let saved = fixed_box(observe(), x / ARG)",
            "saved",
            "Box(n)",
        ),
        (
            "wrapped",
            "",
            "Wrap(fixed_box(observe(), x / ARG))",
            "Wrap(Box(n))",
        ),
        ("direct", "", "fixed_box(observe(), x / ARG)", "Box(n)"),
        (
            "explicit saved",
            "let saved = fixed_box<Bool>(observe(), x / ARG)",
            "saved",
            "Box(n)",
        ),
    ] {
        for (argument, arm, expected_operations) in [
            (0, 0, &["x / 0", "n / 0"][..]),
            (0, 1, &["x / 0"][..]),
            (1, 1, &[][..]),
        ] {
            let label = format!("{case}, argument {argument}, arm {arm}");
            eprintln!("{label}");
            let producer = format!("{setup}\n match {scrutinee}\n {pattern} => n / {arm}\n end")
                .replace("ARG", &argument.to_string());
            let source = format!(
                "{DECLARATIONS}type Wrapped<T>\n Wrap(item: T)\nend\n\
                 fn producer(x: Int)\n {producer}\nend\n\
                 fn consumer(x: Int) -> ()\n let selected = producer(x)\n\
                 keep(selected)\n keep(true)\n ()\nend\n"
            );
            let (fixture, diagnostics) = analyze(&source);
            check_divisor_spans(
                &source,
                &label,
                &diagnostics,
                expected_operations,
                &mut failures,
            );
            let admitted = argument == 1;
            let observed = FixedAdtOutcome::observe(&fixture);
            let expected = FixedAdtOutcome::expected(admitted, case);
            if observed != expected || (admitted && !diagnostics.is_empty()) {
                failures.push(format!(
                    "{label}: {source}\nexpected {expected:?}, got {observed:?}\n{diagnostics:#?}"
                ));
            }
            #[cfg(feature = "typing-oracle")]
            check_fixed_adt_call_decisions(&fixture, admitted, &label, &source, &mut failures);
        }
    }
    assert!(failures.is_empty(), "{}", failures.join("\n\n"));
}

#[derive(Debug, PartialEq)]
struct FixedAdtOutcome<'a> {
    producer_result: Type,
    producer_instances: Vec<&'a str>,
    producer_effects: Vec<&'a str>,
    pattern_bindings: usize,
    consumer_arguments: Vec<String>,
    consumer_effects: Vec<&'a str>,
}

impl<'a> FixedAdtOutcome<'a> {
    fn observe(fixture: &'a Fixture) -> Self {
        let consumer_arguments = facts(fixture, "consumer")
            .generic
            .values()
            .map(|instance| instance.ordinary_arguments[0].render())
            .collect();
        Self {
            producer_result: fixture
                .environment
                .function("producer")
                .unwrap()
                .return_type
                .clone(),
            producer_instances: sorted(generic_targets(fixture, "producer")),
            producer_effects: sorted(effects(fixture, "producer")),
            pattern_bindings: facts(fixture, "producer").pattern_bindings.len(),
            consumer_arguments: sorted(consumer_arguments),
            consumer_effects: sorted(effects(fixture, "consumer")),
        }
    }

    fn expected(admitted: bool, case: &str) -> Self {
        if admitted {
            Self {
                producer_result: Type::int(),
                producer_instances: vec!["fixed_box"],
                producer_effects: vec!["fs", "net"],
                pattern_bindings: 1,
                consumer_arguments: vec!["Bool".to_owned(), "Int".to_owned()],
                consumer_effects: vec!["fs", "net", "time"],
            }
        } else {
            Self {
                producer_result: Type::Unknown,
                producer_instances: vec![],
                producer_effects: vec!["fs"],
                // A match hint can already ground an ordinary recovery
                // binder; it cannot make the refused value evaluable.
                pattern_bindings: usize::from(case != "direct"),
                consumer_arguments: vec!["Bool".to_owned()],
                consumer_effects: vec!["time"],
            }
        }
    }
}

#[cfg(feature = "typing-oracle")]
fn check_fixed_adt_call_decisions(
    fixture: &Fixture,
    admitted: bool,
    label: &str,
    source: &str,
    failures: &mut Vec<String>,
) {
    let bodies = crate::typing_oracle::observations::observe(fixture);
    let expected = if admitted {
        [
            vec![("fixed_box".into(), true), ("observe".into(), true)],
            vec![
                ("keep".into(), true),
                ("keep".into(), true),
                ("producer".into(), true),
            ],
        ]
    } else {
        [
            vec![("fixed_box".into(), false), ("observe".into(), true)],
            vec![("keep".into(), true), ("producer".into(), false)],
        ]
    };
    let observed = ["producer", "consumer"].map(|name| call_decisions(fixture, &bodies, name));
    if observed != expected {
        failures.push(format!(
            "{label}: expected call decisions {expected:?}, got {observed:?}\n{source}"
        ));
    }
}

#[test]
fn saved_and_wrapped_fixed_adt_evidence_requires_a_valid_selection() {
    let declarations = "\
        type Wrapped<T>\n Wrap(item: T)\nend\n\
        type Other\n Box(Int)\nend\n\
        type Choice\n Choice(Int)\n Empty\nend\n\
        type Pair\n Pair(Int, Int)\nend\n\
        fn fixed_empty<T>(tag: T, n: Int) -> Choice::Empty\n Empty\nend\n\
        fn fixed_pair<T>(tag: T, n: Int) -> Pair\n Pair(n, n)\nend\n\
        fn dependent<T>(tag: T, n: Int) -> T\n tag\nend\n";
    let mut failures = Vec::new();
    for (case, call, pattern, expected_operations) in [
        (
            "wrong owner",
            "fixed_box(true, x / 0)",
            "Other::Box(n)",
            &["x / 0"][..],
        ),
        (
            "impossible tag",
            "fixed_empty(true, x / 0)",
            "Choice(n)",
            &["x / 0"][..],
        ),
        (
            "pattern arity",
            "fixed_box(true, x / 0)",
            "Box(n, _)",
            &["x / 0"][..],
        ),
        (
            "duplicate binding",
            "fixed_pair(true, x / 0)",
            "Pair(n, n)",
            &["x / 0"][..],
        ),
        ("missing argument", "fixed_box(true)", "Box(n)", &[][..]),
        (
            "surplus argument",
            "fixed_box(true, x / 0, 1)",
            "Box(n)",
            &["x / 0"][..],
        ),
        (
            "type-dependent result",
            "dependent(Box::Box(x), x / 0)",
            "Box(n)",
            &["x / 0"][..],
        ),
    ] {
        for (transport, setup, scrutinee, selected) in [
            (
                "saved",
                format!("let saved = {call}"),
                "saved".to_owned(),
                pattern.to_owned(),
            ),
            (
                "wrapped",
                String::new(),
                format!("Wrap({call})"),
                format!("Wrap({pattern})"),
            ),
        ] {
            let label = format!("{transport}, {case}");
            eprintln!("{label}");
            let source = format!(
                "{DECLARATIONS}{declarations}pub fn example(x: Int) -> Int\n {setup}\n\
                 match {scrutinee}\n {selected} => n / 0\n _ => 1\n end\nend\n"
            );
            let (_, diagnostics) = analyze(&source);
            check_divisor_spans(
                &source,
                &label,
                &diagnostics,
                expected_operations,
                &mut failures,
            );
            if expected_operations.is_empty()
                && !diagnostics
                    .iter()
                    .any(|d| d.id == "core.call_arity_mismatch")
            {
                failures.push(format!(
                    "{label}: missing original arity error: {diagnostics:#?}"
                ));
            }
        }
    }
    assert!(failures.is_empty(), "{}", failures.join("\n\n"));
}

#[test]
fn a_written_payload_tag_does_not_constrain_other_payloads_of_the_same_parameter() {
    let mut failures = Vec::new();
    for (case, pattern, expected) in [
        ("refused Err payload", "Two(Ok(n), _)", &["x / 0"][..]),
        (
            "independent Ok payload",
            "Two(_, Ok(n))",
            &["x / 0", "n / 0"][..],
        ),
    ] {
        eprintln!("{case}");
        let source = format!(
            "type Two<T>\n Two(first: T, second: T)\nend\n\
             fn fixed_err<T>(tag: T, n: Int) -> Result<Int, String>::Err\n Err(\"bad\")\nend\n\
             pub fn example(x: Int) -> Int\n match Two(fixed_err(true, x / 0), Ok(x))\n\
             {pattern} => n / 0\n _ => 1\n end\nend\n"
        );
        let (_, diagnostics) = analyze(&source);
        check_divisor_spans(&source, case, &diagnostics, expected, &mut failures);
    }
    assert!(failures.is_empty(), "{}", failures.join("\n\n"));
}

pub(super) fn check_divisor_spans(
    source: &str,
    label: &str,
    diagnostics: &[Diagnostic],
    operations: &[&str],
    failures: &mut Vec<String>,
) {
    let file = SourceFile::new("main.veln", source);
    let expected = operations
        .iter()
        .map(|operation| {
            let start = source.find(operation).expect("operator in fixture");
            let end = start + operation.len();
            let operator = if operation.contains(" % ") { "%" } else { "/" };
            (
                divisor_diagnostic_id(operator),
                Some(file.span(TextRange::new(end - 1, end))),
                vec![JsonValue::object([
                    ("kind", JsonValue::string("operation")),
                    (
                        "message",
                        JsonValue::string(if operator == "%" {
                            "Remainder operation is here."
                        } else {
                            "Division operation is here."
                        }),
                    ),
                    (
                        "span",
                        source_span_to_json(&file.span(TextRange::new(start, end))),
                    ),
                ])],
            )
        })
        .collect::<Vec<_>>();
    let observed = diagnostics
        .iter()
        .filter(|d| {
            matches!(
                d.id.as_str(),
                "type.division_by_zero" | "type.remainder_by_zero"
            )
        })
        .map(|d| (d.id.as_str(), d.span.clone(), d.related.clone()))
        .collect::<Vec<_>>();
    if observed != expected {
        failures.push(format!("{label}: expected divisor locations {expected:?}, got {observed:?}\n{source}\n{diagnostics:#?}"));
    }
}
