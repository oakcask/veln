use super::*;

#[derive(Clone, Copy)]
enum Evaluation {
    Inline,
    Call,
    CallWithInferredParameter,
    PendingCallDividend,
}

#[test]
fn pending_return_types_do_not_publish_refused_required_evaluations() {
    let defer = "let seed = if flag\n 1\n else\n f(true)\n end\n defer\n {evaluation}\n ()\n end";
    let choose = "let pending = f(true)\n choose(1, begin\n {evaluation}\n pending\n end)";
    let contextual =
        "fixed(if flag\n Box(begin\n {evaluation}\n None\n end)\n else\n f(true)\n end)";
    let division = &["type.division_by_zero"][..];
    let publication_cases = [
        (
            "direct defer",
            "",
            "{body}",
            Evaluation::Inline,
            "Int",
            None,
            Some(division),
        ),
        (
            "indirect defer",
            "",
            "{body}",
            Evaluation::Call,
            "Int",
            None,
            Some(division),
        ),
        (
            "indirect defer after call-site parameter inference",
            "",
            "{body}",
            Evaluation::CallWithInferredParameter,
            "Int",
            None,
            Some(division),
        ),
        (
            "callee dividend waits on call-site parameter inference",
            "",
            "{body}",
            Evaluation::PendingCallDividend,
            "Int",
            None,
            Some(division),
        ),
        (
            "direct defer in begin",
            "",
            "begin\n {body}\n end",
            Evaluation::Inline,
            "Int",
            None,
            Some(division),
        ),
        (
            "direct defer in begin saved to a local",
            "",
            "let alias = begin\n {body}\n end\n alias",
            Evaluation::Inline,
            "Int",
            None,
            Some(division),
        ),
        (
            "destructured constructor payload reads the refused recursive initializer",
            "type Wrap\n Wrap(Int)\nend\n",
            "let alias = begin\n {body}\n end\n let Wrap(n) = Wrap(alias)\n n",
            Evaluation::Inline,
            "Int",
            None,
            Some(division),
        ),
        (
            "independent constructor ignores the refused recursive initializer",
            "type Wrap\n Wrap(Int)\nend\n",
            "let alias = begin\n {body}\n end\n let Wrap(n) = Wrap(2)\n n",
            Evaluation::Inline,
            "Int",
            None,
            None,
        ),
        (
            "independent constructor payload discards the refused sibling",
            "type Pair\n Pair(Int, Int)\nend\n",
            "let alias = begin\n {body}\n end\n let Pair(_, n) = Pair(alias, 2)\n n",
            Evaluation::Inline,
            "Int",
            None,
            None,
        ),
        (
            "indirect defer after call-site parameter inference saved to a local",
            "",
            "let alias = begin\n {body}\n end\n alias",
            Evaluation::CallWithInferredParameter,
            "Int",
            None,
            Some(division),
        ),
        (
            "selected record field reads the refused recursive initializer",
            "",
            "{value: begin\n {body}\n end}.value",
            Evaluation::Inline,
            "Int",
            None,
            Some(division),
        ),
        (
            "destructured record field reads the refused recursive initializer",
            "",
            "let {value: alias} = {value: begin\n {body}\n end}\n alias",
            Evaluation::Inline,
            "Int",
            None,
            Some(division),
        ),
        (
            "independent record field discards the refused recursive initializer",
            "",
            "{value: begin\n {body}\n end, independent: 2}.independent",
            Evaluation::Inline,
            "Int",
            None,
            None,
        ),
        (
            "match binding reads the refused recursive initializer",
            "",
            "match begin\n {body}\n end\n alias => alias\n end",
            Evaluation::Inline,
            "Int",
            None,
            Some(division),
        ),
        (
            "match wildcard discards the refused recursive initializer",
            "",
            "match begin\n {body}\n end\n _ => 2\n end",
            Evaluation::Inline,
            "Int",
            None,
            None,
        ),
        (
            "direct defer before an independent tail saved to a local",
            "",
            "let alias = begin\n {independent_defer}\n seed\n end\n alias",
            Evaluation::Inline,
            "Int",
            None,
            None,
        ),
        (
            "direct defer in a recursive if arm saved to a local",
            "",
            "let alias = if flag\n {body}\n else\n 2\n end\n alias",
            Evaluation::Inline,
            "Int",
            None,
            Some(division),
        ),
        (
            "direct defer in a recursive match arm saved to a local",
            "",
            "let alias = match flag\n true => begin\n {body}\n end\n false => 2\n end\n alias",
            Evaluation::Inline,
            "Int",
            None,
            Some(division),
        ),
        (
            "indirect defer in begin",
            "",
            "begin\n {body}\n end",
            Evaluation::Call,
            "Int",
            None,
            Some(division),
        ),
        (
            "indirect defer after call-site parameter inference in nested begin",
            "",
            "begin\n begin\n {body}\n end\n end",
            Evaluation::CallWithInferredParameter,
            "Int",
            None,
            Some(division),
        ),
        (
            "independent tail after direct defer in begin",
            "",
            "begin\n {defer}\n 1\n end",
            Evaluation::Inline,
            "Int",
            None,
            None,
        ),
        (
            "independent tail after indirect defer in begin",
            "",
            "begin\n {defer}\n 1\n end",
            Evaluation::Call,
            "Int",
            None,
            None,
        ),
        (
            "generic argument completed by a sibling",
            "fn choose<T>(first: T, second: T) -> T effects [net]\n first\nend\n",
            choose,
            Evaluation::Call,
            "Int",
            Some("choose"),
            Some(&["type.private_inference_incomplete", "type.division_by_zero"][..]),
        ),
        (
            "contextual constructor payload",
            "type Box<T>\n Box(T)\nend\nfn fixed(x: Box<Option<Int>>) -> Box<Option<Int>> effects [net]\n x\nend\n",
            contextual,
            Evaluation::Call,
            "Box<Option<Int>>",
            Some("fixed"),
            Some(division),
        ),
    ];
    let mut mismatches = Vec::new();
    for (path, declarations, shape, evaluation, clean_type, producer, blocked_ids) in
        publication_cases
    {
        let body = publication_body(shape, defer);
        for (divisor, expected_ids, refused) in [
            ("0", blocked_ids.unwrap_or(division), blocked_ids.is_some()),
            ("1", &[], false),
        ] {
            let case = format!("{path}, divisor {divisor}");
            eprintln!("{case}");
            let source =
                publication_source(declarations, &body, evaluation, divisor, producer, refused);
            check_publication(
                &case,
                &source,
                clean_type,
                producer,
                expected_ids,
                refused,
                &mut mismatches,
            );
        }
    }
    assert!(mismatches.is_empty(), "{}", mismatches.join("\n\n"));
}

