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
            let source = format!(
                "{declarations}fn f(flag: Bool)\n {body}\nend\n{bad}\
                 fn relay(value)\n value\nend\n\
                 fn publish<T>(value: T) -> () effects [time]\n ()\nend\n\
                 fn caller(flag: Bool) -> ()\n relay(f(flag))\n {publish}(f(flag))\n {other_witness}\n ()\nend\n"
            );
            let (fixture, diagnostics) = analyze(&source);
            let f = fixture.environment.function("f").unwrap();
            let relay = fixture.environment.function("relay").unwrap();
            let caller = fixture.environment.function("caller").unwrap();
            let instances = facts(&fixture, "caller")
                .generic
                .values()
                .map(|instance| instance.ordinary_arguments[0].render())
                .collect::<Vec<_>>();
            let producer_instances = facts(&fixture, "f").generic.len();
            let observed = (
                (f.return_type != Type::Unknown).then(|| f.return_type.render()),
                relay.params[0].render(),
                caller
                    .effects
                    .iter()
                    .map(String::as_str)
                    .collect::<Vec<_>>(),
                instances,
                producer_instances,
                diagnostic_ids(&diagnostics),
            );
            let expected = if refused {
                (None, "Bool".into(), vec![], vec![], 0, blocked_ids.to_vec())
            } else {
                let effects = if producer.is_some() {
                    vec!["net", "time"]
                } else {
                    vec!["time"]
                };
                (
                    Some(clean_type.into()),
                    clean_type.into(),
                    effects,
                    vec![clean_type.into()],
                    usize::from(producer == Some("choose")),
                    vec![],
                )
            };
            if observed != expected {
                mismatches.push(format!(
                    "{case}: {source}\nexpected {expected:?}\nobserved {observed:?}"
                ));
            }
            #[cfg(feature = "typing-oracle")]
            {
                let bodies = crate::typing_oracle::observations::observe(&fixture);
                let mut decisions = call_decisions(&fixture, &bodies, "caller");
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
                    let admitted = call_decisions(&fixture, &bodies, "f")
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
        }
    }
    assert!(mismatches.is_empty(), "{}", mismatches.join("\n\n"));
}
