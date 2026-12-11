use super::*;
use crate::types::call_query_facts::{
    CyclicEffectArgument, EffectArgumentObservations, ExplicitCallSite, same_callable_shape,
};

// One release session keeps its origin across epochs. Stable real failures
// must remain failures, while every released applicable witness must recover.
// Neither rule freezes effects at unreleased sites: independent effects may
// return and legitimately make a core comparison fail without replay.
#[derive(Clone, Copy)]
pub(in crate::types) struct ReleaseChecks<'a> {
    pub(in crate::types) failures: &'a EffectArgumentObservations,
    pub(in crate::types) origin: &'a crate::types::call_query_facts::CyclicEffectArguments,
}

impl ReleaseChecks<'_> {
    pub(in crate::types) fn preserved_by(
        &self,
        snapshot: &EffectArgumentObservations,
        retained: &crate::types::call_query_facts::CyclicEffectArguments,
        adts: &AdtRegistry,
    ) -> bool {
        snapshot.preserves_failures(self.failures, adts)
            && snapshot.preserves_releases(self.origin, retained, adts)
    }
}

// A local trial leaves observations outside its write closure unchanged. Keep
// that fact as a borrowed boundary, not a copied module-wide comparison map.
pub(in crate::types) struct ReleaseProbe<'a> {
    pub(in crate::types) observations: EffectArgumentObservations,
    pub(in crate::types) functions: Option<&'a [veln_ast::Function]>,
    // Each new removal recovers its own comparison. If it invalidates a prior
    // recovery, keep the probe for interference discovery but not publication:
    // dropping it can leave its mutually dependent peer as a false singleton.
    pub(in crate::types) recovers: bool,
}

impl ReleaseProbe<'static> {
    pub(in crate::types) fn new(
        observations: EffectArgumentObservations,
        retained: &crate::types::call_query_facts::CyclicEffectArguments,
        checks: ReleaseChecks<'_>,
        adts: &AdtRegistry,
    ) -> Self {
        let recovers = observations.preserves_releases(checks.origin, retained, adts);
        Self {
            observations,
            functions: None,
            recovers,
        }
    }
}

// A same-baseline probe records which OTHER candidate comparisons change
// admission when its witness is removed. Mere changes of effect presentation,
// or growth still admitted by the same bound, are not admission dependencies.
// Mutually influencing removals must not select an arbitrary recursive winner.
// A collateral comparison can share a syntactic SCC with that conflict without
// having any path back into it.
pub(in crate::types) fn removal_components(
    candidates: &[Vec<(ExplicitCallSite, CyclicEffectArgument)>],
    probes: &[ReleaseProbe<'_>],
    baseline: &EffectArgumentObservations,
    adts: &AdtRegistry,
) -> Vec<Vec<usize>> {
    let edges = probes
        .iter()
        .enumerate()
        .map(|(index, probe)| {
            candidates
                .iter()
                .enumerate()
                .filter_map(|(other, group)| {
                    (index != other
                        && group.iter().any(|(site, _)| {
                            probe.functions.is_none_or(|functions| {
                                functions
                                    .iter()
                                    .any(|function| site.is_in_function(function))
                            }) && !same_admission_at(baseline, &probe.observations, site, adts)
                        }))
                    .then_some(other)
                })
                .collect::<Vec<_>>()
        })
        .collect::<Vec<_>>();
    crate::graph::strongly_connected_index_components(&edges)
}

fn same_admission_at(
    left: &EffectArgumentObservations,
    right: &EffectArgumentObservations,
    site: &ExplicitCallSite,
    adts: &AdtRegistry,
) -> bool {
    let left = left.arguments.get(site).map_or(&[][..], Vec::as_slice);
    let right = right.arguments.get(site).map_or(&[][..], Vec::as_slice);
    let matches = |a: &CyclicEffectArgument, b: &CyclicEffectArgument| {
        a.row == b.row
            && a.expected == b.expected
            && same_callable_shape(&a.actual, &b.actual)
            && a.rejects(adts) == b.rejects(adts)
    };
    left.iter().all(|a| right.iter().any(|b| matches(a, b)))
        && right.iter().all(|b| left.iter().any(|a| matches(a, b)))
}

// Comparisons for one invocation form an atomic release unit. A block's
// selected value and its outer argument can both witness the same failure;
// probing those witnesses separately would hide the invocation's influence.
// Nested invocations remain separate units so independent evaluation survives.
pub(in crate::types) fn admission_groups<'a>(
    functions: impl IntoIterator<Item = &'a veln_ast::Function>,
    candidates: &[(ExplicitCallSite, CyclicEffectArgument)],
) -> Vec<Vec<(ExplicitCallSite, CyclicEffectArgument)>> {
    let mut units = AdmissionUnits::new(candidates);
    for function in functions {
        units.lines(&function.body, function);
    }
    crate::graph::strongly_connected_index_components(&units.edges(candidates.len()))
        .into_iter()
        .map(|group| {
            group
                .into_iter()
                .map(|index| candidates[index].clone())
                .collect()
        })
        .collect()
}

