use super::*;

#[test]
fn private_wrappers_do_not_publish_a_provisional_refused_result() {
    let mut mismatches = Vec::new();
    let division_by_zero = &["type.division_by_zero"][..];
    for (case, declarations, calls, wrapper_refused, expected_diagnostics) in [
        (
            "refused call first",
            "fn bad(x: Int)\n x / 0\nend\nfn wrapper(x: Int)\n bad(x) + 1\nend\n",
            "relay(wrapper(x))\n relay(true)",
            true,
            division_by_zero,
        ),
        (
            "refused call last",
            "fn bad(x: Int)\n x / 0\nend\nfn wrapper(x: Int)\n bad(x) + 1\nend\n",
            "relay(true)\n relay(wrapper(x))",
            true,
            division_by_zero,
        ),
        (
            "forward dependency through two wrappers",
            "fn wrapper(x: Int)\n middle(x) + 1\nend\nfn middle(x: Int)\n bad(x) + 1\nend\nfn bad(x: Int)\n x / 0\nend\n",
            "relay(wrapper(x))\n relay(true)",
            true,
            division_by_zero,
        ),
        (
            "comparison requires evaluation of an independently typed block",
            "fn wrapper(x: Int)\n begin\n x / 0\n x\n end == x\nend\n",
            "relay(wrapper(x))\n relay(true)",
            true,
            division_by_zero,
        ),
        (
            "arithmetic requires evaluation of an independently typed block",
            "fn wrapper(x: Int)\n begin\n x / 0\n x\n end + x\nend\n",
            "relay(wrapper(x))\n relay(true)",
            true,
            division_by_zero,
        ),
        (
            "nested condition requires evaluation of both of its inputs",
            "fn wrapper(flag: Bool, x: Int)\n if (if flag\n x / 0 == 1\n else\n true\n end)\n 1\n else\n 2\n end\nend\n",
            "relay(wrapper(flag, x))\n relay(true)",
            true,
            division_by_zero,
        ),
        (
            "nonzero divisor",
            "fn bad(x: Int)\n x / (2 - 1)\nend\nfn wrapper(x: Int)\n bad(x) + 1\nend\n",
            "relay(wrapper(x))",
            false,
            &[],
        ),
        (
            "independent tail",
            "fn bad(x: Int)\n x / 0\nend\nfn wrapper(x: Int)\n bad(x)\n 1\nend\n",
            "relay(wrapper(x))",
            false,
            division_by_zero,
        ),
        (
            "self-recursive branch loses its only seed",
            "fn bad(x: Int)\n x / 0\nend\nfn wrapper(flag: Bool, x: Int)\n if flag\n bad(x) + 1\n else\n wrapper(flag, x)\n end\nend\n",
            "relay(wrapper(flag, x))\n relay(true)",
            true,
            division_by_zero,
        ),
        (
            "fixed call cannot recreate a withdrawn recursive result",
            "fn bad(x: Int)\n x / 0\nend\nfn fixed(x: Int) -> Int\n x\nend\nfn wrapper(flag: Bool, x: Int)\n if flag\n bad(x) + 1\n else\n fixed(wrapper(flag, x))\n end\nend\n",
            "relay(wrapper(flag, x))\n relay(true)",
            true,
            division_by_zero,
        ),
        // The peer's bare call has no diagnostic result shape, unlike the
        // wrapper's arithmetic, so it also reports its missing return type.
        (
            "mutually recursive branches lose their only seed",
            "fn wrapper(flag: Bool, x: Int)\n if flag\n bad(x) + 1\n else\n next(flag, x)\n end\nend\nfn next(flag: Bool, x: Int)\n wrapper(flag, x)\nend\nfn bad(x: Int)\n x % 0\nend\n",
            "relay(wrapper(flag, x))\n relay(true)",
            true,
            &[
                "type.private_inference_incomplete",
                "type.remainder_by_zero",
            ],
        ),
        (
            "recursive branch retains an admitted seed",
            "fn bad(x: Int)\n x / 1\nend\nfn wrapper(flag: Bool, x: Int)\n if flag\n bad(x) + 1\n else\n wrapper(flag, x)\n end\nend\n",
            "relay(wrapper(flag, x))",
            false,
            &[],
        ),
        (
            "independent branch retains its type after refusal",
            "fn bad(x: Int)\n x / 0\nend\nfn wrapper(flag: Bool, x: Int)\n if flag\n bad(x) + 1\n else\n x\n end\nend\n",
            "relay(wrapper(flag, x))",
            false,
            division_by_zero,
        ),
        (
            "recursive component retains a different seed after refusal",
            "fn bad(x: Int)\n x / 0\nend\nfn wrapper(flag: Bool, x: Int)\n if flag\n bad(x) + 1\n else\n next(flag, x)\n end\nend\nfn next(flag: Bool, x: Int)\n if flag\n wrapper(flag, x)\n else\n x\n end\nend\n",
            "relay(wrapper(flag, x))",
            false,
            division_by_zero,
        ),
        (
            "callback parameter resolved by caller",
            "fn bad(x: Int)\n x / 0\nend\nfn callback(n: Int) -> Int\n n\nend\nfn wrapper(f, x: Int)\n f(bad(x)) + 1\nend\n",
            "relay(wrapper(callback, x))\n relay(true)",
            true,
            division_by_zero,
        ),
    ] {
        eprintln!("{case}");
        let source = format!(
            "{declarations}fn relay(value)\n value\nend\n\
             pub fn demo(flag: Bool, x: Int) -> ()\n {calls}\n ()\nend\n"
        );
        let (fixture, diagnostics) = analyze(&source);
        let (wrapper_result, relay_type) = if wrapper_refused {
            (Type::Unknown, Type::bool())
        } else {
            (Type::int(), Type::int())
        };
        if let Some(mismatch) = wrapper_relay_publication_mismatch(
            &fixture,
            &diagnostics,
            &wrapper_result,
            &relay_type,
            expected_diagnostics,
        ) {
            mismatches.push(format!("{case}: {source}\n{mismatch}"));
        }
        if let Some(peer) = fixture.environment.function("next")
            && peer.return_type != wrapper_result
        {
            mismatches.push(format!(
                "{case}: {source}\nexpected peer result {:?}\nactual {:?}",
                wrapper_result, peer.return_type,
            ));
        }
        #[cfg(feature = "typing-oracle")]
        mismatches.extend(wrapper_call_decision_mismatch(
            case,
            &source,
            &fixture,
            wrapper_refused,
        ));
    }
    assert!(mismatches.is_empty(), "{}", mismatches.join("\n\n"));
}

