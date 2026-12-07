use super::*;

// A pending initializer owns one monotype, never the declaration's scheme.
// Retain constraints and checked argument types, not executable argument trees.
pub(in crate::analysis::body) struct PendingGenericCall {
    function: FunctionSignature,
    callee: Expr,
    span: SourceSpan,
    argument_spans: Vec<SourceSpan>,
    actuals: Vec<Type>,
    constraints: GenericTypeConstraints,
    solution: Vec<Type>,
}

impl FunctionChecker<'_> {
    pub(super) fn pending_ordinary_instance(
        &self,
        call: &OrdinaryCall<'_>,
        inference: &OrdinaryArguments,
    ) -> Option<std::sync::Arc<PendingGenericCall>> {
        if inference.incomplete
            || self.diagnostics.len() != call.diagnostic_start
            || call.args.len() != call.function.params.len()
            || !inference.solution.iter().any(Type::contains_unknown)
            || inference.actuals.iter().any(|actual| {
                actual
                    .as_ref()
                    .is_none_or(|(ty, valid)| !valid || ty.contains_unknown())
            })
        {
            return None;
        }
        if !unresolved_parameters_occur_in_result(call.function, &inference.solution) {
            return None;
        }
        Some(std::sync::Arc::new(PendingGenericCall {
            function: call.function.clone(),
            callee: call.callee.clone(),
            span: call.expr.span.clone(),
            argument_spans: call.args.iter().map(|arg| arg.span.clone()).collect(),
            actuals: inference
                .actuals
                .iter()
                .map(|actual| actual.as_ref().unwrap().0.clone())
                .collect(),
            constraints: inference.constraints.clone(),
            solution: inference.solution.clone(),
        }))
    }

    pub(in crate::analysis::body) fn complete_pending_generic_local(
        &mut self,
        index: usize,
        group: usize,
        expr: &Expr,
        expected: Option<&ExpectedType>,
    ) -> Type {
        let current = self.binding_type(index);
        let Some(expected) = expected.filter(|expected| !expected.ty.contains_unknown()) else {
            return current;
        };
        let pending = self.transparent_alias_groups[group]
            .pending_generic_call
            .as_ref()
            .unwrap()
            .clone();
        let template = pending.result_template();
        // Solve a copy. A rejected context must not add bounds, publish a call,
        // or complete any alias of this binding.
        let mut constraints = pending.constraints.clone();
        constraints.contribute(&template, &expected.ty, None, &self.environment.adts);
        let start = self.diagnostics.len();
        let solution = match constraints.solve(&self.environment.adts) {
            Ok(solution) => solution,
            Err(failure) => {
                self.push_type_mismatch_diagnostic(
                    expr,
                    &failure.conflict.expected,
                    &failure.conflict.actual,
                    expected,
                    "generic_call_bound",
                );
                pending.annotate_completion(&mut self.diagnostics[start..]);
                return Type::Unknown;
            }
        };
        if solution.iter().any(Type::contains_unknown) {
            return current;
        }
        let (params, result) = generic::instantiate(&pending.function, &solution);
        for (parameter, actual) in params.iter().zip(&pending.actuals) {
            self.check_assignable(expr, parameter, actual, expected, "generic_call_bound");
        }
        self.check_assignable(expr, &expected.ty, &result, expected, "call_result");
        self.validate_recursive_generic_arguments(&pending.callee, &pending.function, &solution);
        if self.diagnostics.len() != start {
            pending.annotate_completion(&mut self.diagnostics[start..]);
            // The use already has its failed fact. Do not let its enclosing
            // assignment diagnose the same fixed result structure again.
            return Type::Unknown;
        }
        self.publish_pending_generic_local(index, group, pending, params, &result);
        result
    }

    fn publish_pending_generic_local(
        &mut self,
        index: usize,
        group: usize,
        pending: std::sync::Arc<PendingGenericCall>,
        params: crate::semantic_model::TypeArgs,
        result: &Type,
    ) {
        self.set_binding_type(index, result.clone());
        if let Some(transaction) = self.binding_inference_transactions.last() {
            if group < transaction.alias_group_count {
                self.binding_inference_changes
                    .push(BindingInferenceChange::PendingGenericCall {
                        group,
                        pending: pending.clone(),
                    });
            }
            self.binding_inference_changes
                .push(BindingInferenceChange::CompletedGenericCall {
                    callee: pending.callee.node_id,
                });
        }
        self.transparent_alias_groups[group].pending_generic_call = None;
        self.checked_call_types.generic.insert(
            pending.callee.node_id,
            crate::semantic_model::GenericCallInstance {
                target_name: pending.function.target_name.clone(),
                params,
                result: result.clone(),
                callsite: pending.function.callsite,
            },
        );
    }
}

impl PendingGenericCall {
    fn result_template(&self) -> Type {
        // Already known portions are part of the binding's monotype. Project
        // the new context only into its unresolved declaration parameters.
        let arguments = self
            .solution
            .iter()
            .enumerate()
            .map(|(index, ty)| {
                if ty.contains_unknown() {
                    Type::named(format!("$param{index}"), vec![])
                } else {
                    ty.clone()
                }
            })
            .collect::<Vec<_>>();
        generic::instantiate(&self.function, &arguments).1
    }

    pub(in crate::analysis::body) fn annotate_incomplete(&self, diagnostic: &mut Diagnostic) {
        diagnostic.related.push(self.initializer_note());
        for (parameter, ty) in self.function.type_parameters.iter().zip(&self.solution) {
            if ty.contains_unknown() {
                diagnostic.related.push(JsonValue::object([
                    ("kind", JsonValue::string("type_parameter_declaration")),
                    ("message", JsonValue::string(format!("Type parameter `{}` is unresolved in this initializer; supply an annotation or explicit type arguments.", parameter.name))),
                    ("span", span_json(&parameter.span)),
                ]));
            }
        }
    }

    fn initializer_note(&self) -> JsonValue {
        JsonValue::object([
            ("kind", JsonValue::string("generic_initializer")),
            (
                "message",
                JsonValue::string("This call initializes the pending monomorphic instance."),
            ),
            ("span", span_json(&self.span)),
        ])
    }

    fn annotate_completion(&self, diagnostics: &mut [Diagnostic]) {
        for diagnostic in diagnostics {
            diagnostic.related.push(self.initializer_note());
            diagnostic
                .related
                .push(generic::declaration_note(&self.function));
            for parameter in &self.function.type_parameters {
                diagnostic.related.push(JsonValue::object([
                    ("kind", JsonValue::string("type_parameter_declaration")),
                    (
                        "message",
                        JsonValue::string(format!(
                            "Type parameter `{}` declared here.",
                            parameter.name
                        )),
                    ),
                    ("span", span_json(&parameter.span)),
                ]));
            }
            for (index, span) in self.argument_spans.iter().enumerate() {
                diagnostic.related.push(JsonValue::object([
                    ("kind", JsonValue::string("generic_argument_bound")),
                    (
                        "message",
                        JsonValue::string(format!(
                            "Argument {} contributes a retained constraint to this initializer.",
                            index + 1
                        )),
                    ),
                    ("span", span_json(span)),
                ]));
            }
        }
    }
}

fn unresolved_parameters_occur_in_result(function: &FunctionSignature, solution: &[Type]) -> bool {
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
