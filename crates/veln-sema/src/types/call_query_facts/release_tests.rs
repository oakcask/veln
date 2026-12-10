use super::*;

#[test]
fn release_recovery_covers_prior_epochs_but_not_unreleased_core_comparisons() {
    use crate::types::call_query_facts::{
        CyclicEffectArgument, EffectArgumentObservations, ExplicitCallSite,
    };
    let parsed = veln_syntax::parse(&veln_source::SourceFile::new(
        "main.veln",
        "fn sites() -> Int\n 1\n 2\n 3\nend\n",
    ));
    assert!(parsed.diagnostics.is_empty());
    let module = veln_ast::lower_surface_ast(&parsed.tree);
    let sites = module.functions[0]
        .body
        .iter()
        .map(|line| {
            let veln_ast::BodyLineKind::Expr { expr } = &line.kind else {
                panic!()
            };
            ExplicitCallSite::new(expr, None, None)
        })
        .collect::<Vec<_>>();
    let pure = Type::function(vec![], Type::int(), vec![]);
    let witness = CyclicEffectArgument {
        row: None,
        expected: pure.clone(),
        actual: Type::function(vec![], Type::int(), vec!["net".to_owned()]),
    };
    let accepted = CyclicEffectArgument {
        actual: pure,
        ..witness.clone()
    };
    let origin: crate::types::call_query_facts::CyclicEffectArguments = sites
        .iter()
        .map(|site| (site.clone(), vec![witness.clone()]))
        .collect();
    let mut retained = origin.clone();
    let adts = crate::adt::registry::AdtRegistry::from_module(&module);
    let mut raw = EffectArgumentObservations::default();
    for site in &sites {
        raw.arguments.insert(site.clone(), vec![accepted.clone()]);
    }
    // The first epoch genuinely recovers site 0.
    retained.remove(&sites[0]);
    assert!(raw.preserves_releases(&origin, &retained, &adts));
    // The second epoch's site 1 is compatible, but site 0 has ceased to be.
    // A check scoped only to this epoch's removals would miss that failure.
    let second_epoch_origin = retained.clone();
    retained.remove(&sites[1]);
    raw.arguments
        .insert(sites[0].clone(), vec![witness.clone()]);
    assert!(raw.preserves_releases(&second_epoch_origin, &retained, &adts));
    assert!(!raw.preserves_releases(&origin, &retained, &adts));
    // Recovery may make an unreleased core comparison invalid without replay;
    // that is not grounds for discarding a legitimate independent effect.
    raw.arguments.insert(sites[0].clone(), vec![accepted]);
    raw.arguments.insert(sites[2].clone(), vec![witness]);
    assert!(raw.preserves_releases(&origin, &retained, &adts));
}
