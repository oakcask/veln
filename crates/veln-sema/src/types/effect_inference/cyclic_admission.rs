use super::*;
use crate::types::call_query_facts::{
    CyclicEffectArgument, EffectArgumentObservations, ExplicitCallSite, same_callable_shape,
};

impl EffectInference<'_> {
    pub(super) fn solve_recursive_component(&mut self, component: &[EffectDependencyNode]) {
        // Only recursive components need comparison observations and orbit
        // detection. Operand queries share the graph and declaration snapshot.
        let observations = Arc::new(std::sync::Mutex::new(EffectArgumentObservations::default()));
        self.argument_types
            .get_or_init(|| CheckedEffectArgumentTypes::new(self.functions, &self.explicit_calls));
        self.argument_types
            .get_mut()
            .unwrap()
            .observe_effect_arguments(observations.clone());
        self.reset_component_effects(component);
        let dependents = self.component_dependents(component);
        let mut candidates = Vec::new();
        while let Err(orbit) = self.settle_component(component, &dependents, &observations) {
            self.retain_orbit_arguments(&orbit, &mut candidates);
        }
        self.release_collateral_arguments(component, &dependents, &observations, &candidates);
        self.argument_types
            .get_mut()
            .unwrap()
            .stop_observing_effect_arguments();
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
        orbit: &[EffectArgumentObservations],
        candidates: &mut Vec<(ExplicitCallSite, CyclicEffectArgument)>,
    ) {
        // Retain only evidence that varied in a repeated orbit, not a
        // failure from an intermediate snapshot on the way to a solution.
        let mut varying = varying_arguments(orbit)
            .arguments
            .into_iter()
            .collect::<Vec<_>>();
        varying.sort_by(|(left, _), (right, _)| left.cmp(right));
        for (site, arguments) in varying {
            for argument in arguments {
                self.retain_cyclic_argument(&site, &argument);
                if !candidates.iter().any(
                    |(old_site, old): &(ExplicitCallSite, CyclicEffectArgument)| {
                        old_site == &site && old.expected == argument.expected
                    },
                ) {
                    candidates.push((site.clone(), argument));
                }
            }
        }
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
            .is_some_and(|arguments| {
                arguments
                    .iter()
                    .any(|old| old.expected == argument.expected)
            })
        {
            return false;
        }
        let stable_effects = self.component_effects(component);
        let previous = self.explicit_calls.cyclic_effect_arguments.clone();
        let calls = Arc::make_mut(&mut self.explicit_calls);
        let retained = Arc::make_mut(&mut calls.cyclic_effect_arguments);
        if let Some(arguments) = retained.get_mut(site) {
            arguments.retain(|old| old.expected != argument.expected);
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

    fn retain_cyclic_argument(&mut self, site: &ExplicitCallSite, argument: &CyclicEffectArgument) {
        let calls = Arc::make_mut(&mut self.explicit_calls);
        let retained = Arc::make_mut(&mut calls.cyclic_effect_arguments)
            .entry(site.clone())
            .or_default();
        if let Some(old) = retained.iter_mut().find(|old| {
            old.expected == argument.expected && same_callable_shape(&old.actual, &argument.actual)
        }) {
            let Type::Function { effects, .. } = &argument.actual else {
                unreachable!()
            };
            let Type::Function { effects: union, .. } = &mut old.actual else {
                unreachable!()
            };
            for effect in effects {
                push_unique_effect(union, effect);
            }
        } else {
            retained.push(argument.clone());
        }
        self.refresh_call_facts();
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
    ) -> Result<(), Vec<EffectArgumentObservations>> {
        let mut seen = HashMap::new();
        let mut history = Vec::new();
        let mut dirty = (0..component.len()).collect::<BTreeSet<_>>();
        seen.insert((self.component_effects(component), dirty.clone()), 0);
        let mut evaluated = BTreeSet::new();
        loop {
            self.evaluate_dirty_nodes(component, dependents, &mut dirty, &mut evaluated);
            let observed = std::mem::take(&mut *observations.lock().unwrap());
            if dirty.is_empty() {
                return Ok(());
            }
            history.push(observed);
            let state = (self.component_effects(component), dirty.clone());
            if let Some(start) = seen.get(&state).copied() {
                return Err(history.drain(start..).collect());
            }
            seen.insert(state, history.len());
        }
    }

    fn evaluate_dirty_nodes(
        &mut self,
        component: &[EffectDependencyNode],
        dependents: &[Vec<usize>],
        dirty: &mut BTreeSet<usize>,
        evaluated: &mut BTreeSet<usize>,
    ) {
        for index in std::mem::take(dirty) {
            let reevaluation = !evaluated.insert(index);
            if self
                .evaluate_node(&component[index], reevaluation)
                .unwrap_or(false)
            {
                dirty.extend(dependents[index].iter().copied());
            }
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
            .map(|node| {
                let mut effects = match node {
                    EffectDependencyNode::Function(key) => self
                        .effects_by_function
                        .get(key)
                        .map(|f| f.effects.clone())
                        .unwrap_or_default(),
                    EffectDependencyNode::PrivateHandler(key) => self
                        .handler_index
                        .get(key)
                        .map(|i| self.handlers[*i].effects.clone())
                        .unwrap_or_default(),
                };
                effects.sort();
                effects
            })
            .collect()
    }
}

fn varying_arguments(history: &[EffectArgumentObservations]) -> EffectArgumentObservations {
    let mut combined = EffectArgumentObservations::default();
    for observations in history {
        for (site, arguments) in &observations.arguments {
            combined
                .arguments
                .entry(site.clone())
                .or_default()
                .extend(arguments.iter().cloned());
        }
    }
    for arguments in combined.arguments.values_mut() {
        let mut varying: Vec<CyclicEffectArgument> = Vec::new();
        for argument in arguments.iter() {
            let Type::Function { effects, .. } = &argument.actual else {
                continue;
            };
            if !arguments.iter().any(|peer| {
                peer.expected == argument.expected
                    && same_callable_shape(&peer.actual, &argument.actual)
                    && peer.actual != argument.actual
            }) {
                continue;
            }
            if let Some(retained) = varying.iter_mut().find(|retained| {
                retained.expected == argument.expected
                    && same_callable_shape(&retained.actual, &argument.actual)
            }) {
                let Type::Function { effects: union, .. } = &mut retained.actual else {
                    unreachable!()
                };
                for effect in effects {
                    push_unique_effect(union, effect);
                }
            } else {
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
