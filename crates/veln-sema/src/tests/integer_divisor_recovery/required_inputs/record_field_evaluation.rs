use super::super::diagnostic_ids;
use super::{Type, analyze};

#[test]
fn record_fields_retain_their_own_selection_prerequisites() {
    let mut mismatches = Vec::new();
    for (case, remainder, division, tested_field, admitted, ids) in [
        (
            "two refused fields",
            0,
            0,
            None,
            false,
            &["type.remainder_by_zero", "type.division_by_zero"][..],
        ),
        (
            "only selected field refused",
            1,
            0,
            None,
            false,
            &["type.division_by_zero"],
        ),
        (
            "only discarded field refused",
            0,
            1,
            None,
            true,
            &["type.remainder_by_zero", "type.mismatch"],
        ),
        (
            "literal test of clean field",
            1,
            0,
            Some("bad"),
            true,
            &["type.division_by_zero", "type.mismatch"],
        ),
        (
            "literal test of refused field",
            1,
            0,
            Some("value"),
            false,
            &["type.division_by_zero"],
        ),
    ] {
        eprintln!("{case}");
        let selection = if let Some(field) = tested_field {
            format!("match rec\n {{{field}: 0}} => x\n _ => x\n end")
        } else {
            "let {value: value, bad: _} = rec\n keep(value)".into()
        };
        let source = format!(
            "fn keep(x: Int) -> Int\n x\nend\n\
             fn producer(x: Int)\n let rec = {{bad: x % {remainder}, value: (match x / {division}\n \
             _ => x\n end)}}\n {selection}\nend\n\
             pub fn demo(x: Int) -> Bool\n producer(x)\nend\n"
        );
        let (fixture, diagnostics) = analyze(&source);
        let producer = fixture.environment.function("producer").unwrap();
        let expected = if admitted { Type::int() } else { Type::Unknown };
        let actual_ids = diagnostic_ids(&diagnostics);
        if producer.return_type != expected || actual_ids != ids {
            mismatches.push(format!(
                "{case}: {source}\nexpected result {expected:?} and diagnostics {ids:?}, got {:?} and {actual_ids:?}",
                producer.return_type
            ));
        }
        #[cfg(feature = "typing-oracle")]
        {
            use super::super::call_decisions;
            use crate::typing_oracle::observations::observe;
            let bodies = observe(&fixture);
            let calls = call_decisions(&fixture, &bodies, "demo");
            if calls != [("producer".into(), admitted)] {
                mismatches.push(format!(
                    "{case}: expected producer admission {admitted}, got {calls:?}"
                ));
            }
            if tested_field.is_none() {
                let calls = call_decisions(&fixture, &bodies, "producer");
                let value = bodies[1]
                    .decisions
                    .values()
                    .find(|call| call.target == "keep")
                    .and_then(|call| call.arguments.first())
                    .and_then(|(id, _)| bodies[1].expressions.get(id))
                    .and_then(|expr| expr.synthesized.as_ref())
                    .map(|ty| ty.display_name());
                if calls != [("keep".into(), admitted)] || value.as_deref() != Some("Int") {
                    mismatches.push(format!("{case}: expected keep admission {admitted} with Int selected type, got {calls:?} and {value:?}"));
                }
            }
        }
    }
    assert!(mismatches.is_empty(), "{}", mismatches.join("\n\n"));
}
