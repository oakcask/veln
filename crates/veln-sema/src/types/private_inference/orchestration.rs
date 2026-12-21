use super::*;
use crate::types::call_query_facts::same_callable_shape;

pub(crate) fn infer_private_function_body_return_types(
    module: &SurfaceModule,
    functions: &mut [FunctionSignature],
    adts: &AdtRegistry,
    explicit_calls: &std::sync::Arc<crate::call_resolution::generic::ExplicitCallTypes>,
) {
    if omitted_private_return_functions(module).next().is_none() {
        return;
    }
    let uses = normal_use_decls(module);
    let mut changed = true;
    while changed {
        changed = false;
        let omitted_private_returns = omitted_private_returns_that_can_change(module, functions);
        if omitted_private_returns.is_empty() {
            return;
        }
        let signatures_by_path = signatures_by_path_with_aliases(module, functions, explicit_calls);
        let returns_by_path = returns_by_path(functions);
        for function in module.functions.iter().filter(|function| {
            function.kind == FunctionKind::Function
                && function.visibility == Visibility::Private
                && private_function_key(function)
                    .is_some_and(|key| omitted_private_returns.contains(&key))
        }) {
            let Some(name) = &function.name else {
                continue;
            };
            let key = (
                function.package_name.clone(),
                function.module_name.clone(),
                name.clone(),
            );
            let inferred = infer_private_function_tail_type(
                function,
                &uses,
                &signatures_by_path,
                &returns_by_path,
                adts,
            );
            if inferred == Type::Unknown {
                continue;
            }
            let Some(signature) = functions.iter_mut().find(|signature| {
                signature.package_name == key.0
                    && signature.module_name == key.1
                    && signature.name == key.2
            }) else {
                continue;
            };
            if signature.return_type == inferred {
                continue;
            }
            if !signature.return_type.contains_unknown() {
                continue;
            }
            if inferred_type_contains(&inferred, &signature.return_type) {
                continue;
            }
            if private_signature_contribution_has_foreign_type_parameter(
                &inferred,
                &signature.type_parameters,
            ) {
                continue;
            }
            signature.return_type = inferred;
            changed = true;
        }
    }
}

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

pub(crate) fn infer_private_function_call_site_signature_types(
    module: &SurfaceModule,
    functions: &mut [FunctionSignature],
    adts: &AdtRegistry,
    explicit_calls: &std::sync::Arc<crate::call_resolution::generic::ExplicitCallTypes>,
) {
    let initial_omitted_private_slots = omitted_private_slots_that_can_change(module, functions);
    if initial_omitted_private_slots.is_empty() {
        return;
    }
    let uses = normal_use_decls(module);
    let function_by_path = function_ast_map(module);
    let private_references = private_reference_map(
        module,
        &function_by_path,
        &modules_with_private_slot_omissions(&initial_omitted_private_slots),
        &initial_omitted_private_slots
            .keys()
            .cloned()
            .collect::<BTreeSet<_>>(),
    );
    let contributors = private_call_site_constraint_contributors(
        module,
        &initial_omitted_private_slots,
        &private_references,
    );
    let mut changed = true;
    while changed {
        changed = false;
        let omitted_private_slots = omitted_private_slots_that_can_change(module, functions);
        if omitted_private_slots.is_empty() {
            return;
        }
        let signatures_by_path = signatures_by_path_with_aliases(module, functions, explicit_calls);
        let returns_by_path = returns_by_path(functions);
        let mut lexical_parameter_bounds = Vec::new();
        for function in module.functions.iter().filter(|function| {
            function_key(function).is_some_and(|key| contributors.contains(&key))
        }) {
            collect_private_call_site_constraints(
                function,
                &mut PrivateCallSiteConstraintContext {
                    uses: &uses,
                    function_by_path: &function_by_path,
                    omitted_private_slots: &omitted_private_slots,
                    signatures_by_path: &signatures_by_path,
                    returns_by_path: &returns_by_path,
                    functions,
                    adts,
                    changed: &mut changed,
                    divisor_candidates: Default::default(),
                    lexical_parameter_bounds: &mut lexical_parameter_bounds,
                },
            );
        }
        // The local's parameter type is an input requirement, not the type
        // of an independently supplied argument (which may be wider). Wait
        // for ordinary constraints to settle, including those forwarded
        // through another private caller, then use local context as fallback
        // for still-omitted slots. Keep encounter order within each class.
        if !changed {
            for bound in lexical_parameter_bounds {
                bound.publish(functions, &mut changed);
            }
        }
    }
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

pub(crate) fn signature_for_key<'a>(
    functions: &'a [FunctionSignature],
    key: &FunctionKey,
) -> Option<&'a FunctionSignature> {
    functions.iter().find(|signature| {
        #[cfg(test)]
        private_inference_counters::record_signature_lookup_step();
        signature.package_name == key.0 && signature.module_name == key.1 && signature.name == key.2
    })
}

pub(crate) fn omitted_private_returns_that_can_change(
    module: &SurfaceModule,
    functions: &[FunctionSignature],
) -> BTreeSet<FunctionKey> {
    omitted_private_return_functions(module)
        .filter_map(|function| {
            let key = private_function_key(function)?;
            let can_change = signature_for_key(functions, &key)
                .is_some_and(|signature| signature.return_type.contains_unknown());
            can_change.then_some(key)
        })
        .collect()
}

pub(crate) fn omitted_private_slots_that_can_change(
    module: &SurfaceModule,
    functions: &[FunctionSignature],
) -> PrivateSlotMap {
    module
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
        .filter_map(|function| {
            let key = private_function_key(function)?;
            let signature = signature_for_key(functions, &key)?;
            let omitted_params = function
                .params
                .iter()
                .enumerate()
                .map(|(index, param)| {
                    if !parameter_annotation_is_omitted(param) {
                        return false;
                    }
                    if param.is_variadic {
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
                })
                .collect::<Vec<_>>();
            let omitted_return = function.return_type.is_none()
                && (signature.return_type.contains_unknown()
                    || matches!(signature.return_type, Type::VariantRefinement { .. }));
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
    omitted_private_return_functions(module)
        .filter_map(|function| {
            let key = private_function_key(function)?;
            let signature = signature_for_key(functions, &key)?;
            (signature.return_type.contains_unknown()
                || private_tail_can_use_expected(function, &signature.return_type, uses, adts))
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