#[test]
fn recursive_dividend_resolves_before_a_defer_can_refuse_its_candidate() {
    let missing_effect = "effect.missing_public";
    let mut mismatches = Vec::new();
    for (case, seed, ty, divisor, late, expected_return, ids) in [
        (
            "Float seed with integer zero",
            "1.0",
            "Float",
            "0",
            false,
            Some(Type::float()),
            &["type.mismatch", missing_effect][..],
        ),
        (
            "Float seed with nonzero integer mismatch",
            "1.0",
            "Float",
            "1",
            false,
            Some(Type::float()),
            &["type.mismatch", missing_effect],
        ),
        (
            "Float zero remains valid",
            "1.0",
            "Float",
            "0.0",
            false,
            Some(Type::float()),
            &[missing_effect],
        ),
        (
            "Int zero withdraws the recursive seed",
            "1",
            "Int",
            "0",
            false,
            None,
            &[],
        ),
        (
            "nonzero Int preserves the recursive seed",
            "1",
            "Int",
            "1",
            false,
            Some(Type::int()),
            &[missing_effect],
        ),
        (
            "Float dividend resolves after call-site inference",
            "1.0",
            "Float",
            "0",
            true,
            Some(Type::float()),
            &["type.mismatch", missing_effect],
        ),
    ] {
        eprintln!("{case}");
        let source = recursive_dividend_source(seed, ty, divisor, late);
        mismatches.extend(recursive_dividend_mismatch(
            case,
            &source,
            late,
            expected_return.as_ref(),
            ids,
        ));
    }
    assert!(mismatches.is_empty(), "{}", mismatches.join("\n\n"));
}

fn recursive_dividend_source(seed: &str, ty: &str, divisor: &str, late: bool) -> String {
    let (dividend, support, argument) = if late {
        (
            "source(1.0)",
            "fn source(n)\n n\nend\nfn relay(value)\n value\nend\n",
            "relay(f(true))",
        )
    } else {
        ("f(true)", "", "f(true)")
    };
    format!(
        "fn f(flag: Bool)\n let seed = if flag\n {seed}\n else\n f(true)\n end\n\
         defer\n {dividend} / {divisor}\n ()\n end\n seed\nend\n\
         fn consume<T>(x: T) -> () effects [time]\n ()\nend\n\
         {support}pub fn caller() -> ()\n consume<{ty}>({argument})\nend\n"
    )
}

