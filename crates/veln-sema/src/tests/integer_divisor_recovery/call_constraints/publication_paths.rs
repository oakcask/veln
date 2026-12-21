use super::super::analyze;
use crate::semantic_model::Type;
use crate::tests::analysis_fixture::Fixture;
use veln_diagnostics::Diagnostic;

#[test]
fn pending_divisor_argument_cannot_reserve_a_fixed_call_bound() {
    for (op, diagnostic) in operators() {
        for saved in [false, true] {
            for written in [false, true] {
                for independent_first in [false, true] {
                    for divisor in [0, 1] {
                        let case = (op, saved, written, independent_first, divisor);
                        let expr = format!("x {op} {divisor}");
                        let source =
                            fixed_call_bound_source(&expr, saved, written, independent_first);
                        let (fixture, diagnostics) = analyze(&source);
                        let zero = divisor == 0;
                        // Declaration order decides the first *admitted* bound.
                        let wrapper_is_int = zero || independent_first;
                        let expected = if wrapper_is_int {
                            Type::int()
                        } else {
                            Type::bool()
                        };
                        assert_eq!(
                            fixture.environment.function("wrapper").unwrap().params,
                            [expected, Type::int()],
                            "{case:?}: {diagnostics:?}"
                        );
                        let mismatched_arg = if wrapper_is_int {
                            source.find("fixed(flag,").unwrap() + "fixed(".len()
                        } else {
                            source.find("wrapper(1, 1)").unwrap() + "wrapper(".len()
                        };
                        let mut expected_diagnostics = vec![("type.mismatch", mismatched_arg)];
                        if zero {
                            expected_diagnostics
                                .push((diagnostic, source.find(&expr).unwrap() + "x / ".len()));
                        }
                        expected_diagnostics.sort_unstable();
                        assert_eq!(
                            sorted_diagnostic_offsets(&diagnostics),
                            expected_diagnostics,
                            "{case:?}: {diagnostics:?}"
                        );
                        check_call(&fixture, "wrapper", "fixed", !wrapper_is_int, case);
                        check_call(&fixture, "independent", "wrapper", wrapper_is_int, case);
                    }
                }
            }
        }
    }
}

fn fixed_call_bound_source(
    expr: &str,
    saved: bool,
    written: bool,
    independent_first: bool,
) -> String {
    let body = if saved {
        format!("let saved: Int = {expr}\n fixed(flag, saved)")
    } else {
        format!("fixed(flag, {expr})")
    };
    let annotation = if written { ": Int" } else { "" };
    let wrapper = format!("fn wrapper(flag, x{annotation}) -> ()\n {body}\nend\n");
    let independent = "fn independent() -> ()\n wrapper(1, 1)\nend\n";
    let (first, second) = if independent_first {
        (independent, wrapper.as_str())
    } else {
        (wrapper.as_str(), independent)
    };
    format!("{}{first}{second}", super::FIXED)
}

fn sorted_diagnostic_offsets(diagnostics: &[Diagnostic]) -> Vec<(&str, usize)> {
    let mut offsets: Vec<_> = diagnostics
        .iter()
        .map(|d| (d.id.as_str(), d.span.as_ref().unwrap().start.offset))
        .collect();
    offsets.sort_unstable();
    offsets
}

#[test]
fn pending_divisor_argument_cannot_reserve_an_omitted_parameter() {
    for (op, diagnostic) in operators() {
        for saved in [false, true] {
            for divisor in [0, 1] {
                let case = (op, saved, divisor);
                let expr = format!("x {op} {divisor}");
                let body = if saved {
                    format!("let saved: Int = {expr}\n relay(saved)")
                } else {
                    format!("relay({expr})")
                };
                let source = format!(
                    "fn relay(value) -> ()\n ()\nend\n\
                     fn use_value(x) -> ()\n {body}\nend\n\
                     fn independent() -> ()\n use_value(1)\n relay(false)\nend\n"
                );
                let (fixture, diagnostics) = analyze(&source);
                let zero = divisor == 0;
                let expected = if zero { Type::bool() } else { Type::int() };
                assert_eq!(
                    fixture.environment.function("relay").unwrap().params,
                    [expected],
                    "{case:?}: {diagnostics:?}"
                );
                assert_eq!(
                    diagnostics.iter().filter(|d| d.id == diagnostic).count(),
                    usize::from(zero),
                    "{case:?}: {diagnostics:?}"
                );
                check_call(&fixture, "use_value", "relay", !zero, case);
                check_call(&fixture, "independent", "relay", zero, case);
            }
        }
    }
}

#[test]
fn required_guard_survives_a_wildcard_but_unused_fields_do_not() {
    for (op, _) in operators() {
        let guarded = format!("if x {op} {{divisor}} == 0\n 1\n else\n 2\n end");
        let unread = format!("{{ item: x {op} {{divisor}} }}");
        for (scrutinee, required) in [(&guarded, true), (&unread, false)] {
            for divisor in ["0", "1"] {
                let case = (op, required, divisor);
                let scrutinee = scrutinee.replace("{divisor}", divisor);
                let source = format!(
                    "fn relay(value) -> ()\n ()\nend\n\
                     fn caller(x: Int) -> ()\n let saved: Int = match {scrutinee}\n _ => 1\n end\n relay(saved)\nend\n\
                     fn independent() -> ()\n relay(false)\nend\n"
                );
                let (fixture, diagnostics) = analyze(&source);
                let blocked = required && divisor == "0";
                let expected = if blocked { Type::bool() } else { Type::int() };
                assert_eq!(
                    fixture.environment.function("relay").unwrap().params,
                    [expected],
                    "{case:?}: {diagnostics:?}"
                );
                check_call(&fixture, "caller", "relay", !blocked, case);
                check_call(&fixture, "independent", "relay", blocked, case);
            }
        }
    }
}

