use crate::semantic_model::Type;
use crate::tests::analysis_fixture::{analyze, facts};

#[test]
fn refused_probe_bound_does_not_block_healthy_argument_context() {
    let source = include_str!(
        "../../../../../examples/specification/check/integer-zero-divisor-probe-recovery/main.veln"
    );
    let (fixture, diagnostics) = analyze(source);
    assert_eq!(diagnostics.len(), 2, "{diagnostics:#?}");
    assert!(diagnostics.iter().all(|d| d.id == "type.division_by_zero"));
    assert!(facts(&fixture, "example").generic.is_empty());
    let control = &facts(&fixture, "control").generic;
    assert_eq!(control.len(), 1);
    assert_eq!(
        control.values().next().unwrap().ordinary_arguments,
        [Type::bool()]
    );

    #[cfg(feature = "typing-oracle")]
    {
        use crate::typing_oracle::observations::{Evidence, observe};
        use veln_ast::{BodyLineKind, ExprKind};

        let observations = observe(&fixture);
        let (example, body) = fixture
            .functions
            .iter()
            .zip(&observations)
            .find(|(function, _)| function.name.as_deref() == Some("example"))
            .unwrap();
        let BodyLineKind::Expr { expr } = &example.body[0].kind else {
            panic!("expected a call statement")
        };
        let ExprKind::Call { args, .. } = &expr.kind else {
            panic!("expected a call expression")
        };
        let decision = &body.decisions[&expr.node_id];
        assert!(!decision.admitted);
        assert_eq!(
            decision.arguments,
            [
                (args[0].node_id, Evidence::Rejected),
                (args[1].node_id, Evidence::Accepted),
                (args[2].node_id, Evidence::Accepted),
            ]
        );
        let list = &body.expressions[&args[2].node_id];
        assert_eq!(list.expected.as_ref().unwrap().display_name(), "Vec<Bool>");
        assert_eq!(
            list.synthesized.as_ref().unwrap().display_name(),
            "Vec<Bool>"
        );
    }
}
