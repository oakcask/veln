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
        let function = generic::explicit_function(callee, self.function, self.environment)?;
        let diagnostic_start = self.diagnostics.len();
        self.begin_binding_inference_transaction();
        let (result, valid_arguments) =
            self.infer_explicit_generic_instance(expr, callee, args, function);
        let valid_result = expected.is_none_or(|expected| {
            is_assignable_with_registry(&expected.ty, &result, &self.environment.adts)
        });
        if valid_arguments && self.diagnostics.len() == diagnostic_start && valid_result {
            self.commit_binding_inference_transaction();
        } else {
            // Keep independent argument diagnostics, but publish no tentative
            // completion of an enclosing local (including transparent aliases).
            self.rollback_binding_inference_transaction();
        }
        Some(result)
    }

    fn infer_explicit_generic_instance(
        &mut self,
        expr: &Expr,
        callee: &Expr,
        args: &[Expr],
        function: &FunctionSignature,
    ) -> (Type, bool) {
        let ExprKind::TypeApply { type_args, .. } = &callee.kind else {
            unreachable!("explicit generic callee");
        };
        if !self.validate_explicit_generic_target(callee, function, type_args.len()) {
            self.infer_unconstrained_arguments(args);
            return (Type::Unknown, false);
        }
        let Some(arguments) = self.parse_explicit_generic_arguments(callee) else {
            self.infer_unconstrained_arguments(args);
            return (Type::Unknown, false);
        };
        if !self.validate_recursive_generic_arguments(callee, function, &arguments) {
            self.infer_unconstrained_arguments(args);
            return (Type::Unknown, false);
        }
        let (params, result) = generic::instantiate(function, &arguments);
        let origin = generic::call_origin(function);
        let diagnostic_start = self.diagnostics.len();
        let effects = self.check_call_arguments(args, &params, None, &origin);
        let resolved_arguments =
            generic::explicit_arguments(callee, self.function, self.environment).is_some();
        if resolved_arguments && let Some(effects) = &effects {
            self.record_call_effects(expr, &origin, effects);
        }
        self.annotate_explicit_argument_mismatches(diagnostic_start, callee, function);
        // Earlier name-resolution failures also reject this transaction, even
        // when an unresolved, unused binder causes no argument mismatch here.
        (result, effects.is_some() && resolved_arguments)
    }

    fn validate_explicit_generic_target(
        &mut self,
        callee: &Expr,
        function: &FunctionSignature,
        argument_count: usize,
    ) -> bool {
        // Explicit arguments never bypass a lexical value binding.
        if matches!(callee.callee_name_path(), Some([name]) if self.visible_binding_index(name).is_some())
        {
            self.generic_call_failure(
                &callee.span,
                function,
                "type.explicit_type_arguments",
                "type arguments require a direct generic function".to_string(),
            );
            return false;
        }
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
        if !generic::in_direct_scope(function, self.function, self.environment) {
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

    fn parse_explicit_generic_arguments(&mut self, callee: &Expr) -> Option<Vec<Type>> {
        let ExprKind::TypeApply {
            type_args,
            type_arg_paths,
            type_arg_refinements,
            ..
        } = &callee.kind
        else {
            return None;
        };
        let mut arguments = Vec::new();
        for ((argument, paths), refinements) in type_args
            .iter()
            .zip(type_arg_paths)
            .zip(type_arg_refinements)
        {
            let span = paths
                .first()
                .map(|path| &path.application_span)
                .unwrap_or(&callee.span);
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

    fn validate_recursive_generic_arguments(
        &mut self,
        callee: &Expr,
        function: &FunctionSignature,
        arguments: &[Type],
    ) -> bool {
        let ExprKind::TypeApply { type_arg_paths, .. } = &callee.kind else {
            return false;
        };
        if self
            .environment
            .same_recursive_group(self.function, function)
        {
            let caller =
                crate::types::TypeParameterIdentityContext::function_parameters(self.function);
            for (index, argument) in arguments.iter().enumerate() {
                let same = caller.get(index).is_some_and(|parameter| matches!(argument,
                    Type::Named { identity, args, .. } if args.is_empty() && identity.as_ref() == parameter.identity));
                if !same {
                    let span = type_arg_paths
                        .get(index)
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

    fn generic_call_failure(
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
        diagnostic.related.push(JsonValue::object([
            ("kind", JsonValue::string("generic_declaration")),
            (
                "message",
                JsonValue::string(format!(
                    "Function `{}` declares {} ordinary type parameter(s).",
                    function.name,
                    function.type_parameters.len()
                )),
            ),
            ("span", span_json(&function.span)),
        ]));
        self.diagnostics.push(diagnostic);
    }
}
