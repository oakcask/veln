use super::*;

#[test]
fn pending_composites_preserve_compatible_recursive_return_candidates() {
    let mut mismatches = Vec::new();
    // Clean programs retain the pre-divisor-check results, including those
    // whose candidate uses an argument expectation. Invalid inputs cannot
    // turn a compatibility check into an admitted call.
    for (case, fixed_param, body, result, mismatch) in [
        (
            "fixed call with an independent if arm",
            "Int",
            "fixed(if base\n 1\n else\n f(true)\n end)",
            Candidate::Integer,
            false,
        ),
        (
            "fixed call with an independent match arm",
            "Int",
            "fixed(match base\n true => 1\n false => f(true)\n end)",
            Candidate::Integer,
            false,
        ),
        (
            "vector tail with a pending member join",
            "Vec<Int>",
            "[if base\n 1\n else\n fixed(f(true))\n end]",
            Candidate::Vector,
            false,
        ),
        (
            "dictionary tail with pending key and value joins",
            "Dict<Int, Int>",
            "{(if base\n 1\n else\n fixed(f(true))\n end): (if base\n 2\n else\n fixed(f(true))\n end)}",
            Candidate::Dictionary,
            false,
        ),
        (
            "record tail with a pending field join",
            "{v: Int}",
            "{v: (if base\n 1\n else\n fixed(f(true))\n end)}",
            Candidate::Record,
            false,
        ),
        (
            "independent record field can be selected",
            "Int",
            "fixed({v: 1, pending: f(true)}.v)",
            Candidate::Integer,
            false,
        ),
        (
            "independent vector member can seed its join",
            "Vec<Int>",
            "fixed([f(true), 1])",
            Candidate::Integer,
            false,
        ),
        (
            "an annotated pending local has only contextual evidence",
            "Vec<Int>",
            "let seed: Vec<Int> = if base\n []\n else\n [f(true)]\n end\n fixed(seed)",
            Candidate::Integer,
            false,
        ),
        (
            "the pending generic result parameter is filled only by context",
            "Vec<Int>",
            "fixed(collect(if base\n 1\n else\n f(true)\n end))",
            Candidate::Integer,
            false,
        ),
        (
            "an explicit call has no candidate from a bare recursive argument",
            "Int",
            "identity<Int>(f(true))",
            Candidate::Unresolved,
            false,
        ),
        (
            "a known incompatible explicit generic argument cannot seed rechecking",
            "Int",
            "identity<Int>(if base\n true\n else\n f(true)\n end)",
            Candidate::Unresolved,
            true,
        ),
        (
            "a contextually widened constructor has independent arguments",
            "Box<{x: Int}>",
            "fixed(Box({x: if base\n 1\n else\n f(true)\n end, y: true}))",
            Candidate::Integer,
            false,
        ),
        (
            "a sibling constructor payload independently supplies the type argument",
            "Tagged<Int>",
            "fixed(Tagged(if base\n 1\n else\n f(true)\n end, [1]))",
            Candidate::Integer,
            false,
        ),
        (
            "a pending constructor can use a contextual type argument",
            "Tagged<Int>",
            "fixed(Tagged(if base\n 1\n else\n f(true)\n end, []))",
            Candidate::Integer,
            false,
        ),
        (
            "ordinary generic result determined by the other argument",
            "Int",
            "let pending = f(true)\n choose(1, pending)",
            Candidate::Integer,
            false,
        ),
        (
            "an unsolved type argument is not a return candidate",
            "Int",
            "drop_value(f(true))",
            Candidate::Unresolved,
            false,
        ),
        (
            "a sibling cannot complete a bare recursive call",
            "Int",
            "choose(1, f(true))",
            Candidate::Unresolved,
            false,
        ),
        (
            "a known mismatch cannot use a sibling solution",
            "Int",
            "let pending = if base\n false\n else\n f(true)\n end\n choose(1, pending)",
            Candidate::Unresolved,
            true,
        ),
        (
            "a written record result supplies a pending field type",
            "Int",
            "let pending = f(true)\n boxed(pending).value",
            Candidate::Integer,
            false,
        ),
        (
            "a contextually typed nullary arm",
            "Option<Int>",
            "fixed(if base\n None\n else\n Some(f(true))\n end)",
            Candidate::Integer,
            false,
        ),
        (
            "a contextually typed nullary arm inside a constructor",
            "Box<Option<Int>>",
            "fixed(if base\n Box(None)\n else\n Box(Some(f(true)))\n end)",
            Candidate::Integer,
            false,
        ),
        (
            "a constructor cannot hide an incompatible pending payload",
            "Option<Int>",
            "fixed(Some(if base\n true\n else\n f(true)\n end))",
            Candidate::Unresolved,
            true,
        ),
        (
            "recursion without an independent arm",
            "Int",
            "fixed(if base\n f(true)\n else\n f(true)\n end)",
            Candidate::Integer,
            false,
        ),
        (
            "only a pending match binding",
            "Int",
            "fixed(match f(true)\n value => value\n end)",
            Candidate::Integer,
            false,
        ),
        (
            "an empty arm gets its type only from the parameter",
            "Vec<Int>",
            "fixed(if base\n []\n else\n [f(true)]\n end)",
            Candidate::Integer,
            false,
        ),
        (
            "an incomplete local arm gets its type only from the parameter",
            "Vec<Int>",
            "let xs = []\n fixed(if base\n xs\n else\n [f(true)]\n end)",
            Candidate::Integer,
            false,
        ),
        (
            "an inferred generic arm gets its type only from the parameter",
            "Vec<Int>",
            "fixed(if base\n empty()\n else\n [f(true)]\n end)",
            Candidate::Integer,
            false,
        ),
        (
            "an inferred generic arm supplies its own type",
            "Int",
            "fixed(if base\n identity(1)\n else\n f(true)\n end)",
            Candidate::Integer,
            false,
        ),
        (
            "the vector item is only expected",
            "Vec<Int>",
            "fixed([f(true)])",
            Candidate::Integer,
            false,
        ),
        (
            "the dictionary value is only expected",
            "Dict<Int, Int>",
            "fixed({1: f(true)})",
            Candidate::Integer,
            false,
        ),
        (
            "the dictionary key is only expected",
            "Dict<Int, Int>",
            "fixed({f(true): 1})",
            Candidate::Integer,
            false,
        ),
        (
            "a pending record field can use its expected type",
            "{v: Int, pending: Int}",
            "fixed({v: 1, pending: f(true)})",
            Candidate::Integer,
            false,
        ),
        (
            "a known incompatible pending member cannot seed rechecking",
            "Vec<Int>",
            "fixed([1, as_bool(f(true))])",
            Candidate::Unresolved,
            true,
        ),
        (
            "a known incompatible arm cannot seed rechecking",
            "Int",
            "fixed(if base\n true\n else\n f(true)\n end)",
            Candidate::Unresolved,
            true,
        ),
    ] {
        if let Some(mismatch) = check_composite_candidate(case, fixed_param, body, result, mismatch)
        {
            mismatches.push(mismatch);
        }
    }
    assert!(mismatches.is_empty(), "{}", mismatches.join("\n\n"));
}

