use crate::semantic_model::Type;
use crate::tests::analysis_fixture::{Fixture, analyze, facts};

#[test]
fn independent_record_fields_contextualize_a_refused_generic_call() {
    let mut failures = Vec::new();
    for (name, shape, record, type_args, noisy_type, outer_admitted, row, errors) in [
        (
            "clean field first",
            "seed: T, bad: Int",
            "seed: x, bad: x / 0",
            "",
            Some("Int"),
            false,
            &["stdio"][..],
            &["type.division_by_zero"][..],
        ),
        (
            "refused field first",
            "seed: T, bad: Int",
            "bad: x / 0, seed: x",
            "",
            Some("Int"),
            false,
            &["stdio"][..],
            &["type.division_by_zero"][..],
        ),
        (
            "written type argument",
            "seed: T, bad: Int",
            "seed: x, bad: x / 0",
            "<Int>",
            Some("Int"),
            false,
            &["stdio"][..],
            &["type.division_by_zero"][..],
        ),
        (
            "nonzero divisor",
            "seed: T, bad: Int",
            "seed: x, bad: x / 1",
            "",
            Some("Int"),
            true,
            &["net", "stdio"][..],
            &[][..],
        ),
        (
            "only refused field constrains T",
            "seed: Int, bad: T",
            "seed: x, bad: x / 0",
            "",
            None,
            false,
            &[][..],
            &["type.division_by_zero", "type.inference_ambiguous"][..],
        ),
        (
            "refused field does not conflict with clean Bool bound",
            "seed: T, bad: T",
            "seed: true, bad: x / 0",
            "",
            Some("Bool"),
            false,
            &["stdio"][..],
            &["type.division_by_zero"][..],
        ),
    ] {
        eprintln!("record argument: {name}");
        let source = format!(
            "fn noisy<T>(items: Vec<T>) -> Vec<T> effects [stdio]\n items\nend\n\
             fn take<T>(items: Vec<T>, rec: {{{shape}}}) -> Int effects [net]\n 1\nend\n\
             fn helper(x: Int) -> Int\n take{type_args}(noisy([]), {{{record}}})\nend\n\
             pub fn caller(x: Int) -> Int effects [net, stdio]\n helper(x)\nend\n"
        );
        let (fixture, diagnostics) = analyze(&source);
        if let Some(mismatch) = result_mismatch(&fixture, &diagnostics, outer_admitted, row, errors)
        {
            failures.push(format!("{name}: {mismatch}\n{source}"));
        }
        #[cfg(feature = "typing-oracle")]
        if let Some(mismatch) = call_observation_mismatch(&fixture, noisy_type, outer_admitted) {
            failures.push(format!("{name}: {mismatch}\n{source}"));
        }
        #[cfg(not(feature = "typing-oracle"))]
        let _ = noisy_type;
    }
    assert!(failures.is_empty(), "{}", failures.join("\n\n"));
}

fn result_mismatch(
    fixture: &Fixture,
    diagnostics: &[veln_diagnostics::Diagnostic],
    outer_admitted: bool,
    row: &[&str],
    errors: &[&str],
) -> Option<String> {
    let mut actual_errors: Vec<_> = diagnostics.iter().map(|d| d.id.as_str()).collect();
    actual_errors.sort_unstable();
    let published: Vec<_> = facts(fixture, "helper")
        .generic
        .values()
        .filter(|instance| instance.target_name == "take")
        .map(|instance| instance.ordinary_arguments.to_vec())
        .collect();
    let effects = &fixture.environment.function("helper").unwrap().effects;
    let expected_published = if outer_admitted {
        vec![vec![Type::int()]]
    } else {
        vec![]
    };
    (effects != row || actual_errors != errors || published != expected_published).then(|| {
        format!(
            "expected effects {row:?}, errors {errors:?}, published take types {expected_published:?}; \
             observed effects {effects:?}, errors {actual_errors:?}, published take types {published:?}"
        )
    })
}

#[cfg(feature = "typing-oracle")]
fn call_observation_mismatch(
    fixture: &Fixture,
    noisy_type: Option<&str>,
    outer_admitted: bool,
) -> Option<String> {
    use crate::typing_oracle::observations::observe;
    use veln_ast::{BodyLineKind, ExprKind};

    let observations = observe(fixture);
    let (helper, body) = fixture
        .functions
        .iter()
        .zip(&observations)
        .find(|(function, _)| function.name.as_deref() == Some("helper"))
        .unwrap();
    let BodyLineKind::Expr { expr } = &helper.body[0].kind else {
        panic!("expected outer call");
    };
    let ExprKind::Call { args, .. } = &expr.kind else {
        panic!("expected outer call arguments");
    };
    let noisy = args[0].node_id;
    let admitted = body.decisions.get(&noisy).is_some_and(|d| d.admitted);
    let ty = body
        .expressions
        .get(&noisy)
        .and_then(|expr| expr.synthesized.as_ref())
        .map(|ty| ty.display_name());
    let outer = body.decisions.get(&expr.node_id).map(|d| d.admitted);
    // A refused call with no ground T may not expose a selection.
    let outer = if noisy_type.is_none() {
        Some(outer.unwrap_or(false))
    } else {
        outer
    };
    let desired = (
        noisy_type.is_some(),
        noisy_type.map(|ty| format!("Vec<{ty}>")),
        Some(outer_admitted),
    );
    let observed = (admitted, ty, outer);
    (observed != desired).then(|| format!("(noisy admission, noisy result, take admission): expected {desired:?}, observed {observed:?}"))
}
