use super::*;

#[test]
fn compound_payload_evidence_does_not_publish_failed_constructor_selections() {
    let mut mismatches = Vec::new();
    for (case, payload, value, pattern, selected) in [
        ("field", "{n: Int}", "{n: n}", "Wrap(r)", "r.n"),
        (
            "destructured field",
            "{n: Int}",
            "{n: n}",
            "Wrap({n: v})",
            "v",
        ),
        (
            "call result",
            "fn() -> Int effects [fs]",
            "observe",
            "Wrap(f)",
            "f()",
        ),
        ("propagation", "Result<Int, Bool>", "Ok(n)", "Wrap(r)", "r?"),
        (
            "field after propagation",
            "Result<{n: Int}, Bool>",
            "Ok({n: n})",
            "Wrap(r)",
            "(r?).n",
        ),
    ] {
        for (argument, op, divisor) in [("false", "/", 0), ("false", "%", 1), ("1", "%", 1)] {
            let label = format!("{case}, fixed(true, {argument}), {op} {divisor}");
            eprintln!("{label}");
            let qualified_pattern = format!("Wrapped::{pattern}");
            let source = format!(
                "type Wrapped\n Wrap({payload})\nend\n\
                 fn observe() -> Int effects [fs]\n 1\nend\n\
                 fn fixed<T>(seed: T, n: Int) -> Wrapped effects [net]\n Wrap({value})\nend\n\
                 fn keep<T>(value: T) -> T effects [time]\n value\nend\n\
                 fn producer()\n match fixed(true, {argument})\n {qualified_pattern} => {selected} {op} {divisor}\n end\nend\n\
                 fn consumer() -> Result<Int, Bool>\n keep(match fixed(true, {argument})\n {qualified_pattern} => {selected} {op} {divisor}\n end)\n Ok(1)\nend\n"
            );
            let (fixture, diagnostics) = analyze(&source);
            let admitted = argument == "1";
            let mut expected = Vec::new();
            if !admitted {
                expected.extend(["type.mismatch"; 2]);
            }
            if divisor == 0 {
                expected.extend([divisor_diagnostic_id(op); 2]);
                expected.push("type.private_inference_incomplete");
            }
            expected.sort_unstable();
            let mut actual = diagnostic_ids(&diagnostics);
            actual.sort_unstable();
            if actual != expected {
                mismatches.push(format!(
                    "{label}: expected {expected:?}, got {diagnostics:#?}"
                ));
            }

            let producer = fixture.environment.function("producer").unwrap();
            let expected_return = if admitted { Type::int() } else { Type::Unknown };
            if producer.return_type != expected_return {
                mismatches.push(format!(
                    "{label}: expected private return {expected_return:?}, got {:?}",
                    producer.return_type
                ));
            }
            check_constructor_publication(&fixture, &label, case, admitted, &mut mismatches);
        }
    }
    assert!(mismatches.is_empty(), "{}", mismatches.join("\n\n"));
}

fn check_constructor_publication(
    fixture: &Fixture,
    label: &str,
    case: &str,
    admitted: bool,
    mismatches: &mut Vec<String>,
) {
    for caller in ["producer", "consumer"] {
        let checked = facts(fixture, caller);
        let mut instances = checked
            .generic
            .values()
            .map(|instance| instance.target_name.as_str())
            .collect::<Vec<_>>();
        instances.sort_unstable();
        let mut effects = fixture
            .environment
            .function(caller)
            .unwrap()
            .effects
            .clone();
        effects.sort_unstable();
        let mut expected_instances = Vec::new();
        let mut expected_effects = Vec::new();
        if admitted {
            expected_instances.push("fixed");
            if case == "call result" {
                expected_effects.push("fs");
            }
            expected_effects.push("net");
            if caller == "consumer" {
                expected_instances.push("keep");
                expected_effects.push("time");
            }
        }
        let expected_bindings = usize::from(admitted);
        if instances != expected_instances
            || effects != expected_effects
            || checked.pattern_bindings.len() != expected_bindings
        {
            mismatches.push(format!(
                "{label}, {caller}: expected {expected_instances:?}, {expected_effects:?}, and {expected_bindings} checked pattern bindings; got {instances:?}, {effects:?}, and {:?}",
                checked.pattern_bindings
            ));
        }
    }
}

#[test]
fn diagnostic_only_callable_payload_cannot_complete_its_argument() {
    let mut mismatches = Vec::new();
    for (case, body, expected_diagnostics) in [
        (
            "direct rejected callable",
            "f(xs) % 0",
            &["type.mismatch", "type.remainder_by_zero"][..],
        ),
        (
            "rejected callable through a record and alias",
            "begin\n let record = {f: f}\n let alias = record.f\n alias(xs) / 0\n end",
            &[
                "type.mismatch",
                "type.division_by_zero",
                "type.local_inference_incomplete",
                "type.local_inference_incomplete",
            ][..],
        ),
    ] {
        eprintln!("{case}");
        let source = format!(
            "\
            type Wrapped\n Wrap(fn(Vec<Int>) -> Int effects [fs])\nend\n\
            fn observe(v: Vec<Int>) -> Int effects [fs]\n 1\nend\n\
            fn fixed<T>(seed: T, required: Int) -> Wrapped effects [net]\n Wrap(observe)\nend\n\
            fn empty<T>() -> Vec<T>\n []\nend\n\
            fn caller() -> Vec<Bool>\n let xs = empty()\n match fixed(true, false)\n \
            Wrapped::Wrap(f) => {body}\n end\n let actual: Vec<Bool> = xs\n actual\nend\n"
        );
        let (fixture, diagnostics) = analyze(&source);
        let signature = fixture.environment.function("caller").unwrap();
        let checked = facts(&fixture, "caller");
        let instances = checked
            .generic
            .values()
            .map(|instance| {
                (
                    instance.target_name.as_str(),
                    instance.ordinary_arguments.as_slice(),
                )
            })
            .collect::<Vec<_>>();
        let expected_arguments = [Type::bool()];
        let expected = (
            expected_diagnostics,
            &[][..],
            vec![("empty", &expected_arguments[..])],
            0,
        );
        let ids = diagnostic_ids(&diagnostics);
        let observed = (
            ids.as_slice(),
            signature.effects.as_slice(),
            instances,
            checked.pattern_bindings.len(),
        );
        if observed != expected {
            mismatches.push(format!(
                "{case}: {source}\nexpected {expected:?}\nobserved {observed:?}\n{diagnostics:#?}"
            ));
        }
    }
    assert!(mismatches.is_empty(), "{}", mismatches.join("\n\n"));
}
