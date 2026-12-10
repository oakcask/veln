use super::super::local_replay;
use super::*;
use crate::types::effect_inference::{
    ReleaseChecks, ReleaseProbe, admission_groups, removal_components, remove_comparison,
};

impl Inference<'_> {
    fn can_release_comparison(
        &self,
        functions: &mut Vec<FunctionSignature>,
        handlers: &mut [HandlerSignature],
        calls: &mut Arc<ExplicitCallTypes>,
        group: &[Candidate],
        checks: ReleaseChecks<'_>,
        region: Option<&local_replay::Region>,
    ) -> Option<ReleaseProbe<'static>> {
        if let Some(region) = region {
            // The region contains every witness site owned by its write bodies.
            // Raw observations visit those bodies only, so the shared origin
            // can be compared with the projected retained map without treating
            // witnesses omitted outside the region as released comparisons.
            let (mut functions, mut calls) = region.snapshot(functions, calls);
            let scoped = Inference {
                module: &region.module,
                declarations: self.declarations,
                validation_environment: self.validation_environment,
                inference_adts: self.inference_adts.clone(),
                seeds: region.seeds.clone(),
            };
            return scoped.can_release_comparison(
                &mut functions,
                &mut [],
                &mut calls,
                group,
                ReleaseChecks {
                    failures: &region.failures,
                    ..checks
                },
                None,
            );
        }
        #[cfg(test)]
        {
            crate::types::effect_inference_counters::record_coupled_release_probes(1);
            crate::types::effect_inference_counters::record_coupled_release_probe_functions(
                self.module.functions.len(),
            );
        }
        let retained = Arc::make_mut(&mut Arc::make_mut(calls).cyclic_effect_arguments);
        for (site, argument) in group {
            remove_comparison(retained, site, argument);
        }
        let expected = calls.cyclic_effect_arguments.clone();
        self.reinfer(functions, calls);
        if !self.settle(functions, handlers, calls, None)
            || calls.cyclic_effect_arguments != expected
        {
            return None;
        }
        let snapshot = self.comparison_snapshot(functions, handlers, calls);
        (snapshot.recovers_candidates(group, &self.declarations.adts)
            && snapshot.preserves_failures(checks.failures, &self.declarations.adts))
        .then(|| {
            ReleaseProbe::new(
                snapshot,
                &calls.cyclic_effect_arguments,
                checks,
                &self.declarations.adts,
            )
        })
    }

    pub(super) fn release_collateral(
        &self,
        functions: &mut Vec<FunctionSignature>,
        handlers: &mut [HandlerSignature],
        calls: &mut Arc<ExplicitCallTypes>,
        candidates: &[Candidate],
    ) {
        let failures = self
            .comparison_snapshot(functions, handlers, calls)
            .recurrent_failures(candidates, &self.declarations.adts);
        let local_replay =
            local_replay::Plan::new(self, functions, handlers, calls, candidates, &failures);
        let groups = admission_groups(&self.module.functions, candidates);
        let origin = calls.cyclic_effect_arguments.clone();
        let checks = ReleaseChecks {
            failures: &failures,
            origin: &origin,
        };
        while ReleaseEpoch::new(self, functions, handlers, calls).release(
            self,
            &groups,
            checks,
            local_replay.as_ref(),
        ) {}
    }

    fn commit_removals(
        &self,
        functions: &mut Vec<FunctionSignature>,
        handlers: &mut [HandlerSignature],
        calls: &mut Arc<ExplicitCallTypes>,
        removable: &[Candidate],
        checks: ReleaseChecks<'_>,
    ) -> bool {
        let retained = Arc::make_mut(&mut Arc::make_mut(calls).cyclic_effect_arguments);
        for (site, argument) in removable {
            remove_comparison(retained, site, argument);
        }
        let expected = calls.cyclic_effect_arguments.clone();
        self.reinfer(functions, calls);
        self.settle(functions, handlers, calls, None)
            && calls.cyclic_effect_arguments == expected
            && {
                let snapshot = self.comparison_snapshot(functions, handlers, calls);
                checks.preserved_by(
                    &snapshot,
                    &calls.cyclic_effect_arguments,
                    &self.declarations.adts,
                )
            }
    }
}

