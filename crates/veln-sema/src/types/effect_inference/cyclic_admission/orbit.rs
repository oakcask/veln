use super::*;
use std::hash::{Hash, Hasher};

// Brent's doubling checkpoints retain one exact component state, not one per
// propagation wave. A commutative, incrementally updated fingerprint avoids
// scanning that state on every wave. Hash equality is only a prefilter: exact
// effect-set and dirty-set equality decides whether a state was repeated.
pub(super) struct ComponentOrbit {
    checkpoint_effects: Vec<Vec<String>>,
    checkpoint_dirty: BTreeSet<usize>,
    checkpoint_hash: u64,
    node_hashes: Vec<u64>,
    effects_hash: u64,
    power: usize,
    distance: usize,
    observations: EffectArgumentObservations,
}

impl ComponentOrbit {
    pub(super) fn new(
        inference: &EffectInference<'_>,
        component: &[EffectDependencyNode],
        dirty: &BTreeSet<usize>,
    ) -> Self {
        let effects = snapshot(inference, component, dirty);
        let node_hashes = effects
            .iter()
            .enumerate()
            .map(|(index, effects)| hash_effects(index, effects))
            .collect::<Vec<_>>();
        let effects_hash = node_hashes.iter().fold(0, |hash, node| hash ^ node);
        Self {
            checkpoint_effects: effects,
            checkpoint_dirty: dirty.clone(),
            checkpoint_hash: effects_hash ^ hash_dirty(dirty),
            node_hashes,
            effects_hash,
            power: 1,
            distance: 0,
            observations: EffectArgumentObservations::default(),
        }
    }

    pub(super) fn update(&mut self, index: usize, effects: &[String]) {
        let hash = hash_effects(index, effects);
        self.effects_hash ^= self.node_hashes[index] ^ hash;
        self.node_hashes[index] = hash;
    }

    pub(super) fn observe(
        &mut self,
        inference: &EffectInference<'_>,
        component: &[EffectDependencyNode],
        dirty: &BTreeSet<usize>,
        observations: EffectArgumentObservations,
    ) -> Option<EffectArgumentObservations> {
        // Deduplicate comparisons since the checkpoint; no per-wave history.
        // Source occurrence, expected type and callable shape stay independent.
        for (site, arguments) in observations.arguments {
            let retained = self.observations.arguments.entry(site).or_default();
            for argument in arguments {
                if !retained.iter().any(|old| {
                    old.row == argument.row
                        && old.expected == argument.expected
                        && old.actual == argument.actual
                }) {
                    retained.push(argument);
                }
            }
        }
        self.distance += 1;
        let hash = self.effects_hash ^ hash_dirty(dirty);
        if hash == self.checkpoint_hash
            && *dirty == self.checkpoint_dirty
            && component
                .iter()
                .zip(&self.checkpoint_effects)
                .all(|(node, previous)| {
                    let effects = inference.node_effects(node);
                    #[cfg(test)]
                    effect_inference_counters::record_orbit_equality_work(1 + effects.len());
                    same_effect_set(effects, previous)
                })
        {
            return Some(std::mem::take(&mut self.observations));
        }
        if self.distance == self.power {
            // Drop the previous snapshot before allocating the next one.
            self.checkpoint_effects = Vec::new();
            self.checkpoint_effects = snapshot(inference, component, dirty);
            self.checkpoint_dirty.clone_from(dirty);
            self.checkpoint_hash = hash;
            self.power = self.power.saturating_mul(2);
            self.distance = 0;
            self.observations = EffectArgumentObservations::default();
        }
        None
    }
}

fn snapshot(
    inference: &EffectInference<'_>,
    component: &[EffectDependencyNode],
    dirty: &BTreeSet<usize>,
) -> Vec<Vec<String>> {
    #[cfg(not(test))]
    let _ = dirty;
    #[cfg(test)]
    {
        let entries = component.len()
            + component
                .iter()
                .map(|node| inference.node_effects(node).len())
                .sum::<usize>();
        // Logical entries in this checkpoint, not total allocations. The
        // separately scoped comparison observations and release-replay backup
        // are not part of this metric.
        effect_inference_counters::record_orbit_snapshot(
            entries + dirty.len(),
            entries + dirty.len() + component.len(),
        );
    }
    inference.component_effects(component)
}

fn hash_effects(index: usize, effects: &[String]) -> u64 {
    #[cfg(test)]
    effect_inference_counters::record_orbit_hash_work(1 + effects.len());
    effects
        .iter()
        .fold(hash_value(&(0u8, index)), |hash, effect| {
            hash ^ hash_value(&(1u8, index, effect))
        })
}

fn hash_dirty(dirty: &BTreeSet<usize>) -> u64 {
    #[cfg(test)]
    effect_inference_counters::record_orbit_hash_work(dirty.len());
    dirty
        .iter()
        .fold(0, |hash, index| hash ^ hash_value(&(2u8, index)))
}

fn hash_value(value: &impl Hash) -> u64 {
    let mut hasher = std::collections::hash_map::DefaultHasher::new();
    value.hash(&mut hasher);
    hasher.finish()
}
