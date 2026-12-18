use super::*;
use crate::aggregate_type_join::GenericConstraintFailure;

impl FunctionChecker<'_> {
    pub(super) fn solve_ordinary_arguments(
        &mut self,
        call: &OrdinaryCall<'_>,
        inference: &mut OrdinaryArguments,
    ) -> bool {
        let checkpoint = ArgumentCheckCheckpoint::new(self);
        self.probe_ordinary_constraints(call, inference);
        let mut pending = (0..call.args.len()).collect::<Vec<_>>();
        loop {
            let (params, _) = generic::instantiate(call.function, &inference.solution);
            // Argument checking recursively re-enters this solver. Keep the
            // iterator/collection adapter stack out of each recursive layer.
            let mut deferred = Vec::new();
            for index in pending {
                if self.infer_ordinary_argument(call, inference, &params, index) {
                    deferred.push(index);
                }
            }
            // Probe bounds are provisional. Remove all bounds from refused
            // arguments in one pass before choosing the next retry context.
            inference
                .constraints
                .discard_argument_bounds(&inference.rejected_bounds);
            inference.rejected_bounds.clear();
            for (index, actual) in inference.independent_refused_bounds.drain(..) {
                inference.constraints.contribute(
                    &inference.templates[index],
                    &actual,
                    Some(index),
                    &self.environment.adts,
                );
            }
            let solved = inference.constraints.solve(&self.environment.adts);
            if let Some(context) = self.ordered_argument_recovery(inference, &deferred, &solved) {
                self.recheck_refused_ordinary_arguments(call, inference, context, checkpoint);
                if let Err(failure) = solved {
                    self.report_ordinary_constraint_failure(call, failure);
                    return false;
                }
                return true;
            }
            match solved {
                Ok(next)
                    if self.retry_generic_arguments
                        && !deferred.is_empty()
                        && next != inference.solution =>
                {
                    inference.solution = next;
                    pending = deferred;
                }
                Ok(next) => {
                    inference.solution = next;
                    inference.incomplete = !deferred.is_empty();
                    self.restore_deferred_ordinary_diagnostics(inference, deferred);
                    return true;
                }
                Err(failure) => {
                    self.restore_deferred_ordinary_diagnostics(inference, deferred);
                    self.report_ordinary_constraint_failure(call, failure);
                    return false;
                }
            }
        }
    }

    fn ordered_argument_recovery(
        &self,
        inference: &OrdinaryArguments,
        deferred: &[usize],
        solved: &Result<Vec<Type>, GenericConstraintFailure>,
    ) -> Option<Vec<Type>> {
        if !inference.refused_argument || deferred.is_empty() || !self.retry_generic_arguments {
            return None;
        }
        match solved {
            Ok(next) if *next != inference.solution && self.has_argument_binding_writes() => {
                Some(next.clone())
            }
            Err(_) => Some(
                inference
                    .constraints
                    .solve_independent(&self.environment.adts),
            ),
            _ => None,
        }
    }

    fn has_argument_binding_writes(&self) -> bool {
        let start = self.binding_inference_transactions.last().unwrap().start;
        self.binding_inference_changes[start..]
            .iter()
            .any(|change| {
                matches!(
                    change,
                    BindingInferenceChange::Binding { .. }
                        | BindingInferenceChange::AliasGroup { .. }
                        | BindingInferenceChange::PendingGenericCall { .. }
                )
            })
    }

    // Independent constraints can flow backwards; contextual binding writes
    // cannot. Restart the refused list from its entry state and check once in
    // source order under the solved parameter context, without a new solve.
    fn recheck_refused_ordinary_arguments(
        &mut self,
        call: &OrdinaryCall<'_>,
        inference: &mut OrdinaryArguments,
        solution: Vec<Type>,
        checkpoint: ArgumentCheckCheckpoint,
    ) {
        self.rollback_binding_inference_transaction();
        self.begin_binding_inference_transaction();
        checkpoint.restore(self, call);
        // This is not an attempt to commit another instance. Preserve the
        // known refusal even if recovery checks under a different context.
        inference.ordered_recovery = true;
        inference.solution = solution;
        inference.contexts.fill(None);
        inference.actuals.fill(None);
        let (params, _) = generic::instantiate(call.function, &inference.solution);
        let mut deferred = Vec::new();
        for index in 0..call.args.len() {
            if self.infer_ordinary_argument(call, inference, &params, index) {
                deferred.push(index);
            }
        }
        inference.incomplete = !deferred.is_empty();
        self.restore_deferred_ordinary_diagnostics(inference, deferred);
    }

    fn probe_ordinary_constraints(
        &mut self,
        call: &OrdinaryCall<'_>,
        inference: &mut OrdinaryArguments,
    ) {
        let (params, _) = generic::instantiate(call.function, &inference.solution);
        if !self.retry_generic_arguments || !generic::needs_independent_probe(&params) {
            return;
        }
        let mut constraints = inference.constraints.clone();
        for (index, arg) in call.args.iter().enumerate() {
            if let Some(template) = inference.templates.get(index)
                && !self
                    .expression_argument_refusal(arg, Some(&params[index]))
                    .selected_recovery
                    .has_recovery()
                && let Some(actual) = self.probe_generic_argument(arg, &params[index])
                && !self.probe_value_has_divisor_recovery(arg, &params[index])
            {
                constraints.contribute(template, &actual, Some(index), &self.environment.adts);
            }
        }
        // A probe supplies constraints, never acceptance or checked facts.
        // Discard a conflicting probe so the checker reports each failed
        // fact once, while retaining independent argument diagnostics.
        if constraints.solve(&self.environment.adts).is_ok() {
            inference.constraints = constraints;
        }
        // Keep the written result context for the first checking pass.
        // Probe bounds are provisional: an unprobed argument may supply a
        // wider lower bound. Gather it under holes before using the joined
        // candidate to complete arguments that actually need context.
    }
}

// Restore observations affected by actual argument checks, not the type-only
// discovery caches. This is used only for a refused list requiring a retry.
struct ArgumentCheckCheckpoint {
    effects: usize,
    rejected: usize,
    unresolved: usize,
    annotations_accepted: bool,
}

impl ArgumentCheckCheckpoint {
    fn new(checker: &FunctionChecker<'_>) -> Self {
        Self {
            effects: checker.inferred_effects.len(),
            rejected: checker.rejected_call_applications,
            unresolved: checker.unresolved_call_results,
            annotations_accepted: checker.annotations_accepted,
        }
    }

    fn restore(self, checker: &mut FunctionChecker<'_>, call: &OrdinaryCall<'_>) {
        checker.inferred_effects.truncate(self.effects);
        checker.rejected_call_applications = self.rejected;
        checker.unresolved_call_results = self.unresolved;
        checker.annotations_accepted = self.annotations_accepted;
        checker.diagnostics.truncate(call.diagnostic_start);
        checker
            .suppressed_diagnostic_indices
            .split_off(&call.diagnostic_start);
        checker.checked_call_types = Default::default();
        #[cfg(feature = "typing-oracle")]
        if let Some(observations) = &mut checker.observations {
            for arg in call.args {
                let mut pending = vec![arg];
                while let Some(expr) = pending.pop() {
                    observations.decisions.remove(&expr.node_id);
                    expr.for_each_child(&mut |child| pending.push(child));
                }
            }
        }
    }
}
