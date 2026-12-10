mod orbit;

use super::*;
use crate::types::call_query_facts::{
    CyclicEffectArgument, EffectArgumentObservations, ExplicitCallSite, same_callable_shape,
};
use orbit::ComponentOrbit;

impl EffectInference<'_> {
    pub(super) fn solve_recursive_component(&mut self, component: &[EffectDependencyNode]) {
        // Only recursive components need comparison observations and orbit
        // detection. Operand queries share the graph and declaration snapshot.
        let observations = Arc::new(std::sync::Mutex::new(EffectArgumentObservations::default()));
        self.observe_component_arguments(observations.clone());
        self.reset_component_effects(component);
        let dependents = self.component_dependents(component);
        if self
            .settle_component(component, &dependents, &observations, false)
            .is_ok()
        {
            self.restore_outer_observer();
            return;
        }
        // Every wave uses a single comparison snapshot. Declaration order
        // cannot pick a different fixed point, including before the first orbit.
        observations.lock().unwrap().arguments.clear();
        self.reset_component_effects(component);
        let mut candidates = Vec::new();
        while let Err(orbit) = self.settle_component(component, &dependents, &observations, true) {
            // Every non-monotone feedback orbit must expose a new contextual
            // callable comparison. Retrying the identical witness set cannot
            // change the result and would loop forever.
            assert!(
                self.retain_orbit_arguments(orbit, &mut candidates),
                "effect admission orbit has no new callable comparison evidence"
            );
        }
        // Counterfactual release probes are not observations from the real
        // coupled orbit. Keep them out of its comparison evidence.
        let outer = self.outer_observations.take();
        self.release_collateral_arguments(component, &dependents, &observations, &candidates);
        self.outer_observations = outer;
        self.restore_outer_observer();
    }

    fn restore_outer_observer(&mut self) {
        if let Some(observations) = &self.outer_observations {
            self.observe_component_arguments(observations.clone());
        } else {
            self.argument_types
                .get_mut()
                .unwrap()
                .stop_observing_effect_arguments();
        }
    }

    pub(super) fn observe_component_arguments(
        &mut self,
        observations: Arc<std::sync::Mutex<EffectArgumentObservations>>,
    ) {
        self.argument_types
            .get_or_init(|| CheckedEffectArgumentTypes::new(self.functions, &self.explicit_calls));
        self.argument_types
            .get_mut()
            .unwrap()
            .observe_effect_arguments(observations);
    }

    fn component_dependents(&self, component: &[EffectDependencyNode]) -> Vec<Vec<usize>> {
        let positions = component
            .iter()
            .enumerate()
            .map(|(index, node)| (node, index))
            .collect::<BTreeMap<_, _>>();
        component
            .iter()
            .map(|node| {
                self.graph
                    .dependents
                    .get(node)
                    .into_iter()
                    .flatten()
                    .filter_map(|dependent| positions.get(dependent).copied())
                    .collect::<Vec<_>>()
            })
            .collect::<Vec<_>>()
    }

    fn retain_orbit_arguments(
        &mut self,
        orbit: EffectArgumentObservations,
        candidates: &mut Vec<(ExplicitCallSite, CyclicEffectArgument)>,
    ) -> bool {
        let mut progressed = false;
        // Retain only evidence that varied in a repeated orbit, not a
        // failure from an intermediate snapshot on the way to a solution.
        let mut varying = varying_arguments(orbit)
            .arguments
            .into_iter()
            .collect::<Vec<_>>();
        varying.sort_by(|(left, _), (right, _)| left.cmp(right));
        for (site, arguments) in varying {
            for argument in arguments {
                // Accepted observations cannot sustain a rejection. Keep the
                // peer for variation detection, but do not replay a candidate
                // which every consumer's type relation will ignore.
                if !argument.rejects(self.adts.as_ref()) {
                    continue;
                }
                progressed |= self.retain_cyclic_argument(&site, &argument);
                if !candidates.iter().any(
                    |(old_site, old): &(ExplicitCallSite, CyclicEffectArgument)| {
                        old_site == &site && same_comparison(old, &argument)
                    },
                ) {
                    candidates.push((site.clone(), argument));
                }
            }
        }
        progressed
    }

    fn release_collateral_arguments(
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
        loop {
            let stable_effects = self.component_effects(component);
            let baseline = self.explicit_calls.cyclic_effect_arguments.clone();
            let raw_baseline = self.raw_comparison_snapshot(component, observations);
            let mut removable = Vec::new();
            let mut probes = Vec::new();
            for group in &groups {
                if let Some(probe) = self.try_release_cyclic_argument(
                    component,
                    dependents,
                    observations,
                    group,
                    &failures,
                ) {
                    removable.push(group.clone());
                    probes.push(probe.into());
                    Arc::make_mut(&mut self.explicit_calls).cyclic_effect_arguments =
                        baseline.clone();
                    self.refresh_call_facts();
                    self.restore_component_effects(component, stable_effects.clone());
                }
            }
            if removable.is_empty() {
                break;
            }
            let all = removable.iter().flatten().cloned().collect::<Vec<_>>();
            if self.commit_removals(component, dependents, observations, &all, &failures) {
                continue;
            }
            Arc::make_mut(&mut self.explicit_calls).cyclic_effect_arguments = baseline.clone();
            self.refresh_call_facts();
            self.restore_component_effects(component, stable_effects.clone());
            let mut independent = Vec::new();
            for group in removal_components(&removable, &probes, &raw_baseline, &self.adts) {
                let single_unit = group.len() == 1;
                let members = group
                    .into_iter()
                    .flat_map(|index| removable[index].clone())
                    .collect::<Vec<_>>();
                // Singletons already succeeded from this exact baseline. An
                // interfering group is tested atomically, never greedily.
                let released = single_unit
                    || self.commit_removals(
                        component,
                        dependents,
                        observations,
                        &members,
                        &failures,
                    );
                Arc::make_mut(&mut self.explicit_calls).cyclic_effect_arguments = baseline.clone();
                self.refresh_call_facts();
                self.restore_component_effects(component, stable_effects.clone());
                if released {
                    independent.extend(members);
                }
            }
            if independent.is_empty()
                || independent.len() == all.len()
                || !self.commit_removals(
                    component,
                    dependents,
                    observations,
                    &independent,
                    &failures,
                )
            {
                Arc::make_mut(&mut self.explicit_calls).cyclic_effect_arguments = baseline;
                self.refresh_call_facts();
                self.restore_component_effects(component, stable_effects);
                break;
            }
        }
    }

    fn commit_removals(
        &mut self,
        component: &[EffectDependencyNode],
        dependents: &[Vec<usize>],
        observations: &Arc<std::sync::Mutex<EffectArgumentObservations>>,
        removable: &[(ExplicitCallSite, CyclicEffectArgument)],
        failures: &EffectArgumentObservations,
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
            && self
                .raw_comparison_snapshot(component, observations)
                .preserves_failures(failures, &self.adts)
    }

    fn try_release_cyclic_argument(
        &mut self,
        component: &[EffectDependencyNode],
        dependents: &[Vec<usize>],
        observations: &Arc<std::sync::Mutex<EffectArgumentObservations>>,
        group: &[(ExplicitCallSite, CyclicEffectArgument)],
        failures: &EffectArgumentObservations,
    ) -> Option<EffectArgumentObservations> {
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
            && snapshot.preserves_failures(failures, &self.adts)
        {
            Some(snapshot)
        } else {
            Arc::make_mut(&mut self.explicit_calls).cyclic_effect_arguments = previous;
            self.refresh_call_facts();
            self.restore_component_effects(component, stable_effects);
            None
        }
    }

    fn retain_cyclic_argument(
        &mut self,
        site: &ExplicitCallSite,
        argument: &CyclicEffectArgument,
    ) -> bool {
        let calls = Arc::make_mut(&mut self.explicit_calls);
        let retained = Arc::make_mut(&mut calls.cyclic_effect_arguments)
            .entry(site.clone())
            .or_default();
        if retained.iter().any(|old| same_comparison(old, argument)) {
            return false;
        }
        // Preserve actual observations independently. Union at every callable
        // path is not monotone under function-parameter contravariance.
        retained.push(argument.clone());
        self.refresh_call_facts();
        true
    }

    fn refresh_call_facts(&mut self) {
        self.argument_types
            .get_mut()
            .unwrap()
            .update_call_facts(&self.explicit_calls);
    }

    fn settle_component(
        &mut self,
        component: &[EffectDependencyNode],
        dependents: &[Vec<usize>],
        observations: &Arc<std::sync::Mutex<EffectArgumentObservations>>,
        synchronous: bool,
    ) -> Result<(), EffectArgumentObservations> {
        let mut orbit: Option<ComponentOrbit> = None;
        let mut dirty = (0..component.len()).collect::<BTreeSet<_>>();
        let mut evaluated = BTreeSet::new();
        loop {
            let removed = self.evaluate_dirty_nodes(
                component,
                dependents,
                &mut dirty,
                &mut evaluated,
                orbit.as_mut(),
                synchronous,
            );
            let observed = std::mem::take(&mut *observations.lock().unwrap());
            // Preserve the existing sparse propagation and presentation order
            // for ordinary growth. A contextual comparison invalidates that
            // probe: restart from the base with a coherent read barrier before
            // selecting any admission state or retaining any evidence.
            if !synchronous && !observed.arguments.is_empty() {
                return Err(observed);
            }
            if let Some(outer) = &self.outer_observations {
                outer.lock().unwrap().extend(observed.clone());
            }
            if dirty.is_empty() {
                return Ok(());
            }
            if let Some(orbit) = orbit.as_mut() {
                if let Some(repeated) = orbit.observe(self, component, &dirty, observed) {
                    return Err(repeated);
                }
            } else if removed {
                // Pure growth cannot revisit a state. Ordinary recursive rings
                // need neither snapshots nor hashing, regardless of wave count.
                orbit = Some(ComponentOrbit::new(self, component, &dirty));
            }
        }
    }

    fn evaluate_dirty_nodes(
        &mut self,
        component: &[EffectDependencyNode],
        dependents: &[Vec<usize>],
        dirty: &mut BTreeSet<usize>,
        evaluated: &mut BTreeSet<usize>,
        mut orbit: Option<&mut ComponentOrbit>,
        synchronous: bool,
    ) -> bool {
        let mut removed = false;
        if !synchronous {
            for index in std::mem::take(dirty) {
                let change = self
                    .evaluate_node(&component[index], !evaluated.insert(index))
                    .unwrap_or_default();
                removed |= change.removed;
                if change.changed {
                    dirty.extend(dependents[index].iter().copied());
                }
            }
            return removed;
        }
        // Collect first, publish second. Reading a peer's newly published
        // effects in the same wave could choose a different admission basin
        // just by moving declarations. Staging only dirty results keeps the
        // ordinary ring worklist sparse; no whole-component clone is needed.
        let pending = std::mem::take(dirty)
            .into_iter()
            .filter_map(|index| {
                if !evaluated.insert(index) {
                    #[cfg(test)]
                    effect_inference_counters::record_changed_reevaluation();
                }
                self.collect_node_effects(&component[index])
                    .map(|effects| (index, effects))
            })
            .collect::<Vec<_>>();
        for (index, effects) in pending {
            let change = self.publish_node_effects(&component[index], effects);
            removed |= change.removed;
            if change.changed {
                if let Some(orbit) = orbit.as_mut() {
                    orbit.update(index, self.node_effects(&component[index]));
                }
                dirty.extend(dependents[index].iter().copied());
            }
        }
        removed
    }

    pub(super) fn node_effects(&self, node: &EffectDependencyNode) -> &[String] {
        match node {
            EffectDependencyNode::Function(key) => self
                .effects_by_function
                .get(key)
                .map_or(&[], |fact| fact.effects.as_slice()),
            EffectDependencyNode::PrivateHandler(key) => self
                .handler_index
                .get(key)
                .map_or(&[], |index| self.handlers[*index].effects.as_slice()),
        }
    }

    fn reset_component_effects(&mut self, component: &[EffectDependencyNode]) {
        let effects = component
            .iter()
            .map(|node| match node {
                EffectDependencyNode::Function(key) => self
                    .declared_function_effects
                    .get(key)
                    .cloned()
                    .unwrap_or_default(),
                EffectDependencyNode::PrivateHandler(_) => Vec::new(),
            })
            .collect();
        self.restore_component_effects(component, effects);
    }

    fn restore_component_effects(
        &mut self,
        component: &[EffectDependencyNode],
        effects: Vec<Vec<String>>,
    ) {
        for (node, effects) in component.iter().zip(effects) {
            match node {
                EffectDependencyNode::Function(key) => self.update_function_effects(key, effects),
                EffectDependencyNode::PrivateHandler(key) => {
                    if let Some(index) = self.handler_index.get(key) {
                        self.handlers[*index].effects = effects;
                    }
                }
            }
        }
    }

    // Observe real comparisons at the fixed published snapshot, with replay
    // disabled and without publishing the counterfactual body's effects.
    pub(super) fn raw_comparison_snapshot(
        &mut self,
        component: &[EffectDependencyNode],
        observer: &Arc<std::sync::Mutex<EffectArgumentObservations>>,
    ) -> EffectArgumentObservations {
        let retained = self.explicit_calls.cyclic_effect_arguments.clone();
        Arc::make_mut(&mut self.explicit_calls).cyclic_effect_arguments = Default::default();
        self.refresh_call_facts();
        let raw = Arc::new(std::sync::Mutex::new(EffectArgumentObservations::default()));
        self.observe_component_arguments(raw.clone());
        for node in component {
            self.collect_node_effects(node);
        }
        Arc::make_mut(&mut self.explicit_calls).cyclic_effect_arguments = retained;
        self.refresh_call_facts();
        self.observe_component_arguments(observer.clone());
        std::mem::take(&mut *raw.lock().unwrap())
    }

    fn component_effects(&self, component: &[EffectDependencyNode]) -> Vec<Vec<String>> {
        component
            .iter()
            .map(|node| self.node_effects(node).to_vec())
            .collect()
    }
}

