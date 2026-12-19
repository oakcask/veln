use super::*;
use std::sync::{Arc, Mutex};

// Only the body-return pass records reads. Use the resolved terminal, so a
// shadowing binding is not a dependency and an admitted alias does not hide one.
#[derive(Clone)]
pub(in crate::types::private_inference) struct BodyReturnReads {
    omitted: Arc<BTreeMap<FunctionKey, usize>>,
    current: Arc<Mutex<ReturnReads>>,
}

#[derive(Default)]
struct ReturnReads {
    callees: BTreeSet<usize>,
    awaiting_dividend: bool,
}

impl BodyReturnReads {
    pub(in crate::types::private_inference) fn record(&self, signature: &FunctionSignature) {
        if signature.visibility == Visibility::Private
            && let Some(index) = self.omitted.get(&signature_key(signature))
        {
            self.current.lock().unwrap().callees.insert(*index);
        }
    }

    pub(in crate::types::private_inference) fn is_pending(
        &self,
        signature: &FunctionSignature,
    ) -> bool {
        signature.return_type == Type::Unknown
            && self.omitted.contains_key(&signature_key(signature))
    }

    pub(in crate::types::private_inference) fn wait_for_dividend(&self) {
        self.current.lock().unwrap().awaiting_dividend = true;
    }

    fn finish(&self, caller: usize, dependents: &mut BTreeMap<usize, BTreeSet<usize>>) -> bool {
        let current = std::mem::take(&mut *self.current.lock().unwrap());
        // Retain reads that may still justify an earlier partial result.
        // Replay can temporarily hide a formerly visible read. Keep observed
        // edges so that withholding one result cannot sever its invalidation path.
        for callee in current.callees {
            dependents.entry(callee).or_default().insert(caller);
        }
        current.awaiting_dividend
    }
}

#[derive(Default)]
pub(crate) struct BodyReturnState {
    dependents: BTreeMap<usize, BTreeSet<usize>>,
    replay: ReturnReplay,
    // A later call-site pass can solve parameters needed by a provisional
    // body's evaluation. Keep the candidates available to that recheck.
    provisional: BTreeSet<usize>,
    // The return-only fixed point could not settle these divisor checks.
    awaiting_dividends: BTreeSet<usize>,
}

impl BodyReturnState {
    pub(crate) fn with_settled_returns(
        &self,
        functions: &mut [FunctionSignature],
        infer_call_sites: impl FnOnce(&mut [FunctionSignature]) -> bool,
    ) -> (bool, bool) {
        // Body rechecking may read a candidate, but neither it nor a result
        // derived from it can constrain omitted slots at call sites yet.
        // Reuse the signature guard only in this view. Independent call
        // arguments can still infer parameters without certifying a result.
        let affected = return_dependent_closure(&self.awaiting_dividends, &self.dependents);
        let hidden = affected
            .into_iter()
            .map(|index| {
                let signature = &mut functions[index];
                (
                    index,
                    std::mem::replace(&mut signature.return_type, Type::Unknown),
                    std::mem::replace(&mut signature.refused_divisor_return, true),
                )
            })
            .collect::<Vec<_>>();
        let changed = infer_call_sites(functions);
        let had_hidden = !hidden.is_empty();
        for (index, ty, refused) in hidden {
            functions[index].return_type = ty;
            functions[index].refused_divisor_return = refused;
        }
        (changed, had_hidden)
    }

    pub(crate) fn discard_unsettled_returns(
        &mut self,
        module: &SurfaceModule,
        functions: &mut [FunctionSignature],
        adts: &AdtRegistry,
        explicit_calls: &Arc<crate::call_resolution::generic::ExplicitCallTypes>,
    ) {
        let roots = std::mem::take(&mut self.awaiting_dividends)
            .into_iter()
            .collect::<Vec<_>>();
        if roots.is_empty() {
            return;
        }
        let mut pass = BodyReturnPass::new(module, functions, adts).unwrap();
        let mut snapshot = BodyReturnSnapshot::new(module, functions, explicit_calls, &pass.reads);
        for &index in &roots {
            self.replay.unstable.insert(index);
            let signature = &mut functions[index];
            signature.return_type = Type::Unknown;
            snapshot.refresh(index, signature);
            snapshot
                .signatures
                .withheld_body_returns
                .insert(signature_key(signature));
        }
        // Keep independent tails in callers that no longer see a tentative
        // result. An unresolved divisor is not a proven zero-divisor error.
        pass.settle_refusals(roots, functions, &mut snapshot, &mut BTreeSet::new(), self);
    }

