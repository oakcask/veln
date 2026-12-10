mod orbit;

use super::*;
use crate::semantic_model::FunctionKey;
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
            .settle_component(component, &dependents, &observations)
            .is_ok()
        {
            self.argument_types
                .get_mut()
                .unwrap()
                .stop_observing_effect_arguments();
            return;
        }
        // Only an actual orbit needs deterministic rejection selection. Keep
        // source propagation order (and effect order) on ordinary growth paths.
        let mut ordered = component.to_vec();
        ordered.sort();
        let component = ordered.as_slice();
        observations.lock().unwrap().arguments.clear();
        self.reset_component_effects(component);
        let dependents = self.component_dependents(component);
        let mut candidates = Vec::new();
        while let Err(orbit) = self.settle_component(component, &dependents, &observations) {
            // Every non-monotone feedback orbit must expose a new contextual
            // callable comparison. Retrying the identical witness set cannot
            // change the result and would loop forever.
            assert!(
                self.retain_orbit_arguments(orbit, &mut candidates),
                "effect admission orbit has no new callable comparison evidence"
            );
        }
        self.order_collateral_candidates(component, &mut candidates);
        self.release_collateral_arguments(component, &dependents, &observations, &candidates);
        self.argument_types
            .get_mut()
            .unwrap()
            .stop_observing_effect_arguments();
    }

    fn observe_component_arguments(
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

    fn component_node_source<'a>(
        &'a self,
        node: &'a EffectDependencyNode,
    ) -> Option<(&'a FunctionKey, &'a SourceSpan)> {
        match node {
            EffectDependencyNode::Function(key) => {
                Some((key, &self.function_ast_by_key.get(key)?.span))
            }
            EffectDependencyNode::PrivateHandler(key) => Some((
                key,
                &self.handlers[*self.handler_index.get(key)?].declaration_span,
            )),
        }
    }

    fn order_collateral_candidates(
        &self,
        component: &[EffectDependencyNode],
        candidates: &mut [(ExplicitCallSite, CyclicEffectArgument)],
    ) {
        // Release in the same declaration-identity order as propagation, not
        // source offsets that change when otherwise identical functions move.
        // Index ranges once; do not scan every declaration for every witness.
        let owners = component
            .iter()
            .filter_map(|node| {
                let (key, span) = self.component_node_source(node)?;
                Some((
                    (
                        key.0.as_deref(),
                        key.1.as_deref(),
                        &span.file,
                        span.start.offset,
                    ),
                    (node, span.end.offset),
                ))
            })
            .collect::<BTreeMap<_, _>>();
        candidates.sort_by_cached_key(|(site, _)| {
            let position = site.source_position();
            let owner = owners.range(..=position).next_back().filter(
                |((package, module, file, _), (_, end))| {
                    *package == position.0
                        && *module == position.1
                        && *file == position.2
                        && position.3 < *end
                },
            );
            (
                owner.map(|((_, _, _, start), (key, _))| ((*key).clone(), position.3 - start)),
                site.clone(),
            )
        });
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
        // Replay without each candidate before publishing any rejection: a
        // comparison may have failed only because of a rejected invocation.
        loop {
            let mut removed = false;
            for (site, argument) in candidates {
                if self.try_release_cyclic_argument(
                    component,
                    dependents,
                    observations,
                    site,
                    argument,
                ) {
                    removed = true;
                }
            }
            if !removed {
                break;
            }
        }
    }

    fn try_release_cyclic_argument(
        &mut self,
        component: &[EffectDependencyNode],
        dependents: &[Vec<usize>],
        observations: &Arc<std::sync::Mutex<EffectArgumentObservations>>,
        site: &ExplicitCallSite,
        argument: &CyclicEffectArgument,
    ) -> bool {
        if !self
            .explicit_calls
            .cyclic_effect_arguments
            .get(site)
            .is_some_and(|arguments| arguments.iter().any(|old| same_comparison(old, argument)))
        {
            return false;
        }
        let stable_effects = self.component_effects(component);
        let previous = self.explicit_calls.cyclic_effect_arguments.clone();
        let calls = Arc::make_mut(&mut self.explicit_calls);
        let retained = Arc::make_mut(&mut calls.cyclic_effect_arguments);
        if let Some(arguments) = retained.get_mut(site) {
            arguments.retain(|old| !same_comparison(old, argument));
            if arguments.is_empty() {
                retained.remove(site);
            }
        }
        self.refresh_call_facts();
        self.reset_component_effects(component);
        if self
            .settle_component(component, dependents, observations)
            .is_err()
        {
            Arc::make_mut(&mut self.explicit_calls).cyclic_effect_arguments = previous;
            self.refresh_call_facts();
            self.restore_component_effects(component, stable_effects);
            false
        } else {
            true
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
            );
            let observed = std::mem::take(&mut *observations.lock().unwrap());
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
    ) -> bool {
        let mut removed = false;
        for index in std::mem::take(dirty) {
            let reevaluation = !evaluated.insert(index);
            let change = self
                .evaluate_node(&component[index], reevaluation)
                .unwrap_or_default();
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

    fn node_effects(&self, node: &EffectDependencyNode) -> &[String] {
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

fn varying_arguments(mut combined: EffectArgumentObservations) -> EffectArgumentObservations {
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