enum Candidate {
    Integer,
    Vector,
    Dictionary,
    Record,
    Unresolved,
}

impl Candidate {
    fn result(self) -> Type {
        match self {
            Self::Integer => Type::int(),
            Self::Vector => Type::vec(Type::int()),
            Self::Dictionary => Type::dict(Type::int(), Type::int()),
            Self::Record => Type::Record(vec![("v".into(), Type::int())]),
            Self::Unresolved => Type::Unknown,
        }
    }
}

fn check_composite_candidate(
    case: &str,
    fixed_param: &str,
    body: &str,
    candidate: Candidate,
    mismatch: bool,
) -> Option<String> {
    let result = candidate.result();
    let source = composite_candidate_source(fixed_param, body);
    eprintln!("{case}");
    let (fixture, diagnostics) = analyze(&source);
    let inferred = &fixture.environment.function("f").unwrap().return_type;
    let diagnosed_mismatch = diagnostics.iter().any(|d| d.id == "type.mismatch");
    if inferred != &result
        || mismatch != diagnosed_mismatch
        || (result != Type::Unknown && !diagnostics.is_empty())
    {
        return Some(format!(
            "{case}: {source}\nexpected {result:?}, mismatch: {mismatch}\n\
             observed {inferred:?}\n{diagnostics:#?}"
        ));
    }
    None
}