    fn record_dividend_wait(
        &mut self,
        index: usize,
        evidence: &PrivateTailEvidence,
        awaiting_dividend: bool,
    ) {
        // An independent non-provisional tail need not wait for an unrelated
        // statement. An unresolved tail also cannot accept caller context
        // before we know whether its divisor can be admitted.
        if awaiting_dividend
            && evidence.refusal != ValueRefusal::ZeroDivisor
            && (evidence.ty == Type::Unknown || self.provisional.contains(&index))
        {
            self.awaiting_dividends.insert(index);
        } else {
            self.awaiting_dividends.remove(&index);
        }
    }

    pub(crate) fn prepare_after_call_site_inference(&mut self, types_changed: bool) {
        if types_changed {
            self.replay = ReturnReplay::default();
        } else {
            // Both the candidate checks and any exclusions remain valid on
            // the unchanged signature snapshot.
            self.provisional.clear();
        }
    }

    fn apply_replayed_evidence(
        &mut self,
        index: usize,
        evidence: PrivateTailEvidence,
        functions: &mut [FunctionSignature],
        snapshot: &mut BodyReturnSnapshot,
        pending: &mut BTreeSet<(usize, usize)>,
        queue_key: impl Fn(usize) -> (usize, usize),
    ) {
        let candidate = evidence.awaiting_private_return && evidence.ty != Type::Unknown;
        let had_result = functions[index].return_type != Type::Unknown;
        if !self.replay.update(
            index,
            &mut functions[index],
            evidence.ty,
            evidence.refusal,
            &self.dependents,
        ) {
            return;
        }
        let signature = &functions[index];
        if candidate && signature.return_type != Type::Unknown {
            self.provisional.insert(index);
        }
        snapshot.apply_replayed_return(index, signature);
        if had_result && signature.return_type == Type::Unknown {
            pending.extend(
                withdraw_dependent_returns(vec![index], functions, snapshot, &self.dependents)
                    .into_iter()
                    .map(queue_key),
            );
        } else {
            pending.extend(return_dependents(&self.dependents, index).map(queue_key));
        }
    }
}

pub(crate) fn infer_private_function_body_return_types(
    module: &SurfaceModule,
    functions: &mut [FunctionSignature],
    adts: &AdtRegistry,
    explicit_calls: &Arc<crate::call_resolution::generic::ExplicitCallTypes>,
    state: &mut BodyReturnState,
) {
    let Some(mut pass) = BodyReturnPass::new(module, functions, adts) else {
        return;
    };
    let mut pending = pass
        .omitted
        .keys()
        .copied()
        .filter(|&index| needs_body_return(index, functions, &state.replay))
        .collect::<BTreeSet<_>>();
    if pending.is_empty() && state.provisional.is_empty() {
        return;
    }
    let mut snapshot = BodyReturnSnapshot::new(module, functions, explicit_calls, &pass.reads);
    loop {
        // Preserve round semantics for positive inference without scanning all
        // unresolved bodies. Publish changes together, then wake only callers
        // that have read a changed return.
        let mut changes =
            pass.infer_round(std::mem::take(&mut pending), functions, &snapshot, state);
        if changes.is_empty() {
            changes = pass.recheck_provisional_divisor_refusals(functions, &snapshot, state);
            if changes.is_empty() {
                break;
            }
        }
        let mut invalidated = Vec::new();
        for (index, refusal_changed) in changes {
            snapshot.refresh(index, &functions[index]);
            pending.extend(return_dependents(&state.dependents, index));
            if refusal_changed {
                invalidated.push(index);
            }
        }
        if !invalidated.is_empty() {
            pass.settle_refusals(invalidated, functions, &mut snapshot, &mut pending, state);
        }
        pending.retain(|&index| needs_body_return(index, functions, &state.replay));
    }
}

