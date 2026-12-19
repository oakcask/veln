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
        if allowed.is_empty() {
            return false;
        }
        let Some((call_sites, slots)) = CallSitePass::new(module, functions, true) else {
            return false;
        };
        let schedule = call_sites.trial_schedule(&slots, functions);
        let mut excluded = BTreeSet::new();
        while !allowed.is_empty() {
            let mut bodies = BodyReturnPass::new(module, functions, adts).unwrap();
            let mut trial = ParameterTrial {
                state: self.clone(),
                signatures: functions.to_vec(),
                exposed: BTreeMap::new(),
                hidden: BTreeSet::new(),
                body_view: bodies.snapshot(module, functions, explicit_calls),
                call_view: call_sites.snapshot(module, functions, explicit_calls),
                slots: slots.clone(),
            };
            trial.state.prepare_after_call_site_inference();
            let result = trial.run(&call_sites, &mut bodies, &schedule, &allowed, &excluded);
            match result {
                TrialResult::Unchanged => return false,
                TrialResult::Settled => {
                    // Publish the checked returns and parameters together.
                    // Neither view can publish call facts during the trial.
                    functions.clone_from_slice(&trial.signatures);
                    *self = trial.state;
                    return true;
                }
                TrialResult::Rejected(rejected) => {
                    // Retry from independent evidence with fewer assumptions.
                    excluded.extend(rejected);
                    let closure = return_dependent_closure(&excluded, &trial.state.dependents);
                    allowed.retain(|index| !closure.contains(index));
                }
            }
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
        let mut snapshot = pass.snapshot(module, functions, explicit_calls);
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
    hidden: BTreeSet<usize>,
    body_view: SignatureSnapshot,
    call_view: SignatureSnapshot,
    slots: PrivateSlotMap,
}

enum TrialResult {
    Unchanged,
    Settled,
    Rejected(BTreeSet<usize>),
}

impl ParameterTrial {
    fn run(
        &mut self,
        call_sites: &CallSitePass<'_>,
        bodies: &mut BodyReturnPass<'_>,
        schedule: &TrialCallSiteSchedule,
        allowed: &BTreeSet<usize>,
        excluded: &BTreeSet<usize>,
    ) -> TrialResult {
        self.call_view.buffered_bodies = Some(BufferedBodies::default());
        self.update_visibility(allowed, excluded, 0..self.signatures.len());
        let mut validation = ValidationBatch::new(bodies, &self.body_view, &self.state, allowed);
        let mut made_progress = false;
        let mut ready = (0..call_sites.contributors.len()).collect();
        let mut writes = schedule.begin_trial();
        loop {
            let changes = self.infer_parameters(call_sites, bodies, schedule, ready, &mut writes);
            if changes.parameters.is_empty() {
                // The deferred candidates were already allowed, so their wait
                // flags did not affect visibility. Settle them before publication.
                bodies.run(
                    BTreeSet::new(),
                    validation.take(),
                    &mut self.signatures,
                    &mut self.body_view,
                    &mut self.state,
                    None,
                );
                let dirty = self.body_view.take_changes();
                let rejected = self.rejected_exposures(&dirty);
                return if rejected.is_empty() {
                    self.finish(made_progress)
                } else {
                    TrialResult::Rejected(rejected)
                };
            }
            made_progress = true;
            let dirty = self.recheck_after_parameters(bodies, &changes, &mut validation);
            let rejected = self.rejected_exposures(&dirty);
            if !rejected.is_empty() {
                return TrialResult::Rejected(rejected);
            }
            let changed = self.update_visibility(allowed, excluded, dirty);
            ready = schedule.wake(changed, &writes);
        }
    }

    fn finish(&self, made_progress: bool) -> TrialResult {
        let waiting =
            return_dependent_closure(&self.state.awaiting_rechecks, &self.state.dependents);
        let rejected = waiting
            .into_iter()
            .filter(|index| self.exposed.contains_key(index))
            .collect::<BTreeSet<_>>();
        if !rejected.is_empty() {
            TrialResult::Rejected(rejected)
        } else if made_progress {
            TrialResult::Settled
        } else {
            TrialResult::Unchanged
        }
    }

    fn recheck_after_parameters(
        &mut self,
        bodies: &mut BodyReturnPass<'_>,
        changes: &TrialChanges,
        validation: &mut ValidationBatch,
    ) -> BTreeSet<usize> {
        self.state.prepare_after_call_site_inference();
        let affected = changes.affected_bodies(bodies, &self.state);
        let pending = affected
            .iter()
            .copied()
            .filter(|&index| needs_body_return(index, &self.signatures, &self.state.replay))
            .collect();
        let rechecks = affected
            .intersection(&self.state.provisional)
            .copied()
            .collect();
        bodies.run(
            pending,
            rechecks,
            &mut self.signatures,
            &mut self.body_view,
            &mut self.state,
            Some(validation),
        );
        self.body_view.take_changes()
    }

    fn rejected_exposures(&self, dirty: &BTreeSet<usize>) -> BTreeSet<usize> {
        dirty
            .iter()
            .copied()
            .filter(|&index| {
                self.exposed.get(&index).is_some_and(|ty| {
                    self.signatures[index].return_type != *ty
                        || self.signatures[index].refused_divisor_return
                })
            })
            .collect()
    }

