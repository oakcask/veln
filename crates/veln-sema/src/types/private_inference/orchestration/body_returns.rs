use super::*;
use std::sync::{Arc, Mutex};

// Only the body-return pass records reads. Use the resolved terminal, so a
// shadowing binding is not a dependency and an admitted alias does not hide one.
#[derive(Clone)]
pub(in crate::types::private_inference) struct BodyReturnReads {
    omitted: Arc<BTreeMap<FunctionKey, usize>>,
    current: Arc<Mutex<BTreeSet<usize>>>,
}

impl BodyReturnReads {
    pub(in crate::types::private_inference) fn record(&self, signature: &FunctionSignature) {
        if signature.visibility == Visibility::Private
            && let Some(index) = self.omitted.get(&signature_key(signature))
        {
            self.current.lock().unwrap().insert(*index);
        }
    }

    fn finish(&self, caller: usize, dependents: &mut BTreeMap<usize, BTreeSet<usize>>) {
        for callee in std::mem::take(&mut *self.current.lock().unwrap()) {
            dependents.entry(callee).or_default().insert(caller);
        }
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
    if omitted_private_return_functions(module).next().is_none() {
        return;
    }
    let indices = functions
        .iter()
        .enumerate()
        .rev()
        .map(|(index, signature)| (signature_key(signature), index))
        .collect::<BTreeMap<_, _>>();
    let omitted = omitted_private_return_functions(module)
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
    let uses = normal_use_decls(module);
    let BodyReturnState { dependents, replay } = state;
    let mut aliases = None;
    loop {
        let unresolved = omitted
            .keys()
            .copied()
            .filter(|&index| {
                functions[index].return_type.contains_unknown() && !replay.unstable.contains(&index)
            })
            .collect::<Vec<_>>();
        if unresolved.is_empty() {
            break;
        }
        let mut signatures = signatures_by_path_with_aliases(module, functions, explicit_calls);
        signatures.body_return_reads = Some(reads.clone());
        let mut returns = returns_by_path(functions);
        let mut changes = Vec::new();
        for index in unresolved {
            let (inferred, refusal) = infer_private_function_tail_evidence(
                omitted[&index],
                &uses,
                &signatures,
                &returns,
                adts,
            );
            reads.finish(index, dependents);
            let Some(refusal_changed) =
                update_private_body_return(&mut functions[index], inferred, refusal, false)
            else {
                continue;
            };
            changes.push((index, refusal_changed));
        }
        if changes.is_empty() {
            break;
        }
        if !changes.iter().any(|&(_, refusal_changed)| refusal_changed) {
            continue;
        }
        // Settle zero-divisor changes before call-site inference can read a
        // provisional scalar result. Keep the ordinary snapshot rounds, but
        // replay newly affected bodies from a worklist instead of cloning the
        // snapshot or scanning every omitted return for each hop.
        let aliases = aliases.get_or_insert_with(|| return_aliases(&indices, &signatures));
        let mut pending = BTreeSet::new();
        for (index, refusal_changed) in changes {
            refresh_snapshot(index, functions, &mut signatures, &mut returns, aliases);
            if refusal_changed {
                pending.extend(dependents.get(&index).into_iter().flatten().copied());
            }
        }
        while let Some(index) = pending.pop_first() {
            if replay.unstable.contains(&index) {
                continue;
            }
            let (inferred, refusal) = infer_private_function_tail_evidence(
                omitted[&index],
                &uses,
                &signatures,
                &returns,
                adts,
            );
            reads.finish(index, dependents);
            if replay.update(index, &mut functions[index], inferred, refusal, dependents) {
                refresh_snapshot(index, functions, &mut signatures, &mut returns, aliases);
                pending.extend(dependents.get(&index).into_iter().flatten().copied());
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

fn refresh_snapshot(
    index: usize,
    functions: &[FunctionSignature],
    signatures: &mut FunctionSignatureMap,
    returns: &mut FunctionReturnMap,
    aliases: &BTreeMap<usize, Vec<FunctionKey>>,
) {
    let signature = &functions[index];
    let key = signature_key(signature);
    returns.insert(key.clone(), signature.return_type.clone());
    signatures.insert(key, signature.clone());
    if let Some(keys) = aliases.get(&index) {
        let terminal = Arc::new(signature.clone());
        for key in keys {
            let alias = signatures.get_mut(key).unwrap();
            alias.alias_declaration = Some(terminal.clone());
            alias.return_type = signature.return_type.clone();
            alias.refused_divisor_return = signature.refused_divisor_return;
        }
    }
}
