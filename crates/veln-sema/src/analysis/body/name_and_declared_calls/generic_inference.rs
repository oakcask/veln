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
        if self.bare_call_is_ambiguous(callee)
            || matches!(callee.callee_name_path(), Some([name]) if self.visible_binding_index(name).is_some())
        {
            return None;
        }
        let function = generic::direct_function(callee, self.function, self.environment)?;
        if function.type_parameters.is_empty()
            || !generic::in_direct_scope(function, self.environment)
        {
            return None;
        }
        let diagnostic_start = self.diagnostics.len();
        self.begin_binding_inference_transaction();
        let result = self.infer_ordinary_instance(expr, callee, args, expected, function);
        if self.diagnostics.len() == diagnostic_start
            && !result.contains_unknown()
            && args.len() == function.params.len()
        {
            self.commit_binding_inference_transaction();
        } else {
            self.rollback_binding_inference_transaction();
        }
        Some(result)
    }

    fn infer_ordinary_instance(
        &mut self,
        expr: &Expr,
        callee: &Expr,
        args: &[Expr],
        expected: Option<&ExpectedType>,
        function: &FunctionSignature,
    ) -> Type {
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
            return Type::Unknown;
        }
        self.complete_ordinary_instance(&call, inference)
    }

    fn solve_ordinary_arguments(
        &mut self,
        call: &OrdinaryCall<'_>,
        inference: &mut OrdinaryArguments,
    ) -> bool {
        let mut pending = (0..call.args.len()).collect::<Vec<_>>();
        loop {
            let (params, _) = generic::instantiate(call.function, &inference.solution);
            let deferred = pending
                .into_iter()
                .filter(|&index| self.infer_ordinary_argument(call, inference, &params, index))
                .collect::<Vec<_>>();
            match inference.constraints.solve(&self.environment.adts) {
                Ok(next) if !deferred.is_empty() && next != inference.solution => {
                    inference.solution = next;
                    pending = deferred;
                }
                Ok(next) => {
                    inference.solution = next;
                    self.finish_deferred_ordinary_arguments(call, inference, deferred);
                    return true;
                }
                Err(failure) => {
                    self.report_ordinary_constraint_failure(call, deferred, failure);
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
        let arg = &call.args[index];
        let parameter = params.get(index).unwrap_or(&Type::Unknown);
        let context = call_argument_expected(parameter, &call.origin, None);
        let diagnostics_before = self.diagnostics.len();
        let effects_before = self.inferred_effects.len();
        self.begin_binding_inference_transaction();
        let actual = self.infer_expr(arg, (parameter != &Type::Unknown).then_some(&context));
        // Reject fixed outer structure and fixed sibling fields before allowing
        // a nested binder to contribute a bound.
        self.check_assignable(arg, parameter, &actual, &context, "call_argument");
        let diagnostics = &self.diagnostics[diagnostics_before..];
        let incomplete = ordinary_argument_is_incomplete(parameter, &actual, diagnostics);
        if diagnostics.is_empty()
            && let Some(template) = inference.templates.get(index)
        {
            // An incomplete aggregate can still supply complete sibling fields.
            inference.constraints.contribute(
                template,
                &actual,
                Some(index),
                &self.environment.adts,
            );
        }
        if incomplete {
            self.rollback_binding_inference_transaction();
            self.diagnostics.truncate(diagnostics_before);
            self.inferred_effects.truncate(effects_before);
        } else {
            self.commit_binding_inference_transaction();
            inference.actuals[index] = Some((actual, self.diagnostics.len() == diagnostics_before));
        }
        incomplete
    }

    fn finish_deferred_ordinary_arguments(
        &mut self,
        call: &OrdinaryCall<'_>,
        inference: &mut OrdinaryArguments,
        deferred: Vec<usize>,
    ) {
        // No new facts can unblock these expressions. Check them once without
        // speculation so independent diagnostics survive.
        let (params, _) = generic::instantiate(call.function, &inference.solution);
        for index in deferred {
            let context = call_argument_expected(
                params.get(index).unwrap_or(&Type::Unknown),
                &call.origin,
                None,
            );
            let before = self.diagnostics.len();
            let actual = self.infer_expr(&call.args[index], Some(&context));
            inference.actuals[index] = Some((actual, self.diagnostics.len() == before));
        }
    }

    fn report_ordinary_constraint_failure(
        &mut self,
        call: &OrdinaryCall<'_>,
        deferred: Vec<usize>,
        failure: crate::aggregate_type_join::GenericConstraintFailure,
    ) {
        // A failed instance must not hide errors in dependent expressions.
        for index in deferred {
            self.infer_expr(&call.args[index], None);
        }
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
        if inference.solution.iter().any(Type::contains_unknown) {
            if self.diagnostics.len() != start {
                self.annotate_inferred_generic_diagnostics(start, function, args, expected);
            } else {
                self.inferred_generic_failure(
                    &expr.span,
                    function,
                    "type.generic_ambiguity",
                    "ordinary type arguments are not uniquely determined".to_string(),
                    args,
                    expected,
                );
            }
            return Type::Unknown;
        }
        if !self.validate_recursive_generic_arguments(callee, function, &inference.solution) {
            return Type::Unknown;
        }
        let (params, result) = generic::instantiate(function, &inference.solution);
        if !self.validate_ordinary_instance(call, &params, &result, inference.actuals) {
            return Type::Unknown;
        }
        if args.len() == params.len() {
            self.record_call_effects(expr, &call.origin, &Default::default());
            self.checked_call_types.generic.insert(
                callee.node_id,
                crate::semantic_model::GenericCallInstance {
                    target_name: function.target_name.clone(),
                    params,
                    result: result.clone(),
                    callsite: function.callsite,
                },
            );
        }
        result
    }

    fn validate_ordinary_instance(
        &mut self,
        call: &OrdinaryCall<'_>,
        params: &[Type],
        result: &Type,
        actuals: Vec<Option<(Type, bool)>>,
    ) -> bool {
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
            .collect();
        let valid = self.check_inferred_call_arguments(inferred, &call.origin, &Default::default());
        if let Some(expected) = call.expected {
            self.check_assignable(call.expr, &expected.ty, result, expected, "call_result");
        }
        self.annotate_inferred_generic_diagnostics(
            call.diagnostic_start,
            call.function,
            call.args,
            call.expected,
        );
        valid && self.diagnostics.len() == call.diagnostic_start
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
        for diagnostic in &mut self.diagnostics[start..] {
            if !matches!(
                diagnostic.id.as_str(),
                "type.mismatch" | "type.generic_ambiguity"
            ) {
                continue;
            }
            for parameter in &function.type_parameters {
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
        && diagnostics.iter().all(|diagnostic| {
            matches!(
                diagnostic.id.as_str(),
                "type.generic_ambiguity" | "type.inference_ambiguous"
            )
        })
}
