use super::*;

#[derive(Clone, Copy)]
enum Dividend {
    Recursive,
    IndependentCallArgument,
    RecursiveCallArgument,
    RecursiveCallChain,
    RecursiveChainAfterDuplicate(DivisionPath),
    RecursiveArgumentWithIndependentForwarder,
    MutuallyRecursiveCallArgument,
    BlockedByUnresolvedReturn,
    WrittenParameter,
}

#[derive(Clone, Copy, Debug)]
enum DivisionPath {
    Direct,
    ListElement,
    RecordField,
    MatchScrutinee,
    MatchArm,
}

impl DivisionPath {
    fn wrap(self, evaluation: String) -> String {
        match self {
            Self::Direct => evaluation,
            Self::ListElement => format!("let _ = [1, {evaluation}]"),
            Self::RecordField => format!("let _ = {{value: {evaluation}}}"),
            Self::MatchScrutinee => {
                format!("match {evaluation} == 1\n true => ()\n false => ()\n end")
            }
            Self::MatchArm => format!("match true\n _ => {evaluation}\n end"),
        }
    }
}

#[test]
fn recursive_dividend_resolves_before_a_defer_can_refuse_its_candidate() {
    use Dividend::*;

    let missing_effect = "effect.missing_public";
    let mismatch = "type.mismatch";
    let incomplete = "type.private_inference_incomplete";
    let mut mismatches = Vec::new();
    for (case, ty, divisor, dividend, effect_annotation, publishes, ids) in [
        (
            "Float seed with integer zero",
            "Float",
            Some("0"),
            Recursive,
            false,
            true,
            &[mismatch, missing_effect][..],
        ),
        (
            "Float seed with nonzero integer mismatch",
            "Float",
            Some("1"),
            Recursive,
            false,
            true,
            &[mismatch, missing_effect],
        ),
        (
            "Float zero remains valid",
            "Float",
            Some("0.0"),
            Recursive,
            false,
            true,
            &[missing_effect],
        ),
        (
            "Int zero withdraws the recursive seed",
            "Int",
            Some("0"),
            Recursive,
            false,
            false,
            &[],
        ),
        (
            "nonzero Int preserves the recursive seed",
            "Int",
            Some("1"),
            Recursive,
            false,
            true,
            &[missing_effect],
        ),
        (
            "independent argument solves omitted parameter",
            "Float",
            Some("0"),
            IndependentCallArgument,
            false,
            true,
            &[mismatch, missing_effect],
        ),
        (
            "recursive argument solves omitted parameter for Float zero",
            "Float",
            Some("0.0"),
            RecursiveCallArgument,
            true,
            true,
            &[],
        ),
        (
            "a dependent return can become known in the trial",
            "Float",
            Some("0.0"),
            MutuallyRecursiveCallArgument,
            true,
            true,
            &[],
        ),
        (
            "an unresolved dividend prerequisite does not restart an unchanged trial",
            "Float",
            Some("0.0"),
            BlockedByUnresolvedReturn,
            false,
            false,
            &[incomplete, incomplete],
        ),
        (
            "recursive argument solves omitted parameter without division",
            "Float",
            None,
            RecursiveCallArgument,
            true,
            true,
            &[],
        ),
        (
            "recursive argument preserves effect provenance",
            "Float",
            Some("0.0"),
            RecursiveCallArgument,
            false,
            true,
            &[missing_effect],
        ),
        (
            "recursive call dividend is Float and the zero is Int",
            "Float",
            Some("0"),
            RecursiveCallArgument,
            false,
            true,
            &[mismatch, missing_effect],
        ),
        (
            "recursive call dividend is Float and the nonzero divisor is Int",
            "Float",
            Some("1"),
            RecursiveCallArgument,
            false,
            true,
            &[mismatch, missing_effect],
        ),
        (
            "recursive argument solves omitted parameter for nonzero Int",
            "Int",
            Some("1"),
            RecursiveCallArgument,
            true,
            true,
            &[],
        ),
        (
            "lexical chain advances on a Float candidate",
            "Float",
            Some("0.0"),
            RecursiveCallChain,
            true,
            true,
            &[],
        ),
        (
            "refused Int candidate rolls back the whole lexical chain",
            "Int",
            Some("0"),
            RecursiveCallChain,
            false,
            false,
            &[incomplete, incomplete, incomplete, incomplete],
        ),
        (
            "lexical chain advances after the duplicate call settles",
            "Int",
            Some("1"),
            RecursiveChainAfterDuplicate(DivisionPath::Direct),
            true,
            true,
            &[],
        ),
        (
            "refused Int candidate rolls back the promoted chain but not the independent relay",
            "Int",
            Some("0"),
            RecursiveChainAfterDuplicate(DivisionPath::Direct),
            false,
            false,
            &[incomplete, incomplete, incomplete, incomplete],
        ),
        (
            "trial Int zero cannot publish its parameter but leaves an independent forwarder",
            "Int",
            Some("0"),
            RecursiveArgumentWithIndependentForwarder,
            false,
            false,
            &[incomplete, incomplete],
        ),
        (
            "written Int parameter keeps the independent divisor diagnosis",
            "Int",
            Some("0"),
            WrittenParameter,
            false,
            false,
            &["type.division_by_zero"],
        ),
    ] {
        eprintln!("{case}");
        mismatches.extend(check_recursive_dividend_candidate(
            case,
            ty,
            divisor,
            dividend,
            effect_annotation,
            publishes,
            ids,
        ));
    }
    assert!(mismatches.is_empty(), "{}", mismatches.join("\n\n"));
}

