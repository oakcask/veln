use super::*;
use crate::types::signatures::FunctionSignature;

// Keep operand shape tied to the operation; encode never has a base operand.
pub(super) enum SchemaOperation<'e> {
    Decode { input: &'e Expr, base: &'e Expr },
    Encode { value: &'e Expr },
    Validate { value: &'e Expr, base: &'e Expr },
}

impl SchemaOperation<'_> {
    fn signature(&self, lowerer: &CoreLowerer<'_>, schema: &[String]) -> Option<FunctionSignature> {
        let lookup = match self {
            Self::Decode { .. } => TypeEnvironment::schema_decode_step_signature_in_owner,
            Self::Encode { .. } => TypeEnvironment::schema_encode_signature_in_owner,
            Self::Validate { .. } => TypeEnvironment::schema_runtime_validation_signature_in_owner,
        };
        lookup(
            lowerer.environment,
            schema,
            lowerer.function.module_name.as_deref(),
            lowerer.function.package_name.as_deref(),
        )
        .cloned()
    }

    fn blocker_reason(&self) -> &'static str {
        match self {
            Self::Decode { .. } => "schema_decode_expression",
            Self::Encode { .. } => "schema_encode_expression",
            Self::Validate { .. } => "schema_validate_expression",
        }
    }

    fn target(&self, signature: &FunctionSignature, schema: &[String]) -> CoreCallTarget {
        let name = |prefix| {
            signature
                .target_name
                .strip_prefix(prefix)
                .unwrap_or_else(|| schema.last().map(String::as_str).unwrap_or("<missing>"))
                .to_string()
        };
        match self {
            Self::Decode { .. } => {
                CoreCallTarget::SchemaDecodeStep(name(SCHEMA_DECODE_STEP_TARGET_PREFIX))
            }
            Self::Encode { .. }
                if signature
                    .target_name
                    .starts_with(SCHEMA_NEUTRAL_ENCODE_TARGET_PREFIX) =>
            {
                CoreCallTarget::SchemaNeutralEncode(name(SCHEMA_NEUTRAL_ENCODE_TARGET_PREFIX))
            }
            Self::Encode { .. } => CoreCallTarget::SchemaEncode(name(SCHEMA_ENCODE_TARGET_PREFIX)),
            Self::Validate { .. } => CoreCallTarget::SchemaRefinementValidate(name(
                SCHEMA_REFINEMENT_VALIDATE_TARGET_PREFIX,
            )),
        }
    }
}

impl CoreLowerer<'_> {
    pub(super) fn lower_schema_operation(
        &mut self,
        expr: &Expr,
        schema: &[String],
        operation: SchemaOperation<'_>,
    ) -> CoreExpr {
        let signature = operation.signature(self, schema);
        let params = signature
            .as_ref()
            .map(|signature| signature.params.iter().map(core_type).collect::<Vec<_>>());
        let (value, base) = match operation {
            SchemaOperation::Decode { input, base } => (input, Some(base)),
            SchemaOperation::Encode { value } => (value, None),
            SchemaOperation::Validate { value, base } => (value, Some(base)),
        };
        let fallback = matches!(operation, SchemaOperation::Decode { .. })
            .then(|| CoreType::named("ByteView", Vec::new()));
        let value = self.lower_expr(
            value,
            params
                .as_ref()
                .and_then(|params| params.first())
                .or(fallback.as_ref()),
        );
        let mut args = vec![value];
        if let Some(base) = base {
            args.push(
                self.lower_expr(
                    base,
                    params
                        .as_ref()
                        .and_then(|params| params.get(1))
                        .or(Some(&CoreType::named("ByteOffset", Vec::new()))),
                ),
            );
        }
        // Even unresolved operations lower every operand first, preserving
        // nested blockers and their source order before the outer blocker.
        let Some(signature) = signature else {
            self.blockers.push(CoreBlocker::UnsupportedExpression {
                node_id: expr.node_id,
                reason: operation.blocker_reason().to_string(),
            });
            return self.core_expr(expr, CoreType::Unknown, CoreExprKind::Missing);
        };
        self.core_expr(
            expr,
            core_type(&signature.return_type),
            CoreExprKind::Call {
                target: operation.target(&signature, schema),
                args,
            },
        )
    }
}
