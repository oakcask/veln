use super::*;

pub(crate) struct InstanceProgress {
    pub(crate) instance: GenericCallInstance,
    pub(crate) complete: bool,
    // All arguments are concrete; only binders occurring in the result remain.
    // This may initialize a pending monotype, unlike an unselected callback.
    pub(crate) result_only_pending: bool,
}

impl InstanceProgress {
    pub(crate) fn into_result_type(self) -> Type {
        // An unused, unresolved binder must not look like a completed concrete
        // result. Unknown-bearing results expose only independent sibling facts.
        if self.complete || self.instance.result.contains_unknown() {
            self.instance.result
        } else {
            Type::Unknown
        }
    }
}

// Bare-binder arguments already retry independently. Probe only composite
// unknown-bearing contexts, where a sibling's progress would otherwise cause
// the whole argument (including context-independent children) to be revisited.
pub(crate) fn needs_independent_probe(params: &[Type]) -> bool {
    params
        .iter()
        .any(|param| param != &Type::Unknown && param.contains_unknown())
}

// Pending is distinct from invalid: concrete sibling fields can constrain an
// enclosing call, but only a complete instance may be published to consumers.
pub(crate) fn infer_instance(
    function: &FunctionSignature,
    expected: Option<&Type>,
    adts: &crate::adt::registry::AdtRegistry,
    retry: bool,
    mut infer: impl FnMut(usize, &Type, bool) -> Option<Type>,
) -> Option<InstanceProgress> {
    use crate::aggregate_type_join::GenericTypeConstraints;
    #[cfg(test)]
    inference_work::record_instance_query();
    let (templates, result_template) = constraint_templates(function);
    let mut constraints = GenericTypeConstraints::new(function.type_parameters.len());
    if let Some(expected) = expected {
        constraints.contribute(&result_template, expected, None, adts);
    }
    let mut solution = constraints.solve(adts).ok()?;
    let mut arguments = PendingInstanceArguments::new(templates.len());
    let (initial_params, _) = instantiate(function, &solution);
    if retry && needs_independent_probe(&initial_params) {
        arguments.probe(
            &initial_params,
            &templates,
            &mut constraints,
            adts,
            &mut infer,
        );
        constraints.solve(adts).ok()?;
        // A probe's partial answer is not a fixed parameter context. Query all
        // arguments with the written result context before completing holes
        // with a candidate selected from the full set of independent bounds.
    }
    loop {
        let (params, _) = instantiate(function, &solution);
        arguments.contribute(
            &params,
            &templates,
            &mut constraints,
            adts,
            // Gather under holes without recursively completing nested calls.
            // Independent siblings may change only one field of this parameter;
            // recursive retries here would multiply whole-subtree queries.
            &mut |index, param| infer(index, param, retry && !param.contains_unknown()),
        );
        let next = constraints.solve(adts).ok()?;
        if !retry || arguments.pending.is_empty() || next == solution {
            solution = next;
            break;
        }
        solution = next;
    }
    validated_instance_progress(function, expected, adts, &solution, &arguments.actuals)
}

// Each argument is queried again only when its parameter context changes.
// Keep the retry context and retained independent facts under the same owner.
struct PendingInstanceArguments {
    actuals: Vec<Type>,
    pending: Vec<usize>,
    contexts: Vec<Option<Type>>,
}

impl PendingInstanceArguments {
    fn new(count: usize) -> Self {
        Self {
            actuals: vec![Type::Unknown; count],
            pending: (0..count).collect(),
            contexts: vec![None; count],
        }
    }

    // The query callback's no-retry answer is already an independent
    // collection pass. Retain that answer instead of querying the same tree
    // again under holes. A declined probe still gets the normal fallback;
    // an incomplete answer waits for the full set of sibling bounds.
    fn probe(
        &mut self,
        params: &[Type],
        templates: &[Type],
        constraints: &mut crate::aggregate_type_join::GenericTypeConstraints,
        adts: &crate::adt::registry::AdtRegistry,
        infer: &mut impl FnMut(usize, &Type, bool) -> Option<Type>,
    ) {
        self.pending.retain(|&index| {
            let Some(actual) = infer(index, &params[index], false) else {
                return true;
            };
            constraints.contribute(&templates[index], &actual, Some(index), adts);
            self.contexts[index] = Some(params[index].clone());
            let incomplete = actual.contains_unknown();
            self.actuals[index] = actual;
            incomplete
        });
    }

    fn contribute(
        &mut self,
        params: &[Type],
        templates: &[Type],
        constraints: &mut crate::aggregate_type_join::GenericTypeConstraints,
        adts: &crate::adt::registry::AdtRegistry,
        infer: &mut impl FnMut(usize, &Type) -> Option<Type>,
    ) {
        let mut deferred = Vec::new();
        for index in std::mem::take(&mut self.pending) {
            if self.contexts[index].as_ref() == Some(&params[index]) {
                deferred.push(index);
                continue;
            }
            self.contexts[index] = Some(params[index].clone());
            let actual = infer(index, &params[index]).unwrap_or(Type::Unknown);
            if actual.contains_unknown() {
                deferred.push(index);
            }
            constraints.contribute(&templates[index], &actual, Some(index), adts);
            self.actuals[index] = actual;
        }
        self.pending = deferred;
    }
}

fn validated_instance_progress(
    function: &FunctionSignature,
    expected: Option<&Type>,
    adts: &crate::adt::registry::AdtRegistry,
    solution: &[Type],
    actuals: &[Type],
) -> Option<InstanceProgress> {
    let complete =
        !solution.iter().any(Type::contains_unknown) && !actuals.iter().any(Type::contains_unknown);
    let (params, result) = instantiate(function, solution);
    if params.iter().zip(actuals).any(|(param, actual)| {
        !crate::type_relations::is_assignable_with_registry(param, actual, adts)
    }) || expected.is_some_and(|expected| {
        !crate::type_relations::is_assignable_with_registry(expected, &result, adts)
    }) {
        return None;
    }
    Some(InstanceProgress {
        instance: GenericCallInstance {
            target_name: function.target_name.clone(),
            params,
            result,
            callsite: function.callsite,
        },
        complete,
        result_only_pending: !complete
            && !actuals.iter().any(Type::contains_unknown)
            && unresolved_parameters_occur_in_result(function, solution),
    })
}

pub(crate) fn unresolved_parameters_occur_in_result(
    function: &FunctionSignature,
    solution: &[Type],
) -> bool {
    let mut result_identities = BTreeSet::new();
    collect_result_identities(&function.return_type, &mut result_identities);
    function
        .type_parameters
        .iter()
        .zip(solution)
        .all(|(parameter, ty)| {
            !ty.contains_unknown() || result_identities.contains(parameter.identity.as_str())
        })
}

fn collect_result_identities<'a>(ty: &'a Type, identities: &mut BTreeSet<&'a str>) {
    match ty {
        Type::Named { identity, args, .. } | Type::VariantRefinement { identity, args, .. } => {
            identities.insert(identity.as_ref());
            for arg in args.iter() {
                collect_result_identities(arg, identities);
            }
        }
        Type::Record(fields) => {
            for (_, ty) in fields {
                collect_result_identities(ty, identities);
            }
        }
        Type::Function {
            params,
            variadic,
            return_type,
            ..
        } => {
            for param in params.iter().chain(variadic.as_deref()) {
                collect_result_identities(param, identities);
            }
            collect_result_identities(return_type, identities);
        }
        Type::Unknown => {}
    }
}