// Keep each trial's mutable publication and its rollback checkpoint together.
// Scoped probes own their write closure; full probes restore this checkpoint.
struct ReleaseEpoch<'a> {
    functions: &'a mut Vec<FunctionSignature>,
    handlers: &'a mut [HandlerSignature],
    calls: &'a mut Arc<ExplicitCallTypes>,
    baseline: CoupledOrbit,
    baseline_calls: Arc<ExplicitCallTypes>,
    raw: EffectArgumentObservations,
}

impl<'a> ReleaseEpoch<'a> {
    fn new(
        inference: &Inference<'_>,
        functions: &'a mut Vec<FunctionSignature>,
        handlers: &'a mut [HandlerSignature],
        calls: &'a mut Arc<ExplicitCallTypes>,
    ) -> Self {
        let baseline = CoupledOrbit::new(functions, handlers, &inference.seeds, calls);
        let baseline_calls = calls.clone();
        let raw = inference.comparison_snapshot(functions, handlers, calls);
        Self {
            functions,
            handlers,
            calls,
            baseline,
            baseline_calls,
            raw,
        }
    }

    fn restore(&mut self) {
        self.baseline.restore(self.functions, self.handlers);
        *self.calls = self.baseline_calls.clone();
    }

    fn rollback(self) {
        self.baseline.restore(self.functions, self.handlers);
        *self.calls = self.baseline_calls;
    }

    fn commit(
        &mut self,
        inference: &Inference<'_>,
        members: &[Candidate],
        checks: ReleaseChecks<'_>,
    ) -> bool {
        inference.commit_removals(self.functions, self.handlers, self.calls, members, checks)
    }

    fn probe_groups<'p>(
        &mut self,
        inference: &Inference<'_>,
        groups: &[Vec<Candidate>],
        checks: ReleaseChecks<'_>,
        plan: Option<&'p local_replay::Plan>,
    ) -> (Vec<Vec<Candidate>>, Vec<ReleaseProbe<'p>>) {
        let mut removable = Vec::new();
        let mut probes = Vec::new();
        for group in groups {
            if !self.is_retained(group) {
                continue;
            }
            let region = plan.and_then(|plan| plan.region(&group[0].0));
            #[cfg(test)]
            if region.is_none() {
                crate::types::effect_inference_counters::record_coupled_release_fallbacks(1);
            }
            if let Some(probe) = inference.can_release_comparison(
                self.functions,
                self.handlers,
                self.calls,
                group,
                checks,
                region,
            ) {
                removable.push(group.clone());
                probes.push(ReleaseProbe {
                    observations: probe.observations,
                    recovers: probe.recovers,
                    functions: region.map(|region| region.module.functions.as_slice()),
                });
            }
            if region.is_none() {
                self.restore();
            }
        }
        (removable, probes)
    }

    fn is_retained(&self, group: &[Candidate]) -> bool {
        group.iter().any(|(site, argument)| {
            self.calls
                .cyclic_effect_arguments
                .get(site)
                .is_some_and(|args| args.contains(argument))
        })
    }

    fn independent_removals(
        &mut self,
        inference: &Inference<'_>,
        removable: &[Vec<Candidate>],
        probes: &[ReleaseProbe<'_>],
        checks: ReleaseChecks<'_>,
    ) -> Vec<Candidate> {
        let mut independent = Vec::new();
        for group in removal_components(removable, probes, &self.raw, &inference.declarations.adts)
        {
            let single_unit = group.len() == 1;
            let recovers = probes[group[0]].recovers;
            let members = group
                .into_iter()
                .flat_map(|index| removable[index].clone())
                .collect::<Vec<_>>();
            let released = if single_unit {
                recovers
            } else {
                self.commit(inference, &members, checks)
            };
            self.restore();
            if released {
                independent.extend(members);
            }
        }
        independent
    }

    fn release(
        mut self,
        inference: &Inference<'_>,
        groups: &[Vec<Candidate>],
        checks: ReleaseChecks<'_>,
        plan: Option<&local_replay::Plan>,
    ) -> bool {
        let (removable, probes) = self.probe_groups(inference, groups, checks, plan);
        if removable.is_empty() {
            return false;
        }
        let all = removable.iter().flatten().cloned().collect::<Vec<_>>();
        if self.commit(inference, &all, checks) {
            return true;
        }
        self.restore();
        let independent = self.independent_removals(inference, &removable, &probes, checks);
        if independent.is_empty()
            || independent.len() == all.len()
            || !self.commit(inference, &independent, checks)
        {
            self.rollback();
            return false;
        }
        true
    }
}
