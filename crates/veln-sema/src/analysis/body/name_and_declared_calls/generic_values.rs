use super::*;
use crate::call_resolution::generic;

impl FunctionChecker<'_> {
    pub(super) fn infer_declared_function_value(
        &mut self,
        function: &FunctionSignature,
        expr: &Expr,
        expected: Option<&ExpectedType>,
    ) -> Type {
        let Some(expected) = expected.filter(|expected| {
            generic::complete_function_context(&expected.ty)
                && !function.type_parameters.is_empty()
                && generic::in_direct_scope(function, self.environment)
        }) else {
            return function.ty();
        };
        match generic::function_value_instance(function, &expected.ty, &self.environment.adts) {
            Ok((arguments, instance)) => {
                if !self.validate_recursive_generic_arguments(expr, function, &arguments) {
                    return Type::Unknown;
                }
                let ty = instance.ty.clone();
                self.checked_call_types
                    .generic_values
                    .insert(expr.node_id, instance);
                ty
            }
            Err(failure) => {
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
                Type::Unknown
            }
        }
    }
}
