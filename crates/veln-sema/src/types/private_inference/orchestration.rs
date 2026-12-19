use super::*;
use crate::types::call_query_facts::same_callable_shape;
pub(super) use body_returns::BodyReturnReads;

mod body_returns;
pub(crate) use body_returns::{BodyReturnState, infer_private_function_body_return_types};

// An unresolved ordinary shape may not contain itself at a deeper position.
// Callable effects are a separate snapshot: cycling through owners with
// different effects must not disguise the same recursive result equation.
// This guards structural growth, not assignability or comparison evidence.
fn inferred_type_contains(inferred: &Type, current: &Type) -> bool {
    if current == &Type::Unknown {
        return false;
    }
    match inferred {
        Type::InferenceSlot(_) | Type::RecoverySlot(_) => false,
        Type::Unknown => false,
        Type::Named { args, .. } | Type::VariantRefinement { args, .. } => args
            .iter()
            .any(|arg| same_callable_shape(arg, current) || inferred_type_contains(arg, current)),
        Type::Record(fields) => fields
            .iter()
            .any(|(_, ty)| same_callable_shape(ty, current) || inferred_type_contains(ty, current)),
        Type::Function {
            params,
            variadic,
            return_type,
            ..
        } => params
            .iter()
            .chain(variadic.iter().map(Box::as_ref))
            .chain(std::iter::once(return_type.as_ref()))
            .any(|ty| same_callable_shape(ty, current) || inferred_type_contains(ty, current)),
    }
}

mod call_site_schedule;
use call_site_schedule::{TrialCallSiteSchedule, TrialWriteFrontier};
mod signature_snapshot;
pub(super) use signature_snapshot::SignatureSnapshot;

pub(crate) fn infer_private_function_call_site_signature_types(
    module: &SurfaceModule,
    functions: &mut [FunctionSignature],
    adts: &AdtRegistry,
    explicit_calls: &std::sync::Arc<crate::call_resolution::generic::ExplicitCallTypes>,
) -> bool {
    infer_private_call_site_types(module, functions, adts, explicit_calls, false)
}

fn infer_private_call_site_types(
    module: &SurfaceModule,
    functions: &mut [FunctionSignature],
    adts: &AdtRegistry,
    explicit_calls: &std::sync::Arc<crate::call_resolution::generic::ExplicitCallTypes>,
    parameters_only: bool,
) -> bool {
    let Some((pass, mut slots)) = CallSitePass::new(module, functions, parameters_only) else {
        return false;
    };
    let mut snapshot = pass.snapshot(module, functions, explicit_calls);
    let mut changed_any = false;
    while !slots.is_empty() {
        let changed = pass.collect(functions, &mut slots, &mut snapshot, adts, None);
        if changed.is_empty() {
            break;
        }
        changed_any = true;
        for index in changed {
            let signature = &functions[index];
            pass.refresh_slots(signature, &mut slots);
            snapshot.refresh(index, signature);
        }
    }
    changed_any
}

struct TrialCallSiteWork<'a> {
    contributors: &'a BTreeSet<usize>,
    writes: &'a TrialWriteFrontier,
    advance: &'a mut AdvanceCallSites<'a>,
}

struct CallSitePass<'a> {
    uses: Vec<UseDecl>,
    function_by_path: FunctionAstMap<'a>,
    indices: BTreeMap<FunctionKey, usize>,
    contributors: Vec<&'a Function>,
}

impl<'a> CallSitePass<'a> {
    fn new(
        module: &'a SurfaceModule,
        functions: &[FunctionSignature],
        parameters_only: bool,
    ) -> Option<(Self, PrivateSlotMap)> {
        let mut slots = omitted_private_slots_that_can_change(module, functions);
        if parameters_only {
            // A trial must establish return evidence from bodies, not from
            // call-site expectations that assume the trial already passed.
            slots.retain(|_, (params, result)| {
                *result = false;
                params.iter().any(|omitted| *omitted)
            });
        }
        if slots.is_empty() {
            return None;
        }
        let function_by_path = function_ast_map(module);
        let private_references = private_reference_map(
            module,
            &function_by_path,
            &modules_with_private_slot_omissions(&slots),
            &slots.keys().cloned().collect(),
        );
        let contributors =
            private_call_site_constraint_contributors(module, &slots, &private_references);
        Some((
            Self {
                uses: normal_use_decls(module),
                indices: signature_indices(functions),
                contributors: module
                    .functions
                    .iter()
                    .filter(|function| {
                        function_key(function).is_some_and(|key| contributors.contains(&key))
                    })
                    .collect(),
                function_by_path,
            },
            slots,
        ))
    }

    fn snapshot(
        &self,
        module: &SurfaceModule,
        functions: &[FunctionSignature],
        explicit_calls: &std::sync::Arc<crate::call_resolution::generic::ExplicitCallTypes>,
    ) -> SignatureSnapshot {
        #[cfg(test)]
        private_inference_counters::record_call_site_snapshot(functions.len());
        SignatureSnapshot::new(module, functions, explicit_calls)
    }

