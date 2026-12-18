use super::super::diagnostic_ids;
use super::{Fixture, Type, analyze, facts};
use veln_diagnostics::Diagnostic;

#[test]
fn bound_block_prefix_controls_dependent_call_admission() {
    let mut mismatches = Vec::new();
    let block = "begin\n x / DIVISOR\n x\n end";
    for (case, parameter, pattern, initializer, divisor, admitted) in [
        ("refused fixed call", "x: Int", "value", block, 0, false),
        ("admitted fixed call", "x: Int", "value", block, 1, true),
        (
            "refused generic call",
            "x: T",
            "value: Int",
            block,
            0,
            false,
        ),
        (
            "admitted generic call",
            "x: T",
            "value: Int",
            block,
            1,
            true,
        ),
        (
            "refused prefix through destructuring",
            "x: T",
            "{field: value}",
            "begin\n x / DIVISOR\n {field: x}\n end",
            0,
            false,
        ),
        (
            "refused evaluation before a catch-all selection",
            "x: Int",
            "value",
            "match begin\n x / DIVISOR\n x\n end\n _ => x\n end",
            0,
            false,
        ),
        (
            "refused evaluation before an unused binding arm",
            "x: T",
            "value",
            "match begin\n x / DIVISOR\n x\n end\n unused => x\n end",
            0,
            false,
        ),
    ] {
        eprintln!("{case}");
        let initializer = initializer.replace("DIVISOR", &divisor.to_string());
        let generic = if parameter == "x: T" { "<T>" } else { "" };
        let (result_type, application) = if generic.is_empty() {
            ("Int", "")
        } else {
            ("T", "<Int>")
        };
        let source = format!(
            "fn keep{generic}({parameter}) -> {result_type}\n x\nend\n\
             fn producer(x: Int)\n let {pattern} = {initializer}\n keep{application}(value)\nend\n\
             pub fn demo(x: Int) -> Bool\n producer(x)\nend\n"
        );
        let (fixture, diagnostics) = analyze(&source);
        let observed = observe_bound_prefix(&fixture, &diagnostics);
        let expected = expected_bound_prefix(admitted, !generic.is_empty());
        if observed != expected {
            mismatches.push(format!(
                "{case}: {source}\nexpected {expected:?}\nobserved {observed:?}\n{diagnostics:#?}"
            ));
        }
        #[cfg(feature = "typing-oracle")]
        check_dependent_call_decisions(&fixture, case, admitted, &mut mismatches);
    }
    assert!(mismatches.is_empty(), "{}", mismatches.join("\n\n"));
}

type BoundPrefixEvidence<'a> = (Type, bool, bool, Vec<Vec<Type>>, Vec<&'a str>);

fn observe_bound_prefix<'a>(
    fixture: &Fixture,
    diagnostics: &'a [Diagnostic],
) -> BoundPrefixEvidence<'a> {
    let producer = fixture.environment.function("producer").unwrap();
    (
        producer.return_type.clone(),
        producer.refused_divisor_return,
        matches!(
            crate::types::FunctionPublication::from(producer),
            crate::types::FunctionPublication::Accepted(_)
        ),
        facts(fixture, "producer")
            .generic
            .values()
            .map(|instance| instance.ordinary_arguments.to_vec())
            .collect::<Vec<_>>(),
        diagnostic_ids(diagnostics),
    )
}

fn expected_bound_prefix(admitted: bool, generic: bool) -> BoundPrefixEvidence<'static> {
    if admitted {
        (
            Type::int(),
            false,
            true,
            if generic {
                vec![vec![Type::int()]]
            } else {
                vec![]
            },
            vec!["type.mismatch"],
        )
    } else {
        (
            Type::Unknown,
            true,
            false,
            vec![],
            vec!["type.division_by_zero"],
        )
    }
}

#[cfg(feature = "typing-oracle")]
fn check_dependent_call_decisions(
    fixture: &Fixture,
    case: &str,
    admitted: bool,
    mismatches: &mut Vec<String>,
) {
    let bodies = crate::typing_oracle::observations::observe(fixture);
    for (owner, callee) in [("producer", "keep"), ("demo", "producer")] {
        let calls = super::super::call_decisions(fixture, &bodies, owner);
        if calls != [(callee.to_owned(), admitted)] {
            mismatches.push(format!(
                        "{case}: {owner} should observe {callee} with admission {admitted}, observed {calls:?}"
                    ));
        }
    }
}
