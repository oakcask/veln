use super::*;
use crate::call_resolution::generic;

impl FunctionChecker<'_> {
    pub(in crate::analysis::body) fn transparent_generic_scheme(
        &self,
        expr: &Expr,
    ) -> Option<std::sync::Arc<FunctionSignature>> {
        let ExprKind::NamePath { segments, .. } = &expr.kind else {
            return None;
        };
        if let [name] = segments.as_slice()
            && let Some(index) = self.visible_binding_index(name)
        {
            return self.bindings[index].generic_scheme.clone();
        }
        if !matches!(
            self.environment.module_value_path_in_owner(
                segments,
                self.function.module_name.as_deref(),
                self.function.package_name.as_deref(),
            ),
            ModuleValueLookup::Missing
        ) || self.bare_call_is_ambiguous(expr)
        {
            return None;
        }
        // An initializer selects a function value, not the more permissive
        // direct-call boundary used by exact test companions.
        let function = match segments.as_slice() {
            [name] => self
                .environment
                .unqualified_function_in_owner(
                    name,
                    self.function.module_name.as_deref(),
                    self.function.package_name.as_deref(),
                )
                .found(),
            _ => self.environment.function_path_for_value_in_owner(
                segments,
                self.function.module_name.as_deref(),
                self.function.package_name.as_deref(),
            ),
        }?;
        (!function.type_parameters.is_empty()
            && generic::in_local_scheme_scope(function, self.environment))
        .then(|| std::sync::Arc::new(function.clone()))
    }

    pub(in crate::analysis::body) fn local_generic_scheme(
        &self,
        expr: &Expr,
    ) -> Option<std::sync::Arc<FunctionSignature>> {
        let [name] = expr.callee_name_path()? else {
            return None;
        };
        self.bindings[self.visible_binding_index(name)?]
            .generic_scheme
            .clone()
    }

    // Actual calls reference the source binding even when their checked target
    // is the scheme's declaration. Keep this separate from read-only lookup
    // used by probes, and outside the instance's type/effect transaction.
    pub(super) fn reference_local_generic_scheme(
        &mut self,
        expr: &Expr,
    ) -> Option<std::sync::Arc<FunctionSignature>> {
        let [name] = expr.callee_name_path()? else {
            return None;
        };
        let index = self.visible_binding_index(name)?;
        let scheme = self.bindings[index].generic_scheme.clone()?;
        self.record_defer_capture(index, name, expr.span.start.offset);
        Some(scheme)
    }

    #[cfg(feature = "typing-oracle")]
    fn observe_declared_function_value(&mut self, function: &FunctionSignature, expr: &Expr) {
        if let Some(body) = &mut self.observations
            && matches!(
                function.declaration().lowering,
                crate::types::signatures::FunctionLowering::Declared
            )
        {
            let declaration = function.declaration();
            body.reference(
                expr.node_id,
                declaration.node_id,
                &declaration.span,
                declaration.package_name.as_deref(),
            );
        }
    }

    pub(super) fn infer_declared_function_value(
        &mut self,
        function: &FunctionSignature,
        expr: &Expr,
        expected: Option<&ExpectedType>,
    ) -> Type {
        #[cfg(feature = "typing-oracle")]
        self.observe_declared_function_value(function, expr);
        if function.refused_divisor_return {
            self.divisor_admission.rejected_results.insert(expr.node_id);
            self.rejected_call_applications += 1;
            return function.ty();
        }
        let joint_scheme = !function.type_parameters.is_empty()
            && generic::in_local_scheme_scope(function, self.environment)
            && !generic::in_direct_scope(function, self.environment);
        // A declaration can still present its unchanged rigid callable type.
        // If that shape fits a complete context, it must not accidentally admit
        // unsupported joint selection just because its binders are unused.
        let selects_declaration = joint_scheme
            && expected.is_some_and(|expected| {
                generic::complete_function_context(&expected.ty)
                    && crate::type_relations::is_assignable_with_registry(
                        &expected.ty,
                        &function.ty(),
                        &self.environment.adts,
                    )
            });
        if joint_scheme
            && (self.local_generic_scheme(expr).is_some()
                || function.alias_declaration.is_some()
                || selects_declaration)
        {
            self.generic_call_failure(
                &expr.span,
                function,
                "type.explicit_type_arguments",
                "joint generic function value requires an explicit call".to_string(),
            );
            return Type::Unknown;
        }
        if function.type_parameters.is_empty()
            || !generic::in_direct_scope(function, self.environment)
        {
            return function.ty();
        }
        let Some(expected) =
            expected.filter(|expected| generic::complete_function_context(&expected.ty))
        else {
            self.generic_call_failure(
                &expr.span,
                function,
                "type.generic_ambiguity",
                "generic function value requires a complete monomorphic function type".to_string(),
            );
            return Type::Unknown;
        };
        match generic::function_value_instance(function, &expected.ty, &self.environment.adts) {
            Ok(instance) => {
                if !self.validate_recursive_generic_arguments(
                    expr,
                    function,
                    &instance.ordinary_arguments,
                ) {
                    return Type::Unknown;
                }
                let ty = instance.ty.as_type().clone();
                self.checked_call_types
                    .generic_values
                    .insert(expr.node_id, instance);
                ty
            }
            Err(failure) => {
                self.report_function_value_failure(function, expr, expected, failure);
                Type::Unknown
            }
        }
    }

    fn report_function_value_failure(
        &mut self,
        function: &FunctionSignature,
        expr: &Expr,
        expected: &ExpectedType,
        failure: generic::FunctionValueFailure,
    ) {
        let (id, message) = match failure {
            generic::FunctionValueFailure::Ambiguous => (
                "type.generic_ambiguity",
                "ordinary type arguments are not uniquely determined".to_string(),
            ),
            generic::FunctionValueFailure::Incompatible => (
                "type.mismatch",
                format!("generic function cannot satisfy `{}`", expected.ty.render()),
            ),
        };
        self.generic_call_failure(&expr.span, function, id, message);
        let diagnostic = self.diagnostics.last_mut().expect("selection diagnostic");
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
        if let Some(span) = &expected.origin_span {
            diagnostic.related.push(JsonValue::object([
                ("kind", JsonValue::string("generic_function_context")),
                (
                    "message",
                    JsonValue::string(format!(
                        "Expected function type `{}` fixed here.",
                        expected.ty.render()
                    )),
                ),
                ("span", span_json(span)),
            ]));
        }
    }
}
