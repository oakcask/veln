use super::*;

impl FunctionChecker<'_> {
    pub(super) fn inferred_generic_failure(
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

    pub(super) fn annotate_inferred_generic_diagnostics(
        &mut self,
        start: usize,
        function: &FunctionSignature,
        args: &[Expr],
        expected: Option<&ExpectedType>,
    ) {
        self.annotate_contextual_call_diagnostics(start, &function.type_parameters, args, expected);
    }

    pub(in crate::analysis::body::name_and_declared_calls) fn annotate_contextual_call_diagnostics(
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
