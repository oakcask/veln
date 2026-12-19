use super::*;

impl BodyReturnState {
    pub(crate) fn recheck_with_tentative_parameters(
        &mut self,
        module: &SurfaceModule,
        functions: &mut [FunctionSignature],
        adts: &AdtRegistry,
        explicit_calls: &Arc<crate::call_resolution::generic::ExplicitCallTypes>,
    ) -> bool {
        let mut allowed = self
            .awaiting_rechecks
            .intersection(&self.provisional)
            .copied()
            .filter(|&index| !functions[index].return_type.contains_unknown())
            .collect::<BTreeSet<_>>();
        let mut excluded = BTreeSet::new();
        while !allowed.is_empty() {
            let mut trial = ParameterTrial {
                state: self.clone(),
                signatures: functions.to_vec(),
                exposed: BTreeMap::new(),
            };
            let mut made_progress = false;
            let rejected = loop {
                let changed =
                    trial.infer_parameters(module, adts, explicit_calls, &allowed, &excluded);
                if changed {
                    made_progress = true;
                    trial.state.prepare_after_call_site_inference();
                    infer_private_function_body_return_types(
                        module,
                        &mut trial.signatures,
                        adts,
                        explicit_calls,
                        &mut trial.state,
                    );
                }
                let rejected = trial.invalidated(!changed);
                if !rejected.is_empty() {
                    break rejected;
                }
                if !changed {
                    if !made_progress {
                        // Another wait can keep every candidate hidden. An
                        // unchanged trial cannot wake the outer loop.
                        return false;
                    }
                    // Publish the checked returns and the parameters they were
                    // checked against together. Trial queries publish no call facts.
                    functions.clone_from_slice(&trial.signatures);
                    *self = trial.state;
                    return true;
                }
            };
            // Retry from independent evidence with fewer assumptions. One
            // refused or stalled group need not block an unrelated group.
            excluded.extend(rejected);
            let excluded_closure = return_dependent_closure(&excluded, &trial.state.dependents);
            allowed.retain(|index| !excluded_closure.contains(index));
        }
        false
    }

    pub(crate) fn recover_independent_returns(
        &mut self,
        module: &SurfaceModule,
        functions: &mut [FunctionSignature],
        adts: &AdtRegistry,
        explicit_calls: &Arc<crate::call_resolution::generic::ExplicitCallTypes>,
    ) -> bool {
        if self.awaiting_rechecks.is_empty() {
            return false;
        }
        let candidates =
            self.replay_with_hidden_candidates(module, functions, adts, explicit_calls);
        let changed = with_hidden_returns(
            candidates.keys().copied().collect(),
            functions,
            |functions| {
                infer_private_call_site_types(module, functions, adts, explicit_calls, true)
            },
        );
        if changed {
            // Only independently supplied parameters survive this retry.
            // They can unblock a candidate that could not justify itself.
            for (index, ty) in candidates {
                functions[index].return_type = ty;
                self.awaiting_rechecks.insert(index);
            }
            self.prepare_after_call_site_inference();
            infer_private_function_body_return_types(module, functions, adts, explicit_calls, self);
        }
        changed
    }

    // A caller can have an independent tail even if a discarded statement
    // reads an unresolved result. Replay with the unresolved results hidden.
    fn replay_with_hidden_candidates(
        &mut self,
        module: &SurfaceModule,
        functions: &mut [FunctionSignature],
        adts: &AdtRegistry,
        explicit_calls: &Arc<crate::call_resolution::generic::ExplicitCallTypes>,
    ) -> BTreeMap<usize, Type> {
        let mut pass = BodyReturnPass::new(module, functions, adts).unwrap();
        let mut snapshot = BodyReturnSnapshot::new(module, functions, explicit_calls, &pass.reads);
        let mut candidates = BTreeMap::new();
        while !self.awaiting_rechecks.is_empty() {
            let roots = std::mem::take(&mut self.awaiting_rechecks);
            snapshot.signatures.withheld_body_returns.extend(
                candidates
                    .keys()
                    .map(|&index: &usize| signature_key(&functions[index])),
            );
            for &index in &roots {
                self.replay.unstable.insert(index);
                let signature = &mut functions[index];
                candidates.insert(
                    index,
                    std::mem::replace(&mut signature.return_type, Type::Unknown),
                );
                snapshot.refresh(index, signature);
                snapshot
                    .signatures
                    .withheld_body_returns
                    .insert(signature_key(signature));
            }
            pass.settle_refusals(
                roots.into_iter().collect(),
                functions,
                &mut snapshot,
                &mut BTreeSet::new(),
                self,
            );
        }
        candidates
    }
}

struct ParameterTrial {
    state: BodyReturnState,
    signatures: Vec<FunctionSignature>,
    exposed: BTreeMap<usize, Type>,
}

impl ParameterTrial {
    fn infer_parameters(
        &mut self,
        module: &SurfaceModule,
        adts: &AdtRegistry,
        explicit_calls: &Arc<crate::call_resolution::generic::ExplicitCallTypes>,
        allowed: &BTreeSet<usize>,
        excluded: &BTreeSet<usize>,
    ) -> bool {
        let roots = excluded
            .iter()
            .copied()
            .chain(self.state.awaiting_rechecks.difference(allowed).copied())
            .collect();
        let hidden = return_dependent_closure(&roots, &self.state.dependents);
        // Retain the return evidence visible to each round. Hiding a result
        // later cannot undo a parameter assignment that already used it.
        for (index, signature) in self.signatures.iter().enumerate() {
            if !hidden.contains(&index) && signature.return_type != Type::Unknown {
                self.exposed
                    .entry(index)
                    .or_insert_with(|| signature.return_type.clone());
            }
        }
        with_hidden_returns(hidden, &mut self.signatures, |signatures| {
            infer_private_call_site_types(module, signatures, adts, explicit_calls, true)
        })
    }

    fn invalidated(&self, finished: bool) -> BTreeSet<usize> {
        let waiting = if finished {
            return_dependent_closure(&self.state.awaiting_rechecks, &self.state.dependents)
        } else {
            BTreeSet::new()
        };
        self.exposed
            .iter()
            .filter_map(|(&index, ty)| {
                let signature = &self.signatures[index];
                (signature.refused_divisor_return
                    || signature.return_type != *ty
                    || waiting.contains(&index))
                .then_some(index)
            })
            .collect()
    }
}
