use super::*;
use crate::types::call_query_facts::{EffectArgumentObservations, replay_row_comparisons};
use std::sync::Mutex;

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

#[test]
fn shared_row_witnesses_keep_whole_observations_and_exact_contexts() {
    let (module, _) = analyze("fn probe() -> ()\n ()\nend\n");
    let veln_ast::BodyLineKind::Expr { expr } = &module.functions[0].body[0].kind else {
        panic!()
    };
    let row = callback(&["...E"]);
    let pure = callback(&[]);
    let net = callback(&["net"]);
    let params = [consumer(row.clone()), row];
    let adts = crate::adt::registry::AdtRegistry::from_module(&module);
    let observations = Mutex::new(EffectArgumentObservations::default());
    let empty = Default::default();
    // Both observations are accepted. Mixing the first one's pure consumer
    // with the second one's net callback would invent a failing row bound.
    for effect in [&pure, &net] {
        let mut comparisons = vec![
            (&params[0], consumer(effect.clone())),
            (&params[1], effect.clone()),
        ];
        assert!(!replay_row_comparisons(
            expr,
            Some("E"),
            &mut comparisons,
            None,
            None,
            &empty,
            Some(&observations),
            &adts
        ));
    }
    let accepted = observations.lock().unwrap().arguments.clone();
    let current = vec![
        (&params[0], consumer(pure.clone())),
        (&params[1], pure.clone()),
    ];
    let mut comparisons = current.clone();
    assert!(!replay_row_comparisons(
        expr,
        Some("E"),
        &mut comparisons,
        None,
        None,
        &accepted,
        None,
        &adts
    ));
    assert_eq!(comparisons, current);

    let rejected = vec![
        (&params[0], consumer(pure.clone())),
        (&params[1], net.clone()),
    ];
    let mut comparisons = rejected.clone();
    replay_row_comparisons(
        expr,
        Some("E"),
        &mut comparisons,
        None,
        None,
        &empty,
        Some(&observations),
        &adts,
    );
    let retained = observations.lock().unwrap().arguments.clone();
    let mut comparisons = current.clone();
    assert!(replay_row_comparisons(
        expr,
        Some("E"),
        &mut comparisons,
        None,
        None,
        &retained,
        None,
        &adts
    ));
    assert_eq!(comparisons, rejected);
    // Replay is not itself recorded as a fresh observed tuple.
    assert_eq!(
        observations
            .lock()
            .unwrap()
            .arguments
            .values()
            .map(Vec::len)
            .sum::<usize>(),
        3
    );

    for (row, module, package) in [
        ("R", None, None),
        ("E", Some("other"), None),
        ("E", None, Some("other")),
    ] {
        let mut comparisons = current.clone();
        assert!(!replay_row_comparisons(
            expr,
            Some(row),
            &mut comparisons,
            module,
            package,
            &retained,
            None,
            &adts
        ));
        assert_eq!(comparisons, current);
    }
    let mut nested_anchor = expr.clone();
    nested_anchor.span.end.offset += 1;
    let mut comparisons = current.clone();
    assert!(!replay_row_comparisons(
        &nested_anchor,
        Some("E"),
        &mut comparisons,
        None,
        None,
        &retained,
        None,
        &adts
    ));
    assert_eq!(comparisons, current);
    let widened = [consumer(net.clone()), params[1].clone()];
    let mut comparisons = vec![
        (&widened[0], consumer(pure.clone())),
        (&widened[1], pure.clone()),
    ];
    let original = comparisons.clone();
    assert!(!replay_row_comparisons(
        expr,
        Some("E"),
        &mut comparisons,
        None,
        None,
        &retained,
        None,
        &adts
    ));
    assert_eq!(comparisons, original);
    let mut comparisons = vec![(&params[0], consumer(Type::Unknown)), (&params[1], pure)];
    let original = comparisons.clone();
    assert!(!replay_row_comparisons(
        expr,
        Some("E"),
        &mut comparisons,
        None,
        None,
        &retained,
        None,
        &adts
    ));
    assert_eq!(comparisons, original);
}
