use super::*;

pub(crate) struct CallInstanceShape {
    pub(crate) params: TypeArgs,
    pub(crate) result: Type,
}

pub(crate) struct InstanceProgress {
    pub(crate) instance: CallInstanceShape,
    pub(crate) ordinary_arguments: Vec<Type>,
    pub(super) admission: InstanceAdmission,
    argument_admission: Option<crate::types::admission::Admission>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum InstanceAdmission {
    Complete,
    ArgumentsAcceptedResultPending,
    ShapeOnly,
}

impl InstanceProgress {
    pub(crate) fn is_complete(&self) -> bool {
        self.admission == InstanceAdmission::Complete
    }

    pub(crate) fn arguments_accepted(&self) -> bool {
        #[cfg(test)]
        assert_eq!(
            self.argument_admission.is_some(),
            matches!(
                self.admission,
                InstanceAdmission::Complete | InstanceAdmission::ArgumentsAcceptedResultPending
            ),
            "ordinary inference admission changed"
        );
        self.argument_admission.is_some()
    }

    pub(crate) fn argument_admission(&self) -> Option<&crate::types::admission::Admission> {
        self.argument_admission.as_ref()
    }

    pub(super) fn reject(&mut self) {
        self.admission = InstanceAdmission::ShapeOnly;
        self.argument_admission = None;
    }

