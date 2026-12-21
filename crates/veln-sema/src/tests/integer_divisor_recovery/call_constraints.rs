use super::super::analysis_fixture::{Fixture, from_module};
use super::analyze;
use crate::semantic_model::Type;
use veln_diagnostics::Diagnostic;
use veln_source::SourceFile;

#[test]
fn refused_application_does_not_publish_any_omitted_parameter() {
    let cases = [
        (
            "refusal last",
            "value, other: Int",
            "relay(false, x / 0)",
            "relay(1, 1)",
            0,
            true,
            false,
        ),
        (
            "refusal first",
            "other: Int, value",
            "relay(x / 0, false)",
            "relay(1, 1)",
            1,
            true,
            false,
        ),
        (
            "refused piped input",
            "other: Int, value",
            "(x / 0) |> relay(false)",
            "relay(1, 1)",
            1,
            true,
            false,
        ),
        (
            "refusal after the piped argument",
            "value, other: Int",
            "false |> relay(x / 0)",
            "relay(1, 1)",
            0,
            true,
            false,
        ),
        (
            "written mismatch is independent of the refusal",
            "value, other: Int, flag: Bool",
            "relay(false, x / 0, 3)",
            "relay(1, 1, true)",
            0,
            true,
            false,
        ),
        (
            "nested application contributes independently",
            "value, other: Int",
            "relay(false, begin\n let _ = relay(1, 1)\n x / 0\n end)",
            "relay(1, 1)",
            0,
            true,
            false,
        ),
        (
            "only admitted application",
            "value, other: Int",
            "()",
            "relay(1, 1)",
            0,
            false,
            false,
        ),
        (
            "clean control publishes its first bound",
            "value, other: Int",
            "relay(false, x / 1)",
            "relay(1, 1)",
            0,
            false,
            true,
        ),
        (
            "same callee inside an admitted argument",
            "value, other: Int",
            "relay(false, begin\n let _ = relay(1, 1)\n x / 1\n end)",
            "relay(false, 1)",
            0,
            false,
            true,
        ),
    ];
    let mut failures = Vec::new();
    for (case, params, call, independent, slot, refused, first_is_bool) in cases {
        let source = format!(
            "fn relay({params}) -> ()\n ()\nend\n\
             fn caller(x: Int) -> ()\n {call}\nend\n\
             fn independent() -> ()\n {independent}\nend\n"
        );
        let (fixture, diagnostics) = analyze(&source);
        let signature = fixture.environment.function("relay").unwrap();
        let ty = if first_is_bool {
            Type::bool()
        } else {
            Type::int()
        };
        let ids: Vec<_> = diagnostics.iter().map(|d| d.id.as_str()).collect();
        let expected = if case == "written mismatch is independent of the refusal" {
            vec!["type.division_by_zero", "type.mismatch"]
        } else if refused {
            vec!["type.division_by_zero"]
        } else if first_is_bool {
            vec!["type.mismatch"]
        } else {
            vec![]
        };
        if signature.params[slot] != ty || ids != expected {
            failures.push(format!(
                "{case}: expected {ty:?} and {expected:?}, got {:?} and {diagnostics:?}",
                signature.params,
            ));
        }
        #[cfg(feature = "typing-oracle")]
        check_admitted(
            &fixture,
            "independent",
            !first_is_bool || call.contains("begin"),
            case,
            &mut failures,
        );
    }
    assert!(failures.is_empty(), "{}", failures.join("\n\n"));
}