fn needs_body_return(index: usize, functions: &[FunctionSignature], replay: &ReturnReplay) -> bool {
    functions[index].return_type.contains_unknown() && !replay.unstable.contains(&index)
}

struct BodyReturnPass<'a> {
    omitted: BTreeMap<usize, &'a Function>,
    uses: Vec<veln_ast::UseDecl>,
    adts: &'a AdtRegistry,
    reads: BodyReturnReads,
}

impl<'a> BodyReturnPass<'a> {
    fn new(
        module: &'a SurfaceModule,
        functions: &[FunctionSignature],
        adts: &'a AdtRegistry,
    ) -> Option<Self> {
        let mut declarations = omitted_private_return_functions(module).peekable();
        declarations.peek()?;
        let indices = functions
            .iter()
            .enumerate()
            .rev()
            .map(|(index, signature)| (signature_key(signature), index))
            .collect::<BTreeMap<_, _>>();
        let omitted = declarations
            .filter_map(|function| {
                let key = private_function_key(function)?;
                Some((*indices.get(&key)?, function))
            })
            .collect::<BTreeMap<_, _>>();
        let reads = BodyReturnReads {
            omitted: Arc::new(
                omitted
                    .keys()
                    .map(|&index| (signature_key(&functions[index]), index))
                    .collect(),
            ),
            current: Default::default(),
        };
        Some(Self {
            omitted,
            uses: normal_use_decls(module),
            adts,
            reads,
        })
    }

    fn infer(
        &mut self,
        index: usize,
        snapshot: &BodyReturnSnapshot,
        dependents: &mut BTreeMap<usize, BTreeSet<usize>>,
    ) -> (PrivateTailEvidence, bool) {
        let evidence = infer_private_function_tail_evidence(
            self.omitted[&index],
            &self.uses,
            &snapshot.signatures,
            &snapshot.returns,
            self.adts,
        );
        let awaiting_dividend = self.reads.finish(index, dependents);
        (evidence, awaiting_dividend)
    }

    // Keep the provenance of an installed candidate across replay. A new
    // scan can resolve its tail type but refuse evaluation elsewhere in the
    // body (such as a defer that originally waited on another omitted result).
    fn validate_candidate(
        index: usize,
        evidence: &mut PrivateTailEvidence,
        provisional: &mut BTreeSet<usize>,
        replay: &mut ReturnReplay,
    ) {
        if evidence.prerequisites.refused_prefix()
            && (evidence.prerequisites.waits_for_return() || provisional.contains(&index))
        {
            // Rechecking with newly inferred parameters must not turn a
            // refused recursive read into an independent tail witness.
            provisional.insert(index);
            evidence.ty = Type::Unknown;
            evidence.refusal = ValueRefusal::ZeroDivisor;
            replay.unstable.insert(index);
        }
    }

    // A scalar result can seed a circular return while one of its inputs
    // still waits. Withdraw that seed only if settling the wait reveals that
    // the selected result depends on a refused divisor. Leave ordinary type
    // recovery unchanged, including mismatches reported through callers.
    fn recheck_provisional_divisor_refusals(
        &mut self,
        functions: &mut [FunctionSignature],
        snapshot: &BodyReturnSnapshot,
        state: &mut BodyReturnState,
    ) -> Vec<(usize, bool)> {
        let candidates = state.provisional.iter().copied().collect::<Vec<_>>();
        candidates
            .into_iter()
            .filter_map(|index| {
                if state.replay.unstable.contains(&index) {
                    state.awaiting_dividends.remove(&index);
                    return None;
                }
                let (mut evidence, awaiting_dividend) =
                    self.infer(index, snapshot, &mut state.dependents);
                Self::validate_candidate(
                    index,
                    &mut evidence,
                    &mut state.provisional,
                    &mut state.replay,
                );
                state.record_dividend_wait(index, &evidence, awaiting_dividend);
                if evidence.refusal != ValueRefusal::ZeroDivisor {
                    return None;
                }
                let signature = &mut functions[index];
                signature.return_type = Type::Unknown;
                signature.refused_divisor_return = true;
                // Don't recreate a disproved seed from peers that depended on it.
                state.replay.unstable.insert(index);
                Some((index, true))
            })
            .collect()
    }

