use super::*;

#[cfg(test)]
fn owned_type_nodes(ty: &Type, seen_args: &mut HashSet<*const Vec<Type>>) -> usize {
    let mut nodes = 0;
    let mut pending = vec![ty];
    while let Some(ty) = pending.pop() {
        nodes += 1;
        match ty {
            Type::InferenceSlot(_) | Type::RecoverySlot(_) => {},
            Type::Unknown => {}
            Type::Named { args, .. } => {
                if seen_args.insert(args.allocation_ptr()) {
                    pending.extend(args);
                }
            }
            Type::VariantRefinement {
                args,
                unresolved_alternatives,
                ..
            } => {
                if seen_args.insert(args.allocation_ptr()) {
                    pending.extend(args);
                }
                for (_, alternatives, _) in unresolved_alternatives {
                    pending.extend(alternatives);
                }
            }
            Type::Record(fields) => pending.extend(fields.iter().map(|(_, field)| field)),
            Type::Function {
                params,
                variadic,
                return_type,
                ..
            } => {
                pending.extend(params);
                pending.extend(variadic.as_deref());
                pending.push(return_type);
            }
        }
    }
    nodes
}

#[cfg(test)]
#[derive(Default)]
struct RetainedProjectionState {
    seen: HashSet<*const Type>,
    seen_args: HashSet<*const Vec<Type>>,
    units: usize,
}

#[cfg(test)]
impl RetainedProjectionState {
    fn context(&mut self, context: &Rc<Type>) {
        self.units += if self.seen.insert(Rc::as_ptr(context)) {
            owned_type_nodes(context.as_ref(), &mut self.seen_args)
        } else {
            1
        };
    }

    fn task(&mut self, task: &ProjectionTask<'_, '_>) {
        match task {
            ProjectionTask::Evaluate(_, admitted) | ProjectionTask::FinishList(admitted, _) => {
                self.context(admitted);
            }
            ProjectionTask::FinishDict(_) => {}
            ProjectionTask::FinishDirectCall {
                admitted, expected, ..
            } => {
                self.context(admitted);
                self.context(expected);
            }
            ProjectionTask::FinishCall {
                admitted,
                expected_args,
                affected,
                ..
            } => {
                self.context(admitted);
                self.units += expected_args
                    .iter()
                    .map(|expected| owned_type_nodes(expected, &mut self.seen_args))
                    .sum::<usize>();
                self.units += affected.len() + affected.iter().map(Vec::len).sum::<usize>();
            }
        }
    }
}

impl ContextProjection<'_, '_> {
    #[cfg(test)]
    pub(super) fn record_retained_state(&self, active: Option<&ProjectionTask<'_, '_>>) {
        let mut retained = RetainedProjectionState {
            units: self.tasks.len()
                + self.results.len()
                + self.local_contexts.len()
                + self.direct_argument_contexts.len()
                + usize::from(active.is_some()),
            ..RetainedProjectionState::default()
        };
        for task in self.tasks.iter().chain(active) {
            retained.task(task);
        }
        for result in &self.results {
            retained.context(result);
        }
        for (admitted, argument) in self.direct_argument_contexts.values() {
            retained.context(admitted);
            retained.context(argument);
        }
        record_context_retained(retained.units);
    }

    #[cfg(not(test))]
    pub(super) fn record_retained_state(&self, _active: Option<&ProjectionTask<'_, '_>>) {}
}

#[cfg(test)]
thread_local! {
    static CONTEXT_CLASSIFICATION_WORK: std::cell::Cell<ContextProjectionWork> =
        const { std::cell::Cell::new(ContextProjectionWork::new()) };
}

#[cfg(test)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct ContextProjectionWork {
    pub(crate) input_type_nodes_scanned: usize,
    pub(crate) expression_or_parameter_edges_scanned: usize,
    pub(crate) type_nodes_cloned: usize,
    pub(crate) materialized_type_nodes: usize,
    pub(crate) structural_merge_probes: usize,
    pub(crate) shared_context_reuses: usize,
    pub(crate) max_retained_state: usize,
}

#[cfg(test)]
impl ContextProjectionWork {
    const fn new() -> Self {
        Self {
            input_type_nodes_scanned: 0,
            expression_or_parameter_edges_scanned: 0,
            type_nodes_cloned: 0,
            materialized_type_nodes: 0,
            structural_merge_probes: 0,
            shared_context_reuses: 0,
            max_retained_state: 0,
        }
    }

    pub(crate) fn total_relevant_work(self) -> usize {
        self.input_type_nodes_scanned
            + self.expression_or_parameter_edges_scanned
            + self.type_nodes_cloned
            + self.materialized_type_nodes
            + self.structural_merge_probes
    }
}

#[cfg(test)]
fn update_context_work(update: impl FnOnce(&mut ContextProjectionWork)) {
    CONTEXT_CLASSIFICATION_WORK.with(|work| {
        let mut current = work.get();
        update(&mut current);
        work.set(current);
    });
}

#[cfg(test)]
pub(super) fn record_context_classification_work(units: usize) {
    update_context_work(|work| work.expression_or_parameter_edges_scanned += units);
}

#[cfg(not(test))]
pub(super) fn record_context_classification_work(_units: usize) {}

#[cfg(test)]
pub(super) fn record_context_input_type(ty: &Type) {
    let (units, _) = type_shape(ty);
    update_context_work(|work| work.input_type_nodes_scanned += units);
}

#[cfg(not(test))]
pub(super) fn record_context_input_type(_ty: &Type) {}

#[cfg(test)]
pub(super) fn record_context_clone(units: usize) {
    update_context_work(|work| work.type_nodes_cloned += units);
}

#[cfg(test)]
pub(super) fn record_context_materialization(units: usize) {
    update_context_work(|work| work.materialized_type_nodes += units);
}

#[cfg(not(test))]
pub(super) fn record_context_materialization(_units: usize) {}

#[cfg(test)]
pub(super) fn record_structural_merge_probes(units: usize) {
    update_context_work(|work| work.structural_merge_probes += units);
}

#[cfg(not(test))]
pub(super) fn record_structural_merge_probes(_units: usize) {}

#[cfg(test)]
pub(super) fn record_shared_context_reuse() {
    update_context_work(|work| work.shared_context_reuses += 1);
}

#[cfg(not(test))]
pub(super) fn record_shared_context_reuse() {}

#[cfg(test)]
pub(super) fn record_payload_template_materialization(
    constructor: AdtConstructor<'_>,
    payload_index: usize,
) {
    let Some(AdtPayloadType::Concrete(template)) = constructor
        .variant
        .payload_fields
        .get(payload_index)
        .map(|field| &field.ty)
    else {
        return;
    };
    let (nodes, _) = type_shape(template);
    record_context_materialization(nodes);
}

#[cfg(not(test))]
pub(super) fn record_payload_template_materialization(
    _constructor: AdtConstructor<'_>,
    _payload_index: usize,
) {
}

#[cfg(test)]
pub(super) fn record_context_retained(units: usize) {
    update_context_work(|work| work.max_retained_state = work.max_retained_state.max(units));
}

#[cfg(not(test))]
pub(super) fn record_context_retained(_units: usize) {}

#[cfg(test)]
pub(crate) fn reset_context_classification_work() {
    CONTEXT_CLASSIFICATION_WORK.with(|work| work.set(ContextProjectionWork::new()));
}

#[cfg(test)]
pub(crate) fn take_context_classification_work() -> ContextProjectionWork {
    CONTEXT_CLASSIFICATION_WORK.with(|work| work.replace(ContextProjectionWork::new()))
}
