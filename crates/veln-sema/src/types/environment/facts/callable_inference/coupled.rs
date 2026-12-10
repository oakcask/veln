use super::*;
use crate::types::call_query_facts::{
    CyclicEffectArgument, CyclicEffectArguments, EffectArgumentObservations, ExplicitCallSite,
    ExplicitCallTypes,
};
use crate::types::effect_inference::{remove_comparison, same_effect_set, varying_arguments};

type Candidate = (ExplicitCallSite, CyclicEffectArgument);

pub(super) struct Inference<'a> {
    pub(super) module: &'a SurfaceModule,
    pub(super) declarations: &'a DeclarationFacts,
    pub(super) validation_environment: &'a TypeEnvironment,
    pub(super) inference_adts: Option<Arc<AdtRegistry>>,
    pub(super) seeds: Vec<PrivateTypeSeed>,
}

impl Inference<'_> {
    pub(super) fn run(
        &self,
        functions: &mut Vec<FunctionSignature>,
        handlers: &mut [HandlerSignature],
        calls: &mut Arc<ExplicitCallTypes>,
    ) {
        let mut candidates = Vec::new();
        self.settle(functions, handlers, calls, Some(&mut candidates));
        if !candidates.is_empty() {
            self.release_collateral(functions, handlers, calls, &candidates);
        }
    }

    fn reinfer(
        &self,
        functions: &mut Vec<FunctionSignature>,
        calls: &Arc<ExplicitCallTypes>,
    ) -> bool {
        reinfer_private_types(
            self.module,
            functions,
            &self.declarations.adts,
            calls,
            &self.seeds,
            self.validation_environment,
        )
    }

    // A probe may detect an orbit, but may not publish new evidence to repair it.
    fn settle(
        &self,
        functions: &mut Vec<FunctionSignature>,
        handlers: &mut [HandlerSignature],
        calls: &mut Arc<ExplicitCallTypes>,
        mut candidates: Option<&mut Vec<Candidate>>,
    ) -> bool {
        let observations = (!self.seeds.is_empty())
            .then(|| Arc::new(std::sync::Mutex::new(EffectArgumentObservations::default())));
        let mut orbit = observations
            .as_ref()
            .map(|_| CoupledOrbit::new(functions, handlers, &self.seeds, calls));
        loop {
            if !self.effect_step(functions, handlers, calls, observations.clone())
                || !self.reinfer(functions, calls)
            {
                return true;
            }
            let observations = observations.as_ref().unwrap();
            let orbit = orbit.as_mut().unwrap();
            if orbit.observe(functions, handlers, &self.seeds, calls) {
                let Some(candidates) = candidates.as_deref_mut() else {
                    return false;
                };
                self.retain_failing_comparisons(observations, calls, candidates);
                self.reinfer(functions, calls);
                *orbit = CoupledOrbit::new(functions, handlers, &self.seeds, calls);
            } else if orbit.distance == 0 {
                // Comparisons before this checkpoint can be provisional
                // failures, not evidence in the repeated interval.
                observations.lock().unwrap().arguments.clear();
            }
        }
    }

    // Effect stability is meaningful only for the current private-type snapshot.
    fn effect_step(
        &self,
        functions: &mut Vec<FunctionSignature>,
        handlers: &mut [HandlerSignature],
        calls: &mut Arc<ExplicitCallTypes>,
        observations: Option<Arc<std::sync::Mutex<EffectArgumentObservations>>>,
    ) -> bool {
        let previous = observations
            .as_ref()
            .map(|_| CoupledOrbit::new(functions, handlers, &[], calls));
        let previous_calls = calls.clone();
        let declaration_count = functions.len();
        append_publishable_aliases(self.module, functions, self.validation_environment);
        *calls = infer_function_and_private_handler_effects(
            self.module,
            functions,
            &self.declarations.effects,
            handlers,
            self.inference_adts.clone(),
            self.validation_environment,
            calls,
            observations,
        );
        functions.truncate(declaration_count);
        previous.is_some_and(|previous| {
            !Arc::ptr_eq(&previous_calls, calls) || !previous.matches_effects(functions, handlers)
        })
    }

    fn retain_failing_comparisons(
        &self,
        observations: &std::sync::Mutex<EffectArgumentObservations>,
        calls: &mut Arc<ExplicitCallTypes>,
        candidates: &mut Vec<Candidate>,
    ) {
        // Retain actual failing comparisons, not recovered private signatures
        // or a union of incompatible callable snapshots.
        let varying = varying_arguments(std::mem::take(&mut *observations.lock().unwrap()));
        let facts = Arc::make_mut(calls);
        let retained = Arc::make_mut(&mut facts.cyclic_effect_arguments);
        let mut progressed = false;
        for (site, arguments) in varying.arguments {
            for argument in arguments {
                if argument.rejects(&self.declarations.adts) {
                    let at_site = retained.entry(site.clone()).or_default();
                    if !at_site.contains(&argument) {
                        at_site.push(argument.clone());
                        candidates.push((site.clone(), argument));
                        progressed = true;
                    }
                }
            }
        }
        assert!(
            progressed,
            "coupled callable orbit has no new comparison evidence"
        );
    }

    fn comparison_snapshot(
        &self,
        functions: &mut Vec<FunctionSignature>,
        handlers: &mut [HandlerSignature],
        calls: &Arc<ExplicitCallTypes>,
    ) -> EffectArgumentObservations {
        let declaration_count = functions.len();
        append_publishable_aliases(self.module, functions, self.validation_environment);
        let snapshot = crate::types::effect_inference::callable_comparison_snapshot(
            self.module,
            functions,
            &self.declarations.effects,
            handlers,
            self.inference_adts.clone(),
            self.validation_environment,
            calls,
        );
        functions.truncate(declaration_count);
        snapshot
    }

    fn can_release_comparison(
        &self,
        functions: &mut Vec<FunctionSignature>,
        handlers: &mut [HandlerSignature],
        calls: &mut Arc<ExplicitCallTypes>,
        site: &ExplicitCallSite,
        argument: &CyclicEffectArgument,
        failures: &EffectArgumentObservations,
    ) -> bool {
        remove_comparison(
            Arc::make_mut(&mut Arc::make_mut(calls).cyclic_effect_arguments),
            site,
            argument,
        );
        let expected = calls.cyclic_effect_arguments.clone();
        self.reinfer(functions, calls);
        self.settle(functions, handlers, calls, None)
            && calls.cyclic_effect_arguments == expected
            && self
                .comparison_snapshot(functions, handlers, calls)
                .preserves_failures(failures, &self.declarations.adts)
    }

    fn release_collateral(
        &self,
        functions: &mut Vec<FunctionSignature>,
        handlers: &mut [HandlerSignature],
        calls: &mut Arc<ExplicitCallTypes>,
        candidates: &[Candidate],
    ) {
        let failures = self
            .comparison_snapshot(functions, handlers, calls)
            .recurrent_failures(candidates, &self.declarations.adts);
        loop {
            let baseline = CoupledOrbit::new(functions, handlers, &self.seeds, calls);
            let baseline_calls = calls.clone();
            let mut removable = Vec::new();
            for (site, argument) in candidates {
                if !calls
                    .cyclic_effect_arguments
                    .get(site)
                    .is_some_and(|args| args.contains(argument))
                {
                    continue;
                }
                if self
                    .can_release_comparison(functions, handlers, calls, site, argument, &failures)
                {
                    removable.push((site, argument));
                }
                baseline.restore(functions, handlers);
                *calls = baseline_calls.clone();
            }
            if removable.is_empty() {
                break;
            }
            for (site, argument) in removable {
                remove_comparison(
                    Arc::make_mut(&mut Arc::make_mut(calls).cyclic_effect_arguments),
                    site,
                    argument,
                );
            }
            let expected = calls.cyclic_effect_arguments.clone();
            self.reinfer(functions, calls);
            if !self.settle(functions, handlers, calls, None)
                || calls.cyclic_effect_arguments != expected
                || !self
                    .comparison_snapshot(functions, handlers, calls)
                    .preserves_failures(&failures, &self.declarations.adts)
            {
                // Individually removable witnesses can support one another.
                // Do not choose an arbitrary source/name-ordered winner.
                baseline.restore(functions, handlers);
                *calls = baseline_calls;
                break;
            }
        }
    }
}