    fn infer_round(
        &mut self,
        pending: BTreeSet<usize>,
        functions: &mut [FunctionSignature],
        snapshot: &BodyReturnSnapshot,
        state: &mut BodyReturnState,
    ) -> Vec<(usize, bool)> {
        pending
            .into_iter()
            .filter_map(|index| {
                let (mut evidence, awaiting_dividend) =
                    self.infer(index, snapshot, &mut state.dependents);
                Self::validate_candidate(
                    index,
                    &mut evidence,
                    &mut state.provisional,
                    &mut state.replay,
                );
                let provisional = evidence.awaiting_private_return && evidence.ty != Type::Unknown;
                if provisional {
                    state.provisional.insert(index);
                }
                state.record_dividend_wait(index, &evidence, awaiting_dividend);
                let refusal_changed = update_private_body_return(
                    &mut functions[index],
                    evidence.ty,
                    evidence.refusal,
                    false,
                )?;
                Some((index, refusal_changed))
            })
            .collect()
    }

    // Settle divisor refusals before call-site inference can read provisional
    // results. Replay only affected bodies, patching the snapshot in place.
    fn settle_refusals(
        &mut self,
        invalidated: Vec<usize>,
        functions: &mut [FunctionSignature],
        snapshot: &mut BodyReturnSnapshot,
        ready: &mut BTreeSet<usize>,
        state: &mut BodyReturnState,
    ) {
        let affected =
            withdraw_dependent_returns(invalidated, functions, snapshot, &state.dependents);
        let ranks = return_replay_ranks(&affected, &state.dependents);
        let queue_key = |index| (ranks.get(&index).copied().unwrap_or(usize::MAX), index);
        let mut pending = affected.into_iter().map(queue_key).collect::<BTreeSet<_>>();
        let mut replacements = BTreeMap::new();
        // A temporarily hidden arm can appear to leave an independent seed
        // until a refusal reaches that arm. Settle refusals and recheck their
        // callers within a component before restoring a withheld result.
        loop {
            let (key, evidence) = if let Some(&key) = pending.first()
                && replacements
                    .first_key_value()
                    .is_none_or(|(&(rank, _), _)| key.0 <= rank)
            {
                let (_, index) = pending.pop_first().unwrap();
                // A dependency changed since this replacement was checked.
                replacements.remove(&key);
                if state.replay.unstable.contains(&index) {
                    continue;
                }
                let (mut evidence, awaiting_dividend) =
                    self.infer(index, snapshot, &mut state.dependents);
                Self::validate_candidate(
                    index,
                    &mut evidence,
                    &mut state.provisional,
                    &mut state.replay,
                );
                state.record_dividend_wait(index, &evidence, awaiting_dividend);
                if evidence.ty != Type::Unknown {
                    replacements.insert(key, evidence);
                    continue;
                }
                (key, evidence)
            } else if let Some(replacement) = replacements.pop_first() {
                replacement
            } else {
                break;
            };
            state.apply_replayed_evidence(
                key.1,
                evidence,
                functions,
                snapshot,
                &mut pending,
                queue_key,
            );
        }
        self.wake_waiting_callers(functions, snapshot, ready, &state.dependents);
    }

    fn wake_waiting_callers(
        &self,
        functions: &[FunctionSignature],
        snapshot: &mut BodyReturnSnapshot,
        ready: &mut BTreeSet<usize>,
        dependents: &BTreeMap<usize, BTreeSet<usize>>,
    ) {
        // A caller that saw a withheld result may now see a normal wait.
        // Clearing withholding has no effect if the result is still refused.
        for key in std::mem::take(&mut snapshot.signatures.withheld_body_returns) {
            let index = self.reads.omitted[&key];
            if !functions[index].refused_divisor_return {
                ready.extend(return_dependents(dependents, index));
            }
        }
    }
}