fn recursive_dividend_mismatch(
    case: &str,
    source: &str,
    late: bool,
    expected_return: Option<&Type>,
    ids: &[&str],
) -> Option<String> {
    let (fixture, diagnostics) = analyze(source);
    let f = fixture.environment.function("f").unwrap();
    let instances = facts(&fixture, "caller")
        .generic
        .values()
        .flat_map(|instance| instance.ordinary_arguments.iter().cloned())
        .collect::<Vec<_>>();
    let expected_instances = expected_return.cloned().into_iter().collect::<Vec<_>>();
    let observed_ids = diagnostic_ids(&diagnostics);
    let relay_param = fixture.environment.function("relay").map(|f| &f.params[0]);
    if f.return_type != *expected_return.unwrap_or(&Type::Unknown)
        || f.refused_divisor_return != expected_return.is_none()
        || instances != expected_instances
        || observed_ids != ids
        || (late && relay_param != expected_return)
    {
        return Some(format!(
            "{case}: {source}\nexpected {expected_return:?} and {ids:?}; \
             observed return {}, refused {}, instances {instances:?}, relay parameter {relay_param:?}, diagnostics {diagnostics:#?}",
            f.return_type.render(),
            f.refused_divisor_return,
        ));
    }
    None
}

fn publication_body(shape: &str, defer: &str) -> String {
    shape
        .replace("{body}", &format!("{defer}\n seed"))
        .replace("{defer}", defer)
        .replace("{independent_defer}", &defer.replace("f(true)", "2"))
}

fn check_publication(
    case: &str,
    source: &str,
    clean_type: &str,
    producer: Option<&str>,
    expected_ids: &[&str],
    refused: bool,
    mismatches: &mut Vec<String>,
) {
    let (fixture, diagnostics) = analyze(source);
    if let Some(mismatch) = publication_mismatch(
        &fixture,
        &diagnostics,
        clean_type,
        producer,
        expected_ids,
        refused,
    ) {
        mismatches.push(format!("{case}: {source}\n{mismatch}"));
    }
    if expected_ids.contains(&"type.division_by_zero")
        && let Some(diagnostic) = diagnostics.iter().find(|d| d.id == "type.division_by_zero")
        && let Some(mismatch) = division_location_mismatch(source, diagnostic)
    {
        mismatches.push(format!("{case}: {source}\n{mismatch}"));
    }
    #[cfg(feature = "typing-oracle")]
    check_call_admission(
        &fixture,
        producer,
        refused,
        mismatches,
        &format!("{case}: {source}"),
    );
}

fn division_location_mismatch(source: &str, diagnostic: &Diagnostic) -> Option<String> {
    use veln_diagnostics::{JsonValue, source_span_to_json};
    use veln_source::{SourceFile, TextRange};

    let operation = ["1 / 0", "n / 0", "source(1) / 0"]
        .into_iter()
        .find_map(|text| source.find(text).map(|start| start..start + text.len()))
        .expect("zero division operation in the fixture");
    let source = SourceFile::new("main.veln", source);
    let divisor_span = source.span(TextRange::new(operation.end - 1, operation.end));
    let operation_span = source.span(TextRange::new(operation.start, operation.end));
    let operation_note = JsonValue::object([
        ("kind", JsonValue::string("operation")),
        ("message", JsonValue::string("Division operation is here.")),
        ("span", source_span_to_json(&operation_span)),
    ]);
    (diagnostic.span.as_ref() != Some(&divisor_span) || diagnostic.related != [operation_note])
        .then(|| {
            format!(
                "expected divisor at {divisor_span:?}, with operation note at {operation_span:?}; observed {diagnostic:#?}"
            )
        })
}

fn publication_source(
    declarations: &str,
    body: &str,
    evaluation: Evaluation,
    divisor: &str,
    producer: Option<&str>,
    refused: bool,
) -> String {
    let operation = format!("1 / {divisor}");
    let pending_dividend = format!("source(1) / {divisor}");
    let (input, bad) = match evaluation {
        Evaluation::Inline => (operation.as_str(), String::new()),
        Evaluation::Call => ("bad()", format!("fn bad()\n {operation}\nend\n")),
        Evaluation::CallWithInferredParameter => {
            ("bad(1)", format!("fn bad(n)\n n / {divisor}\nend\n"))
        }
        Evaluation::PendingCallDividend => {
            (pending_dividend.as_str(), "fn source(n)\n n\nend\n".into())
        }
    };
    let body = body.replace("{evaluation}", input);
    let other_witness = if refused { "relay(true)" } else { "" };
    let publish = if producer.is_none() {
        "publish<Int>"
    } else {
        "publish"
    };
    format!(
        "{declarations}fn f(flag: Bool)\n {body}\nend\n{bad}\
         fn relay(value)\n value\nend\n\
         fn independent() -> () effects [fs]\n ()\nend\n\
         fn publish<T>(value: T, evaluated: ()) -> () effects [time]\n ()\nend\n\
         fn caller(flag: Bool) -> ()\n relay(f(flag))\n {publish}(f(flag), independent())\n {other_witness}\n ()\nend\n"
    )
}