// One exact doubling checkpoint bounds history independently of wave count.
// Private slots include nested callable effects. Function/handler effects and
// retained comparisons also affect the next pass. Immutable explicit ordinary
// substitutions, owner facts and annotation acceptance need no new snapshot.
struct CoupledOrbit {
    types: Vec<PrivateTypeSeed>,
    effects: Vec<Vec<String>>,
    handlers: Vec<Vec<String>>,
    comparisons: Arc<CyclicEffectArguments>,
    power: usize,
    distance: usize,
}

impl CoupledOrbit {
    fn new(
        functions: &[FunctionSignature],
        handlers: &[HandlerSignature],
        seeds: &[PrivateTypeSeed],
        calls: &ExplicitCallTypes,
    ) -> Self {
        Self {
            types: seeds
                .iter()
                .map(|seed| PrivateTypeSeed::from_signature(seed.index, &functions[seed.index]))
                .collect(),
            effects: functions.iter().map(|f| f.effects.clone()).collect(),
            handlers: handlers.iter().map(|h| h.effects.clone()).collect(),
            comparisons: calls.cyclic_effect_arguments.clone(),
            power: 1,
            distance: 0,
        }
    }

    fn restore(&self, functions: &mut [FunctionSignature], handlers: &mut [HandlerSignature]) {
        for seed in &self.types {
            seed.restore(functions);
        }
        for (function, effects) in functions.iter_mut().zip(&self.effects) {
            function.effects.clone_from(effects);
        }
        for (handler, effects) in handlers.iter_mut().zip(&self.handlers) {
            handler.effects.clone_from(effects);
        }
    }

    fn matches_effects(
        &self,
        functions: &[FunctionSignature],
        handlers: &[HandlerSignature],
    ) -> bool {
        functions
            .iter()
            .zip(&self.effects)
            .all(|(f, e)| same_effect_set(&f.effects, e))
            && handlers
                .iter()
                .zip(&self.handlers)
                .all(|(h, e)| same_effect_set(&h.effects, e))
    }

    fn observe(
        &mut self,
        functions: &[FunctionSignature],
        handlers: &[HandlerSignature],
        seeds: &[PrivateTypeSeed],
        calls: &ExplicitCallTypes,
    ) -> bool {
        self.distance += 1;
        if self.types.iter().all(|seed| seed.matches(functions))
            && self.matches_effects(functions, handlers)
            && self.comparisons == calls.cyclic_effect_arguments
        {
            return true;
        }
        if self.distance == self.power {
            let power = self.power.saturating_mul(2);
            *self = Self::new(functions, handlers, seeds, calls);
            self.power = power;
        }
        false
    }
}
