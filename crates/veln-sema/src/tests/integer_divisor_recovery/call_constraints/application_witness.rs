use super::super::analyze;
use crate::semantic_model::Type;
use crate::tests::analysis_fixture::{Fixture, from_module};
use veln_diagnostics::Diagnostic;
use veln_source::SourceFile;

pub(super) const QUALIFIED: &str = "use helpers\n";
pub(super) const FIXED: &str = "fn fixed(flag: Bool, x: Int) -> ()\n  ()\nend\n";

pub(super) type ApplicationCase<'a> = (
    &'a str,
    &'a str,
    &'a str,
    &'a str,
    &'a str,
    Type,
    &'a [(&'a str, bool)],
    bool,
    &'a [&'a str],
);

pub(super) fn check_application_case(
    row: ApplicationCase<'_>,
    inner: &str,
    failures: &mut Vec<String>,
) {
    let (case, declarations, caller, body, independent, ty, calls, independent_admitted, ids) = row;
    eprintln!("{case}");
    let has_inner = body.contains("inner(");
    let inner = if has_inner { inner } else { "" };
    let marked = format!(
        "{declarations}{inner}fn {caller} -> ()\n  {body}\nend\nfn independent() -> ()\n  {independent}\nend\n"
    );
    let (source, expected_diagnostics) = expected_primary_diagnostics(&marked, ids, case);
    let (fixture, diagnostics) = analyze_private_application_source(&source, declarations);
    for failure in check_private_application_signatures(
        &fixture,
        &ty,
        has_inner,
        &diagnostics,
        &expected_diagnostics,
    ) {
        failures.push(format!("{case}: {source}\n{failure}"));
    }
    #[cfg(feature = "typing-oracle")]
    check_application_decisions(
        &fixture,
        caller.split_once('(').unwrap().0,
        calls,
        independent_admitted,
        case,
        failures,
    );
    #[cfg(not(feature = "typing-oracle"))]
    let _ = (calls, independent_admitted);
}

fn analyze_private_application_source(
    source: &str,
    declarations: &str,
) -> (Fixture, Vec<Diagnostic>) {
    if declarations == QUALIFIED {
        from_module(crate::tests::merged_modules_with_identities(vec![
            (
                "helpers",
                SourceFile::new("helpers.veln", format!("pub {FIXED}")),
            ),
            ("main", SourceFile::new("main.veln", source)),
        ]))
    } else {
        analyze(source)
    }
}

fn check_private_application_signatures(
    fixture: &Fixture,
    ty: &Type,
    has_inner: bool,
    diagnostics: &[Diagnostic],
    expected_diagnostics: &[(&str, std::ops::Range<usize>)],
) -> impl Iterator<Item = String> {
    let relay =
        check_relay_signature_and_diagnostics(fixture, ty, diagnostics, expected_diagnostics);
    let inner = has_inner.then(|| check_independent_inner_signature(fixture));
    [Some(relay), inner]
        .into_iter()
        .flatten()
        .filter_map(Result::err)
}

fn check_relay_signature_and_diagnostics(
    fixture: &Fixture,
    ty: &Type,
    diagnostics: &[Diagnostic],
    expected_diagnostics: &[(&str, std::ops::Range<usize>)],
) -> Result<(), String> {
    let relay = fixture.environment.function("relay").unwrap();
    let mut actual_diagnostics = diagnostics
        .iter()
        .map(|diagnostic| {
            let span = diagnostic.span.as_ref().unwrap();
            (diagnostic.id.as_str(), span.start.offset..span.end.offset)
        })
        .collect::<Vec<_>>();
    actual_diagnostics.sort_by_key(|(_, span)| span.start);
    if relay.params[0] == *ty && actual_diagnostics == expected_diagnostics {
        Ok(())
    } else {
        Err(format!(
            "expected slot {ty:?}, diagnostics {expected_diagnostics:?}; got slot {:?}, diagnostics {actual_diagnostics:?}",
            relay.params[0],
        ))
    }
}

fn check_independent_inner_signature(fixture: &Fixture) -> Result<(), String> {
    let inner = fixture.environment.function("inner").unwrap();
    if inner.params == [Type::string()] {
        Ok(())
    } else {
        Err(format!(
            "nested slot expected String, got {:?}",
            inner.params
        ))
    }
}

fn expected_primary_diagnostics<'a>(
    marked: &str,
    ids: &[&'a str],
    case: &str,
) -> (String, Vec<(&'a str, std::ops::Range<usize>)>) {
    let (source, spans) = marked_primary_spans(marked);
    assert_eq!(spans.len(), ids.len(), "{case}");
    (source, ids.iter().copied().zip(spans).collect())
}

fn marked_primary_spans(marked: &str) -> (String, Vec<std::ops::Range<usize>>) {
    let mut spans = Vec::new();
    let mut source = String::new();
    for part in marked.split('«') {
        if let Some((span, suffix)) = part.split_once('»') {
            let start = source.len();
            source.push_str(span);
            spans.push(start..source.len());
            source.push_str(suffix);
        } else {
            source.push_str(part);
        }
    }
    (source, spans)
}

#[cfg(feature = "typing-oracle")]
fn check_application_decisions(
    fixture: &Fixture,
    caller: &str,
    caller_calls: &[(&str, bool)],
    independent_admitted: bool,
    case: &str,
    failures: &mut Vec<String>,
) {
    let (_, bodies) = crate::typing_oracle::observations::observe_module(fixture);
    for (name, expected) in [
        (caller, caller_calls),
        ("independent", &[("relay", independent_admitted)][..]),
    ] {
        let index = fixture
            .functions
            .iter()
            .position(|f| f.name.as_deref() == Some(name))
            .unwrap();
        let mut decisions = bodies[index].decisions.iter().collect::<Vec<_>>();
        decisions.sort_by_key(|(node, _)| node.as_u32());
        let actual = decisions
            .iter()
            .map(|(_, d)| (d.target.as_str(), d.admitted))
            .collect::<Vec<_>>();
        if case.starts_with("shadowed") {
            let actual_is_lexical = decisions
                .iter()
                .find(|(_, d)| d.target == "relay")
                .map(|(_, d)| d.declaration.is_none());
            let expected_is_lexical = name == caller;
            if actual_is_lexical != Some(expected_is_lexical) {
                failures.push(format!(
                    "{case}: {name} expected lexical target {expected_is_lexical}, got {actual_is_lexical:?}"
                ));
            }
        }
        if actual != expected {
            failures.push(format!(
                "{case}: {name} calls expected {expected:?}, got {actual:?}"
            ));
        }
    }
}
