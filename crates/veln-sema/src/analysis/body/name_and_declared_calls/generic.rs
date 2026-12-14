use super::*;
use crate::call_resolution::generic;

impl FunctionChecker<'_> {
    pub(super) fn infer_explicit_generic_call(
        &mut self,
        expr: &Expr,
        callee: &Expr,
        args: &[Expr],
        expected: Option<&ExpectedType>,
    ) -> Option<Type> {
        if !matches!(callee.kind, ExprKind::TypeApply { .. }) {
            return None;
        }
        #[cfg(feature = "typing-oracle")]
        if let Some(body) = &mut self.observations {
            body.resolved_type_arguments.remove(&callee.node_id);
        }
        let local_scheme = self.reference_local_generic_scheme(callee);
        if local_scheme.is_none()
            && let Some([name]) = callee.callee_name_path()
            && let Some(index) = self.visible_binding_index(name)
        {
            self.reject_monomorphic_type_application(index, callee, args);
            return Some(Type::Unknown);
        }
        let function = local_scheme
            .as_deref()
            .or_else(|| generic::explicit_function(callee, self.function, self.environment))?;
        #[cfg(feature = "typing-oracle")]
        self.observe_explicit_alias(callee, function, local_scheme.is_some());
        let diagnostic_start = self.diagnostics.len();
        let checked_before = std::mem::take(&mut self.checked_call_types);
        self.begin_binding_inference_transaction();
        let (result, substitutions) =
            self.infer_explicit_generic_instance(expr, callee, args, function);
        let valid_result = self.check_explicit_generic_result(
            expr,
            expected,
            &result,
            function,
            substitutions.is_some(),
        );
        self.annotate_explicit_argument_mismatches(diagnostic_start, callee, function);
        let accepted =
            substitutions.is_some() && self.diagnostics.len() == diagnostic_start && valid_result;
        if accepted {
            self.commit_explicit_generic_call(expr, function, substitutions.as_ref().unwrap());
        } else {
            // Keep independent argument diagnostics, but publish no tentative
            // completion of an enclosing local (including transparent aliases).
            self.rollback_binding_inference_transaction();
        }
        self.finish_ordinary_checked_calls(checked_before, accepted);
        Some(
            if !accepted && !generic::in_direct_scope(function, self.environment) {
                Type::Unknown
            } else {
                result
            },
        )
    }

    #[cfg(feature = "typing-oracle")]
    fn observe_explicit_alias(&mut self, callee: &Expr, function: &FunctionSignature, local: bool) {
        use crate::typing_oracle::observations::{SchemeAliasSource, SchemeAliasTarget};

        let ExprKind::TypeApply { callee: name, .. } = &callee.kind else {
            return;
        };
        let source = if local {
            let Some([name]) = name.callee_name_path() else {
                return;
            };
            let Some((key, _)) = self.local_names.get(name) else {
                return;
            };
            SchemeAliasSource::Local(key.clone())
        } else if function.alias_declaration.is_some() {
            SchemeAliasSource::Public(function.name.clone())
        } else {
            return;
        };
        if let Some(body) = &mut self.observations
            && let Some(declaration) = body.scheme_declaration(function)
        {
            body.scheme_alias_targets.insert(
                name.node_id,
                SchemeAliasTarget {
                    declaration,
                    source,
                },
            );
        }
    }

    fn commit_explicit_generic_call(
        &mut self,
        expr: &Expr,
        function: &FunctionSignature,
        substitutions: &crate::types::admission::Admission,
    ) {
        let origin = generic::explicit_call_origin(function, self.environment);
        self.record_call_effects(expr, &origin, substitutions);
        self.commit_binding_inference_transaction();
    }

    fn check_explicit_generic_result(
        &mut self,
        expr: &Expr,
        expected: Option<&ExpectedType>,
        result: &Type,
        function: &FunctionSignature,
        valid_arguments: bool,
    ) -> bool {
        let Some(expected) = expected else {
            return true;
        };
        let valid = is_assignable_with_registry(&expected.ty, result, &self.environment.adts);
        if !valid && valid_arguments && !generic::in_direct_scope(function, self.environment) {
            self.check_assignable(expr, &expected.ty, result, expected, "call_result");
        }
        valid
    }

    fn reject_monomorphic_type_application(&mut self, index: usize, callee: &Expr, args: &[Expr]) {
        let mut diagnostic = Diagnostic::new(
            "type.explicit_type_arguments",
            Severity::Error,
            DiagnosticKind::Type,
            "monomorphic value does not accept type arguments",
            Some(callee.span.clone()),
            JsonValue::object([("phase", JsonValue::string("type"))]),
        );
        if let Some(origin) = &self.bindings[index].type_origin {
            diagnostic.related.push(JsonValue::object([
                ("kind", JsonValue::string("type_origin")),
                (
                    "message",
                    JsonValue::string("Monomorphic function type fixed here."),
                ),
                ("span", span_json(&origin.span)),
            ]));
        }
        self.diagnostics.push(diagnostic);
        let checked_before = std::mem::take(&mut self.checked_call_types);
        self.begin_binding_inference_transaction();
        self.infer_unconstrained_arguments(args);
        self.rollback_binding_inference_transaction();
        self.finish_ordinary_checked_calls(checked_before, false);
    }

    fn infer_explicit_generic_instance(
        &mut self,
        expr: &Expr,
        callee: &Expr,
        args: &[Expr],
        function: &FunctionSignature,
    ) -> (Type, Option<crate::types::admission::Admission>) {
        let ExprKind::TypeApply { type_args, .. } = &callee.kind else {
            unreachable!("explicit generic callee");
        };
        if !self.validate_explicit_generic_target(callee, function, type_args.len()) {
            self.infer_unconstrained_arguments(args);
            return (Type::Unknown, None);
        }
        let valid_arity = self.validate_scheme_call_arity(expr, callee, args.len(), function);
        let Some(arguments) = self.parse_explicit_generic_arguments(callee) else {
            self.infer_unconstrained_arguments(args);
            return (Type::Unknown, None);
        };
        if !self.validate_recursive_generic_arguments(callee, function, &arguments) {
            self.infer_unconstrained_arguments(args);
            return (Type::Unknown, None);
        }
        let instance = generic::explicit_instance(function, &arguments, self.environment);
        let origin = generic::explicit_call_origin(function, self.environment);
        if !valid_arity {
            // Complete written ordinary types are independent context even on
            // this arity exit. Never solve the rejected call's row: mask it
            // before checking only the supplied prefix (extras have no context).
            let params = instance
                .params
                .iter()
                .map(|param| {
                    instance.call_bound_row.as_deref().map_or_else(
                        || param.clone(),
                        |row| crate::effect_rows::mask_call_bound_effect_row(param, row),
                    )
                })
                .collect::<Vec<_>>();
            self.check_call_arguments_with_origin(args, &params, None, &origin, None, None);
            return (Type::Unknown, None);
        }
        let substitutions = self.check_call_arguments_with_origin(
            args,
            &instance.params,
            None,
            &origin,
            None,
            instance.call_bound_row.as_deref(),
        );
        let written_arguments =
            generic::explicit_arguments(callee, self.function, self.environment);
        let resolved_arguments = written_arguments.is_some();
        #[cfg(feature = "typing-oracle")]
        if let Some(body) = &mut self.observations
            && let Some(arguments) = &written_arguments
            && let Some(resolved) = arguments
                .iter()
                .map(crate::typing_oracle::observations::ObservedType::ground)
                .collect::<Option<Vec<_>>>()
        {
            body.resolved_type_arguments
                .insert(callee.node_id, resolved);
        }
        let result = if resolved_arguments && let Some(substitutions) = &substitutions {
            self.instantiate_explicit_call_rows(
                callee,
                function,
                arguments,
                instance,
                substitutions,
            )
        } else {
            instance.result
        };
        // Earlier name-resolution failures also reject enclosing argument
        // transactions, even when a fixed result supplies a recovery shape
        // and this phase has no new diagnostic to report.
        if !resolved_arguments {
            self.rejected_call_applications += 1;
        }
        (result, substitutions.filter(|_| resolved_arguments))
    }

    // Preserve the admitted ordinary and row-substituted instance for lowering.
    // Direct-scope calls cross the same publication boundary as aliases.
    fn instantiate_explicit_call_rows(
        &mut self,
        callee: &Expr,
        function: &FunctionSignature,
        arguments: Vec<Type>,
        instance: generic::ExplicitCallShape,
        substitutions: &crate::types::admission::Admission,
    ) -> Type {
        let result = instantiate_effect_rows_in_type(&instance.result, substitutions);
        let params = instance
            .params
            .iter()
            .map(|param| instantiate_effect_rows_in_type(param, substitutions))
            .collect();
        let Ok(accepted) = crate::semantic_model::GenericCallInstance::try_new(
            substitutions,
            function,
            arguments,
            params,
            result.clone(),
        ) else {
            self.reject_incomplete_call_fact(callee);
            return Type::Unknown;
        };
        self.checked_call_types
            .generic
            .insert(callee.node_id, accepted);
        if !self.binding_inference_transactions.is_empty() {
            self.binding_inference_changes.push(
                super::super::BindingInferenceChange::CompletedGenericCall {
                    callee: callee.node_id,
                },
            );
        }
        result
    }

    pub(super) fn validate_scheme_call_arity(
        &mut self,
        expr: &Expr,
        _callee: &Expr,
        actual: usize,
        function: &FunctionSignature,
    ) -> bool {
        if actual == function.params.len() {
            return true;
        }
        let expected = function.params.len();
        let mut diagnostic = Diagnostic::new(
            "core.call_arity_mismatch",
            Severity::Error,
            DiagnosticKind::Type,
            format!("call expects {expected} argument(s), but got {actual}"),
            Some(expr.span.clone()),
            JsonValue::object([
                ("phase", JsonValue::string("type")),
                ("node_id", JsonValue::string(expr.node_id.display("expr"))),
                ("reason", JsonValue::string("call_arity_mismatch")),
                (
                    "facts",
                    JsonValue::object([
                        (
                            "expected_argument_count",
                            JsonValue::Number(expected as i64),
                        ),
                        ("actual_argument_count", JsonValue::Number(actual as i64)),
                    ]),
                ),
            ]),
        );
        diagnostic.related.push(generic::declaration_note(function));
        self.diagnostics.push(diagnostic);
        false
    }

    fn validate_explicit_generic_target(
        &mut self,
        callee: &Expr,
        function: &FunctionSignature,
        argument_count: usize,
    ) -> bool {
        if argument_count != function.type_parameters.len() || function.type_parameters.is_empty() {
            self.generic_call_failure(
                &callee.span,
                function,
                "type.type_argument_count",
                format!(
                    "expected {} type argument(s), but found {}",
                    function.type_parameters.len(),
                    argument_count
                ),
            );
            return false;
        }
        if !generic::in_explicit_direct_scope(function, self.environment) {
            self.generic_call_failure(
                &callee.span,
                function,
                "type.explicit_type_arguments",
                "this function does not support explicit ordinary type arguments".to_string(),
            );
            return false;
        }
        true
    }

    pub(super) fn parse_explicit_generic_arguments(&mut self, callee: &Expr) -> Option<Vec<Type>> {
        let ExprKind::TypeApply {
            type_args,
            type_arg_paths,
            type_arg_effect_labels,
            type_arg_refinements,
            ..
        } = &callee.kind
        else {
            return None;
        };
        let mut arguments = Vec::new();
        for (((argument, paths), refinements), labels) in type_args
            .iter()
            .zip(type_arg_paths)
            .zip(type_arg_refinements)
            .zip(type_arg_effect_labels)
        {
            let span = paths
                .first()
                .map(|path| &path.application_span)
                .unwrap_or(&callee.span);
            self.diagnostics
                .extend(super::super::super::check_explicit_type_effect_labels(
                    argument,
                    span,
                    labels,
                    self.function,
                    self.environment,
                ));
            let parsed = self.parse_annotation(
                argument,
                (refinements, paths),
                callee.node_id,
                span,
                ExpectedTypeSource::DeclaredParameter,
                "Explicit type argument fixed here.",
            )?;
            arguments.push(parsed.ty);
        }
        Some(arguments)
    }

    pub(super) fn validate_recursive_generic_arguments(
        &mut self,
        callee: &Expr,
        function: &FunctionSignature,
        arguments: &[Type],
    ) -> bool {
        let type_arg_paths = match &callee.kind {
            ExprKind::TypeApply { type_arg_paths, .. } => Some(type_arg_paths),
            _ => None,
        };
        if self
            .environment
            .same_recursive_group(self.function, function)
        {
            let caller =
                crate::types::TypeParameterIdentityContext::function_parameters(self.function);
            let identities = caller
                .into_iter()
                .map(|parameter| parameter.identity)
                .collect::<Vec<_>>();
            if let Some(index) = generic::changing_recursive_argument(arguments, &identities) {
                let argument = &arguments[index];
                let span = type_arg_paths
                    .and_then(|paths| paths.get(index))
                    .and_then(|paths| paths.first())
                    .map(|path| &path.application_span)
                    .unwrap_or(&callee.span);
                self.generic_call_failure(
                    span,
                    function,
                    "type.polymorphic_recursion",
                    format!(
                        "recursive type argument `{}` changes the rigid instance",
                        argument.render()
                    ),
                );
                return false;
            }
        }
        true
    }

    fn annotate_explicit_argument_mismatches(
        &mut self,
        diagnostic_start: usize,
        callee: &Expr,
        function: &FunctionSignature,
    ) {
        for diagnostic in &mut self.diagnostics[diagnostic_start..] {
            if diagnostic.id == "type.mismatch" {
                diagnostic.related.push(JsonValue::object([
                    ("kind", JsonValue::string("explicit_instantiation")),
                    (
                        "message",
                        JsonValue::string(
                            "Explicit type arguments fix this call's parameter types here.",
                        ),
                    ),
                    ("span", span_json(&callee.span)),
                ]));
                if let Some(binder) = self.environment.explicit_generic_effect_binder(function) {
                    diagnostic.related.push(JsonValue::object([
                        ("kind", JsonValue::string("effect_parameter_declaration")),
                        (
                            "message",
                            JsonValue::string(format!(
                                "Effect row `{}` declared here.",
                                binder.name
                            )),
                        ),
                        ("span", span_json(&binder.span)),
                    ]));
                }
                for parameter in &function.type_parameters {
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
            }
        }
    }

    pub(super) fn generic_call_failure(
        &mut self,
        span: &SourceSpan,
        function: &FunctionSignature,
        id: &str,
        message: String,
    ) {
        let mut diagnostic = Diagnostic::new(
            id,
            Severity::Error,
            DiagnosticKind::Type,
            message,
            Some(span.clone()),
            JsonValue::object([
                ("phase", JsonValue::string("type")),
                (
                    "expected_type_argument_count",
                    JsonValue::Number(function.type_parameters.len() as i64),
                ),
            ]),
        );
        diagnostic.related.push(generic::declaration_note(function));
        self.diagnostics.push(diagnostic);
    }
}

#[cfg(test)]
mod tests;
