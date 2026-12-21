use super::analyze;
use crate::semantic_model::Type;

mod application_cases;
mod application_witness;
mod publication_paths;
use application_witness::{FIXED, check_application_case};

#[test]
fn refused_application_does_not_publish_any_omitted_parameter() {
    let cases = [
        (
            "refusal last",
            "value, other: Int",
            "relay(false, x / 0)",
            "relay(1, 1)",
            0,
            true,
            false,
        ),
        (
            "refusal first",
            "other: Int, value",
            "relay(x / 0, false)",
            "relay(1, 1)",
            1,
            true,
            false,
        ),
        (
            "refused piped input",
            "other: Int, value",
            "(x / 0) |> relay(false)",
            "relay(1, 1)",
            1,
            true,
            false,
        ),
        (
            "refusal after the piped argument",
            "value, other: Int",
            "false |> relay(x / 0)",
            "relay(1, 1)",
            0,
            true,
            false,
        ),
        (
            "written mismatch is independent of the refusal",
            "value, other: Int, flag: Bool",
            "relay(false, x / 0, 3)",
            "relay(1, 1, true)",
            0,
            true,
            false,
        ),
        (
            "nested application contributes independently",
            "value, other: Int",
            "relay(false, begin\n let _ = relay(1, 1)\n x / 0\n end)",
            "relay(1, 1)",
            0,
            true,
            false,
        ),
        (
            "only admitted application",
            "value, other: Int",
            "()",
            "relay(1, 1)",
            0,
            false,
            false,
        ),
        (
            "clean control publishes its first bound",
            "value, other: Int",
            "relay(false, x / 1)",
            "relay(1, 1)",
            0,
            false,
            true,
        ),
        (
            "same callee inside an admitted argument",
            "value, other: Int",
            "relay(false, begin\n let _ = relay(1, 1)\n x / 1\n end)",
            "relay(false, 1)",
            0,
            false,
            true,
        ),
    ];
    let mut failures = Vec::new();
    for (case, params, call, independent, slot, refused, first_is_bool) in cases {
        let source = format!(
            "fn relay({params}) -> ()\n ()\nend\n\
             fn caller(x: Int) -> ()\n {call}\nend\n\
             fn independent() -> ()\n {independent}\nend\n"
        );
        let (fixture, diagnostics) = analyze(&source);
        let signature = fixture.environment.function("relay").unwrap();
        let ty = if first_is_bool {
            Type::bool()
        } else {
            Type::int()
        };
        let ids: Vec<_> = diagnostics.iter().map(|d| d.id.as_str()).collect();
        let expected = if case == "written mismatch is independent of the refusal" {
            vec!["type.division_by_zero", "type.mismatch"]
        } else if refused {
            vec!["type.division_by_zero"]
        } else if first_is_bool {
            vec!["type.mismatch"]
        } else {
            vec![]
        };
        if signature.params[slot] != ty || ids != expected {
            failures.push(format!(
                "{case}: expected {ty:?} and {expected:?}, got {:?} and {diagnostics:?}",
                signature.params,
            ));
        }
        #[cfg(feature = "typing-oracle")]
        check_admitted(
            &fixture,
            "independent",
            !first_is_bool || call.contains("begin"),
            case,
            &mut failures,
        );
    }
    assert!(failures.is_empty(), "{}", failures.join("\n\n"));
}

#[test]
fn recovery_operator_type_cannot_refuse_the_enclosing_divisor() {
    let mut failures = Vec::new();
    for (case, dividend, divisor, expected_type, ids) in [
        (
            "wrong left input, zero",
            "true + 1",
            "0",
            Type::int(),
            ["type.mismatch", "type.mismatch"],
        ),
        (
            "wrong left input, nonzero",
            "true + 1",
            "1",
            Type::int(),
            ["type.mismatch", "type.mismatch"],
        ),
        (
            "wrong right input, zero",
            "1 + true",
            "0",
            Type::int(),
            ["type.mismatch", "type.mismatch"],
        ),
        (
            "wrong right input, nonzero",
            "1 + true",
            "1",
            Type::int(),
            ["type.mismatch", "type.mismatch"],
        ),
        (
            "no constant divisor",
            "x",
            "1 + true",
            Type::int(),
            ["type.mismatch", "type.mismatch"],
        ),
    ] {
        for op in ["/", "%"] {
            let source = format!(
                "fn relay(value) -> ()\n ()\nend\n\
                 fn caller(flag: Bool, x: Int) -> ()\n relay(if flag\n ({dividend}) {op} ({divisor})\n else\n 1\n end)\nend\n\
                 fn independent() -> ()\n relay(false)\nend\n"
            );
            let (fixture, diagnostics) = analyze(&source);
            let params = &fixture.environment.function("relay").unwrap().params;
            let actual_ids: Vec<_> = diagnostics.iter().map(|d| d.id.as_str()).collect();
            if params.as_slice() != std::slice::from_ref(&expected_type) || actual_ids != ids {
                failures.push(format!(
                    "{case} ({op}): expected {expected_type:?} and {ids:?}, got {params:?} and {diagnostics:?}",
                ));
            }
            #[cfg(feature = "typing-oracle")]
            check_admitted(&fixture, "independent", false, case, &mut failures);
        }
    }
    assert!(failures.is_empty(), "{}", failures.join("\n\n"));
}