fn same_comparison(left: &CyclicEffectArgument, right: &CyclicEffectArgument) -> bool {
    left.row == right.row && left.expected == right.expected && left.actual == right.actual
}

pub(in crate::types) fn varying_arguments(
    mut combined: EffectArgumentObservations,
) -> EffectArgumentObservations {
    for arguments in combined.arguments.values_mut() {
        let mut varying: Vec<CyclicEffectArgument> = Vec::new();
        for argument in arguments.iter() {
            // Both sides can vary as inferred rows move around a component.
            // Variation only discovers evidence; replay still requires the
            // exact expected type of each individually observed comparison.
            if !arguments.iter().any(|peer| {
                peer.row == argument.row
                    && same_callable_shape(&peer.expected, &argument.expected)
                    && same_callable_shape(&peer.actual, &argument.actual)
                    && !same_comparison(peer, argument)
            }) {
                continue;
            }
            // Retain each distinct observation, not a type synthesized by
            // unioning effects through positive and negative positions.
            if !varying
                .iter()
                .any(|retained| same_comparison(retained, argument))
            {
                varying.push(argument.clone());
            }
        }
        *arguments = varying;
    }
    combined
        .arguments
        .retain(|_, arguments| !arguments.is_empty());
    combined
}

pub(in crate::types) fn remove_comparison(
    retained: &mut crate::types::call_query_facts::CyclicEffectArguments,
    site: &ExplicitCallSite,
    argument: &CyclicEffectArgument,
) {
    if let Some(arguments) = retained.get_mut(site) {
        arguments.retain(|old| !same_comparison(old, argument));
        if arguments.is_empty() {
            retained.remove(site);
        }
    }
}