#[test]
fn recursive_dividend_withdraws_buffered_inference_at_nested_paths() {
    let incomplete = "type.private_inference_incomplete";
    let mut mismatches = Vec::new();
    for path in [
        DivisionPath::ListElement,
        DivisionPath::RecordField,
        DivisionPath::MatchScrutinee,
        DivisionPath::MatchArm,
    ] {
        // The duplicate call keeps the lexical writes buffered until the
        // candidate is replayed. A zero reached through these children must
        // still withdraw it, not publish the parameters inferred from it.
        for (divisor, publishes, ids) in [
            ("1", true, &[][..]),
            (
                "0",
                false,
                &[incomplete, incomplete, incomplete, incomplete][..],
            ),
        ] {
            let case = format!("buffered chain through {path:?}, divisor {divisor}");
            mismatches.extend(check_recursive_dividend_candidate(
                &case,
                "Int",
                Some(divisor),
                Dividend::RecursiveChainAfterDuplicate(path),
                publishes,
                publishes,
                ids,
            ));
        }
    }
    assert!(mismatches.is_empty(), "{}", mismatches.join("\n\n"));
}

fn check_recursive_dividend_candidate(
    case: &str,
    ty: &str,
    divisor: Option<&str>,
    dividend: Dividend,
    effect_annotation: bool,
    publishes: bool,
    ids: &[&str],
) -> Option<String> {
    use Dividend::*;

    let source = recursive_dividend_source(ty, divisor, dividend, effect_annotation);
    let seed_type = if ty == "Float" {
        Type::float()
    } else {
        Type::int()
    };
    let expected_return = publishes.then_some(&seed_type);
    let expected_parameter = match dividend {
        Recursive => None,
        IndependentCallArgument | WrittenParameter => Some(&seed_type),
        RecursiveCallArgument
        | RecursiveCallChain
        | RecursiveChainAfterDuplicate(_)
        | MutuallyRecursiveCallArgument
        | BlockedByUnresolvedReturn
        | RecursiveArgumentWithIndependentForwarder => {
            Some(expected_return.unwrap_or(&Type::Unknown))
        }
    };
    let expected_relay = matches!(
        dividend,
        IndependentCallArgument
            | RecursiveArgumentWithIndependentForwarder
            | RecursiveChainAfterDuplicate(_)
    )
    .then(Type::float);
    let expected_refused = !publishes && matches!(dividend, Recursive | WrittenParameter);
    recursive_dividend_mismatch(
        case,
        &source,
        Expected {
            result: expected_return,
            parameter: expected_parameter,
            relay: expected_relay.as_ref(),
            finish: matches!(
                dividend,
                RecursiveCallChain | RecursiveChainAfterDuplicate(_)
            )
            .then_some(expected_parameter.unwrap_or(&Type::Unknown)),
            refused: expected_refused,
            ids,
        },
    )
}

