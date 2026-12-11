use super::*;
use crate::types::call_query_facts::CyclicEffectArguments;

type Candidate = (ExplicitCallSite, CyclicEffectArgument);

impl EffectInference<'_> {
    pub(super) fn release_collateral_arguments(
        &mut self,
        component: &[EffectDependencyNode],
        dependents: &[Vec<usize>],
        observations: &Arc<std::sync::Mutex<EffectArgumentObservations>>,
        candidates: &[(ExplicitCallSite, CyclicEffectArgument)],
    ) {
        if candidates.is_empty() {
            return;
        }
        // Probe every removal against the SAME stable baseline. Commit the
        // removable set only if replay without the entire set also settles.
        // Greedy release would choose an arbitrary source/name-ordered winner
        // when individually removable comparisons support each other. Anchors
        // belong to this epoch's recurrent sites, not unrelated comparisons,
        // and outlive removal of their now-unnecessary replay witnesses.
        let failures = self
            .raw_comparison_snapshot(component, observations)
            .recurrent_failures(candidates, &self.adts);
        let groups = admission_groups(
            component.iter().filter_map(|node| match node {
                EffectDependencyNode::Function(key) => self.function_ast_by_key.get(key).copied(),
                EffectDependencyNode::PrivateHandler(_) => None,
            }),
            candidates,
        );
        let origin = self.explicit_calls.cyclic_effect_arguments.clone();
        let checks = ReleaseChecks {
            failures: &failures,
            origin: &origin,
        };
        while ReleaseEpoch::new(self, component, dependents, observations, checks)
            .release(self, &groups)
        {}
    }

    fn commit_removals(
        &mut self,
        component: &[EffectDependencyNode],
        dependents: &[Vec<usize>],
        observations: &Arc<std::sync::Mutex<EffectArgumentObservations>>,
        removable: &[(ExplicitCallSite, CyclicEffectArgument)],
        checks: ReleaseChecks<'_>,
    ) -> bool {
        let retained =
            Arc::make_mut(&mut Arc::make_mut(&mut self.explicit_calls).cyclic_effect_arguments);
        for (site, argument) in removable {
            remove_comparison(retained, site, argument);
        }
        let expected = self.explicit_calls.cyclic_effect_arguments.clone();
        self.refresh_call_facts();
        self.reset_component_effects(component);
        self.settle_component(component, dependents, observations, true)
            .is_ok()
            && self.explicit_calls.cyclic_effect_arguments == expected
            && {
                let snapshot = self.raw_comparison_snapshot(component, observations);
                checks.preserved_by(
                    &snapshot,
                    &self.explicit_calls.cyclic_effect_arguments,
                    &self.adts,
                )
            }
    }

    fn try_release_cyclic_argument(
        &mut self,
        component: &[EffectDependencyNode],
        dependents: &[Vec<usize>],
        observations: &Arc<std::sync::Mutex<EffectArgumentObservations>>,
        group: &[(ExplicitCallSite, CyclicEffectArgument)],
        checks: ReleaseChecks<'_>,
    ) -> Option<ReleaseProbe<'static>> {
        if !group.iter().any(|(site, argument)| {
            self.explicit_calls
                .cyclic_effect_arguments
                .get(site)
                .is_some_and(|args| args.contains(argument))
        }) {
            return None;
        }
        let stable_effects = self.component_effects(component);
        let previous = self.explicit_calls.cyclic_effect_arguments.clone();
        let calls = Arc::make_mut(&mut self.explicit_calls);
        let retained = Arc::make_mut(&mut calls.cyclic_effect_arguments);
        for (site, argument) in group {
            remove_comparison(retained, site, argument);
        }
        self.refresh_call_facts();
        self.reset_component_effects(component);
        let expected = self.explicit_calls.cyclic_effect_arguments.clone();
        let snapshot = self
            .settle_component(component, dependents, observations, true)
            .is_ok()
            .then(|| self.raw_comparison_snapshot(component, observations));
        if let Some(snapshot) = snapshot
            && self.explicit_calls.cyclic_effect_arguments == expected
            && snapshot.recovers_candidates(group, &self.adts)
            && snapshot.preserves_failures(checks.failures, &self.adts)
        {
            Some(ReleaseProbe::new(
                snapshot,
                &self.explicit_calls.cyclic_effect_arguments,
                checks,
                &self.adts,
            ))
        } else {
            Arc::make_mut(&mut self.explicit_calls).cyclic_effect_arguments = previous;
            self.refresh_call_facts();
            self.restore_component_effects(component, stable_effects);
            None
        }
    }
}