#[test]
fn recursive_guards_use_a_branch_seed_without_publishing_a_refused_result() {
    let mut mismatches = Vec::new();
    for (case, prelude, guard, arm, has_return, refused) in [
        (
            "waiting guard with an independent arm",
            "",
            "wrapper(true, n)",
            "false",
            true,
            false,
        ),
        (
            "guard refused after the callee's omitted return is checked",
            "fn bad(n: Int)\n n / 0\nend\n",
            "bad(n) == n",
            "false",
            false,
            true,
        ),
        (
            "waiting guard without an independent arm",
            "",
            "wrapper(true, n)",
            "wrapper(true, n)",
            false,
            false,
        ),
    ] {
        let independent_caller = if refused { "relay(1)" } else { "" };
        let source = format!(
            "{prelude}fn wrapper(flag: Bool, n: Int)\n              let guarded = if flag\n {arm}\n else\n {guard}\n end\n              if guarded\n {arm}\n else\n {arm}\n end\nend\n             fn relay(value)\n value\nend\n             fn keep<T>(value: T) -> T effects [net]\n value\nend\n             fn caller(n: Int) -> ()\n relay(wrapper(false, n))\n              keep(wrapper(false, n))\n {independent_caller}\n ()\nend\n"
        );
        eprintln!("{case}");
        let (fixture, diagnostics) = analyze(&source);
        let wrapper = fixture.environment.function("wrapper").unwrap();
        let relay = fixture.environment.function("relay").unwrap();
        let caller = fixture.environment.function("caller").unwrap();
        let instances = facts(&fixture, "caller");
        let generic_arguments = instances
            .generic
            .values()
            .map(|instance| {
                (
                    instance.target_name.as_str(),
                    instance.ordinary_arguments.as_slice(),
                )
            })
            .collect::<Vec<_>>();
        let relay_type = if has_return {
            Type::bool()
        } else if refused {
            Type::int()
        } else {
            Type::Unknown
        };
        let wrapper_type = if has_return {
            Type::bool()
        } else {
            Type::Unknown
        };
        let parameters = std::slice::from_ref(&relay_type);
        let expected = (
            &wrapper_type,
            refused,
            parameters,
            &relay_type,
            if has_return {
                vec![("keep", parameters)]
            } else {
                vec![]
            },
            if has_return { vec!["net"] } else { vec![] },
        );
        let observed = (
            &wrapper.return_type,
            wrapper.refused_divisor_return,
            relay.params.as_slice(),
            &relay.return_type,
            generic_arguments,
            caller
                .effects
                .iter()
                .map(String::as_str)
                .collect::<Vec<_>>(),
        );
        let diagnosed_divisor = diagnostics.iter().any(|d| d.id == "type.division_by_zero");
        if observed != expected
            || diagnosed_divisor != refused
            || (has_return && !diagnostics.is_empty())
        {
            mismatches.push(format!(
                "{case}: {source}\nexpected {expected:?}\nobserved {observed:?}\n{diagnostics:#?}"
            ));
        }
    }
    assert!(mismatches.is_empty(), "{}", mismatches.join("\n\n"));
}