fn return_dependents(
    dependents: &BTreeMap<usize, BTreeSet<usize>>,
    index: usize,
) -> impl Iterator<Item = usize> + '_ {
    dependents
        .get(&index)
        .into_iter()
        .flatten()
        .copied()
        .inspect(|_| {
            #[cfg(test)]
            private_inference_counters::record_body_return_dependent_edge();
        })
}

fn return_dependent_closure(
    roots: &BTreeSet<usize>,
    dependents: &BTreeMap<usize, BTreeSet<usize>>,
) -> BTreeSet<usize> {
    let mut affected = BTreeSet::new();
    let mut pending = roots.iter().copied().collect::<Vec<_>>();
    while let Some(index) = pending.pop() {
        if affected.insert(index) {
            pending.extend(return_dependents(dependents, index));
        }
    }
    affected
}

// Withdraw the affected provisional evidence before reading any body. A cycle
// may otherwise re-establish the same type from its own old result even after
// losing its only seed. Keep refusal flags: they record why an unknown result
// is not a contextual hole. Replay can clear them using new independent
// evidence. Declarations outside the reverse dependency closure stay intact.
fn withdraw_dependent_returns(
    mut roots: Vec<usize>,
    functions: &mut [FunctionSignature],
    snapshot: &mut BodyReturnSnapshot,
    dependents: &BTreeMap<usize, BTreeSet<usize>>,
) -> BTreeSet<usize> {
    let mut pending = BTreeSet::new();
    while let Some(root) = roots.pop() {
        for index in return_dependents(dependents, root) {
            if !pending.insert(index) {
                continue;
            }
            roots.push(index);
            let signature = &mut functions[index];
            snapshot
                .signatures
                .withheld_body_returns
                .insert(signature_key(signature));
            if signature.return_type != Type::Unknown {
                signature.return_type = Type::Unknown;
                snapshot.refresh(index, signature);
            }
        }
    }
    pending
}

// Process dependencies before callers. With a reverse-ordered chain of
// declarations, source order could repeatedly rebuild then withdraw the same
// suffix. Iterate within recursive components using the replay work queue.
fn return_replay_ranks(
    affected: &BTreeSet<usize>,
    dependents: &BTreeMap<usize, BTreeSet<usize>>,
) -> BTreeMap<usize, usize> {
    let indices = affected.iter().copied().collect::<Vec<_>>();
    let edges = indices
        .iter()
        .map(|index| {
            return_dependents(dependents, *index)
                .filter_map(|dependent| indices.binary_search(&dependent).ok())
                .collect()
        })
        .collect::<Vec<_>>();
    crate::graph::strongly_connected_index_components(&edges)
        .into_iter()
        .enumerate()
        .flat_map(|(rank, component)| component.into_iter().map(move |i| (i, rank)))
        .map(|(i, rank)| (indices[i], rank))
        .collect()
}

struct BodyReturnSnapshot {
    signatures: FunctionSignatureMap,
    returns: FunctionReturnMap,
    aliases: BTreeMap<usize, Vec<FunctionKey>>,
}

impl BodyReturnSnapshot {
    fn new(
        module: &SurfaceModule,
        functions: &[FunctionSignature],
        explicit_calls: &Arc<crate::call_resolution::generic::ExplicitCallTypes>,
        reads: &BodyReturnReads,
    ) -> Self {
        #[cfg(test)]
        private_inference_counters::record_body_return_snapshot(functions.len());

        let mut signatures = signatures_by_path_with_aliases(module, functions, explicit_calls);
        let aliases = return_aliases(&reads.omitted, &signatures);
        signatures.body_return_reads = Some(reads.clone());
        Self {
            signatures,
            returns: returns_by_path(functions),
            aliases,
        }
    }

    fn apply_replayed_return(&mut self, index: usize, signature: &FunctionSignature) {
        if signature.return_type != Type::Unknown {
            self.signatures
                .withheld_body_returns
                .remove(&signature_key(signature));
        }
        self.refresh(index, signature);
    }

