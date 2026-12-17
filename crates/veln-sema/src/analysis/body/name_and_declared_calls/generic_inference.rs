use super::*;
use crate::aggregate_type_join::GenericTypeConstraints;
use crate::call_resolution::generic;

impl FunctionChecker<'_> {
    pub(super) fn infer_implicit_generic_call(
        &mut self,
        expr: &Expr,
        callee: &Expr,
        args: &[Expr],
        expected: Option<&ExpectedType>,
    ) -> Option<Type> {
        self.infer_ordinary_generic_call(expr, callee, args, expected, false)
            .map(|(ty, _)| ty)
    }

    pub(in crate::analysis::body) fn infer_local_generic_initializer(
        &mut self,
        expr: &Expr,
    ) -> Option<(Type, Option<std::sync::Arc<PendingGenericCall>>)> {
        let ExprKind::Call { callee, args } = &expr.kind else {
            return None;
        };
        #[cfg(feature = "typing-oracle")]
        let previous = self
            .observations
            .as_mut()
            .and_then(|b| b.current_call.replace(expr.node_id));
        let result = self.infer_ordinary_generic_call(expr, callee, args, None, true);
        #[cfg(feature = "typing-oracle")]
        if let Some(body) = self.observations.as_mut() {
            body.current_call = previous;
            if let Some((ty, _)) = &result {
                body.expression(expr, None, ty);
            }
        }
        result
    }

    fn infer_ordinary_generic_call(
        &mut self,
        expr: &Expr,
        callee: &Expr,
        args: &[Expr],
        expected: Option<&ExpectedType>,
        allow_pending: bool,
    ) -> Option<(Type, Option<std::sync::Arc<PendingGenericCall>>)> {
        if !matches!(callee.kind, ExprKind::NamePath { .. }) {
            return None;
        }
        let local_scheme = self.reference_local_generic_scheme(callee);
        if self.bare_call_is_ambiguous(callee)
            || (local_scheme.is_none()
                && matches!(callee.callee_name_path(), Some([name]) if self.visible_binding_index(name).is_some()))
        {
            return None;
        }
        let function = local_scheme
            .as_deref()
            .or_else(|| generic::direct_function(callee, self.function, self.environment))?;
        #[cfg(feature = "typing-oracle")]
        if !function.type_parameters.is_empty() {
            self.observe_scheme_alias_target(callee, function, local_scheme.is_some());
        }
        // A named joint scheme needs explicit ordinary arguments regardless of
        // whether resolution selected its declaration or a transparent alias.
        // Do not fall back to a monomorphic call when its binders are unused:
        // the effect collector rejects that same omitted invocation.
        if !function.type_parameters.is_empty()
            && generic::in_local_scheme_scope(function, self.environment)
            && !generic::in_direct_scope(function, self.environment)
        {
            self.reject_implicit_joint_scheme_call(callee, args, function);
            return Some((Type::Unknown, None));
        }
        if function.type_parameters.is_empty()
            || !generic::in_direct_scope(function, self.environment)
        {
            return None;
        }
        Some(self.infer_ordinary_call_transaction(
            expr,
            callee,
            args,
            expected,
            function,
            allow_pending,
        ))
    }

    fn infer_ordinary_call_transaction(
        &mut self,
        expr: &Expr,
        callee: &Expr,
        args: &[Expr],
        expected: Option<&ExpectedType>,
        function: &FunctionSignature,
        allow_pending: bool,
    ) -> (Type, Option<std::sync::Arc<PendingGenericCall>>) {
        // Initializer dispatch bypasses infer_expr only for this direct call.
        #[cfg(test)]
        if allow_pending {
            crate::call_resolution::generic::inference_work::record_checker_visit();
        }
        let diagnostic_start = self.diagnostics.len();
        let checked_before = std::mem::take(&mut self.checked_call_types);
        self.begin_binding_inference_transaction();
        let (result, pending) =
            self.infer_ordinary_instance(expr, callee, args, expected, function, allow_pending);
        let accepted = self.diagnostics.len() == diagnostic_start
            && (pending.is_some() || !result.contains_unknown())
            && args.len() == function.params.len();
        if accepted {
            self.commit_binding_inference_transaction();
        } else {
            self.rollback_binding_inference_transaction();
        }
        self.finish_ordinary_checked_calls(checked_before, accepted);
        (result, pending)
    }

    fn reject_implicit_joint_scheme_call(
        &mut self,
        callee: &Expr,
        args: &[Expr],
        function: &FunctionSignature,
    ) {
        self.generic_call_failure(
            &callee.span,
            function,
            "type.explicit_type_arguments",
            "this function requires explicit ordinary type arguments".to_string(),
        );
        let checked_before = std::mem::take(&mut self.checked_call_types);
        self.begin_binding_inference_transaction();
        self.infer_unconstrained_arguments(args);
        self.rollback_binding_inference_transaction();
        self.finish_ordinary_checked_calls(checked_before, false);
    }

    fn infer_ordinary_instance(
        &mut self,
        expr: &Expr,
        callee: &Expr,
        args: &[Expr],
        expected: Option<&ExpectedType>,
        function: &FunctionSignature,
        allow_pending: bool,
    ) -> (Type, Option<std::sync::Arc<PendingGenericCall>>) {
        if !self.validate_scheme_call_arity(expr, callee, args.len(), function) {
            // A rejected arity supplies no solved ordinary arguments. Fixed
            // declaration structure still contextualizes the supplied prefix;
            // extras have no invented parameter and the outer transaction
            // rolls back all speculative completions and checked instances.
            let unsolved = vec![Type::Unknown; function.type_parameters.len()];
            let (params, _) = generic::instantiate(function, &unsolved);
            let origin = generic::call_origin(function);
            self.check_call_arguments_with_origin(args, &params, None, &origin, None, None);
            return (Type::Unknown, None);
        }
        let call = OrdinaryCall {
            expr,
            callee,
            args,
            expected,
            function,
            origin: generic::call_origin(function),
            diagnostic_start: self.diagnostics.len(),
        };
        let mut inference = OrdinaryArguments::new(&call, &self.environment.adts);
        if !self.solve_ordinary_arguments(&call, &mut inference) {
            self.annotate_inferred_generic_diagnostics(
                call.diagnostic_start,
                function,
                args,
                expected,
            );
            return (Type::Unknown, None);
        }
        if inference.rejected_value {
            self.rejected_call_applications += 1;
        }
        if allow_pending && let Some(pending) = self.pending_ordinary_instance(&call, &inference) {
            let (params, result) = generic::instantiate(function, &inference.solution);
            let admission = crate::types::admission::admit(
                args.len() == params.len(),
                true,
                params.iter().zip(
                    inference
                        .actuals
                        .iter()
                        .map(|actual| &actual.as_ref().unwrap().0),
                ),
                &Default::default(),
                &self.environment.adts,
            )
            .expect("pending call has admitted arguments");
            self.record_call_effects(expr, &call.origin, &admission);
            return (result, Some(pending));
        }
        (self.complete_ordinary_instance(&call, inference), None)
    }

    fn solve_ordinary_arguments(
        &mut self,
        call: &OrdinaryCall<'_>,
        inference: &mut OrdinaryArguments,
    ) -> bool {
        let (params, _) = generic::instantiate(call.function, &inference.solution);
        if self.retry_generic_arguments && generic::needs_independent_probe(&params) {
            let mut constraints = inference.constraints.clone();
            for (index, arg) in call.args.iter().enumerate() {
                if let Some(template) = inference.templates.get(index)
                    && !self.expression_value_is_rejected(arg, Some(&params[index]))
                    && let Some(actual) = self.probe_generic_argument(arg, &params[index])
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

    // Return true when an argument needs another independent constraint before
    // its speculative binding/effect facts can be committed.
    fn infer_ordinary_argument(
        &mut self,
        call: &OrdinaryCall<'_>,
        inference: &mut OrdinaryArguments,
        params: &[Type],
        index: usize,
    ) -> bool {
        let parameter = params.get(index).unwrap_or(&Type::Unknown);
        // A different binder's progress is not a reason to recheck this tree.
        if inference.contexts[index].as_ref() == Some(parameter) {
            return true;
        }
        inference.contexts[index] = Some(parameter.clone());
        let context = call_argument_expected(parameter, &call.origin, None);
        let diagnostics_before = self.diagnostics.len();
        let rejected_before = self.rejected_call_applications;
        let enclosing_annotations_accepted = self.begin_annotation_query();
        let effects_before = self.inferred_effects.len();
        self.begin_binding_inference_transaction();
        let checked_before = std::mem::take(&mut self.checked_call_types);
        let actual = self.check_ordinary_argument_type(call, index, parameter, &context);
        let annotations_accepted = self.end_annotation_query(enclosing_annotations_accepted);
        let rejected_value = self.expression_value_is_rejected(&call.args[index], Some(parameter));
        inference.rejected_value |= rejected_value;
        let diagnostics = &self.diagnostics[diagnostics_before..];
        let incomplete =
            !rejected_value && ordinary_argument_is_incomplete(parameter, &actual, diagnostics);
        if !rejected_value {
            inference.contribute_checked_argument(
                index,
                &actual,
                diagnostics,
                incomplete,
                &self.environment.adts,
            );
        }
        if incomplete {
            self.rollback_binding_inference_transaction();
            inference.deferred_diagnostics[index] = self.diagnostics.split_off(diagnostics_before);
            self.inferred_effects.truncate(effects_before);
        } else {
            inference.deferred_diagnostics[index].clear();
            self.commit_binding_inference_transaction();
            inference.actuals[index] = Some((
                actual,
                self.diagnostics.len() == diagnostics_before
                    && self.rejected_call_applications == rejected_before
                    && annotations_accepted
                    && !rejected_value,
            ));
        }
        self.finish_ordinary_checked_calls(checked_before, !incomplete);
        incomplete
    }

    fn check_ordinary_argument_type(
        &mut self,
        call: &OrdinaryCall<'_>,
        index: usize,
        parameter: &Type,
        context: &ExpectedType,
    ) -> Type {
        let arg = &call.args[index];
        // An incomplete context is a constraint-gathering pass, not permission
        // for each nested call to run its own completion loop. Once this call
        // has gathered all siblings, it retries only with the improved context.
        // This bounds fallback work even when the read-only probe cannot answer.
        let retry = self.retry_generic_arguments;
        self.retry_generic_arguments = retry && !parameter.contains_unknown();
        let actual = self.infer_expr(arg, (parameter != &Type::Unknown).then_some(context));
        self.retry_generic_arguments = retry;
        // Reject fixed outer structure and fixed sibling fields before allowing
        // a nested binder to contribute a bound.
        let declaration = call.function.declaration();
        if declaration.lowering == crate::types::signatures::FunctionLowering::PreludeBuiltin
            || (declaration.package_name.as_deref() == Some("std")
                && declaration.module_name.as_deref() == Some("std::prelude"))
        {
            self.check_prelude_argument_assignable(&declaration.name, index, arg, context, &actual);
        } else {
            self.check_assignable(arg, parameter, &actual, context, "call_argument");
        }
        actual
    }

    // Checked call facts follow the same acceptance boundary as bindings. Keep
    // pre-existing facts, but publish speculative nested facts only on commit.
    pub(super) fn finish_ordinary_checked_calls(
        &mut self,
        mut previous: crate::semantic_model::FunctionCallTypes,
        accepted: bool,
    ) {
        if accepted {
            #[cfg(feature = "typing-oracle")]
            previous.selected_patterns.extend(std::mem::take(
                &mut self.checked_call_types.selected_patterns,
            ));
            previous.completed_locals.extend(std::mem::take(
                &mut self.checked_call_types.completed_locals,
            ));
            previous.pattern_bindings.extend(std::mem::take(
                &mut self.checked_call_types.pattern_bindings,
            ));
            previous.completed_expressions.extend(std::mem::take(
                &mut self.checked_call_types.completed_expressions,
            ));
            previous
                .float_operators
                .extend(std::mem::take(&mut self.checked_call_types.float_operators));
            previous.equality_operands.extend(std::mem::take(
                &mut self.checked_call_types.equality_operands,
            ));
            previous
                .state
                .extend(std::mem::take(&mut self.checked_call_types.state));
            previous
                .row_calls
                .extend(std::mem::take(&mut self.checked_call_types.row_calls));
            previous
                .generic_values
                .extend(std::mem::take(&mut self.checked_call_types.generic_values));
            previous
                .generic
                .extend(std::mem::take(&mut self.checked_call_types.generic));
        }
        self.checked_call_types = previous;
    }

    fn restore_deferred_ordinary_diagnostics(
        &mut self,
        inference: &mut OrdinaryArguments,
        deferred: Vec<usize>,
    ) {
        // Keep the original failure evidence. Rechecking an unchanged subtree
        // here doubles the work at every enclosing unresolved generic call.
        for index in deferred {
            self.diagnostics
                .append(&mut inference.deferred_diagnostics[index]);
        }
    }

    fn report_ordinary_constraint_failure(
        &mut self,
        call: &OrdinaryCall<'_>,
        failure: crate::aggregate_type_join::GenericConstraintFailure,
    ) {
        let failed = failure
            .argument
            .and_then(|index| call.args.get(index))
            .unwrap_or(call.expr);
        let conflict = failure.conflict;
        let context = call_argument_expected(&conflict.expected, &call.origin, None);
        self.push_type_mismatch_diagnostic(
            failed,
            &conflict.expected,
            &conflict.actual,
            &context,
            "generic_call_bound",
        );
    }

    fn complete_ordinary_instance(
        &mut self,
        call: &OrdinaryCall<'_>,
        inference: OrdinaryArguments,
    ) -> Type {
        let OrdinaryCall {
            expr,
            callee,
            args,
            expected,
            function,
            diagnostic_start: start,
            ..
        } = *call;
        if inference.incomplete || inference.solution.iter().any(Type::contains_unknown) {
            if self.diagnostics.len() != start {
                self.annotate_inferred_generic_diagnostics(start, function, args, expected);
            } else if !inference.rejected_value {
                self.inferred_generic_failure(
                    &expr.span,
                    function,
                    "type.generic_ambiguity",
                    "ordinary type arguments are not uniquely determined".to_string(),
                    args,
                    expected,
                );
            }
            if inference.rejected_value {
                return Type::Unknown;
            }
            // Independent, concrete result fields remain useful to an outer
            // instance even while another binder is waiting for context. This
            // is not an accepted instance and publishes no checked call facts.
            let (_, partial) = generic::instantiate(function, &inference.solution);
            return if !self.retry_generic_arguments || partial.contains_unknown() {
                partial
            } else {
                Type::Unknown
            };
        }
        let (params, result) = generic::instantiate(function, &inference.solution);
        let Ok(shape) = crate::semantic_model::GenericCallInstanceData::try_new(
            function,
            inference.solution,
            params,
            result.clone(),
        ) else {
            self.reject_incomplete_call_fact(callee);
            return Type::Unknown;
        };
        if !self.validate_recursive_generic_arguments(callee, function, &shape.ordinary_arguments) {
            return Type::Unknown;
        }
        let Some(admission) =
            self.validate_ordinary_instance(call, &shape.params, &shape.result, inference.actuals)
        else {
            return Type::Unknown;
        };
        let instance = crate::semantic_model::GenericCallInstance::admitted(shape, &admission);
        if args.len() == instance.params.len() {
            self.record_call_effects(expr, &call.origin, &admission);
            self.checked_call_types
                .generic
                .insert(callee.node_id, instance);
        }
        result
    }

    fn validate_ordinary_instance(
        &mut self,
        call: &OrdinaryCall<'_>,
        params: &[Type],
        result: &Type,
        actuals: Vec<Option<(Type, bool)>>,
    ) -> Option<crate::types::admission::Admission> {
        // Suppressed or earlier-phase diagnostics need not be emitted again,
        // but their recovery types still cannot prove argument acceptance.
        let arguments_accepted = actuals
            .iter()
            .all(|actual| actual.as_ref().is_some_and(|(_, accepted)| *accepted));
        #[cfg(feature = "typing-oracle")]
        if let Some(body) = self.observations.as_mut() {
            body.decision(
                &call.origin,
                call.args.len() == params.len(),
                None,
                call.args.iter().zip(&actuals).filter_map(|(arg, value)| {
                    value.as_ref().map(|(actual, valid)| (arg, actual, *valid))
                }),
            );
        }
        let inferred = call
            .args
            .iter()
            .zip(actuals)
            .zip(params.iter())
            .filter_map(|((arg, actual), param)| {
                let (actual, valid) = actual.expect("argument checked");
                valid.then(|| {
                    (
                        arg,
                        call_argument_expected(param, &call.origin, None),
                        actual,
                        valid,
                    )
                })
            })
            .collect::<Vec<_>>();
        let valid =
            self.check_inferred_call_arguments(&inferred, &call.origin, &Default::default());
        if let Some(expected) = call.expected {
            self.check_assignable(call.expr, &expected.ty, result, expected, "call_result");
        }
        self.annotate_inferred_generic_diagnostics(
            call.diagnostic_start,
            call.function,
            call.args,
            call.expected,
        );
        let admission = crate::types::admission::admit(
            call.args.len() == params.len(),
            arguments_accepted && self.diagnostics.len() == call.diagnostic_start,
            inferred
                .iter()
                .map(|(_, expected, actual, _)| (&expected.ty, actual)),
            &Default::default(),
            &self.environment.adts,
        );
        #[cfg(test)]
        crate::types::admission::assert_agreement(
            "ordinary body",
            arguments_accepted && valid && self.diagnostics.len() == call.diagnostic_start,
            &admission,
        );
        #[cfg(feature = "typing-oracle")]
        if let Some(decision) = self
            .observations
            .as_mut()
            .and_then(|body| body.decisions.get_mut(&call.expr.node_id))
        {
            decision.admitted = admission.is_some();
        }
        let _ = valid;
        admission
    }

    fn inferred_generic_failure(
        &mut self,
        span: &SourceSpan,
        function: &FunctionSignature,
        id: &str,
        message: String,
        args: &[Expr],
        expected: Option<&ExpectedType>,
    ) {
        let start = self.diagnostics.len();
        self.generic_call_failure(span, function, id, message);
        self.annotate_inferred_generic_diagnostics(start, function, args, expected);
    }

    fn annotate_inferred_generic_diagnostics(
        &mut self,
        start: usize,
        function: &FunctionSignature,
        args: &[Expr],
        expected: Option<&ExpectedType>,
    ) {
        self.annotate_contextual_call_diagnostics(start, &function.type_parameters, args, expected);
    }

    pub(super) fn annotate_contextual_call_diagnostics(
        &mut self,
        start: usize,
        parameters: &[crate::types::signatures::FunctionTypeParameter],
        args: &[Expr],
        expected: Option<&ExpectedType>,
    ) {
        for diagnostic in &mut self.diagnostics[start..] {
            if !matches!(
                diagnostic.id.as_str(),
                "type.mismatch" | "type.generic_ambiguity"
            ) {
                continue;
            }
            for parameter in parameters {
                diagnostic.related.push(JsonValue::object([
                    ("kind", JsonValue::string("type_parameter_declaration")),
                    ("message", JsonValue::string(format!("Type parameter `{}` declared here; supply an annotation or explicit type arguments if needed.", parameter.name))),
                    ("span", span_json(&parameter.span)),
                ]));
            }
            for (index, arg) in args.iter().enumerate() {
                diagnostic.related.push(JsonValue::object([
                    ("kind", JsonValue::string("generic_argument_bound")),
                    (
                        "message",
                        JsonValue::string(format!(
                            "Argument {} contributes to this call's type constraints.",
                            index + 1
                        )),
                    ),
                    ("span", span_json(&arg.span)),
                ]));
            }
            if let Some(expected) = expected
                && let Some(span) = &expected.origin_span
            {
                diagnostic.related.push(JsonValue::object([
                    ("kind", JsonValue::string("generic_result_context")),
                    (
                        "message",
                        JsonValue::string(format!(
                            "Expected result `{}` constrains this call here.",
                            expected.ty.render()
                        )),
                    ),
                    ("span", span_json(span)),
                ]));
            }
        }
    }
}

struct OrdinaryCall<'a> {
    expr: &'a Expr,
    callee: &'a Expr,
    args: &'a [Expr],
    expected: Option<&'a ExpectedType>,
    function: &'a FunctionSignature,
    origin: crate::semantic_model::CallOrigin,
    diagnostic_start: usize,
}

struct OrdinaryArguments {
    templates: crate::semantic_model::TypeArgs,
    constraints: GenericTypeConstraints,
    solution: Vec<Type>,
    actuals: Vec<Option<(Type, bool)>>,
    contexts: Vec<Option<Type>>,
    deferred_diagnostics: Vec<Vec<Diagnostic>>,
    incomplete: bool,
    rejected_value: bool,
}

impl OrdinaryArguments {
    fn new(call: &OrdinaryCall<'_>, adts: &crate::adt::registry::AdtRegistry) -> Self {
        let (templates, result_template) = generic::constraint_templates(call.function);
        let mut constraints = GenericTypeConstraints::new(call.function.type_parameters.len());
        if let Some(expected) = call.expected {
            constraints.contribute(&result_template, &expected.ty, None, adts);
        }
        let solution = constraints
            .solve(adts)
            .unwrap_or_else(|_| vec![Type::Unknown; call.function.type_parameters.len()]);
        Self {
            templates,
            constraints,
            solution,
            actuals: vec![None; call.args.len()],
            contexts: vec![None; call.args.len()],
            deferred_diagnostics: (0..call.args.len()).map(|_| Vec::new()).collect(),
            incomplete: false,
            rejected_value: false,
        }
    }

    fn contribute_checked_argument(
        &mut self,
        index: usize,
        actual: &Type,
        diagnostics: &[Diagnostic],
        incomplete: bool,
        adts: &crate::adt::registry::AdtRegistry,
    ) {
        // Only a clean or ambiguity-only result supplies independent bounds.
        // A real mismatch may still need a retry to complete unrelated holes,
        // but its actual type must not become constraint evidence.
        if (diagnostics.is_empty()
            || (incomplete && diagnostics.iter().all(ordinary_diagnostic_is_ambiguity)))
            && let Some(template) = self.templates.get(index)
        {
            // An incomplete aggregate can still supply complete sibling fields.
            self.constraints
                .contribute(template, actual, Some(index), adts);
        }
    }
}

fn ordinary_argument_is_incomplete(
    parameter: &Type,
    actual: &Type,
    diagnostics: &[Diagnostic],
) -> bool {
    parameter.contains_unknown()
        && (actual.contains_unknown() || !diagnostics.is_empty())
        // A mismatch in a partial context must be reported against the completed
        // signature when independent siblings fill its holes. Its actual type
        // still supplies no bounds (see contribute_checked_argument).
        && (diagnostics.is_empty()
            || diagnostics.iter().any(|diagnostic| {
                ordinary_diagnostic_is_ambiguity(diagnostic) || diagnostic.id == "type.mismatch"
            }))
}

fn ordinary_diagnostic_is_ambiguity(diagnostic: &Diagnostic) -> bool {
    matches!(
        diagnostic.id.as_str(),
        "type.generic_ambiguity" | "type.inference_ambiguous"
    )
}

#[cfg(test)]
mod tests;

mod pending_local;
pub(in crate::analysis::body) use pending_local::PendingGenericCall;