#[test]
fn lexical_function_invocation_needs_a_produced_callable() {
    for (op, _) in operators() {
        for divisor in [0, 1] {
            let case = (op, divisor);
            let source = format!(
                "{}fn answer() -> Int\n 1\nend\n\
                 fn give(x: Int) -> fn() -> Int\n answer\nend\n\
                 fn wrapper(flag, x: Int) -> ()\n let f: fn() -> Int = give(x {op} {divisor})\n\
                 let saved: Int = f()\n fixed(flag, saved)\nend\n\
                 fn independent() -> ()\n wrapper(1, 1)\nend\n",
                super::FIXED
            );
            let (fixture, diagnostics) = analyze(&source);
            let zero = divisor == 0;
            let expected = if zero { Type::int() } else { Type::bool() };
            assert_eq!(
                fixture.environment.function("wrapper").unwrap().params,
                [expected, Type::int()],
                "{case:?}: {diagnostics:?}"
            );
            for target in ["give", "f", "fixed"] {
                check_call(&fixture, "wrapper", target, !zero, case);
            }
            check_call(&fixture, "independent", "wrapper", zero, case);
        }
    }
}

#[test]
fn selected_monomorphic_local_not_shadowed_declaration_constrains_parameter() {
    for (alias, shadowed_type) in [("fixed", "Int"), ("actual", "Int"), ("actual", "Bool")] {
        let case = (alias, shadowed_type);
        let source = format!(
            "fn fixed(value: {shadowed_type}) -> ()\n ()\nend\n\
             fn actual(value: Int) -> ()\n ()\nend\n\
             fn wrapper(value) -> ()\n let fixed = {alias}\n fixed(value)\nend\n"
        );
        let (fixture, diagnostics) = analyze(&source);
        assert!(diagnostics.is_empty(), "{case:?}: {diagnostics:?}");
        assert_eq!(
            fixture.environment.function("wrapper").unwrap().params,
            [Type::int()],
            "{case:?}"
        );
        check_call(&fixture, "wrapper", "fixed", true, case);
    }
}

#[test]
fn monomorphic_local_uses_the_same_parameter_slots_with_a_pipe_input() {
    for (case, call) in [
        ("direct", "local(1, flag)"),
        ("pipeline", "1 |> local(flag)"),
    ] {
        let source = format!(
            "fn local(first: Int, second: Int) -> ()\n ()\nend\n\
             fn pair(first: Int, second: Bool) -> ()\n ()\nend\n\
             fn wrapper(flag) -> ()\n let local = pair\n {call}\nend\n\
             pub fn main() -> ()\n wrapper(false)\nend\n"
        );
        let (fixture, diagnostics) = analyze(&source);
        assert_eq!(
            fixture.environment.function("wrapper").unwrap().params,
            [Type::bool()],
            "{case}: {diagnostics:?}"
        );
        assert!(diagnostics.is_empty(), "{case}: {diagnostics:?}");
        check_call(&fixture, "main", "wrapper", true, case);
    }
}

#[test]
fn ordinary_recovery_does_not_withhold_a_clean_branch_bound() {
    let source = "fn id<T>(x: T) -> T\n x\nend\n\
                  fn fixed(x: Int) -> Int\n x\nend\n\
                  fn helper(flag: Bool)\n if flag\n fixed(id::<Int>(false))\n else\n 1\n end\nend\n\
                  fn independent() -> Bool\n helper(false)\nend\n";
    let (fixture, diagnostics) = analyze(source);
    let locations: Vec<_> = diagnostics
        .iter()
        .map(|d| {
            let span = d.span.as_ref().unwrap();
            (d.id.as_str(), &source[span.start.offset..span.end.offset])
        })
        .collect();
    assert_eq!(
        fixture.environment.function("helper").unwrap().return_type,
        Type::int(),
        "{diagnostics:?}"
    );
    assert_eq!(
        locations,
        [
            ("type.mismatch", "false"),
            ("type.mismatch", "helper(false)")
        ]
    );
    // As at the base, only the result's use in a Bool context fails;
    // the call's argument application itself is admitted.
    check_call(&fixture, "independent", "helper", true, ());
}

fn operators() -> [(&'static str, &'static str); 2] {
    [
        ("/", "type.division_by_zero"),
        ("%", "type.remainder_by_zero"),
    ]
}

fn check_call(
    fixture: &Fixture,
    function: &str,
    target: &str,
    admitted: bool,
    case: impl std::fmt::Debug,
) {
    #[cfg(feature = "typing-oracle")]
    {
        let (_, bodies) = crate::typing_oracle::observations::observe_module(fixture);
        let index = fixture
            .functions
            .iter()
            .position(|f| f.name.as_deref() == Some(function))
            .unwrap();
        let admission: Vec<_> = bodies[index]
            .decisions
            .values()
            .filter(|d| d.target == target)
            .map(|d| d.admitted)
            .collect();
        assert_eq!(
            admission,
            [admitted],
            "{case:?}: {function} calling {target}"
        );
    }
    #[cfg(not(feature = "typing-oracle"))]
    let _ = (fixture, function, target, admitted, case);
}