    pub(crate) fn into_result_type(self) -> Type {
        if self.is_complete() || self.instance.result.contains_unknown() {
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

// Shape evidence can constrain siblings without proving that its expression
// was accepted (for example, a fixed Int result from an unresolved call).
// Retain both facts so a concrete shape cannot authorize an invocation.
pub(crate) struct InstanceArgument {
    pub(crate) ty: Type,
    pub(crate) accepted: bool,
}

pub(crate) fn infer_instance(
    function: &FunctionSignature,
    expected: Option<&Type>,
    adts: &crate::adt::registry::AdtRegistry,
    retry: bool,
    mut infer: impl FnMut(usize, &Type, bool) -> Option<Type>,
) -> Option<InstanceProgress> {
    infer_instance_with_evidence(function, expected, adts, retry, |index, param, retry| {
        infer(index, param, retry).map(|ty| InstanceArgument { ty, accepted: true })
    })
}

pub(crate) fn infer_instance_with_evidence(
    function: &FunctionSignature,
    expected: Option<&Type>,
    adts: &crate::adt::registry::AdtRegistry,
    retry: bool,
    infer: impl FnMut(usize, &Type, bool) -> Option<InstanceArgument>,
) -> Option<InstanceProgress> {
    infer_instance_attempt(function, expected, adts, retry, &[], None, infer).into_progress()
}

// A no-retry shape query may still need to complete a captured monotype from
// sibling bounds. Retry only those pending arguments, not unrelated subtrees.
// Already accepted independent arguments and unaccepted shape evidence retain
// the same meaning as in the ordinary retry loop.
pub(crate) enum InstanceAttempt {
    Checked(InstanceProgress),
    // Solved parameter context is not proof of argument assignability. A
    // mismatch in one slot need not erase context for the other arguments.
    Refused(TypeArgs),
}

impl InstanceAttempt {
    pub(crate) fn into_progress(self) -> Option<InstanceProgress> {
        match self {
            Self::Checked(progress) => Some(progress),
            Self::Refused(_) => None,
        }
    }

    pub(crate) fn into_recovery_params(self) -> TypeArgs {
        match self {
            Self::Checked(progress) => progress.instance.params,
            Self::Refused(params) => params,
        }
    }
}

pub(crate) fn infer_instance_attempt(
    function: &FunctionSignature,
    expected: Option<&Type>,
    adts: &crate::adt::registry::AdtRegistry,
    retry: bool,
    local_completion: &[bool],
    stop_before_retry: Option<&std::cell::Cell<bool>>,
    mut infer: impl FnMut(usize, &Type, bool) -> Option<InstanceArgument>,
) -> InstanceAttempt {
    use crate::aggregate_type_join::GenericTypeConstraints;
    #[cfg(test)]
    inference_work::record_instance_query();
    let (templates, result_template) = constraint_templates(function);
    let mut constraints = GenericTypeConstraints::new(function.type_parameters.len());
    if let Some(expected) = expected {
        constraints.contribute(&result_template, expected, None, adts);
    }
    let recovery = |constraints: &GenericTypeConstraints| {
        InstanceAttempt::Refused(instantiate(function, &constraints.solve_independent(adts)).0)
    };
    let lexical_fence = || stop_before_retry.is_some_and(std::cell::Cell::get);
    let Ok(mut solution) = constraints.solve(adts) else {
        return recovery(&constraints);
    };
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
        if lexical_fence() || constraints.solve(adts).is_err() {
            return recovery(&constraints);
        }
        // A probe's partial answer is not a fixed parameter context. Query all
        // arguments with the written result context before completing holes
        // with a candidate selected from the full set of independent bounds.
    }
    let argument_can_retry = |index| retry || local_completion.get(index).copied().unwrap_or(false);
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
            argument_can_retry,
            &mut infer,
        );
        if lexical_fence() {
            return recovery(&constraints);
        }
        let Ok(next) = constraints.solve(adts) else {
            return recovery(&constraints);
        };
        let can_retry = arguments.pending.iter().copied().any(argument_can_retry);
        if !can_retry || next == solution {
            solution = next;
            break;
        }
        solution = next;
    }
    let (params, result) = instantiate(function, &solution);
    let actuals = &arguments.actuals;
    if params.iter().zip(actuals).any(|(param, actual)| {
        !crate::type_relations::is_assignable_with_registry(param, actual, adts)
    }) || expected.is_some_and(|expected| {
        !crate::type_relations::is_assignable_with_registry(expected, &result, adts)
    }) {
        return InstanceAttempt::Refused(params);
    }
    InstanceAttempt::Checked(instance_progress(
        function, adts, solution, &arguments, params, result,
    ))
}

// Each argument is queried again only when its parameter or retry context changes.
// Keep the retry context and retained independent facts under the same owner.
struct PendingInstanceArguments {
    actuals: Vec<Type>,
    accepted: Vec<bool>,
    pending: Vec<usize>,
    contexts: Vec<Option<(Type, bool)>>,
}

impl PendingInstanceArguments {
    fn new(count: usize) -> Self {
        Self {
            actuals: vec![Type::Unknown; count],
            accepted: vec![false; count],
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
        infer: &mut impl FnMut(usize, &Type, bool) -> Option<InstanceArgument>,
    ) {
        self.pending.retain(|&index| {
            let Some(actual) = infer(index, &params[index], false) else {
                return true;
            };
            constraints.contribute(&templates[index], &actual.ty, Some(index), adts);
            self.contexts[index] = Some((params[index].clone(), false));
            let incomplete = actual.ty.contains_unknown() || !actual.accepted;
            self.accepted[index] = actual.accepted;
            self.actuals[index] = actual.ty;
            incomplete
        });
    }

    fn contribute(
        &mut self,
        params: &[Type],
        templates: &[Type],
        constraints: &mut crate::aggregate_type_join::GenericTypeConstraints,
        adts: &crate::adt::registry::AdtRegistry,
        can_retry: impl Fn(usize) -> bool,
        infer: &mut impl FnMut(usize, &Type, bool) -> Option<InstanceArgument>,
    ) {
        let mut deferred = Vec::new();
        for index in std::mem::take(&mut self.pending) {
            let can_retry = can_retry(index);
            // An independent no-retry answer remains shape evidence only.
            // A sibling's completion does not authorize a contextual requery
            // or promote that shape into an accepted argument.
            if !can_retry && self.contexts[index].is_some() {
                deferred.push(index);
                continue;
            }
            let argument_retry = can_retry && !params[index].contains_unknown();
            if self.contexts[index]
                .as_ref()
                .is_some_and(|(param, retry)| param == &params[index] && *retry == argument_retry)
            {
                deferred.push(index);
                continue;
            }
            self.contexts[index] = Some((params[index].clone(), argument_retry));
            let actual = infer(index, &params[index], argument_retry).unwrap_or(InstanceArgument {
                ty: Type::Unknown,
                accepted: false,
            });
            if actual.ty.contains_unknown() || !actual.accepted {
                deferred.push(index);
            }
            constraints.contribute(&templates[index], &actual.ty, Some(index), adts);
            self.accepted[index] = actual.accepted;
            self.actuals[index] = actual.ty;
        }
        self.pending = deferred;
    }
}

fn instance_progress(
    function: &FunctionSignature,
    adts: &crate::adt::registry::AdtRegistry,
    solution: Vec<Type>,
    arguments: &PendingInstanceArguments,
    params: TypeArgs,
    result: Type,
) -> InstanceProgress {
    let actuals = &arguments.actuals;
    let arguments_accepted = arguments.accepted.iter().all(|accepted| *accepted);
    let complete = arguments_accepted
        && !solution.iter().any(Type::contains_unknown)
        && !actuals.iter().any(Type::contains_unknown);
    let result_can_complete =
        !complete && unresolved_parameters_occur_in_result(function, &solution);
    let argument_admission = crate::types::admission::admit(
        true,
        arguments_accepted && !actuals.iter().any(Type::contains_unknown),
        params.iter().zip(actuals),
        &Default::default(),
        adts,
    )
    .filter(|_| complete || result_can_complete);
    InstanceProgress {
        argument_admission,
        ordinary_arguments: solution,
        instance: CallInstanceShape { params, result },
        admission: if complete {
            InstanceAdmission::Complete
        } else if arguments_accepted
            && !actuals.iter().any(Type::contains_unknown)
            && result_can_complete
        {
            InstanceAdmission::ArgumentsAcceptedResultPending
        } else {
            InstanceAdmission::ShapeOnly
        },
    }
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
        Type::InferenceSlot(_) | Type::RecoverySlot(_) => {}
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