    fn infer_parameters(
        &mut self,
        call_sites: &CallSitePass<'_>,
        bodies: &mut BodyReturnPass<'_>,
        schedule: &TrialCallSiteSchedule,
        mut ready: BTreeSet<usize>,
        writes: &mut TrialWriteFrontier,
    ) -> TrialChanges {
        let mut all = TrialChanges::default();
        let adts = bodies.adts;
        while !self.slots.is_empty() && !ready.is_empty() {
            let mut settled = Vec::new();
            let mut advance = |functions: &mut [FunctionSignature],
                               call_view: &mut SignatureSnapshot,
                               slots: &mut PrivateSlotMap,
                               changed| {
                for index in changed {
                    all.parameters.insert(index);
                    let signature = &functions[index];
                    if call_sites.refresh_slots(signature, slots) {
                        settled.push(index);
                    }
                    self.body_view.refresh(index, signature);
                    if let Some(result) = advance_lexical_return(
                        index,
                        &mut functions[index],
                        slots,
                        bodies,
                        &self.body_view,
                        &mut self.state,
                        &self.hidden,
                    ) {
                        all.returns.insert(index);
                        self.body_view.refresh(index, &functions[index]);
                        self.exposed.insert(index, result);
                    }
                    call_view.refresh(
                        index,
                        &visible_signature(&functions[index], &self.hidden, index),
                    );
                }
            };
            let buffered = call_sites.collect(
                &mut self.signatures,
                &mut self.slots,
                &mut self.call_view,
                adts,
                Some(TrialCallSiteWork {
                    contributors: &ready,
                    writes,
                    advance: &mut advance,
                }),
            );
            for &index in &buffered {
                let signature = &self.signatures[index];
                if call_sites.refresh_slots(signature, &mut self.slots) {
                    settled.push(index);
                }
                self.body_view.refresh(index, signature);
                self.call_view
                    .refresh(index, &visible_signature(signature, &self.hidden, index));
            }
            all.parameters.extend(buffered);
            schedule.retire(settled, writes);
            ready = schedule.wake(self.call_view.take_changes(), writes);
        }
        all
    }

    fn update_visibility(
        &mut self,
        allowed: &BTreeSet<usize>,
        excluded: &BTreeSet<usize>,
        dirty: impl IntoIterator<Item = usize>,
    ) -> BTreeSet<usize> {
        let roots = excluded
            .iter()
            .copied()
            .chain(self.state.awaiting_rechecks.difference(allowed).copied())
            .collect();
        let hidden = return_dependent_closure(&roots, &self.state.dependents);
        let changes = dirty
            .into_iter()
            .chain(self.hidden.symmetric_difference(&hidden).copied())
            .collect::<BTreeSet<_>>();
        for index in changes {
            let signature = &self.signatures[index];
            if !hidden.contains(&index) && signature.return_type != Type::Unknown {
                self.exposed
                    .entry(index)
                    .or_insert_with(|| signature.return_type.clone());
            }
            self.call_view
                .refresh(index, &visible_signature(signature, &hidden, index));
        }
        self.hidden = hidden;
        self.call_view.take_changes()
    }
}

// A lexical chain can consume a newly known result in its next statement.
// Only independent positive results advance here; negative replay and
// provisional checks wait for the parameter sweep to finish.
fn advance_lexical_return(
    index: usize,
    signature: &mut FunctionSignature,
    slots: &PrivateSlotMap,
    bodies: &mut BodyReturnPass<'_>,
    body_view: &SignatureSnapshot,
    state: &mut BodyReturnState,
    hidden: &BTreeSet<usize>,
) -> Option<Type> {
    if hidden.contains(&index)
        || state.provisional.contains(&index)
        || signature.refused_divisor_return
        || signature.return_type != Type::Unknown
        || !bodies.omitted.contains_key(&index)
        || slots.contains_key(&signature_key(signature))
    {
        return None;
    }
    let (evidence, waits) = bodies.infer(index, body_view, state);
    if evidence.awaiting_private_return
        || waits.dividend
        || waits.parameters
        || evidence.ty.contains_unknown()
        || evidence.refusal != ValueRefusal::None
    {
        return None;
    }
    update_private_body_return(signature, evidence.ty, evidence.refusal, false)?;
    Some(signature.return_type.clone())
}

// A hidden result does not prevent independently typed arguments supplying
// parameter evidence. Retain the real result in the body-return snapshot.
fn visible_signature(
    signature: &FunctionSignature,
    hidden: &BTreeSet<usize>,
    index: usize,
) -> FunctionSignature {
    let mut signature = signature.clone();
    if hidden.contains(&index) {
        signature.return_type = Type::Unknown;
        signature.refused_divisor_return = true;
    }
    signature
}

#[derive(Default)]
struct TrialChanges {
    parameters: BTreeSet<usize>,
    returns: BTreeSet<usize>,
}

impl TrialChanges {
    fn affected_bodies(
        &self,
        bodies: &BodyReturnPass<'_>,
        state: &BodyReturnState,
    ) -> BTreeSet<usize> {
        let mut affected = BTreeSet::new();
        for &index in &self.parameters {
            if bodies.omitted.contains_key(&index) {
                affected.insert(index);
            }
            affected.extend(return_dependents(&state.parameter_dependents, index));
        }
        for &index in &self.returns {
            affected.extend(return_dependents(&state.dependents, index));
        }
        affected
    }
}
