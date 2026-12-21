use super::super::analysis_fixture::{analyze, facts};
use crate::semantic_model::Type;

#[test]
fn required_inputs_control_result_evidence_after_binding() {
    for (case, initializer) in [
        (
            "first condition",
            "if x / {divisor} == 0\n 7\n else\n 8\n end",
        ),
        (
            "later condition",
            "if false\n 7\n else if x / {divisor} == 0\n 8\n else\n 9\n end",
        ),
        (
            "scalar scrutinee",
            "match x / {divisor}\n 0 => 7\n _ => 8\n end",
        ),
        (
            "handler argument",
            "handle perform Ask::value() with ask(x / {divisor})",
        ),
    ] {
        for (divisor, follow_up, expected) in
            [("0", "relay(true)", Type::bool()), ("1", "", Type::int())]
        {
            let case = format!("{case}, divisor {divisor}");
            eprintln!("{case}");
            let initializer = initializer.replace("{divisor}", divisor);
            let source = format!(
                "effect Ask\n value() -> Int\nend\n\
                 handler ask(offset: Int) for Ask\n value() => offset\nend\n\
                 fn keep<T>(value: T) -> T effects [net]\n value\nend\n\
                 fn relay(value)\n value\nend\n\
                 fn caller(x: Int) -> ()\n let value: Int = {initializer}\n \
                 keep(value)\n relay(value)\n {follow_up}\n ()\nend\n"
            );
            let (fixture, diagnostics) = analyze(&source);
            let relay = fixture.environment.function("relay").unwrap();
            let caller = fixture.environment.function("caller").unwrap();
            assert_eq!(
                relay.params.as_slice(),
                std::slice::from_ref(&expected),
                "{case}: {diagnostics:#?}"
            );
            assert_eq!(relay.return_type, expected, "{case}");
            let generic_args = facts(&fixture, "caller")
                .generic
                .values()
                .map(|instance| instance.ordinary_arguments.to_vec())
                .collect::<Vec<_>>();
            if divisor == "0" {
                assert_required_input_divisor_diagnostic(&source, &diagnostics, &case);
                assert!(generic_args.is_empty(), "{case}: {generic_args:?}");
                assert!(caller.effects.is_empty(), "{case}: {:?}", caller.effects);
            } else {
                assert!(diagnostics.is_empty(), "{case}: {diagnostics:#?}");
                assert_eq!(generic_args, [vec![Type::int()]], "{case}");
                assert_eq!(caller.effects, ["net"], "{case}");
            }
        }
    }
}

#[test]
fn rejected_condition_blocks_a_direct_call_argument() {
    let source = "fn keep<T>(value: T) -> T effects [net]\n value\nend\n\
                  fn caller(x: Int) -> ()\n keep(if x / 0 == 0\n 7\n else\n 8\n end)\n ()\nend\n";
    let (fixture, diagnostics) = analyze(source);
    assert_required_input_divisor_diagnostic(source, &diagnostics, "direct argument");
    assert!(facts(&fixture, "caller").generic.is_empty());
    assert!(
        fixture
            .environment
            .function("caller")
            .unwrap()
            .effects
            .is_empty()
    );
}

fn assert_required_input_divisor_diagnostic(
    source: &str,
    diagnostics: &[veln_diagnostics::Diagnostic],
    case: &str,
) {
    assert_eq!(diagnostics.len(), 1, "{case}: {diagnostics:#?}");
    assert_eq!(diagnostics[0].id, "type.division_by_zero", "{case}");
    let operation_start = source.find("x / 0").unwrap();
    let divisor = diagnostics[0].span.as_ref().unwrap();
    assert_eq!(
        divisor.start.offset,
        operation_start + "x / ".len(),
        "{case}"
    );
    assert_eq!(
        divisor.end.offset,
        operation_start + "x / 0".len(),
        "{case}"
    );
}
