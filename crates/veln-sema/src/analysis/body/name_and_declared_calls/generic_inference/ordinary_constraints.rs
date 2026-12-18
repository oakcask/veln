use super::*;

impl FunctionChecker<'_> {
    pub(super) fn solve_ordinary_arguments(
        &mut self,
        call: &OrdinaryCall<'_>,
        inference: &mut OrdinaryArguments,
    ) -> bool {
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
            match inference.constraints.solve(&self.environment.adts) {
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
                    .selected_value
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
