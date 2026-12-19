use super::*;
use std::fmt::Write as _;
use veln_diagnostics::{Diagnostic, JsonValue, source_span_to_json};
use veln_source::{SourceFile, TextRange};

fn callable_join_source(
    width: usize,
    distinct: bool,
    selected: usize,
    bool_last: bool,
    divisor: usize,
) -> String {
    let mut source = String::from("fn one() -> Int effects [time]\n 1\nend\n");
    if bool_last {
        source.push_str("fn yes() -> Bool effects [time]\n true\nend\n");
    }
    for index in 0..width {
        let field = if distinct { index } else { 0 };
        let (result, value) = if bool_last && index == width - 1 {
            ("Bool", "yes")
        } else {
            ("Int", "one")
        };
        writeln!(
            source,
            "fn fixed{index}<T>(tag: T, required: Int) -> {{f{field}: fn() -> {result} effects [time]}} effects [net]\n {{f{field}: {value}}}\nend",
        )
        .unwrap();
    }
    source.push_str("fn caller(flag: Bool) -> Int\n let r0 = fixed0(true, false)\n");
    for index in 1..width {
        writeln!(
            source,
            " let r{index} = if flag\n r{}\n else\n fixed{index}(true, false)\n end",
            index - 1,
        )
        .unwrap();
    }
    writeln!(
        source,
        " let f = r{}.f{selected}\n f() / {divisor}\nend",
        width - 1,
    )
    .unwrap();
    source
}

#[test]
fn diagnostic_callable_branch_prefixes_preserve_selected_paths_without_admitting_calls() {
    const ZERO: &[&str] = &["type.division_by_zero"];
    const UNRESOLVED: &[&str] = &["name.unresolved"];
    let mut mismatches = Vec::new();
    for (case, width, distinct, selected, bool_last, divisor, extra_ids) in [
        ("wide, distinct field names", 48, true, 0, false, 0, ZERO),
        ("wide, repeated field name", 48, false, 0, false, 0, ZERO),
        ("select first branch", 3, true, 0, false, 0, ZERO),
        ("select last branch", 3, true, 2, false, 0, ZERO),
        (
            "last branch with nonzero divisor",
            3,
            true,
            2,
            false,
            1,
            &[],
        ),
        (
            "last branch with a Bool callable",
            3,
            true,
            2,
            true,
            0,
            UNRESOLVED,
        ),
    ] {
        eprintln!("{case}");
        let source = callable_join_source(width, distinct, selected, bool_last, divisor);
        let (fixture, diagnostics) = analyze(&source);
        let mut expected_ids = vec!["type.mismatch"; width];
        expected_ids.push("type.local_inference_incomplete");
        expected_ids.extend_from_slice(extra_ids);
        let expected = (sorted(expected_ids), vec![], vec![]);
        let observed = generic_call_observations(&fixture, &diagnostics, "caller");
        if observed != expected {
            mismatches.push(format!(
                "{case}: expected {expected:?}, got {observed:?}\n{source}"
            ));
        }
        let completed = &facts(&fixture, "caller").completed_locals;
        if !completed.is_empty() {
            mismatches.push(format!(
                "{case}: unexpectedly completed locals: {completed:?}\n{source}"
            ));
        }
        #[cfg(feature = "typing-oracle")]
        if let Some(mismatch) = unexpected_admitted_calls(&fixture) {
            mismatches.push(format!("{case}: {mismatch}\n{source}"));
        }
        if let Some(mismatch) = unexpected_divisor_location(&source, divisor, &diagnostics) {
            mismatches.push(format!("{case}: {mismatch}\n{source}"));
        }
    }
    assert!(mismatches.is_empty(), "{}", mismatches.join("\n\n"));
}

#[cfg(feature = "typing-oracle")]
fn unexpected_admitted_calls(fixture: &Fixture) -> Option<String> {
    let bodies = crate::typing_oracle::observations::observe(fixture);
    let admitted = call_decisions(fixture, &bodies, "caller")
        .into_iter()
        .filter(|(_, admitted)| *admitted)
        .collect::<Vec<_>>();
    (!admitted.is_empty()).then(|| format!("unexpectedly admitted calls: {admitted:?}"))
}

fn unexpected_divisor_location(
    source: &str,
    divisor: usize,
    diagnostics: &[Diagnostic],
) -> Option<String> {
    let diagnostic = diagnostics
        .iter()
        .find(|d| d.id == "type.division_by_zero")?;
    let operation = format!("f() / {divisor}");
    let start = source.find(&operation).expect("operation in fixture");
    let end = start + operation.len();
    let file = SourceFile::new("main.veln", source);
    let expected_span = file.span(TextRange::new(end - 1, end));
    let expected_note = JsonValue::object([
        ("kind", JsonValue::string("operation")),
        ("message", JsonValue::string("Division operation is here.")),
        (
            "span",
            source_span_to_json(&file.span(TextRange::new(start, end))),
        ),
    ]);
    (diagnostic.span.as_ref() != Some(&expected_span) || diagnostic.related != [expected_note])
        .then(|| {
            format!("expected span for `0` and related span for `{operation}`, got {diagnostic:#?}")
        })
}
