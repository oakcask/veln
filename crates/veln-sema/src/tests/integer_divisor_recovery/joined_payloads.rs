use super::observe_caller_admission;
use crate::semantic_model::Type;
use crate::tests::{SourceFile, analysis_fixture::from_module, merged_modules_with_identities};

#[test]
fn joined_constructor_payload_refusal_follows_the_resolved_variant() {
    let cases = [
        ("direct constructor", "Box(x / 0)", "Box(0)", true, true),
        (
            "if with refused branch first",
            "if flag\n Box(x / 0)\n else\n Box(x)\n end",
            "Box(0)",
            true,
            true,
        ),
        (
            "if with refused branch last",
            "if flag\n Box(x)\n else\n Box(x / 0)\n end",
            "Box(0)",
            true,
            true,
        ),
        (
            "match producer and qualified pattern",
            "match flag\n true => Box(x / 0)\n false => Box(x)\n end",
            "Carrier::Box(0)",
            true,
            true,
        ),
        (
            "wildcard does not read the refused payload",
            "if flag\n Box(x / 0)\n else\n Box(x)\n end",
            "Box(_)",
            false,
            true,
        ),
        (
            "a different variant's payload is clean",
            "if flag\n Box(x / 0)\n else\n Clean(x)\n end",
            "Clean(0)",
            false,
            true,
        ),
        (
            "a different variant does not hide the refusal",
            "if flag\n Box(x / 0)\n else\n Clean(x)\n end",
            "Box(0)",
            true,
            true,
        ),
        (
            "two clean branches allow a payload read",
            "if flag\n Box(x)\n else\n Box(1)\n end",
            "Box(0)",
            false,
            false,
        ),
    ];
    let mut failures = Vec::new();
    for (case, producer, pattern, refused, zero_divisor) in cases {
        let independent = if refused { "relay(1)" } else { "" };
        let source = format!(
            "type Carrier\n Box(value: Int)\n Clean(value: Int)\nend\n\
             fn relay(value)\n value\nend\n\
             fn caller(flag: Bool, x: Int) -> ()\n let carrier: Carrier = {producer}\n\
              let selected: Bool = match carrier\n {pattern} => false\n _ => true\n end\n\
              relay(selected)\n {independent}\n ()\nend\n"
        );
        let (expected, admitted): (_, &[_]) = if refused {
            (Type::int(), &[false, true])
        } else {
            (Type::bool(), &[true])
        };
        failures.extend(check_payload_case(
            case,
            &source,
            expected,
            admitted,
            zero_divisor,
        ));
    }
    assert!(failures.is_empty(), "{}", failures.join("\n\n"));
}

#[test]
fn propagation_reads_only_the_ok_payload_of_a_joined_result() {
    let mut failures = Vec::new();
    for (case, producer, independent, expected, admitted) in [
        (
            "refused Ok blocks the success value",
            "if flag\n Ok(x / 0)\n else\n Ok(x)\n end",
            "relay(true)",
            Type::bool(),
            &[false, true][..],
        ),
        (
            "refused Err does not taint the success value",
            "if flag\n Err(x / 0)\n else\n Ok(x)\n end",
            "",
            Type::int(),
            &[true][..],
        ),
    ] {
        let source = format!(
            "fn relay(value)\n value\nend\n\
             fn caller(flag: Bool, x: Int) -> Result<(), Int>\n\
              let carrier: Result<Int, Int> = {producer}\n\
              let selected: Int = carrier?\n relay(selected)\n {independent}\n let done: Result<(), Int> = Ok(())\n done\nend\n"
        );
        failures.extend(check_payload_case(case, &source, expected, admitted, true));
    }
    assert!(failures.is_empty(), "{}", failures.join("\n\n"));
}

fn check_payload_case(
    case: &str,
    source: &str,
    expected: Type,
    admitted: &[bool],
    zero_divisor: bool,
) -> Option<String> {
    let module =
        merged_modules_with_identities(vec![("main", SourceFile::new("main.veln", source))]);
    let (fixture, diagnostics) = from_module(module);
    let relay = fixture.environment.function("relay").unwrap();
    let diagnostic_ids = diagnostics
        .iter()
        .map(|diagnostic| diagnostic.id.as_str())
        .collect::<Vec<_>>();
    let expected_ids: &[_] = if zero_divisor {
        &["type.division_by_zero"]
    } else {
        &[]
    };
    let observed = observe_caller_admission(&fixture);
    if relay.params.as_slice() == std::slice::from_ref(&expected)
        && relay.return_type == expected
        && diagnostic_ids == expected_ids
        && observed
            .as_deref()
            .is_none_or(|observed| observed == admitted)
    {
        return None;
    }
    Some(format!(
        "{case}: expected {expected:?} -> {expected:?}, diagnostics {expected_ids:?}, and admission {admitted:?}; \
         got {:?} -> {:?}, diagnostics {diagnostic_ids:?}, and admission {observed:?}\n{source}",
        relay.params, relay.return_type,
    ))
}