fn publication_mismatch(
    fixture: &Fixture,
    diagnostics: &[Diagnostic],
    clean_type: &str,
    producer: Option<&str>,
    expected_ids: &[&str],
    refused: bool,
) -> Option<String> {
    let observed = published_facts(fixture, diagnostics);
    let expected = if refused {
        Publication {
            return_type: None,
            refused_divisor_return: true,
            relay_parameter: "Bool".into(),
            caller_effects: vec!["fs"],
            caller_type_arguments: vec![],
            producer_instances: 0,
            diagnostics: expected_ids.to_vec(),
        }
    } else {
        Publication {
            return_type: Some(clean_type.into()),
            refused_divisor_return: false,
            relay_parameter: clean_type.into(),
            caller_effects: if producer.is_some() {
                vec!["net", "time", "fs"]
            } else {
                vec!["time", "fs"]
            },
            caller_type_arguments: vec![clean_type.into()],
            producer_instances: usize::from(producer == Some("choose")),
            diagnostics: expected_ids.to_vec(),
        }
    };
    (observed != expected).then(|| format!("expected {expected:?}\nobserved {observed:?}"))
}
#[derive(Debug, PartialEq, Eq)]
struct Publication<'a> {
    return_type: Option<String>,
    refused_divisor_return: bool,
    relay_parameter: String,
    caller_effects: Vec<&'a str>,
    caller_type_arguments: Vec<String>,
    producer_instances: usize,
    diagnostics: Vec<&'a str>,
}

fn published_facts<'a>(fixture: &'a Fixture, diagnostics: &'a [Diagnostic]) -> Publication<'a> {
    let f = fixture.environment.function("f").unwrap();
    let relay = fixture.environment.function("relay").unwrap();
    let caller = fixture.environment.function("caller").unwrap();
    let instances = facts(fixture, "caller")
        .generic
        .values()
        .map(|instance| instance.ordinary_arguments[0].render())
        .collect::<Vec<_>>();
    let producer_instances = facts(fixture, "f").generic.len();
    Publication {
        return_type: (f.return_type != Type::Unknown).then(|| f.return_type.render()),
        refused_divisor_return: f.refused_divisor_return,
        relay_parameter: relay.params[0].render(),
        caller_effects: caller.effects.iter().map(String::as_str).collect(),
        caller_type_arguments: instances,
        producer_instances,
        diagnostics: diagnostic_ids(diagnostics),
    }
}

#[cfg(feature = "typing-oracle")]
fn check_call_admission(
    fixture: &Fixture,
    producer: Option<&str>,
    refused: bool,
    mismatches: &mut Vec<String>,
    case: &str,
) {
    let bodies = crate::typing_oracle::observations::observe(fixture);
    let mut decisions = call_decisions(fixture, &bodies, "caller");
    let calls_to_f = decisions
        .extract_if(.., |(name, _)| name == "f")
        .map(|(_, admitted)| admitted)
        .collect::<Vec<_>>();
    if calls_to_f != [!refused, !refused] {
        mismatches.push(format!("{case}: caller's two f admissions: {calls_to_f:?}"));
    }
    let producer_decisions = call_decisions(fixture, &bodies, "f");
    if producer_decisions
        .iter()
        .any(|(target, admitted)| target == "f" && *admitted == refused)
    {
        mismatches.push(format!(
            "{case}: unexpected recursive admission: {producer_decisions:?}"
        ));
    }
    let expected = if refused {
        let mut expected = vec![
            ("independent".into(), true),
            ("relay".into(), false),
            ("relay".into(), true),
        ];
        if producer.is_none() {
            expected.insert(1, ("publish".into(), false));
        }
        expected
    } else {
        vec![
            ("independent".into(), true),
            ("publish".into(), true),
            ("relay".into(), true),
        ]
    };
    if decisions != expected {
        mismatches.push(format!(
            "{case}: expected {expected:?}, observed {decisions:?}"
        ));
    }
    if let Some(target) = producer {
        let admitted = call_decisions(fixture, &bodies, "f")
            .iter()
            .any(|(name, accepted)| name == target && *accepted);
        if admitted == refused {
            mismatches.push(format!(
                "{case}: expected {target} admission {}, observed {admitted}",
                !refused
            ));
        }
    }
}