// Own candidate indexing and invocation membership separately from the graph
// projection. Traversal preserves the nearest invocation through value blocks.
#[derive(Default)]
struct AdmissionUnits {
    by_site: std::collections::HashMap<ExplicitCallSite, Vec<usize>>,
    members: std::collections::HashMap<ExplicitCallSite, Vec<usize>>,
}

impl AdmissionUnits {
    fn new(candidates: &[(ExplicitCallSite, CyclicEffectArgument)]) -> Self {
        let mut units = Self::default();
        for (index, (site, _)) in candidates.iter().enumerate() {
            units.by_site.entry(site.clone()).or_default().push(index);
        }
        units
    }

    fn record(
        &mut self,
        value: &Expr,
        parent: Option<&ExplicitCallSite>,
        function: &veln_ast::Function,
    ) {
        let module = function.module_name.as_deref();
        let package = function.package_name.as_deref();
        for site in [
            ExplicitCallSite::new(value, module, package),
            ExplicitCallSite::row_comparison(value, module, package),
        ] {
            if let Some(indices) = self.by_site.get(&site) {
                self.members
                    .entry(parent.unwrap_or(&site).clone())
                    .or_default()
                    .extend(indices);
            }
        }
    }

    fn expr(
        &mut self,
        value: &Expr,
        parent: Option<&ExplicitCallSite>,
        function: &veln_ast::Function,
    ) {
        #[cfg(test)]
        effect_inference_counters::record_comparison_group_expression();
        self.record(value, parent, function);
        match &value.kind {
            ExprKind::Call { args, .. } | ExprKind::Perform { args, .. } => {
                let unit = ExplicitCallSite::row_comparison(
                    value,
                    function.module_name.as_deref(),
                    function.package_name.as_deref(),
                );
                for arg in args {
                    self.expr(arg, Some(&unit), function);
                }
            }
            ExprKind::Binary {
                op: veln_ast::BinaryOp::PipeGreater,
                left,
                right,
            } => self.pipe_arguments(value, left, right, function),
            _ => value.for_each_child(&mut |child| self.expr(child, parent, function)),
        }
    }

    fn pipe_arguments(
        &mut self,
        value: &Expr,
        left: &Expr,
        right: &Expr,
        function: &veln_ast::Function,
    ) {
        let unit = ExplicitCallSite::row_comparison(
            value,
            function.module_name.as_deref(),
            function.package_name.as_deref(),
        );
        self.expr(left, Some(&unit), function);
        if let ExprKind::Call { args, .. } = &right.kind {
            for arg in args {
                self.expr(arg, Some(&unit), function);
            }
        } else {
            self.expr(right, Some(&unit), function);
        }
    }

    fn lines(&mut self, body: &[veln_ast::BodyLine], function: &veln_ast::Function) {
        for line in body {
            match &line.kind {
                veln_ast::BodyLineKind::Let { expr: value, .. }
                | veln_ast::BodyLineKind::Expr { expr: value } => self.expr(value, None, function),
                veln_ast::BodyLineKind::Defer { body, .. } => self.lines(body, function),
            }
        }
    }

    fn edges(&self, candidate_count: usize) -> Vec<Vec<usize>> {
        let mut edges = vec![Vec::new(); candidate_count];
        for members in self.members.values() {
            if let Some((&first, rest)) = members.split_first() {
                for &other in rest {
                    if first != other {
                        edges[first].push(other);
                        edges[other].push(first);
                    }
                }
            }
        }
        edges
    }
}