fn composite_candidate_source(fixed_param: &str, body: &str) -> String {
    format!(
        "fn fixed(value: {fixed_param}) -> Int\n 1\nend\nfn as_bool(value: Int) -> Bool\n true\nend\n\
             fn empty<T>() -> Vec<T>\n []\nend\nfn identity<T>(x: T) -> T\n x\nend\n\
             fn collect<T>(value: Int) -> Vec<T>\n []\nend\n\
             fn choose<T>(first: T, second: T) -> T\n first\nend\n\
             fn drop_value<T>(value: T) -> Int\n 1\nend\n\
             fn boxed(value: Int) -> {return_record}\n {{value: value}}\nend\n\
             type Tagged<T>\n Tagged(Int, Vec<T>)\nend\n\
             type Box<T>\n Box(T)\nend\n\
             fn f(base: Bool)\n {body}\nend\n\
             pub fn caller(base: Bool) -> ()\n f(base)\n ()\nend\n",
        return_record = "{value: Int}",
    )
}

#[test]
fn deferred_evaluation_composes_with_pending_local_reads() {
    let mut mismatches = Vec::new();
    for (case, deferred, result, failure) in [
        ("admitted", "()", Type::int(), None),
        (
            "pending with a unit tail",
            "\n f(true)\n ()\n end",
            Type::int(),
            None,
        ),
        ("non-unit", "1", Type::Unknown, Some("defer.non_unit")),
        (
            "refused before a unit tail",
            "\n 1 / 0\n ()\n end",
            Type::Unknown,
            Some("type.division_by_zero"),
        ),
    ] {
        let source = format!(
            "fn f(base: Bool)\n let seed = if base\n 1\n else\n f(true)\n end\n\
             defer {deferred}\n seed\nend\n\
             pub fn caller() -> ()\n f(true)\n ()\nend\n"
        );
        eprintln!("{case}");
        let (fixture, diagnostics) = analyze(&source);
        let inferred = &fixture.environment.function("f").unwrap().return_type;
        if inferred != &result
            || failure.map_or_else(
                || !diagnostics.is_empty(),
                |id| !diagnostics.iter().any(|d| d.id == id),
            )
        {
            mismatches.push(format!(
                "{case}: {source}\nexpected {result:?}, diagnostic: {failure:?}\n\
                 observed {inferred:?}\n{diagnostics:#?}"
            ));
        }
    }
    assert!(mismatches.is_empty(), "{}", mismatches.join("\n\n"));
}