    fn collect(
        &self,
        functions: &mut [FunctionSignature],
        slots: &mut PrivateSlotMap,
        snapshot: &mut SignatureSnapshot,
        adts: &AdtRegistry,
        mut trial: Option<TrialCallSiteWork<'_>>,
    ) -> BTreeSet<usize> {
        let mut changed = BTreeSet::new();
        let work: Box<dyn Iterator<Item = usize>> = match &trial {
            Some(trial) => Box::new(trial.contributors.iter().copied()),
            None => Box::new(0..self.contributors.len()),
        };
        for index in work {
            let function = self.contributors[index];
            let mut local_changes = BTreeSet::new();
            let lexical = trial
                .as_ref()
                .is_some_and(|trial| trial.writes.is_lexical(index));
            let buffered_contributor = (trial.is_some() && !lexical).then_some(index);
            let mut advance_local = |functions: &mut [FunctionSignature],
                                     snapshot: &mut SignatureSnapshot,
                                     slots: &mut PrivateSlotMap,
                                     changed| {
                if let Some(trial) = &mut trial {
                    (trial.advance)(functions, snapshot, slots, changed);
                }
            };
            let mut context = PrivateCallSiteConstraintContext {
                uses: &self.uses,
                function_by_path: &self.function_by_path,
                omitted_private_slots: slots,
                indices: &self.indices,
                snapshot,
                functions,
                adts,
                changed: if lexical {
                    &mut local_changes
                } else {
                    &mut changed
                },
                advance: lexical.then_some(&mut advance_local),
                buffered_contributor,
                undo: None,
            };
            collect_private_call_site_constraints(function, &mut context);
            changed.extend(local_changes);
        }
        changed
    }

    fn refresh_slots(&self, signature: &FunctionSignature, slots: &mut PrivateSlotMap) -> bool {
        let key = signature_key(signature);
        if let Some((params, result)) = slots.get_mut(&key) {
            let function = self.function_by_path[&key];
            for (position, omitted) in params.iter_mut().enumerate() {
                *omitted &= parameter_type_unresolved(function, signature, position);
            }
            *result &= return_type_can_change(signature);
            if !*result && !params.iter().any(|omitted| *omitted) {
                slots.remove(&key);
                return true;
            }
        }
        false
    }
}

fn signature_indices(functions: &[FunctionSignature]) -> BTreeMap<FunctionKey, usize> {
    functions
        .iter()
        .enumerate()
        .rev()
        .map(|(index, signature)| (signature_key(signature), index))
        .collect()
}

fn signature_key(signature: &FunctionSignature) -> FunctionKey {
    (
        signature.package_name.clone(),
        signature.module_name.clone(),
        signature.name.clone(),
    )
}

fn parameter_type_unresolved(
    function: &Function,
    signature: &FunctionSignature,
    index: usize,
) -> bool {
    if function.params[index].is_variadic {
        signature
            .variadic
            .as_ref()
            .is_some_and(Type::contains_unknown)
    } else {
        signature
            .params
            .get(index)
            .is_some_and(Type::contains_unknown)
    }
}

fn return_type_can_change(signature: &FunctionSignature) -> bool {
    signature.return_type.contains_unknown()
        || matches!(signature.return_type, Type::VariantRefinement { .. })
}

pub(crate) fn function_key(function: &Function) -> Option<FunctionKey> {
    Some((
        function.package_name.clone(),
        function.module_name.clone(),
        function.name.clone()?,
    ))
}

pub(crate) fn private_function_key(function: &Function) -> Option<FunctionKey> {
    Some((
        function.package_name.clone(),
        function.module_name.clone(),
        function.name.clone()?,
    ))
}

fn signature_for_key<'a>(
    functions: &'a [FunctionSignature],
    indices: &BTreeMap<FunctionKey, usize>,
    key: &FunctionKey,
) -> Option<&'a FunctionSignature> {
    #[cfg(test)]
    private_inference_counters::record_signature_lookup_step();
    Some(&functions[*indices.get(key)?])
}

pub(crate) fn omitted_private_slots_that_can_change(
    module: &SurfaceModule,
    functions: &[FunctionSignature],
) -> PrivateSlotMap {
    let mut eligible = module
        .functions
        .iter()
        .filter(|function| {
            function.kind == FunctionKind::Function
                && function.visibility == Visibility::Private
                && function.type_binders.is_empty()
                && function.name.is_some()
                && (function.return_type.is_none()
                    || function.params.iter().any(parameter_annotation_is_omitted))
        })
        .peekable();
    if eligible.peek().is_none() {
        return BTreeMap::new();
    }
    let indices = signature_indices(functions);
    eligible
        .filter_map(|function| {
            let key = private_function_key(function)?;
            let signature = signature_for_key(functions, &indices, &key)?;
            let omitted_params = function
                .params
                .iter()
                .enumerate()
                .map(|(index, param)| {
                    parameter_annotation_is_omitted(param)
                        && parameter_type_unresolved(function, signature, index)
                })
                .collect::<Vec<_>>();
            let omitted_return =
                function.return_type.is_none() && return_type_can_change(signature);
            (omitted_params.iter().any(|omitted| *omitted) || omitted_return)
                .then_some((key, (omitted_params, omitted_return)))
        })
        .collect()
}