    fn refresh(&mut self, index: usize, signature: &FunctionSignature) {
        let key = signature_key(signature);
        self.returns
            .insert(key.clone(), signature.return_type.clone());
        self.signatures.insert(key, signature.clone());
        if let Some(keys) = self.aliases.get(&index) {
            let terminal = Arc::new(signature.clone());
            for key in keys {
                let alias = self.signatures.get_mut(key).unwrap();
                alias.alias_declaration = Some(terminal.clone());
                alias.return_type = signature.return_type.clone();
                alias.refused_divisor_return = signature.refused_divisor_return;
            }
        }
    }
}

#[derive(Default)]
struct ReturnReplay {
    states: BTreeMap<usize, Vec<(Type, bool)>>,
    unstable: BTreeSet<usize>,
}

impl ReturnReplay {
    fn update(
        &mut self,
        index: usize,
        signature: &mut FunctionSignature,
        inferred: Type,
        refusal: ValueRefusal,
        dependents: &BTreeMap<usize, BTreeSet<usize>>,
    ) -> bool {
        let previous = (
            signature.return_type.clone(),
            signature.refused_divisor_return,
        );
        if update_private_body_return(signature, inferred, refusal, true).is_none() {
            return false;
        }
        let states = self.states.entry(index).or_default();
        states.push(previous);
        let next = (
            signature.return_type.clone(),
            signature.refused_divisor_return,
        );
        if states.contains(&next) && has_return_cycle(index, dependents) {
            // A recursive body can switch its selected branch when a peer's
            // result is withdrawn. An oscillating result is not a type witness.
            // Keep it unresolved on this parameter snapshot; later inference
            // passes can still retry with independent parameter evidence.
            self.unstable.insert(index);
            signature.return_type = Type::Unknown;
            signature.refused_divisor_return = states.iter().any(|(_, refused)| *refused);
        }
        true
    }
}

fn has_return_cycle(index: usize, dependents: &BTreeMap<usize, BTreeSet<usize>>) -> bool {
    let mut seen = BTreeSet::new();
    let mut pending = Vec::new();
    pending.extend(return_dependents(dependents, index));
    while let Some(next) = pending.pop() {
        if next == index {
            return true;
        }
        if seen.insert(next) {
            pending.extend(return_dependents(dependents, next));
        }
    }
    false
}

fn update_private_body_return(
    signature: &mut FunctionSignature,
    inferred: Type,
    refusal: ValueRefusal,
    revalidate: bool,
) -> Option<bool> {
    let refused = refusal == ValueRefusal::ZeroDivisor;
    let refusal_changed = signature.refused_divisor_return != refused;
    signature.refused_divisor_return = refused;
    if refused {
        let had_result = signature.return_type != Type::Unknown;
        signature.return_type = Type::Unknown;
        return (refusal_changed || had_result).then_some(refusal_changed);
    }
    // A surviving branch may provide only a partial type. Do not preserve
    // a concrete argument formerly supplied by a now-refused branch.
    if (!revalidate && (inferred == Type::Unknown || !signature.return_type.contains_unknown()))
        || signature.return_type == inferred
        || inferred_type_contains(&inferred, &signature.return_type)
        || private_signature_contribution_has_foreign_type_parameter(
            &inferred,
            &signature.type_parameters,
        )
    {
        return refusal_changed.then_some(true);
    }
    signature.return_type = inferred;
    Some(refusal_changed)
}

fn signature_key(signature: &FunctionSignature) -> FunctionKey {
    (
        signature.package_name.clone(),
        signature.module_name.clone(),
        signature.name.clone(),
    )
}

fn return_aliases(
    indices: &BTreeMap<FunctionKey, usize>,
    signatures: &FunctionSignatureMap,
) -> BTreeMap<usize, Vec<FunctionKey>> {
    let mut aliases = BTreeMap::<_, Vec<_>>::new();
    for (key, signature) in signatures.iter() {
        if let Some(terminal) = &signature.alias_declaration
            && let Some(index) = indices.get(&signature_key(terminal))
        {
            aliases.entry(*index).or_default().push(key.clone());
        }
    }
    aliases
}