#[test]
fn rechecking_withdraws_a_refused_pending_call_seed() {
    let seed = "if flag\n n\n else\n if flag\n wrapper(true, n)\n else\n bad(n)\n end\n end";
    for (path, param, body, successful_wrapper_effects, successful_wrapper_instances) in [
        ("fixed", "Int", format!("fixed({seed})"), &["fs"][..], 0),
        (
            "local, inferred and explicit generic, then constructor",
            "Option<Int>",
            format!("let seed = {seed}\n fixed(Some(identity<Int>(identity(seed))))"),
            &["fs", "net"][..],
            2,
        ),
        (
            "construction widened by parameter context",
            "Box<{x: Int}>",
            format!("fixed(Box({{x: {seed}, y: true}}))"),
            &["fs"][..],
            0,
        ),
    ] {
        for (divisor, refused, independent_caller, wrapper_result, relay_result, caller_effects) in [
            (
                "2 - 1",
                false,
                "",
                Type::int(),
                Type::int(),
                &["fs", "net", "time"][..],
            ),
            (
                "1 - 1",
                true,
                "relay(true)",
                Type::Unknown,
                Type::bool(),
                &["time"][..],
            ),
        ] {
            let case = format!("{path}: {divisor}");
            // The first return scan sees `wrapper` and `bad` as pending. The
            // `n` arm seeds rechecking, but the `bad` arm can later refuse it.
            let source = format!(
                "fn fixed(value: {param}) -> Int effects [fs]\n 1\nend\n\
                 fn identity<T>(n: T) -> T effects [net]\n n\nend\n\
                 type Box<T>\n Box(T)\nend\n\
                 fn wrapper(flag: Bool, n: Int)\n {body}\nend\n\
                 fn bad(n: Int)\n n / ({divisor})\nend\n\
                 fn independent() -> () effects [time]\n ()\nend\n\
                 fn keep<T>(n: T, evaluated: ()) -> T effects [net]\n n\nend\n\
                 fn relay(value)\n value\nend\n\
                 fn caller(flag: Bool, n: Int) -> ()\n\
                 relay(wrapper(flag, n))\n keep(wrapper(flag, n), independent())\n {independent_caller}\n ()\nend\n"
            );
            let (fixture, diagnostics) = analyze(&source);
            let wrapper = fixture.environment.function("wrapper").unwrap();
            let relay = fixture.environment.function("relay").unwrap();
            let caller = fixture.environment.function("caller").unwrap();
            assert_eq!(
                wrapper.return_type, wrapper_result,
                "{case}: {diagnostics:#?}"
            );
            assert_eq!(wrapper.refused_divisor_return, refused, "{case}");
            assert_eq!(
                relay.params.as_slice(),
                std::slice::from_ref(&relay_result),
                "{case}: {diagnostics:#?}"
            );
            assert_eq!(relay.return_type, relay_result, "{case}");
            assert_eq!(
                wrapper.effects,
                if refused {
                    &[]
                } else {
                    successful_wrapper_effects
                },
                "{case}"
            );
            assert_eq!(caller.effects, caller_effects, "{case}");
            assert_published_int_instances(&fixture, "caller", usize::from(!refused), &case);
            let wrapper_instances = if refused {
                0
            } else {
                successful_wrapper_instances
            };
            assert_published_int_instances(&fixture, "wrapper", wrapper_instances, &case);
            assert_rechecked_diagnostics(&diagnostics, refused, &case);
            #[cfg(feature = "typing-oracle")]
            assert_rechecked_call_decisions(&fixture, refused, &case);
        }
    }
}

fn assert_published_int_instances(fixture: &Fixture, function: &str, count: usize, case: &str) {
    let arguments = facts(fixture, function)
        .generic
        .values()
        .map(|instance| instance.ordinary_arguments.as_slice().to_vec())
        .collect::<Vec<_>>();
    assert_eq!(
        arguments,
        vec![vec![Type::int()]; count],
        "{case}: {function}"
    );
}

fn assert_rechecked_diagnostics(diagnostics: &[Diagnostic], refused: bool, case: &str) {
    let ids = diagnostic_ids(diagnostics);
    if refused {
        assert!(
            ids.contains(&"type.division_by_zero") && !ids.contains(&"type.mismatch"),
            "{case}: {diagnostics:#?}"
        );
    } else {
        assert!(ids.is_empty(), "{case}: {diagnostics:#?}");
    }
}

#[cfg(feature = "typing-oracle")]
fn assert_rechecked_call_decisions(fixture: &Fixture, refused: bool, case: &str) {
    let bodies = crate::typing_oracle::observations::observe(fixture);
    assert_eq!(
        call_decisions(fixture, &bodies, "wrapper")
            .into_iter()
            .find(|(target, _)| target == "fixed"),
        Some(("fixed".into(), !refused)),
        "{case}",
    );
    let mut expected = vec![("independent".into(), true), ("relay".into(), !refused)];
    if refused {
        expected.push(("relay".into(), true));
    } else {
        expected.insert(1, ("keep".into(), true));
    }
    expected.extend([("wrapper".into(), !refused), ("wrapper".into(), !refused)]);
    assert_eq!(
        call_decisions(fixture, &bodies, "caller"),
        expected,
        "{case}"
    );
}
