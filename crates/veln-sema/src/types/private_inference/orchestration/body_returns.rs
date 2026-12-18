use super::*;
use std::cell::RefCell;
use std::sync::{Arc, Mutex};

// Only the body-return pass records reads. Use the resolved terminal, so a
// shadowing binding is not a dependency and an admitted alias does not hide one.
#[derive(Clone)]
pub(in crate::types::private_inference) struct BodyReturnReads {
    omitted: Arc<BTreeMap<FunctionKey, usize>>,
    current: Arc<Mutex<CurrentReads>>,
}

#[derive(Default)]
struct CurrentReads {
    callees: BTreeSet<usize>,
    awaited_explicit_argument: bool,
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

    pub(in crate::types::private_inference) fn record_awaited_explicit_argument(&self) {
        self.current.lock().unwrap().awaited_explicit_argument = true;
    }

    fn finish(&self, caller: usize, dependents: &mut BTreeMap<usize, BTreeSet<usize>>) -> bool {
        let current = std::mem::take(&mut *self.current.lock().unwrap());
        for callee in current.callees {
            dependents.entry(callee).or_default().insert(caller);
        }
        current.awaited_explicit_argument
    }
}

#[derive(Default)]
pub(crate) struct BodyReturnState {
    dependents: BTreeMap<usize, BTreeSet<usize>>,
    replay: ReturnReplay,
}

impl BodyReturnState {
    pub(crate) fn retry_with_new_call_site_types(&mut self) {
        self.replay = ReturnReplay::default();
    }
}

pub(crate) fn infer_private_function_body_return_types(
    module: &SurfaceModule,
    functions: &mut [FunctionSignature],
    adts: &AdtRegistry,
    explicit_calls: &Arc<crate::call_resolution::generic::ExplicitCallTypes>,
    state: &mut BodyReturnState,
) {
    let Some(pass) = BodyReturnPass::new(module, functions, adts) else {
        return;
    };
    let mut aliases = None;
    loop {
        let unresolved = pass.unresolved(functions, &state.replay);
        if unresolved.is_empty() && pass.provisional.borrow().is_empty() {
            break;
        }
        let mut snapshot = BodyReturnSnapshot::new(module, functions, explicit_calls, &pass.reads);
        let mut changes = pass.infer_round(unresolved, functions, &snapshot, &mut state.dependents);
        if changes.is_empty() {
            changes = pass.recheck_provisional(functions, &snapshot, state);
            if changes.is_empty() {
                break;
            }
        }
        if changes.iter().any(|&(_, refusal_changed)| refusal_changed) {
            let aliases =
                aliases.get_or_insert_with(|| return_aliases(&pass.indices, &snapshot.signatures));
            pass.settle_refusals(changes, functions, &mut snapshot, aliases, state);
        }
    }
}

