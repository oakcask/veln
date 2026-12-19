#[cfg(feature = "typing-oracle")]
use super::Fixture;
use super::{analyze, diagnostic_ids};

#[test]
fn field_projections_require_only_the_saved_selection_but_do_not_skip_evaluation() {
    let partial = "{bad: x % 0, value: x}";
    let joined = "if flag\n {bad: x % 0, value: x}\n else\n {bad: x, value: x}\n end";
    let clean = "{bad: x, value: x}";
    let mut mismatches = Vec::new();
    for (case, initializer, selection, target, refused, admitted) in [
        ("saved dot", partial, "keep(rec.value)", "keep", true, true),
        (
            "saved destructuring",
            partial,
            "let {value: v, bad: _} = rec\n keep(v)",
            "keep",
            true,
            true,
        ),
        ("joined dot", joined, "keep(rec.value)", "keep", true, true),
        (
            "joined destructuring",
            joined,
            "let {value: v, bad: _} = rec\n keep(v)",
            "keep",
            true,
            true,
        ),
        (
            "saved nested dot",
            "{inner: {bad: x % 0, value: x}}",
            "keep(rec.inner.value)",
            "keep",
            true,
            true,
        ),
        (
            "nested dot after saving the intermediate value",
            "{inner: {bad: x % 0, value: x}}",
            "let inner = rec.inner\n keep(inner.value)",
            "keep",
            true,
            true,
        ),
        (
            "selected field refused",
            partial,
            "keep(rec.bad)",
            "keep",
            true,
            false,
        ),
        (
            "refused conditional guard",
            "if x % 0 == x\n {bad: x, value: x}\n else\n {bad: x, value: x}\n end",
            "keep(rec.value)",
            "keep",
            true,
            false,
        ),
        (
            "refused block prefix in one branch",
            "if flag\n x % 0\n {bad: x, value: x}\n else\n {bad: x, value: x}\n end",
            "keep(rec.value)",
            "keep",
            true,
            false,
        ),
        (
            "unselected field has a refused block prefix",
            "{bad: (begin\n x % 0\n x\n end), value: x}",
            "keep(rec.value)",
            "keep",
            true,
            true,
        ),
        (
            "selected field has a refused block prefix",
            "{bad: x, value: (begin\n x % 0\n x\n end)}",
            "keep(rec.value)",
            "keep",
            true,
            false,
        ),
        (
            "whole record required",
            partial,
            "keep_record(rec)",
            "keep_record",
            true,
            false,
        ),
        (
            "inline base still evaluated across projections",
            clean,
            "keep({bad: x % 0, inner: {value: x}}.inner.value)",
            "keep",
            true,
            false,
        ),
        (
            "nonzero divisor",
            "{bad: x % 1, value: x}",
            "keep(rec.value)",
            "keep",
            false,
            true,
        ),
    ] {
        eprintln!("{case}");
        let source = format!(
            "fn keep(v: Int) -> Int effects [net]\n v\nend\n\
             fn keep_record(v: {{bad: Int, value: Int}}) -> Int effects [net]\n v.value\nend\n\
             fn caller(flag: Bool, x: Int) -> Int\n let rec = {initializer}\n {selection}\nend\n"
        );
        let (fixture, diagnostics) = analyze(&source);
        let effects = &fixture.environment.function("caller").unwrap().effects;
        let expected = (
            if refused {
                &["type.remainder_by_zero"][..]
            } else {
                &[]
            },
            if admitted { &["net"][..] } else { &[] },
        );
        let observed = (
            diagnostic_ids(&diagnostics),
            effects.iter().map(String::as_str).collect::<Vec<_>>(),
        );
        if (observed.0.as_slice(), observed.1.as_slice()) != expected {
            mismatches.push(format!(
                "{case}: {source}\nexpected {expected:?}, got {observed:?}"
            ));
        }
        #[cfg(feature = "typing-oracle")]
        if let Some(mismatch) = call_mismatch(&fixture, target, admitted) {
            mismatches.push(format!("{case}: {source}\n{mismatch}"));
        }
        #[cfg(not(feature = "typing-oracle"))]
        let _ = target;
    }
    assert!(mismatches.is_empty(), "{}", mismatches.join("\n\n"));
}

#[test]
fn contextual_record_fields_keep_disagreement_separate_from_missing_evidence() {
    // The second literal is checked in the shape of the first. Only evidence
    // at the selected field decides whether the dividend is known to be Int.
    let mut mismatches = Vec::new();
    for (case, before, after, expected) in [
        (
            "selected field conflict with Int context",
            "{n: 1}",
            "{n: true}",
            &[("type.mismatch", 5)][..],
        ),
        (
            "selected field conflict with Bool context",
            "{n: true}",
            "{n: 1}",
            &[("type.mismatch", 5), ("type.mismatch", 7)][..],
        ),
        (
            "selected field agreement",
            "{n: 1}",
            "{n: 2}",
            &[("type.division_by_zero", 7)][..],
        ),
        (
            "selected field has no contrary evidence",
            "{n: 1}",
            "{n: missing}",
            &[("name.unresolved", 5), ("type.division_by_zero", 7)][..],
        ),
        (
            "conflict in unselected field",
            "{n: 1, other: 1}",
            "{n: 2, other: true}",
            &[("type.mismatch", 5), ("type.division_by_zero", 7)][..],
        ),
    ] {
        eprintln!("{case}");
        let source = format!(
            "pub fn probe(flag: Bool) -> Int\n  let r = if flag\n    {before}\n  else\n    {after}\n  end\n  r.n / 0\nend\n"
        );
        let (_, diagnostics) = analyze(&source);
        let observed = diagnostics
            .iter()
            .map(|d| (d.id.as_str(), d.span.as_ref().unwrap().start.line))
            .collect::<Vec<_>>();
        if observed != expected {
            mismatches.push(format!(
                "{case}: {source}\nexpected {expected:?}, got {observed:?}"
            ));
        }
    }
    assert!(mismatches.is_empty(), "{}", mismatches.join("\n\n"));
}

#[cfg(feature = "typing-oracle")]
fn call_mismatch(fixture: &Fixture, target: &str, admitted: bool) -> Option<String> {
    use crate::typing_oracle::observations::{Evidence, observe};

    let observations = observe(fixture);
    let body = observations.last().unwrap();
    let decisions = body
        .decisions
        .values()
        .map(|call| {
            (
                call.target.as_str(),
                call.admitted,
                call.arguments
                    .iter()
                    .map(|(_, evidence)| evidence)
                    .collect::<Vec<_>>(),
            )
        })
        .collect::<Vec<_>>();
    let expected = [(
        target,
        admitted,
        vec![if admitted {
            &Evidence::Accepted
        } else {
            &Evidence::Rejected
        }],
    )];
    (decisions != expected)
        .then(|| format!("expected call and slot {expected:?}, got {decisions:?}"))
}