#[test]
fn recovery_operator_type_cannot_refuse_the_enclosing_divisor() {
    let mut failures = Vec::new();
    for (case, dividend, divisor, expected_type, ids) in [
        (
            "wrong left input, zero",
            "true + 1",
            "0",
            Type::int(),
            ["type.mismatch", "type.mismatch"],
        ),
        (
            "wrong left input, nonzero",
            "true + 1",
            "1",
            Type::int(),
            ["type.mismatch", "type.mismatch"],
        ),
        (
            "wrong right input, zero",
            "1 + true",
            "0",
            Type::int(),
            ["type.mismatch", "type.mismatch"],
        ),
        (
            "wrong right input, nonzero",
            "1 + true",
            "1",
            Type::int(),
            ["type.mismatch", "type.mismatch"],
        ),
        (
            "no constant divisor",
            "x",
            "1 + true",
            Type::int(),
            ["type.mismatch", "type.mismatch"],
        ),
    ] {
        for op in ["/", "%"] {
            let source = format!(
                "fn relay(value) -> ()\n ()\nend\n\
                 fn caller(flag: Bool, x: Int) -> ()\n relay(if flag\n ({dividend}) {op} ({divisor})\n else\n 1\n end)\nend\n\
                 fn independent() -> ()\n relay(false)\nend\n"
            );
            let (fixture, diagnostics) = analyze(&source);
            let params = &fixture.environment.function("relay").unwrap().params;
            let actual_ids: Vec<_> = diagnostics.iter().map(|d| d.id.as_str()).collect();
            if params.as_slice() != std::slice::from_ref(&expected_type) || actual_ids != ids {
                failures.push(format!(
                    "{case} ({op}): expected {expected_type:?} and {ids:?}, got {params:?} and {diagnostics:?}",
                ));
            }
            #[cfg(feature = "typing-oracle")]
            check_admitted(&fixture, "independent", false, case, &mut failures);
        }
    }
    assert!(failures.is_empty(), "{}", failures.join("\n\n"));
}

#[cfg(feature = "typing-oracle")]
fn check_admitted(
    fixture: &super::super::analysis_fixture::Fixture,
    name: &str,
    expected: bool,
    case: &str,
    failures: &mut Vec<String>,
) {
    let (_, bodies) = crate::typing_oracle::observations::observe_module(fixture);
    let (index, function) = fixture
        .functions
        .iter()
        .enumerate()
        .find(|(_, f)| f.name.as_deref() == Some(name))
        .unwrap();
    let veln_ast::BodyLineKind::Expr { expr } = &function.body.last().unwrap().kind else {
        panic!("{case}: missing call");
    };
    let actual = bodies[index]
        .decisions
        .get(&expr.node_id)
        .map(|d| d.admitted);
    if actual != Some(expected) {
        failures.push(format!(
            "{case}: {name} call admission: expected {expected}, got {actual:?}"
        ));
    }
}

#[test]
fn propagation_does_not_publish_the_result_of_a_refused_block() {
    for (divisor, independent, ty, admitted) in [
        (0, "false", Type::bool(), false),
        (1, "1", Type::int(), true),
    ] {
        let source = format!(
            "fn relay(value) -> ()\n ()\nend\n\
             fn caller(x: Int, r: Result<Int, Int>) -> Result<Int, Int>\n\
             let value: Int = begin\n let _ = x / {divisor}\n r\n end? % 1\n\
             relay(value)\n r\nend\n\
             fn independent() -> ()\n relay({independent})\nend\n"
        );
        let (fixture, diagnostics) = analyze(&source);
        let params = &fixture.environment.function("relay").unwrap().params;
        let expected: &[_] = if admitted {
            &[]
        } else {
            &["type.division_by_zero"]
        };
        let ids: Vec<_> = diagnostics.iter().map(|d| d.id.as_str()).collect();
        assert_eq!(
            params.as_slice(),
            &[ty],
            "divisor {divisor}: {diagnostics:?}"
        );
        assert_eq!(ids, expected, "divisor {divisor}: {diagnostics:?}");
        #[cfg(feature = "typing-oracle")]
        {
            let mut failures = Vec::new();
            check_admitted(&fixture, "independent", true, &source, &mut failures);
            assert!(failures.is_empty(), "{}", failures.join("\n\n"));
        }
    }
}

const QUALIFIED: &str = "use helpers\n";
const FIXED: &str = "fn fixed(flag: Bool, x: Int) -> ()\n  ()\nend\n";

