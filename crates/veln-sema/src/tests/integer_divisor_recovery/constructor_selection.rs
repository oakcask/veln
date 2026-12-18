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
            for caller in ["producer", "consumer"] {
                let checked = facts(&fixture, caller);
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
    }
    assert!(mismatches.is_empty(), "{}", mismatches.join("\n\n"));
}

#[test]
fn diagnostic_only_callable_payload_cannot_complete_its_argument() {
    let source = "\
type Wrapped
 Wrap(fn(Vec<Int>) -> Int effects [fs])
end
fn observe(v: Vec<Int>) -> Int effects [fs]
 1
end
fn fixed<T>(seed: T, required: Int) -> Wrapped effects [net]
 Wrap(observe)
end
fn empty<T>() -> Vec<T>
 []
end
fn caller() -> Vec<Bool>
 let xs = empty()
 match fixed(true, false)
  Wrapped::Wrap(f) => f(xs) % 0
 end
 let actual: Vec<Bool> = xs
 actual
end
";
    let (fixture, diagnostics) = analyze(source);
    assert_eq!(
        diagnostic_ids(&diagnostics),
        ["type.mismatch", "type.remainder_by_zero"],
        "{diagnostics:#?}"
    );
    let signature = fixture.environment.function("caller").unwrap();
    assert!(signature.effects.is_empty(), "{:?}", signature.effects);
    let checked = facts(&fixture, "caller");
    let instances = checked.generic.values().collect::<Vec<_>>();
    assert_eq!(
        instances.len(),
        1,
        "expected only the independent empty call"
    );
    assert_eq!(instances[0].target_name, "empty");
    assert_eq!(instances[0].ordinary_arguments, [Type::bool()]);
    assert!(checked.pattern_bindings.is_empty());
}