// A release epoch owns one immutable baseline. Every trial is rolled back to
// it before another unit is considered; only an accepted batch starts an epoch.
struct ReleaseEpoch<'a> {
    component: &'a [EffectDependencyNode],
    dependents: &'a [Vec<usize>],
    observations: &'a Arc<std::sync::Mutex<EffectArgumentObservations>>,
    checks: ReleaseChecks<'a>,
    effects: Vec<Vec<String>>,
    comparisons: Arc<CyclicEffectArguments>,
    raw: EffectArgumentObservations,
}

impl<'a> ReleaseEpoch<'a> {
    fn new(
        inference: &mut EffectInference<'_>,
        component: &'a [EffectDependencyNode],
        dependents: &'a [Vec<usize>],
        observations: &'a Arc<std::sync::Mutex<EffectArgumentObservations>>,
        checks: ReleaseChecks<'a>,
    ) -> Self {
        let effects = inference.component_effects(component);
        let comparisons = inference.explicit_calls.cyclic_effect_arguments.clone();
        let raw = inference.raw_comparison_snapshot(component, observations);
        Self {
            component,
            dependents,
            observations,
            checks,
            effects,
            comparisons,
            raw,
        }
    }

    fn restore(&self, inference: &mut EffectInference<'_>) {
        Arc::make_mut(&mut inference.explicit_calls).cyclic_effect_arguments =
            self.comparisons.clone();
        inference.refresh_call_facts();
        inference.restore_component_effects(self.component, self.effects.clone());
    }

    fn rollback(self, inference: &mut EffectInference<'_>) {
        Arc::make_mut(&mut inference.explicit_calls).cyclic_effect_arguments = self.comparisons;
        inference.refresh_call_facts();
        inference.restore_component_effects(self.component, self.effects);
    }

    fn commit(&self, inference: &mut EffectInference<'_>, members: &[Candidate]) -> bool {
        inference.commit_removals(
            self.component,
            self.dependents,
            self.observations,
            members,
            self.checks,
        )
    }

    fn probe_groups(
        &self,
        inference: &mut EffectInference<'_>,
        groups: &[Vec<Candidate>],
    ) -> (Vec<Vec<Candidate>>, Vec<ReleaseProbe<'static>>) {
        let mut removable = Vec::new();
        let mut probes = Vec::new();
        for group in groups {
            if let Some(probe) = inference.try_release_cyclic_argument(
                self.component,
                self.dependents,
                self.observations,
                group,
                self.checks,
            ) {
                removable.push(group.clone());
                probes.push(probe);
                self.restore(inference);
            }
        }
        (removable, probes)
    }

    fn independent_removals(
        &self,
        inference: &mut EffectInference<'_>,
        removable: &[Vec<Candidate>],
        probes: &[ReleaseProbe<'_>],
    ) -> Vec<Candidate> {
        let mut independent = Vec::new();
        for group in removal_components(removable, probes, &self.raw, &inference.adts) {
            let single_unit = group.len() == 1;
            let recovers = probes[group[0]].recovers;
            let members = group
                .into_iter()
                .flat_map(|index| removable[index].clone())
                .collect::<Vec<_>>();
            // A singleton's recovery was checked at this exact baseline. Keep
            // non-recovering probes in the graph but do not release them alone.
            // Interfering units are tested atomically, never greedily.
            let released = if single_unit {
                recovers
            } else {
                self.commit(inference, &members)
            };
            self.restore(inference);
            if released {
                independent.extend(members);
            }
        }
        independent
    }

    fn release(self, inference: &mut EffectInference<'_>, groups: &[Vec<Candidate>]) -> bool {
        let (removable, probes) = self.probe_groups(inference, groups);
        if removable.is_empty() {
            return false;
        }
        let all = removable.iter().flatten().cloned().collect::<Vec<_>>();
        if self.commit(inference, &all) {
            return true;
        }
        self.restore(inference);
        let independent = self.independent_removals(inference, &removable, &probes);
        if independent.is_empty()
            || independent.len() == all.len()
            || !self.commit(inference, &independent)
        {
            self.rollback(inference);
            return false;
        }
        true
    }
}