fn wrapper_relay_publication_mismatch(
    fixture: &Fixture,
    diagnostics: &[Diagnostic],
    wrapper_result: &Type,
    relay_type: &Type,
    expected_diagnostics: &[&str],
) -> Option<String> {
    let wrapper = fixture.environment.function("wrapper").unwrap();
    let relay = fixture.environment.function("relay").unwrap();
    let expected = (
        wrapper_result,
        std::slice::from_ref(relay_type),
        relay_type,
        expected_diagnostics,
    );
    let ids = diagnostic_ids(diagnostics);
    let observed = (
        &wrapper.return_type,
        relay.params.as_slice(),
        &relay.return_type,
        ids.as_slice(),
    );
    (observed != expected).then(|| {
        format!("expected wrapper and relay publication {expected:?}\nobserved {observed:?}\n{diagnostics:#?}")
    })
}

#[cfg(feature = "typing-oracle")]
fn wrapper_call_decision_mismatch(
    case: &str,
    source: &str,
    fixture: &Fixture,
    wrapper_refused: bool,
) -> Option<String> {
    let mut expected = vec![
        ("relay".into(), !wrapper_refused),
        ("wrapper".into(), !wrapper_refused),
    ];
    if wrapper_refused {
        expected.insert(1, ("relay".into(), true));
    }
    let actual = observe_demo_call_decisions(fixture);
    (actual != expected)
        .then(|| format!("{case}: {source}\nexpected calls {expected:?}\nactual calls {actual:?}"))
}