pub(crate) fn modules_with_private_slot_omissions(
    omitted_private_slots: &PrivateSlotMap,
) -> BTreeSet<(Option<String>, Option<String>)> {
    modules_with_private_omissions(omitted_private_slots.keys())
}

pub(crate) fn modules_with_private_return_omissions(
    omitted_private_returns: &BTreeSet<FunctionKey>,
) -> BTreeSet<(Option<String>, Option<String>)> {
    modules_with_private_omissions(omitted_private_returns.iter())
}

fn modules_with_private_omissions<'a>(
    keys: impl IntoIterator<Item = &'a FunctionKey>,
) -> BTreeSet<(Option<String>, Option<String>)> {
    keys.into_iter()
        .map(|key| (key.0.clone(), key.1.clone()))
        .collect()
}

pub(crate) fn omitted_private_returns_requiring_prelude_pass(
    module: &SurfaceModule,
    functions: &[FunctionSignature],
    uses: &[UseDecl],
    adts: &AdtRegistry,
) -> BTreeSet<FunctionKey> {
    let mut omitted = omitted_private_return_functions(module).peekable();
    if omitted.peek().is_none() {
        return BTreeSet::new();
    }
    let indices = signature_indices(functions);
    omitted
        .filter_map(|function| {
            let key = private_function_key(function)?;
            let signature = signature_for_key(functions, &indices, &key)?;
            (!signature.refused_divisor_return
                && (signature.return_type.contains_unknown()
                    || private_tail_can_use_expected(function, &signature.return_type, uses, adts)))
            .then_some(key)
        })
        .collect()
}

pub(crate) fn omitted_private_return_functions(
    module: &SurfaceModule,
) -> impl Iterator<Item = &Function> {
    module.functions.iter().filter(|function| {
        function.kind == FunctionKind::Function
            && function.visibility == Visibility::Private
            && function.type_binders.is_empty()
            && function.return_type.is_none()
    })
}

pub(crate) fn private_reference_map(
    module: &SurfaceModule,
    function_by_path: &FunctionAstMap<'_>,
    modules_with_omitted_slots: &BTreeSet<(Option<String>, Option<String>)>,
    omitted_private_keys: &BTreeSet<FunctionKey>,
) -> PrivateReferenceMap {
    let candidates_by_module = private_reference_candidates_by_module(omitted_private_keys);
    module
        .functions
        .iter()
        .filter(|function| {
            modules_with_omitted_slots
                .contains(&(function.package_name.clone(), function.module_name.clone()))
        })
        .filter(|function| {
            private_function_needs_reference_index(
                function,
                function_by_path,
                &candidates_by_module,
                omitted_private_keys,
            )
        })
        .filter_map(|function| {
            let key = function_key(function)?;
            let mut references = BTreeSet::new();
            #[cfg(test)]
            private_inference_counters::record_private_reference_index_scan();
            collect_private_function_references(function, function_by_path, &mut references);
            Some((key, references))
        })
        .collect()
}

pub(crate) fn private_reference_candidates_by_module(
    omitted_private_keys: &BTreeSet<FunctionKey>,
) -> BTreeMap<(Option<String>, Option<String>), BTreeSet<String>> {
    let mut candidates: BTreeMap<(Option<String>, Option<String>), BTreeSet<String>> =
        BTreeMap::new();
    for (package_name, module_name, name) in omitted_private_keys {
        candidates
            .entry((package_name.clone(), module_name.clone()))
            .or_default()
            .insert(name.clone());
    }
    candidates
}

pub(crate) fn private_function_needs_reference_index(
    function: &Function,
    function_by_path: &FunctionAstMap<'_>,
    candidates_by_module: &BTreeMap<(Option<String>, Option<String>), BTreeSet<String>>,
    omitted_private_keys: &BTreeSet<FunctionKey>,
) -> bool {
    let Some(key) = function_key(function) else {
        return false;
    };
    if omitted_private_keys.contains(&key) {
        return true;
    }
    let Some(candidates) =
        candidates_by_module.get(&(function.package_name.clone(), function.module_name.clone()))
    else {
        return false;
    };
    #[cfg(test)]
    private_inference_counters::record_private_reference_candidate_scan();
    private_function_mentions_candidate(function, function_by_path, candidates)
}