fn recursive_dividend_source(
    ty: &str,
    divisor: Option<&str>,
    dividend: Dividend,
    effect_annotation: bool,
) -> String {
    let seed = if ty == "Float" { "1.0" } else { "1" };
    let call_arg = if matches!(dividend, Dividend::IndependentCallArgument) {
        "relay(f(true))"
    } else {
        "f(true)"
    };
    let independent_call = if matches!(
        dividend,
        Dividend::RecursiveArgumentWithIndependentForwarder
            | Dividend::RecursiveChainAfterDuplicate(_)
    ) {
        "relay(wrapper())\n "
    } else {
        ""
    };
    let path = match dividend {
        Dividend::RecursiveChainAfterDuplicate(path) => path,
        _ => DivisionPath::Direct,
    };
    let (prefix, dividend, support) = match dividend {
        Dividend::Recursive => ("", "f(true)", "".into()),
        Dividend::IndependentCallArgument => (
            "",
            "source(1.0)",
            "fn source(n)\n n\nend\nfn relay(n)\n n\nend\n".into(),
        ),
        Dividend::MutuallyRecursiveCallArgument => (
            "",
            "source(f(true))",
            "fn source(n)\n f(true)\n n\nend\n".into(),
        ),
        Dividend::BlockedByUnresolvedReturn => (
            "",
            "blocked(true)\n source(f(true))",
            "fn source(n)\n n\nend\nfn blocked(flag: Bool)\n blocked(flag) / 0\nend\n".into(),
        ),
        Dividend::RecursiveCallArgument => ("", "source(f(true))", "fn source(n)\n n\nend\n".into()),
        Dividend::RecursiveCallChain => (
            "",
            "let next = source(f(true))\n finish(next)",
            "fn source(n)\n n\nend\nfn finish(value)\n value\nend\n".into(),
        ),
        Dividend::RecursiveChainAfterDuplicate(_) => (
            "let next = source(f(true))\n source(f(true))\n ",
            "finish(next)",
            "fn source(n)\n n\nend\nfn finish(value)\n value\nend\nfn wrapper()\n f(true)\n 2.0\nend\nfn relay(n)\n n\nend\n"
                .into(),
        ),
        Dividend::RecursiveArgumentWithIndependentForwarder => (
            "",
            "source(f(true))",
            "fn source(n)\n n\nend\nfn wrapper()\n f(true)\n 2.0\nend\nfn relay(n)\n n\nend\n"
                .into(),
        ),
        Dividend::WrittenParameter => ("", "source(f(true))", format!("fn source(n: {ty})\n n\nend\n")),
    };
    let evaluation = divisor.map_or_else(
        || dividend.into(),
        |divisor| format!("{dividend} / {divisor}"),
    );
    let evaluation = path.wrap(evaluation);
    let annotation = if effect_annotation {
        " effects [time]"
    } else {
        ""
    };
    format!(
        "fn f(flag: Bool)\n let seed = if flag\n {seed}\n else\n f(true)\n end\n\
         defer\n {prefix}{evaluation}\n ()\n end\n seed\nend\n\
         fn consume<T>(x: T) -> () effects [time]\n ()\nend\n\
         {support}pub fn caller() -> (){annotation}\n {independent_call}consume<{ty}>({call_arg})\nend\n"
    )
}

struct Expected<'a> {
    result: Option<&'a Type>,
    parameter: Option<&'a Type>,
    relay: Option<&'a Type>,
    finish: Option<&'a Type>,
    refused: bool,
    ids: &'a [&'a str],
}

fn recursive_dividend_mismatch(case: &str, source: &str, expected: Expected<'_>) -> Option<String> {
    let Expected {
        result: expected_return,
        parameter: expected_parameter,
        relay: expected_relay,
        finish: expected_finish,
        refused,
        ids,
    } = expected;
    let (fixture, diagnostics) = analyze(source);
    let f = fixture.environment.function("f").unwrap();
    let (instances, caller_effects) = caller_publication(&fixture);
    let expected_instances = expected_return.cloned().into_iter().collect::<Vec<_>>();
    let observed_ids = diagnostic_ids(&diagnostics);
    let source_signature = fixture.environment.function("source");
    let source_slots = source_signature.map(|f| (&f.params[0], &f.return_type));
    let expected_slots = expected_parameter.map(|ty| (ty, ty));
    let relay = fixture.environment.function("relay");
    let relay_slots = relay.map(|signature| (&signature.params[0], &signature.return_type));
    let finish_slots = fixture
        .environment
        .function("finish")
        .map(|sig| (&sig.params[0], &sig.return_type));
    let expected_effects = if expected_return.is_some() {
        &["time"][..]
    } else {
        &[]
    };
    if f.return_type != *expected_return.unwrap_or(&Type::Unknown)
        || f.refused_divisor_return != refused
        || instances != expected_instances
        || observed_ids != ids
        || source_slots != expected_slots
        || relay_slots != expected_relay.map(|ty| (ty, ty))
        || finish_slots != expected_finish.map(|ty| (ty, ty))
        || caller_effects != expected_effects
    {
        return Some(format!(
            "{case}: {source}\nexpected {expected_return:?}, source slot types {expected_slots:?}, relay {expected_relay:?}, finish {expected_finish:?}, refused {refused}, effects {expected_effects:?} and {ids:?}; \
             observed return {}, refused {}, instances {instances:?}, source slot types {source_slots:?}, relay {relay_slots:?}, finish {finish_slots:?}, effects {caller_effects:?}, diagnostics {diagnostics:#?}",
            f.return_type.render(),
            f.refused_divisor_return,
        ));
    }
    None
}

fn caller_publication(fixture: &Fixture) -> (Vec<Type>, Vec<&str>) {
    let instances = facts(fixture, "caller")
        .generic
        .values()
        .flat_map(|instance| instance.ordinary_arguments.iter().cloned())
        .collect::<Vec<_>>();
    let caller = fixture.environment.function("caller").unwrap();
    let caller_effects = caller
        .effects
        .iter()
        .map(String::as_str)
        .collect::<Vec<_>>();
    (instances, caller_effects)
}