#[test]
fn comparisons_constrain_generic_arguments_only_with_admitted_operands() {
    const REFUSED_WITH_INT_CONTEXT: Option<(&str, bool)> = Some(("Vec<Int>", false));

    let mut mismatches = Vec::new();
    for (case, divisor, first, second, diagnostic, instance, evidence) in [
        (
            "direct refused call",
            "1 - 1",
            "bad(n)",
            Some("n"),
            Some("type.division_by_zero"),
            None,
            REFUSED_WITH_INT_CONTEXT,
        ),
        (
            "comparison of refused calls",
            "1 - 1",
            "bad(n) == bad(n)",
            Some("n"),
            Some("type.division_by_zero"),
            None,
            REFUSED_WITH_INT_CONTEXT,
        ),
        (
            "comparison of a block with an independent tail",
            "2 - 1",
            "begin\n n / 0\n n\n end == n",
            Some("n"),
            Some("type.division_by_zero"),
            None,
            REFUSED_WITH_INT_CONTEXT,
        ),
        (
            "comparison of admitted calls",
            "2 - 1",
            "bad(n) == bad(n)",
            Some("true"),
            None,
            Some(Type::bool()),
            Some(("Vec<Bool>", true)),
        ),
        (
            "independent Bool and Int disagree",
            "2 - 1",
            "bad(n) == bad(n)",
            Some("n"),
            Some("type.mismatch"),
            None,
            None,
        ),
        (
            "selected field is independent of the refused sibling",
            "1 - 1",
            "{good: n, refused: bad(n)}.good",
            None,
            Some("type.division_by_zero"),
            None,
            REFUSED_WITH_INT_CONTEXT,
        ),
        (
            "unselected sibling emits a divisor diagnostic in the argument",
            "2 - 1",
            "{good: n, refused: n / 0}.good",
            None,
            Some("type.division_by_zero"),
            None,
            REFUSED_WITH_INT_CONTEXT,
        ),
        (
            "block tail is independent of the refused statement",
            "1 - 1",
            "begin\n bad(n)\n n\n end",
            None,
            Some("type.division_by_zero"),
            None,
            REFUSED_WITH_INT_CONTEXT,
        ),
    ] {
        eprintln!("{case}");
        let source = generic_argument_source(divisor, first, second);
        let (fixture, diagnostics) = analyze(&source);
        if let Some(mismatch) = generic_argument_publication_mismatch(
            &fixture,
            &diagnostics,
            diagnostic,
            instance,
            evidence.is_some(),
        ) {
            mismatches.push(format!("{case}: {source}\n{mismatch}"));
        }
        #[cfg(feature = "typing-oracle")]
        if let Some((vector_type, admitted)) = evidence {
            mismatches.extend(take_argument_evidence_mismatch(
                case,
                &source,
                &fixture,
                vector_type,
                admitted,
            ));
        }
    }
    assert!(mismatches.is_empty(), "{}", mismatches.join("\n\n"));
}

fn generic_argument_source(divisor: &str, first: &str, second: Option<&str>) -> String {
    let (second_param, second_arg) = second.map_or_else(
        || ("", String::new()),
        |arg| ("second: T, ", format!("{arg}, ")),
    );
    format!(
        "fn bad(x: Int)\n x / ({divisor})\nend\nfn take<T>(first: T, {second_param}rest: Vec<T>) -> ()\n ()\nend\n\
         pub fn demo(n: Int) -> ()\n take({first}, {second_arg}[])\nend\n"
    )
}

fn generic_argument_publication_mismatch(
    fixture: &Fixture,
    diagnostics: &[Diagnostic],
    diagnostic: Option<&str>,
    instance: Option<Type>,
    exact_diagnostics: bool,
) -> Option<String> {
    let expected = (
        diagnostic.into_iter().collect::<Vec<_>>(),
        instance.into_iter().map(|ty| vec![ty]).collect::<Vec<_>>(),
    );
    let observed = (
        diagnostics
            .iter()
            .map(|d| d.id.as_str())
            .collect::<Vec<_>>(),
        facts(fixture, "demo")
            .generic
            .values()
            .map(|i| i.ordinary_arguments.as_slice().to_vec())
            .collect::<Vec<_>>(),
    );
    // Genuine disagreement can also leave the empty literal without a context.
    let matches = if exact_diagnostics {
        observed == expected
    } else {
        observed.0.contains(&"type.mismatch") && observed.1.is_empty()
    };
    (!matches).then(|| format!("expected {expected:?}\nactual {observed:?}\n{diagnostics:#?}"))
}