struct BodyReturnPass<'a> {
    indices: BTreeMap<FunctionKey, usize>,
    omitted: BTreeMap<usize, &'a Function>,
    uses: Vec<veln_ast::UseDecl>,
    adts: &'a AdtRegistry,
    reads: BodyReturnReads,
    provisional: RefCell<BTreeSet<usize>>,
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
            indices,
            omitted,
            uses: normal_use_decls(module),
            adts,
            reads,
            provisional: Default::default(),
        })
    }

    fn unresolved(&self, functions: &[FunctionSignature], replay: &ReturnReplay) -> Vec<usize> {
        self.omitted
            .keys()
            .copied()
            .filter(|&index| {
                functions[index].return_type.contains_unknown() && !replay.unstable.contains(&index)
            })
            .collect()
    }

    fn infer(
        &self,
        index: usize,
        snapshot: &BodyReturnSnapshot,
        dependents: &mut BTreeMap<usize, BTreeSet<usize>>,
    ) -> (Type, ValueRefusal) {
        let evidence = infer_private_function_tail_evidence(
            self.omitted[&index],
            &self.uses,
            &snapshot.signatures,
            &snapshot.returns,
            self.adts,
        );
        let awaited = self.reads.finish(index, dependents);
        let mut provisional = self.provisional.borrow_mut();
        if awaited && evidence.0 != Type::Unknown {
            provisional.insert(index);
        } else {
            provisional.remove(&index);
        }
        evidence
    }

    // A scalar result can seed a circular return, but the tentative shape
    // must not survive when an awaited explicit argument resolves to a known
    // refusal. Recheck only these seeds, before call-site inference uses them.
    fn recheck_provisional(
        &self,
        functions: &mut [FunctionSignature],
        snapshot: &BodyReturnSnapshot,
        state: &mut BodyReturnState,
    ) -> Vec<(usize, bool)> {
        let provisional = std::mem::take(&mut *self.provisional.borrow_mut());
        provisional
            .into_iter()
            .filter_map(|index| {
                let (inferred, refusal) = self.infer(index, snapshot, &mut state.dependents);
                if inferred != Type::Unknown || refusal == ValueRefusal::None {
                    return None;
                }
                let signature = &mut functions[index];
                signature.return_type = Type::Unknown;
                signature.refused_divisor_return = refusal == ValueRefusal::ZeroDivisor;
                // Don't recreate a disproved seed from peers that depended on it.
                state.replay.unstable.insert(index);
                Some((index, true))
            })
            .collect()
    }

    fn infer_round(
        &self,
        unresolved: Vec<usize>,
        functions: &mut [FunctionSignature],
        snapshot: &BodyReturnSnapshot,
        dependents: &mut BTreeMap<usize, BTreeSet<usize>>,
    ) -> Vec<(usize, bool)> {
        unresolved
            .into_iter()
            .filter_map(|index| {
                let (inferred, refusal) = self.infer(index, snapshot, dependents);
                let refusal_changed =
                    update_private_body_return(&mut functions[index], inferred, refusal, false)?;
                Some((index, refusal_changed))
            })
            .collect()
    }

    // Settle divisor refusals before call-site inference can read provisional
    // results. Replay only affected bodies, patching the snapshot in place.
    fn settle_refusals(
        &self,
        changes: Vec<(usize, bool)>,
        functions: &mut [FunctionSignature],
        snapshot: &mut BodyReturnSnapshot,
        aliases: &BTreeMap<usize, Vec<FunctionKey>>,
        state: &mut BodyReturnState,
    ) {
        let BodyReturnState { dependents, replay } = state;
        let invalidated = snapshot.apply_round(changes, functions, aliases);
        let affected =
            withdraw_dependent_returns(invalidated, functions, snapshot, aliases, dependents);
        let ranks = return_replay_ranks(&affected, dependents);
        let queue_key = |index| (ranks.get(&index).copied().unwrap_or(usize::MAX), index);
        let mut pending = affected.into_iter().map(queue_key).collect::<BTreeSet<_>>();
        while let Some((_, index)) = pending.pop_first() {
            if replay.unstable.contains(&index) {
                continue;
            }
            let (inferred, refusal) = self.infer(index, snapshot, dependents);
            let had_result = functions[index].return_type != Type::Unknown;
            if replay.update(index, &mut functions[index], inferred, refusal, dependents) {
                let signature = &functions[index];
                snapshot.apply_replayed_return(index, signature, aliases);
                if had_result && signature.return_type == Type::Unknown {
                    pending.extend(
                        withdraw_dependent_returns(
                            vec![index],
                            functions,
                            snapshot,
                            aliases,
                            dependents,
                        )
                        .into_iter()
                        .map(queue_key),
                    );
                } else {
                    pending.extend(
                        dependents
                            .get(&index)
                            .into_iter()
                            .flatten()
                            .copied()
                            .map(queue_key),
                    );
                }
            }
        }
    }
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
    aliases: &BTreeMap<usize, Vec<FunctionKey>>,
    dependents: &BTreeMap<usize, BTreeSet<usize>>,
) -> BTreeSet<usize> {
    let mut pending = BTreeSet::new();
    while let Some(root) = roots.pop() {
        for &index in dependents.get(&root).into_iter().flatten() {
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
                snapshot.refresh(index, signature, aliases);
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
            dependents
                .get(index)
                .into_iter()
                .flatten()
                .filter_map(|dependent| indices.binary_search(dependent).ok())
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
}

impl BodyReturnSnapshot {
    fn new(
        module: &SurfaceModule,
        functions: &[FunctionSignature],
        explicit_calls: &Arc<crate::call_resolution::generic::ExplicitCallTypes>,
        reads: &BodyReturnReads,
    ) -> Self {
        let mut signatures = signatures_by_path_with_aliases(module, functions, explicit_calls);
        signatures.body_return_reads = Some(reads.clone());
        Self {
            signatures,
            returns: returns_by_path(functions),
        }
    }

    fn apply_round(
        &mut self,
        changes: Vec<(usize, bool)>,
        functions: &[FunctionSignature],
        aliases: &BTreeMap<usize, Vec<FunctionKey>>,
    ) -> Vec<usize> {
        let mut invalidated = Vec::new();
        for (index, refusal_changed) in changes {
            self.refresh(index, &functions[index], aliases);
            if refusal_changed {
                invalidated.push(index);
            }
        }
        invalidated
    }

    fn apply_replayed_return(
        &mut self,
        index: usize,
        signature: &FunctionSignature,
        aliases: &BTreeMap<usize, Vec<FunctionKey>>,
    ) {
        if signature.return_type != Type::Unknown {
            self.signatures
                .withheld_body_returns
                .remove(&signature_key(signature));
        }
        self.refresh(index, signature, aliases);
    }

    fn refresh(
        &mut self,
        index: usize,
        signature: &FunctionSignature,
        aliases: &BTreeMap<usize, Vec<FunctionKey>>,
    ) {
        let key = signature_key(signature);
        self.returns
            .insert(key.clone(), signature.return_type.clone());
        self.signatures.insert(key, signature.clone());
        if let Some(keys) = aliases.get(&index) {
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
    pending.extend(dependents.get(&index).into_iter().flatten().copied());
    while let Some(next) = pending.pop() {
        if next == index {
            return true;
        }
        if seen.insert(next) {
            pending.extend(dependents.get(&next).into_iter().flatten().copied());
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
