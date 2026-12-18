use crate::semantic_model::Type;
use crate::tests::analysis_fixture::{analyze, facts};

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
        let mut actual_errors: Vec<_> = diagnostics.iter().map(|d| d.id.as_str()).collect();
        actual_errors.sort_unstable();
        let published: Vec<_> = facts(&fixture, "helper")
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
        let mut actual = format!(
            "effect row: {effects:?}; errors: {actual_errors:?}; published take types: {published:?}"
        );
        let mut expected = format!(
            "effect row: {row:?}; errors: {errors:?}; published take types: {expected_published:?}"
        );
        #[cfg(feature = "typing-oracle")]
        {
            use crate::typing_oracle::observations::observe;
            use veln_ast::{BodyLineKind, ExprKind};

            let observations = observe(&fixture);
            let (helper, body) = fixture
                .functions
                .iter()
                .zip(&observations)
                .find(|(function, _)| function.name.as_deref() == Some("helper"))
                .unwrap();
            let BodyLineKind::Expr { expr } = &helper.body[0].kind else {
                panic!("expected outer call: {name}");
            };
            let ExprKind::Call { args, .. } = &expr.kind else {
                panic!("expected outer call arguments: {name}");
            };
            let noisy = &args[0];
            let observed = body
                .decisions
                .get(&noisy.node_id)
                .is_some_and(|d| d.admitted);
            let ty = body
                .expressions
                .get(&noisy.node_id)
                .and_then(|expr| expr.synthesized.as_ref())
                .map(|ty| ty.display_name());
            let observed = (observed, ty);
            let desired = (
                noisy_type.is_some(),
                noisy_type.map(|ty| format!("Vec<{ty}>")),
            );
            let outer = body.decisions.get(&expr.node_id).map(|d| d.admitted);
            // A refused call with no ground T may not expose a selection.
            let outer = if noisy_type.is_none() {
                Some(outer.unwrap_or(false))
            } else {
                outer
            };
            actual.push_str(&format!(
                "; noisy admission/result: {observed:?}; take admission: {outer:?}"
            ));
            let desired_outer = Some(outer_admitted);
            expected.push_str(&format!(
                "; noisy admission/result: {desired:?}; take admission: {desired_outer:?}"
            ));
        }
        #[cfg(not(feature = "typing-oracle"))]
        let _ = (noisy_type, &mut actual, &mut expected);
        if actual != expected {
            failures.push(format!(
                "{name}:\n{source}\nexpected {expected}\nobserved {actual}"
            ));
        }
    }
    assert!(failures.is_empty(), "{}", failures.join("\n\n"));
}
