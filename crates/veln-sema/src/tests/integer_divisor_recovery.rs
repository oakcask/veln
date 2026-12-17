use super::analysis_fixture::{analyze, facts};
use crate::semantic_model::Type;

#[test]
fn rejected_divisor_arguments_do_not_commit_generic_instances_or_effects() {
    for (case, setup, call, diagnostic) in [
        (
            "direct division",
            "",
            "keep(x / (1 - 1))",
            "type.division_by_zero",
        ),
        (
            "saved remainder",
            "let bad = x % 0",
            "keep(bad)",
            "type.remainder_by_zero",
        ),
        (
            "saved division with explicit arguments",
            "let bad = x / (1 - 1)",
            "keep<Int>(bad)",
            "type.division_by_zero",
        ),
    ] {
        let source = format!(
            "fn keep<T>(value: T) -> T effects [net]\n value\nend\n\
             fn rejected_only(x: Int) -> ()\n {setup}\n {call}\n ()\nend\n\
             fn with_independent(x: Int) -> ()\n {setup}\n {call}\n keep(true)\n ()\nend\n"
        );
        let (fixture, diagnostics) = analyze(&source);
        assert_eq!(
            diagnostics
                .iter()
                .map(|d| d.id.as_str())
                .collect::<Vec<_>>(),
            [diagnostic, diagnostic],
            "{case}: {diagnostics:#?}"
        );
        assert!(
            facts(&fixture, "rejected_only").generic.is_empty(),
            "{case}"
        );
        assert!(
            fixture
                .environment
                .function("rejected_only")
                .unwrap()
                .effects
                .is_empty(),
            "{case}"
        );
        let valid = facts(&fixture, "with_independent")
            .generic
            .values()
            .collect::<Vec<_>>();
        assert_eq!(valid.len(), 1, "{case}");
        assert_eq!(valid[0].ordinary_arguments, [Type::bool()], "{case}");
        assert_eq!(
            fixture
                .environment
                .function("with_independent")
                .unwrap()
                .effects,
            ["net"],
            "{case}"
        );
    }
}

#[test]
fn rejected_divisor_values_do_not_constrain_omitted_private_parameters() {
    for (case, binding, calls, expected) in [
        ("rejected only", "bad", "relay(bad)", Type::Unknown),
        (
            "rejected first",
            "bad",
            "relay(bad)\n relay(true)",
            Type::bool(),
        ),
        (
            "rejected last",
            "bad",
            "relay(true)\n relay(bad)",
            Type::bool(),
        ),
        (
            "written annotation",
            "bad: Int",
            "relay(bad)\n relay(true)",
            Type::bool(),
        ),
    ] {
        let source = format!(
            "fn relay(value)\n value\nend\n\
             fn caller(x: Int) -> ()\n let {binding} = x / (1 - 1)\n {calls}\n ()\nend\n"
        );
        let (fixture, diagnostics) = analyze(&source);
        let relay = fixture.environment.function("relay").unwrap();
        assert_eq!(
            relay.params.as_slice(),
            std::slice::from_ref(&expected),
            "{case}: {diagnostics:#?}"
        );
        assert_eq!(relay.return_type, expected, "{case}: {diagnostics:#?}");
        assert_eq!(
            diagnostics
                .iter()
                .filter(|d| d.id == "type.division_by_zero")
                .count(),
            1,
            "{case}: {diagnostics:#?}"
        );
    }
}

#[test]
fn static_divisor_rejection_follows_private_tail_values_not_body_admission() {
    for (case, body, expected) in [
        ("direct", "x / (1 - 1)", Type::Unknown),
        ("negated", "-(x / (1 - 1))", Type::Unknown),
        (
            "annotated",
            "let bad: Int = x / (1 - 1)\n bad",
            Type::Unknown,
        ),
        (
            "computed from a saved result",
            "let bad = x / (1 - 1)\n bad + 1",
            Type::Unknown,
        ),
        (
            "independent tail",
            "let _bad = x / (1 - 1)\n true",
            Type::bool(),
        ),
    ] {
        let source = format!("fn producer(x: Int)\n {body}\nend\n");
        let (fixture, diagnostics) = analyze(&source);
        assert_eq!(
            fixture
                .environment
                .function("producer")
                .unwrap()
                .return_type,
            expected,
            "{case}: {diagnostics:#?}"
        );
        assert_eq!(
            diagnostics
                .iter()
                .filter(|d| d.id == "type.division_by_zero")
                .count(),
            1,
            "{case}: {diagnostics:#?}"
        );
    }
}
