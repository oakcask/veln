use super::*;

#[derive(Clone, Copy)]
enum Evaluation {
    Inline,
    Call,
    CallWithInferredParameter,
}

#[test]
fn pending_return_types_do_not_publish_refused_required_evaluations() {
    let defer =
        "let seed = if flag\n 1\n else\n f(true)\n end\n defer\n {evaluation}\n ()\n end\n seed";
    let choose = "let pending = f(true)\n choose(1, begin\n {evaluation}\n pending\n end)";
    let contextual =
        "fixed(if flag\n Box(begin\n {evaluation}\n None\n end)\n else\n f(true)\n end)";
    let mut mismatches = Vec::new();
    for (path, declarations, body, evaluation, clean_type, producer, blocked_ids) in [
        (
            "direct defer",
            "",
            defer,
            Evaluation::Inline,
            "Int",
            None,
            &["type.division_by_zero"][..],
        ),
        (
            "indirect defer",
            "",
            defer,
            Evaluation::Call,
            "Int",
            None,
            &["type.division_by_zero"][..],
        ),
        (
            "indirect defer after call-site parameter inference",
            "",
            defer,
            Evaluation::CallWithInferredParameter,
            "Int",
            None,
            &["type.division_by_zero"][..],
        ),
        (
            "generic argument completed by a sibling",
            "fn choose<T>(first: T, second: T) -> T effects [net]\n first\nend\n",
            choose,
            Evaluation::Call,
            "Int",
            Some("choose"),
            &["type.private_inference_incomplete", "type.division_by_zero"][..],
        ),
        (
            "contextual constructor payload",
            "type Box<T>\n Box(T)\nend\nfn fixed(x: Box<Option<Int>>) -> Box<Option<Int>> effects [net]\n x\nend\n",
            contextual,
            Evaluation::Call,
            "Box<Option<Int>>",
            Some("fixed"),
            &["type.division_by_zero"][..],
        ),
    ] {
        for (divisor, refused) in [("0", true), ("1", false)] {
            let case = format!("{path}, divisor {divisor}");
            eprintln!("{case}");
            let source =
                publication_source(declarations, body, evaluation, divisor, producer, refused);
            let (fixture, diagnostics) = analyze(&source);
            if let Some(mismatch) = publication_mismatch(
                &fixture,
                &diagnostics,
                clean_type,
                producer,
                blocked_ids,
                refused,
            ) {
                mismatches.push(format!("{case}: {source}\n{mismatch}"));
            }
            #[cfg(feature = "typing-oracle")]
            check_call_admission(&fixture, producer, refused, &mut mismatches, &case);
        }
    }
    assert!(mismatches.is_empty(), "{}", mismatches.join("\n\n"));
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
    let (input, bad) = match evaluation {
        Evaluation::Inline => (operation.as_str(), String::new()),
        Evaluation::Call => ("bad()", format!("fn bad()\n {operation}\nend\n")),
        Evaluation::CallWithInferredParameter => {
            ("bad(1)", format!("fn bad(n)\n n / {divisor}\nend\n"))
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
         fn publish<T>(value: T) -> () effects [time]\n ()\nend\n\
         fn caller(flag: Bool) -> ()\n relay(f(flag))\n {publish}(f(flag))\n {other_witness}\n ()\nend\n"
    )
}

fn publication_mismatch(
    fixture: &Fixture,
    diagnostics: &[Diagnostic],
    clean_type: &str,
    producer: Option<&str>,
    blocked_ids: &[&str],
    refused: bool,
) -> Option<String> {
    let observed = published_facts(fixture, diagnostics);
    let expected = if refused {
        Publication {
            return_type: None,
            relay_parameter: "Bool".into(),
            caller_effects: vec![],
            caller_type_arguments: vec![],
            producer_instances: 0,
            diagnostics: blocked_ids.to_vec(),
        }
    } else {
        Publication {
            return_type: Some(clean_type.into()),
            relay_parameter: clean_type.into(),
            caller_effects: if producer.is_some() {
                vec!["net", "time"]
            } else {
                vec!["time"]
            },
            caller_type_arguments: vec![clean_type.into()],
            producer_instances: usize::from(producer == Some("choose")),
            diagnostics: vec![],
        }
    };
    (observed != expected).then(|| format!("expected {expected:?}\nobserved {observed:?}"))
}
#[derive(Debug, PartialEq, Eq)]
struct Publication<'a> {
    return_type: Option<String>,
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
    decisions.retain(|(name, _)| name != "f");
    let expected = if refused {
        let mut expected = vec![("relay".into(), false), ("relay".into(), true)];
        if producer.is_none() {
            expected.insert(0, ("publish".into(), false));
        }
        expected
    } else {
        vec![("publish".into(), true), ("relay".into(), true)]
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
