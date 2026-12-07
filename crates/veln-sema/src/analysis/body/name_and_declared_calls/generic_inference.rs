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
        let start = self.diagnostics.len();
        let origin = generic::call_origin(function);
        let (templates, result_template) = generic::constraint_templates(function);
        let mut constraints = GenericTypeConstraints::new(function.type_parameters.len());
        if let Some(expected) = expected {
            constraints.contribute(&result_template, &expected.ty, None, &self.environment.adts);
        }
        let unknowns = || vec![Type::Unknown; function.type_parameters.len()];
        let mut solution = constraints
            .solve(&self.environment.adts)
            .unwrap_or_else(|_| unknowns());
        let mut actuals = vec![None; args.len()];
        let mut pending = (0..args.len()).collect::<Vec<_>>();
        loop {
            let (params, _) = generic::instantiate(function, &solution);
            let mut deferred = Vec::new();
            for index in pending {
                let arg = &args[index];
                let parameter = params.get(index).unwrap_or(&Type::Unknown);
                let context = call_argument_expected(parameter, &origin, None);
                let diagnostics_before = self.diagnostics.len();
                let effects_before = self.inferred_effects.len();
                self.begin_binding_inference_transaction();
                let actual =
                    self.infer_expr(arg, (parameter != &Type::Unknown).then_some(&context));
                // Reject fixed outer structure and fixed sibling fields before
                // allowing any nested binder to contribute a bound.
                self.check_assignable(arg, parameter, &actual, &context, "call_argument");
                let diagnostics = &self.diagnostics[diagnostics_before..];
                let incomplete = parameter.contains_unknown()
                    && (actual.contains_unknown() || !diagnostics.is_empty())
                    && diagnostics.iter().all(|diagnostic| {
                        matches!(
                            diagnostic.id.as_str(),
                            "type.generic_ambiguity" | "type.inference_ambiguous"
                        )
                    });
                if let Some(template) = templates.get(index) {
                    // Even an incomplete aggregate can supply complete sibling fields.
                    if diagnostics.is_empty() {
                        constraints.contribute(
                            template,
                            &actual,
                            Some(index),
                            &self.environment.adts,
                        );
                    }
                }
                if incomplete {
                    self.rollback_binding_inference_transaction();
                    self.diagnostics.truncate(diagnostics_before);
                    self.inferred_effects.truncate(effects_before);
                    deferred.push(index);
                } else {
                    self.commit_binding_inference_transaction();
                    actuals[index] = Some((actual, self.diagnostics.len() == diagnostics_before));
                }
            }
            let next = constraints.solve(&self.environment.adts);
            match next {
                Ok(next) if !deferred.is_empty() && next != solution => {
                    solution = next;
                    pending = deferred;
                }
                Ok(next) => {
                    solution = next;
                    // No new information can unblock these expressions. Check them
                    // once without speculation so independent diagnostics survive.
                    let (params, _) = generic::instantiate(function, &solution);
                    for index in deferred {
                        let context = call_argument_expected(
                            params.get(index).unwrap_or(&Type::Unknown),
                            &origin,
                            None,
                        );
                        let before = self.diagnostics.len();
                        let actual = self.infer_expr(&args[index], Some(&context));
                        actuals[index] = Some((actual, self.diagnostics.len() == before));
                    }
                    break;
                }
                Err(failure) => {
                    // Continue checking deferred expressions even after conflicting
                    // independent bounds; a failed instance must not hide errors.
                    for index in deferred {
                        self.infer_expr(&args[index], None);
                    }
                    let failed = failure
                        .argument
                        .and_then(|index| args.get(index))
                        .unwrap_or(expr);
                    let conflict = failure.conflict;
                    let context = call_argument_expected(&conflict.expected, &origin, None);
                    self.push_type_mismatch_diagnostic(
                        failed,
                        &conflict.expected,
                        &conflict.actual,
                        &context,
                        "generic_call_bound",
                    );
                    self.annotate_inferred_generic_diagnostics(start, function, args, expected);
                    return Type::Unknown;
                }
            }
        }
        if solution.iter().any(Type::contains_unknown) {
            if self.diagnostics.len() != start {
                self.annotate_inferred_generic_diagnostics(start, function, args, expected);
                return Type::Unknown;
            }
            self.inferred_generic_failure(
                &expr.span,
                function,
                "type.generic_ambiguity",
                "ordinary type arguments are not uniquely determined".to_string(),
                args,
                expected,
            );
            return Type::Unknown;
        }
        if !self.validate_recursive_generic_arguments(callee, function, &solution) {
            return Type::Unknown;
        }
        let (params, result) = generic::instantiate(function, &solution);
        let inferred = args
            .iter()
            .zip(actuals)
            .zip(params.iter())
            .filter_map(|((arg, actual), param)| {
                let (actual, valid) = actual.expect("argument checked");
                valid.then(|| {
                    (
                        arg,
                        call_argument_expected(param, &origin, None),
                        actual,
                        valid,
                    )
                })
            })
            .collect();
        let valid_arguments =
            self.check_inferred_call_arguments(inferred, &origin, &Default::default());
        if let Some(expected) = expected {
            self.check_assignable(expr, &expected.ty, &result, expected, "call_result");
        }
        self.annotate_inferred_generic_diagnostics(start, function, args, expected);
        if valid_arguments && self.diagnostics.len() == start {
            if args.len() != params.len() {
                return result;
            }
            self.record_call_effects(expr, &origin, &Default::default());
            self.checked_call_types.generic.insert(
                callee.node_id,
                generic::GenericCallInstance {
                    target_name: function.target_name.clone(),
                    params,
                    result: result.clone(),
                    callsite: function.callsite,
                },
            );
            result
        } else {
            Type::Unknown
        }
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