#[cfg(feature = "typing-oracle")]
fn take_argument_evidence_mismatch(
    case: &str,
    source: &str,
    fixture: &Fixture,
    vector_type: &str,
    admitted: bool,
) -> Option<String> {
    use crate::typing_oracle::observations::{Evidence, observe};

    let bodies = observe(fixture);
    let body = &bodies[2];
    let decision = body
        .decisions
        .values()
        .find(|decision| decision.target == "take");
    let actual = decision.and_then(|d| {
        let (first, rest) = (d.arguments.first()?, d.arguments.last()?);
        let rest_type = body
            .expressions
            .get(&rest.0)?
            .synthesized
            .as_ref()?
            .display_name();
        Some((rest_type, d.admitted, first.1 == Evidence::Accepted))
    });
    let expected = Some((vector_type.to_owned(), admitted, admitted));
    (actual != expected).then(|| {
        format!(
            "{case}: {source}\nexpected argument evidence {expected:?}\nactual {actual:?}\n{decision:?}"
        )
    })
}

#[test]
fn cyclic_divisor_result_cannot_oscillate_between_refusal_and_publication() {
    let source = "fn a(flag: Bool)\n let value = if flag\n b(flag)\n else\n fallback()\n end\n value / 0\nend\n\
                  fn b(flag: Bool)\n to_int(a(flag))\nend\n\
                  fn fallback()\n 1.0\nend\n\
                  fn to_int(value: Float) -> Int\n 1\nend\n\
                  pub fn demo() -> ()\n a(true)\n ()\nend\n";
    let (fixture, diagnostics) = analyze(source);
    assert!(!diagnostics.is_empty(), "{diagnostics:#?}");
    assert!(
        ["a", "b"].into_iter().any(|name| fixture
            .environment
            .function(name)
            .unwrap()
            .return_type
            .contains_unknown()),
        "cyclic results must not both be published: {diagnostics:#?}"
    );
    let independent = source
        .replace("to_int(a(flag))", "a(flag)\n 1.0")
        .replace("value / 0", "value / 0.0");
    let (fixture, diagnostics) = analyze(&independent);
    assert!(diagnostics.is_empty(), "{diagnostics:#?}");
    for name in ["a", "b"] {
        assert_eq!(
            fixture.environment.function(name).unwrap().return_type,
            Type::float(),
            "{name}"
        );
    }
}

#[test]
fn private_branch_cannot_supply_an_argument_from_a_refused_alternative() {
    let source = "fn bad(x: Int)\n x / 0\nend\n\
                  fn wrapper(x: Int)\n if x == 1\n Some(bad(x) + 1)\n else\n None\n end\nend\n";
    let (fixture, diagnostics) = analyze(source);
    assert!(
        fixture
            .environment
            .function("wrapper")
            .unwrap()
            .return_type
            .contains_unknown(),
        "None did not determine the element type: {diagnostics:#?}"
    );
    assert_divisor_without_mismatch(&diagnostics, "partial result from independent branch");
}