#[cfg(feature = "typing-oracle")]
fn check_admitted(
    fixture: &super::super::analysis_fixture::Fixture,
    name: &str,
    expected: bool,
    case: &str,
    failures: &mut Vec<String>,
) {
    let (_, bodies) = crate::typing_oracle::observations::observe_module(fixture);
    let (index, function) = fixture
        .functions
        .iter()
        .enumerate()
        .find(|(_, f)| f.name.as_deref() == Some(name))
        .unwrap();
    let veln_ast::BodyLineKind::Expr { expr } = &function.body.last().unwrap().kind else {
        panic!("{case}: missing call");
    };
    let actual = bodies[index]
        .decisions
        .get(&expr.node_id)
        .map(|d| d.admitted);
    if actual != Some(expected) {
        failures.push(format!(
            "{case}: {name} call admission: expected {expected}, got {actual:?}"
        ));
    }
}

#[test]
fn propagation_does_not_publish_the_result_of_a_refused_block() {
    for (divisor, independent, ty, admitted) in [
        (0, "false", Type::bool(), false),
        (1, "1", Type::int(), true),
    ] {
        let source = format!(
            "fn relay(value) -> ()\n ()\nend\n\
             fn caller(x: Int, r: Result<Int, Int>) -> Result<Int, Int>\n\
             let value: Int = begin\n let _ = x / {divisor}\n r\n end? % 1\n\
             relay(value)\n r\nend\n\
             fn independent() -> ()\n relay({independent})\nend\n"
        );
        let (fixture, diagnostics) = analyze(&source);
        let params = &fixture.environment.function("relay").unwrap().params;
        let expected: &[_] = if admitted {
            &[]
        } else {
            &["type.division_by_zero"]
        };
        let ids: Vec<_> = diagnostics.iter().map(|d| d.id.as_str()).collect();
        assert_eq!(
            params.as_slice(),
            &[ty],
            "divisor {divisor}: {diagnostics:?}"
        );
        assert_eq!(ids, expected, "divisor {divisor}: {diagnostics:?}");
        #[cfg(feature = "typing-oracle")]
        {
            let mut failures = Vec::new();
            check_admitted(&fixture, "independent", true, &source, &mut failures);
            assert!(failures.is_empty(), "{}", failures.join("\n\n"));
        }
    }
}

#[test]
fn saving_an_argument_preserves_required_evaluation_refusal() {
    // Signature publication, the two application decisions, and the written
    // Bool mismatch must agree across storage and direct argument evaluation.
    const INNER: &str = "fn inner(value) -> ()\n  ()\nend\n";
    let mut failures = Vec::new();
    for (kind, template) in [
        (
            "if guard",
            "if x {op} {divisor} == 0\n  1\n else\n  2\n end",
        ),
        (
            "match literal",
            "match x {op} {divisor}\n  0 => 1\n  _ => 2\n end",
        ),
        (
            "block statement",
            "begin\n  inner(\"independent\")\n  let _ = x {op} {divisor}\n  1\n end",
        ),
    ] {
        for (op, zero_id) in [
            ("/", "type.division_by_zero"),
            ("%", "type.remainder_by_zero"),
        ] {
            for (storage, annotation) in [("direct", ""), ("inferred", ""), ("annotated", ": Int")]
            {
                for zero in [false, true] {
                    let divisor = if zero { "«0»" } else { "1" };
                    let value = if zero { "«value»" } else { "value" };
                    let expr = template.replace("{op}", op).replace("{divisor}", divisor);
                    let (body, ids) = if storage == "direct" {
                        (
                            format!("fixed({value}, {expr})"),
                            ["type.mismatch", zero_id],
                        )
                    } else {
                        (
                            format!("let saved{annotation} = {expr}\n  fixed({value}, saved)"),
                            [zero_id, "type.mismatch"],
                        )
                    };
                    let case = format!("{kind}, {storage}, {op}, zero={zero}");
                    let mut calls = vec![("fixed", !zero)];
                    if kind == "block statement" {
                        if storage == "direct" {
                            calls.push(("inner", true));
                        } else {
                            calls.insert(0, ("inner", true));
                        }
                    }
                    check_application_case(
                        (
                            &case,
                            FIXED,
                            "relay(value, x: Int)",
                            &body,
                            if zero {
                                "relay(1, 1)"
                            } else {
                                "relay(«1», 1)"
                            },
                            if zero { Type::int() } else { Type::bool() },
                            &calls,
                            zero,
                            if zero { &ids } else { &["type.mismatch"] },
                        ),
                        INNER,
                        &mut failures,
                    );
                }
            }
        }
    }
    assert!(failures.is_empty(), "{}", failures.join("\n\n"));
}
