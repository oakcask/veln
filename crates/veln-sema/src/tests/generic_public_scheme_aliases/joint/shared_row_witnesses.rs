use super::*;
use crate::types::call_query_facts::{
    CyclicEffectArguments, EffectArgumentObservations, replay_row_comparisons,
};
use std::sync::Mutex;
use veln_ast::Expr;

fn callback(row: &[&str]) -> Type {
    Type::function(
        vec![],
        Type::int(),
        row.iter().map(|e| (*e).to_owned()).collect(),
    )
}

fn consumer(callback: Type) -> Type {
    Type::function(vec![callback], Type::unit(), vec![])
}

struct RowEvidenceFixture {
    expr: Expr,
    params: [Type; 2],
    adts: crate::adt::registry::AdtRegistry,
    observations: Mutex<EffectArgumentObservations>,
}

impl RowEvidenceFixture {
    fn new() -> Self {
        let (module, _) = analyze("fn probe() -> ()\n ()\nend\n");
        let veln_ast::BodyLineKind::Expr { expr } = &module.functions[0].body[0].kind else {
            panic!()
        };
        let row = callback(&["...E"]);
        Self {
            expr: expr.clone(),
            params: [consumer(row.clone()), row],
            adts: crate::adt::registry::AdtRegistry::from_module(&module),
            observations: Mutex::new(EffectArgumentObservations::default()),
        }
    }

    fn comparisons(&self, upper: &[&str], lower: &[&str]) -> Vec<(&Type, Type)> {
        vec![
            (&self.params[0], consumer(callback(upper))),
            (&self.params[1], callback(lower)),
        ]
    }

    fn observe(&self, upper: &[&str], lower: &[&str]) {
        assert!(!replay_row_comparisons(
            &self.expr,
            Some("E"),
            &mut self.comparisons(upper, lower),
            None,
            None,
            &Default::default(),
            Some(&self.observations),
            &self.adts,
        ));
    }

    fn retained(&self) -> CyclicEffectArguments {
        self.observations.lock().unwrap().arguments.clone()
    }

    fn replay(&self, comparisons: &mut [(&Type, Type)]) -> bool {
        replay_row_comparisons(
            &self.expr,
            Some("E"),
            comparisons,
            None,
            None,
            &self.retained(),
            None,
            &self.adts,
        )
    }
}

#[test]
fn shared_row_witnesses_do_not_mix_separately_accepted_observations() {
    let fixture = RowEvidenceFixture::new();
    // Mixing the pure consumer with the net callback would invent a failure.
    fixture.observe(&[], &[]);
    fixture.observe(&["net"], &["net"]);
    let original = fixture.comparisons(&[], &[]);
    let mut comparisons = original.clone();
    assert!(!fixture.replay(&mut comparisons));
    assert_eq!(comparisons, original);
}

#[test]
fn shared_row_witnesses_replay_a_whole_rejected_observation() {
    let fixture = RowEvidenceFixture::new();
    fixture.observe(&[], &[]);
    fixture.observe(&["net"], &["net"]);
    fixture.observe(&[], &["net"]);
    let mut comparisons = fixture.comparisons(&[], &[]);
    assert!(fixture.replay(&mut comparisons));
    assert_eq!(comparisons, fixture.comparisons(&[], &["net"]));
    assert_eq!(fixture.retained().values().map(Vec::len).sum::<usize>(), 3);
}

#[test]
fn shared_row_witnesses_require_the_same_row_owner_and_source_occurrence() {
    let fixture = RowEvidenceFixture::new();
    fixture.observe(&[], &["net"]);
    let retained = fixture.retained();
    let original = fixture.comparisons(&[], &[]);
    for (row, module, package) in [
        ("R", None, None),
        ("E", Some("other"), None),
        ("E", None, Some("other")),
    ] {
        let mut comparisons = original.clone();
        assert!(!replay_row_comparisons(
            &fixture.expr,
            Some(row),
            &mut comparisons,
            module,
            package,
            &retained,
            None,
            &fixture.adts,
        ));
        assert_eq!(comparisons, original);
    }
    let mut nested_anchor = fixture.expr.clone();
    nested_anchor.span.end.offset += 1;
    let mut comparisons = original.clone();
    assert!(!replay_row_comparisons(
        &nested_anchor,
        Some("E"),
        &mut comparisons,
        None,
        None,
        &retained,
        None,
        &fixture.adts,
    ));
    assert_eq!(comparisons, original);
}

#[test]
fn shared_row_witnesses_require_exact_expected_context_and_actual_shape() {
    let fixture = RowEvidenceFixture::new();
    fixture.observe(&[], &["net"]);
    let widened = [consumer(callback(&["net"])), fixture.params[1].clone()];
    let mut comparisons = vec![
        (&widened[0], consumer(callback(&[]))),
        (&widened[1], callback(&[])),
    ];
    let original = comparisons.clone();
    assert!(!fixture.replay(&mut comparisons));
    assert_eq!(comparisons, original);
    let mut comparisons = vec![
        (&fixture.params[0], consumer(Type::Unknown)),
        (&fixture.params[1], callback(&[])),
    ];
    let original = comparisons.clone();
    assert!(!fixture.replay(&mut comparisons));
    assert_eq!(comparisons, original);
}