#[test]
fn private_return_seeds_recheck_pending_arguments_inside_selected_values() {
    let mut mismatches = Vec::new();
    for (case, body, result, instance, expected_ids) in [
        (
            "conditional value branch",
            "true or id<Bool>(if true\n f()\n else\n false\n end)",
            Type::bool(),
            Some("Bool"),
            &[][..],
        ),
        (
            "match value arm",
            "true or id<Bool>(match true\n true => f()\n false => false\n end)",
            Type::bool(),
            Some("Bool"),
            &[],
        ),
        (
            "match tests a pending record field",
            "true or id<Bool>(match {field: f()}\n {field: false} => false\n _ => true\n end)",
            Type::bool(),
            Some("Bool"),
            &[],
        ),
        (
            "projected record field",
            "true or id<Bool>({field: f()}.field)",
            Type::bool(),
            Some("Bool"),
            &[],
        ),
        (
            "selected field seeds a pending sibling",
            "{pending: id<Bool>(f()), independent: true}.independent",
            Type::bool(),
            Some("Bool"),
            &[],
        ),
        (
            "selected field seed survives an ordinary sibling mismatch",
            "{pending: id<Int>(f()), independent: true}.independent",
            Type::bool(),
            None,
            &["type.mismatch"],
        ),
        (
            "vector member",
            "true or id<Vec<Bool>>([f()]) == [true]",
            Type::bool(),
            Some("Vec<Bool>"),
            &[],
        ),
        (
            "dictionary value",
            "true or id<Dict<String, Bool>>({\"field\": f()}) == {\"field\": true}",
            Type::bool(),
            Some("Dict<String, Bool>"),
            &[],
        ),
        (
            "constructor payload",
            "true or id<Option<Bool>>(Some(f())) == Some(false)",
            Type::bool(),
            Some("Option<Bool>"),
            &[],
        ),
        (
            "context without an independent seed",
            "id<Bool>(if true\n f()\n else\n f()\n end)",
            Type::Unknown,
            None,
            &[],
        ),
        (
            "ordinary vector member mismatch does not withdraw the seed",
            "true or id<Vec<Int>>([f()]) == [1]",
            Type::bool(),
            None,
            &["type.mismatch"],
        ),
        (
            "pending payload cannot defer a refused operand evaluation",
            "true or id<Option<Bool>>(Some(begin\n 1 / 0\n f()\n end)) == Some(false)",
            Type::Unknown,
            None,
            &["type.division_by_zero"],
        ),
    ] {
        mismatches.extend(private_return_seed_case_mismatches(
            case,
            body,
            &result,
            instance,
            expected_ids,
        ));
    }
    assert!(mismatches.is_empty(), "{}", mismatches.join("\n\n"));
}

fn private_return_seed_case_mismatches(
    case: &str,
    body: &str,
    result: &Type,
    instance: Option<&str>,
    expected_ids: &[&str],
) -> Vec<String> {
    eprintln!("{case}");
    let source = format!("fn id<T>(x: T) -> T\n x\nend\nfn f()\n {body}\nend\n");
    let (fixture, diagnostics) = analyze(&source);
    [
        private_return_seed_publication_mismatch(
            &fixture,
            &diagnostics,
            result,
            instance,
            expected_ids,
        ),
        #[cfg(feature = "typing-oracle")]
        private_return_seed_admission_mismatch(&fixture, instance.is_some()),
    ]
    .into_iter()
    .flatten()
    .map(|mismatch| format!("{case}: {source}\n{mismatch}"))
    .collect()
}

fn private_return_seed_publication_mismatch(
    fixture: &Fixture,
    diagnostics: &[Diagnostic],
    result: &Type,
    instance: Option<&str>,
    expected_ids: &[&str],
) -> Option<String> {
    let signature = fixture.environment.function("f").unwrap();
    let observed_instances = facts(fixture, "f")
        .generic
        .values()
        .map(|instance| {
            (
                instance.ordinary_arguments[0].render(),
                instance.result.as_type().render(),
            )
        })
        .collect::<Vec<_>>();
    let expected_instances = instance
        .into_iter()
        .map(|arg| (arg.into(), arg.into()))
        .collect::<Vec<_>>();
    let ids = diagnostic_ids(diagnostics);
    (&signature.return_type != result
        || ids != expected_ids
        || observed_instances != expected_instances)
        .then(|| {
            format!(
                "expected {result:?}, {expected_ids:?}, {expected_instances:?}\nobserved {:?}, {ids:?}, {observed_instances:?}\n{diagnostics:#?}",
                signature.return_type,
            )
        })
}

#[cfg(feature = "typing-oracle")]
fn private_return_seed_admission_mismatch(fixture: &Fixture, admitted: bool) -> Option<String> {
    let observations = crate::typing_oracle::observations::observe(fixture);
    let observed = observations[1]
        .decisions
        .values()
        .filter(|decision| decision.target == "id")
        .map(|decision| decision.admitted)
        .collect::<Vec<_>>();
    let expected = [admitted];
    (observed != expected)
        .then(|| format!("expected id admission {expected:?}\nobserved {observed:?}"))
}