#[test]
fn application_refusal_preserves_only_independent_signature_constraints() {
    // The markers surround the primary span, independently of the observed ID.
    const OMITTED: &str = "fn relay(value, other: Int) -> ()\n  ()\nend\n";
    const WRITTEN: &str = "fn relay(value, other: Int, flag: Bool) -> ()\n  ()\nend\n";
    const PIPELINE: &str = "fn fixed(x: Int, middle: Bool, flag: Bool) -> ()\n  ()\nend\n";
    const INNER: &str = "fn inner(value) -> ()\n  ()\nend\n";
    const ZERO: &str = "type.division_by_zero";
    const MISMATCH: &str = "type.mismatch";
    const SHADOWED: &str =
        "fn relay(value) -> ()\n  ()\nend\nfn local(flag: Bool, other: ()) -> ()\n  ()\nend\n";
    const GENERIC: &str = "fn generic<T>(value: T, other: Int) -> Int\n  other\nend\nfn fixed(flag: Bool, x: Int) -> ()\n  ()\nend\n";
    let cases = [
        (
            "direct zero",
            OMITTED,
            "caller(x: Int)",
            "relay(false, x / «0»)",
            "relay(1, 1)",
            Type::int(),
            &[("relay", false)][..],
            true,
            &[ZERO][..],
        ),
        (
            "non-tail zero with independent nested call",
            OMITTED,
            "caller(x: Int)",
            "relay(false, begin\n    inner(\"independent\")\n    let _ = x / «0»\n    1\n  end)",
            "relay(1, 1)",
            Type::int(),
            &[("relay", false), ("inner", true)],
            true,
            &[ZERO],
        ),
        (
            "non-tail nonzero with independent nested call",
            OMITTED,
            "caller(x: Int)",
            "relay(false, begin\n    inner(\"independent\")\n    let _ = x / 1\n    1\n  end)",
            "relay(«1», 1)",
            Type::bool(),
            &[("relay", true), ("inner", true)],
            false,
            &[MISMATCH],
        ),
        (
            "shadowed pipeline visits the piped input in lexical scope",
            SHADOWED,
            "caller()",
            "let _ = begin\n    let relay = local\n    (begin\n      inner(\"piped\")\n      false\n    end) |> relay(())\n  end",
            "relay(1)",
            Type::int(),
            &[("inner", true), ("relay", true)],
            true,
            &[],
        ),
        (
            "shadowed pipeline visits the explicit argument in lexical scope",
            SHADOWED,
            "caller()",
            "let _ = begin\n    let relay = local\n    false |> relay(inner(\"argument\"))\n  end",
            "relay(1)",
            Type::int(),
            &[("relay", true), ("inner", true)],
            true,
            &[],
        ),
        (
            "shadowed direct call cannot constrain the declaration",
            SHADOWED,
            "caller()",
            "let _ = begin\n    let relay = local\n    relay(false, ())\n  end",
            "relay(1)",
            Type::int(),
            &[("relay", true)],
            true,
            &[],
        ),
        (
            "non-tail vector refusal keeps an independent member call",
            OMITTED,
            "caller(x: Int)",
            "relay(begin\n    let _ = [x / «0», begin\n      inner(\"independent\")\n      1\n    end]\n    false\n  end, 1)",
            "relay(1, 1)",
            Type::int(),
            &[("relay", false), ("inner", true)],
            true,
            &[ZERO],
        ),
        (
            "non-tail vector admitted",
            OMITTED,
            "caller(x: Int)",
            "relay(begin\n    let _ = [x / 1]\n    false\n  end, 1)",
            "relay(«1», 1)",
            Type::bool(),
            &[("relay", true)],
            false,
            &[MISMATCH],
        ),
        (
            "non-tail dictionary key refused",
            OMITTED,
            "caller(x: Int)",
            "relay(begin\n    let _ = {x / «0»: true}\n    false\n  end, 1)",
            "relay(1, 1)",
            Type::int(),
            &[("relay", false)],
            true,
            &[ZERO],
        ),
        (
            "non-tail dictionary value refused",
            OMITTED,
            "caller(x: Int)",
            "relay(begin\n    let _ = {1: x / «0»}\n    false\n  end, 1)",
            "relay(1, 1)",
            Type::int(),
            &[("relay", false)],
            true,
            &[ZERO],
        ),
        (
            "saved inferred generic refusal cannot constrain the caller",
            GENERIC,
            "relay(value, x: Int)",
            "let saved: Int = generic(1, x / «0»)\n  fixed(«value», saved)",
            "relay(1, 1)",
            Type::int(),
            &[("generic", false), ("fixed", false)],
            true,
            &[ZERO, MISMATCH],
        ),
        (
            "saved explicit generic refusal has the same boundary",
            GENERIC,
            "relay(value, x: Int)",
            "let saved: Int = generic::<Int>(1, x / «0»)\n  fixed(«value», saved)",
            "relay(1, 1)",
            Type::int(),
            &[("generic", false), ("fixed", false)],
            true,
            &[ZERO, MISMATCH],
        ),
        (
            "saved inferred generic nonzero constrains the caller",
            GENERIC,
            "relay(value, x: Int)",
            "let saved: Int = generic(1, x / 1)\n  fixed(value, saved)",
            "relay(«1», 1)",
            Type::bool(),
            &[("generic", true), ("fixed", true)],
            false,
            &[MISMATCH],
        ),
        (
            "fixed zero cannot constrain its caller",
            FIXED,
            "relay(value, x: Int)",
            "fixed(«value», x / «0»)",
            "relay(1, 1)",
            Type::int(),
            &[("fixed", false)],
            true,
            &[MISMATCH, ZERO],
        ),
        (
            "fixed nonzero constrains its caller",
            FIXED,
            "relay(value, x: Int)",
            "fixed(value, x / 1)",
            "relay(«1», 1)",
            Type::bool(),
            &[("fixed", true)],
            false,
            &[MISMATCH],
        ),
        (
            "unresolved dividend must not let the fixed call constrain its caller first",
            FIXED,
            "relay(value, x)",
            "fixed(«value», x / «0»)",
            "relay(1, 1)",
            Type::int(),
            &[("fixed", false)],
            true,
            &[MISMATCH, ZERO],
        ),
        (
            "fixed pipeline zero cannot constrain its caller",
            PIPELINE,
            "relay(value, x: Int)",
            "(x / «0») |> fixed(true, «value»)",
            "relay(1, 1)",
            Type::int(),
            &[("fixed", false)],
            true,
            &[ZERO, MISMATCH],
        ),
        (
            "fixed pipeline nonzero constrains its caller",
            PIPELINE,
            "relay(value, x: Int)",
            "(x / 1) |> fixed(true, value)",
            "relay(«1», 1)",
            Type::bool(),
            &[("fixed", true)],
            false,
            &[MISMATCH],
        ),
        (
            "qualified fixed zero cannot constrain its caller",
            QUALIFIED,
            "relay(value, x: Int)",
            "helpers::fixed(«value», x / «0»)",
            "relay(1, 1)",
            Type::int(),
            &[("helpers::fixed", false)],
            true,
            &[MISMATCH, ZERO],
        ),
        (
            "qualified fixed nonzero constrains its caller",
            QUALIFIED,
            "relay(value, x: Int)",
            "helpers::fixed(value, x / 1)",
            "relay(«1», 1)",
            Type::bool(),
            &[("helpers::fixed", true)],
            false,
            &[MISMATCH],
        ),
        (
            "saved zero",
            OMITTED,
            "caller(x: Int)",
            "let bad: Int = x / «0»\n  relay(false, bad)",
            "relay(1, 1)",
            Type::int(),
            &[("relay", false)],
            true,
            &[ZERO],
        ),
        (
            "saved nonzero",
            OMITTED,
            "caller(x: Int)",
            "let good: Int = x / 1\n  relay(false, good)",
            "relay(«1», 1)",
            Type::bool(),
            &[("relay", true)],
            false,
            &[MISMATCH],
        ),
        (
            "saved zero still checks written parameter",
            WRITTEN,
            "caller(x: Int)",
            "let bad: Int = x / «0»\n  relay(false, bad, «3»)",
            "relay(1, 1, true)",
            Type::int(),
            &[("relay", false)],
            true,
            &[ZERO, MISMATCH],
        ),
        (
            "saved selected field retains the cause",
            OMITTED,
            "caller(x: Int)",
            "let pair = {bad: x / «0», good: 1}\n  let bad = pair.bad\n  relay(false, bad)",
            "relay(1, 1)",
            Type::int(),
            &[("relay", false)],
            true,
            &[ZERO],
        ),
        (
            "saved independent field does not inherit the cause",
            OMITTED,
            "caller(x: Int)",
            "let pair = {bad: x / «0», good: 1}\n  relay(false, pair.good)",
            "relay(«1», 1)",
            Type::bool(),
            &[("relay", true)],
            false,
            &[ZERO, MISMATCH],
        ),
    ];
    let mut failures = Vec::new();
    for (case, declarations, caller, body, independent, ty, calls, independent_admitted, ids) in
        cases
    {
        eprintln!("{case}");
        let has_inner = body.contains("inner(");
        let inner = if has_inner { INNER } else { "" };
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
            &mut failures,
        );
        #[cfg(not(feature = "typing-oracle"))]
        let _ = (calls, independent_admitted);
    }
    assert!(failures.is_empty(), "{}", failures.join("\n\n"));
}

fn analyze_private_application_source(
    source: &str,
    declarations: &str,
) -> (Fixture, Vec<Diagnostic>) {
    if declarations == QUALIFIED {
        from_module(super::super::merged_modules_with_identities(vec![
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
    fixture: &super::super::analysis_fixture::Fixture,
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
