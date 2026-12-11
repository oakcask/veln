use super::*;
use crate::adt::registry::AdtRegistry;
use crate::types::call_query_facts::{
    CyclicEffectArgument, CyclicEffectArguments, EffectArgumentObservations, ExplicitCallSite,
};

struct ReleaseFixture {
    sites: Vec<ExplicitCallSite>,
    origin: CyclicEffectArguments,
    retained: CyclicEffectArguments,
    observed: EffectArgumentObservations,
    adts: AdtRegistry,
    rejected: CyclicEffectArgument,
}

fn comparison_sites() -> (Vec<ExplicitCallSite>, AdtRegistry) {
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
    (sites, AdtRegistry::from_module(&module))
}

fn release_fixture() -> ReleaseFixture {
    let (sites, adts) = comparison_sites();
    let pure = Type::function(vec![], Type::int(), vec![]);
    let rejected = CyclicEffectArgument {
        row: None,
        expected: pure.clone(),
        actual: Type::function(vec![], Type::int(), vec!["net".to_owned()]),
    };
    let accepted = CyclicEffectArgument {
        actual: pure,
        ..rejected.clone()
    };
    let origin: CyclicEffectArguments = sites
        .iter()
        .map(|site| (site.clone(), vec![rejected.clone()]))
        .collect();
    let mut observed = EffectArgumentObservations::default();
    for site in &sites {
        observed
            .arguments
            .insert(site.clone(), vec![accepted.clone()]);
    }
    ReleaseFixture {
        sites,
        retained: origin.clone(),
        origin,
        observed,
        adts,
        rejected,
    }
}

#[test]
fn release_recovery_covers_prior_epochs() {
    let mut fixture = release_fixture();
    // The first epoch genuinely recovers site 0.
    fixture.retained.remove(&fixture.sites[0]);
    assert!(
        fixture
            .observed
            .preserves_releases(&fixture.origin, &fixture.retained, &fixture.adts)
    );
    // The second epoch's site 1 is compatible, but site 0 has ceased to be.
    // A check scoped only to this epoch's removals would miss that failure.
    let second_epoch_origin = fixture.retained.clone();
    fixture.retained.remove(&fixture.sites[1]);
    fixture
        .observed
        .arguments
        .insert(fixture.sites[0].clone(), vec![fixture.rejected]);
    assert!(fixture.observed.preserves_releases(
        &second_epoch_origin,
        &fixture.retained,
        &fixture.adts,
    ));
    assert!(!fixture.observed.preserves_releases(
        &fixture.origin,
        &fixture.retained,
        &fixture.adts,
    ));
}

#[test]
fn release_recovery_allows_unreleased_core_comparisons_to_change() {
    let mut fixture = release_fixture();
    fixture.retained.remove(&fixture.sites[0]);
    fixture.retained.remove(&fixture.sites[1]);
    // Recovery may make an unreleased core comparison invalid without replay;
    // that is not grounds for discarding a legitimate independent effect.
    fixture
        .observed
        .arguments
        .insert(fixture.sites[2].clone(), vec![fixture.rejected]);
    assert!(
        fixture
            .observed
            .preserves_releases(&fixture.origin, &fixture.retained, &fixture.adts)
    );
}
