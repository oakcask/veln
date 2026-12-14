use super::*;

#[derive(Clone, Copy)]
enum SchemaOperation {
    Decode,
    Encode,
    Validate,
}

struct SchemaOperationMetadata {
    name: &'static str,
    detail: &'static str,
    unresolved_eligibility: &'static str,
}

impl SchemaOperation {
    fn metadata(self) -> SchemaOperationMetadata {
        match self {
            Self::Decode => SchemaOperationMetadata {
                name: "decode",
                detail: "decode_step",
                unresolved_eligibility: "eligible binary schema",
            },
            Self::Encode => SchemaOperationMetadata {
                name: "encode",
                detail: "encode",
                unresolved_eligibility: "eligible schema encode helper",
            },
            Self::Validate => SchemaOperationMetadata {
                name: "validate",
                detail: "runtime_validate",
                unresolved_eligibility: "eligible format-neutral schema",
            },
        }
    }
}

fn schema_operation_failure(
    operation: SchemaOperation,
    symbol: &str,
    kind: SchemaReferenceErrorKind,
    resolved_kind: Option<&str>,
) -> (&'static str, String) {
    let reason = match kind {
        SchemaReferenceErrorKind::Unresolved | SchemaReferenceErrorKind::SelectedWithoutHelper => {
            "unresolved_schema"
        }
        SchemaReferenceErrorKind::Private => "private_schema",
        SchemaReferenceErrorKind::WrongKind => "wrong_kind",
        SchemaReferenceErrorKind::Ambiguous => "ambiguous_target",
    };
    let metadata = operation.metadata();
    let operation_name = metadata.name;
    let message = match (kind, resolved_kind) {
        (SchemaReferenceErrorKind::Private, _) => {
            format!("schema {operation_name} expression schema `{symbol}` is private")
        }
        (SchemaReferenceErrorKind::WrongKind, Some(kind)) => {
            format!(
                "schema {operation_name} expression target `{symbol}` is a {kind}, not a schema"
            )
        }
        (SchemaReferenceErrorKind::Ambiguous, Some(kind)) => format!(
            "schema {operation_name} expression target `{symbol}` is ambiguous between a schema and a {kind}"
        ),
        (SchemaReferenceErrorKind::Ambiguous, None) => format!(
            "schema {operation_name} expression target `{symbol}` is ambiguous in the schema namespace"
        ),
        _ => format!(
            "schema {operation_name} expression cannot resolve `{symbol}` as an {}",
            metadata.unresolved_eligibility,
        ),
    };
    (reason, message)
}

fn schema_operation_details(
    expr: &Expr,
    operation: SchemaOperation,
    symbol: &str,
    reason: &str,
    resolved_kind: Option<&str>,
    current_module: Option<&str>,
    companion_target_module: Option<&str>,
) -> JsonValue {
    let mut details = vec![
        ("phase", JsonValue::string("body_analysis")),
        ("node_id", JsonValue::string(expr.node_id.display("expr"))),
        ("schema_path", JsonValue::string(symbol)),
        ("operation", JsonValue::string(operation.metadata().detail)),
        ("reason", JsonValue::string(reason)),
    ];
    if let Some(kind) = resolved_kind {
        details.push(("resolved_kind", JsonValue::string(kind)));
    }
    if let Some(target_module) = companion_target_module {
        if let Some(current_module) = current_module {
            details.push(("companion_module", JsonValue::string(current_module)));
        }
        details.push(("companion_target_module", JsonValue::string(target_module)));
    }
    JsonValue::object(details)
}

fn companion_schema_target_related(target_module: &str) -> JsonValue {
    JsonValue::object([
        ("kind", JsonValue::string("companion_target")),
        (
            "message",
            JsonValue::string(format!(
                "This test companion may access private schemas only from target module `{target_module}`."
            )),
        ),
        ("target_module", JsonValue::string(target_module)),
    ])
}

impl<'a> FunctionChecker<'a> {
    pub(in crate::analysis::body) fn infer_schema_decode(
        &mut self,
        expr: &Expr,
        schema: &[String],
        input: &Expr,
        base: &Expr,
    ) -> Type {
        let input_expected = ExpectedType {
            ty: Type::named("ByteView", Vec::new()),
            source: ExpectedTypeSource::DeclaredParameter,
            origin_node_id: expr.node_id,
            origin_span: Some(expr.span.clone()),
            declaration_span: None,
            origin_message: "Schema decode input must be a ByteView.",
        };
        let input_actual = self.infer_expr(input, Some(&input_expected));
        #[cfg(feature = "typing-oracle")]
        let input_diagnostics = self.diagnostics.len();
        self.check_assignable(
            input,
            &input_expected.ty,
            &input_actual,
            &input_expected,
            "schema_decode_input",
        );

        #[cfg(feature = "typing-oracle")]
        let input_admitted = self.diagnostics.len() == input_diagnostics;
        let base_expected = ExpectedType {
            ty: Type::named("ByteOffset", Vec::new()),
            source: ExpectedTypeSource::DeclaredParameter,
            origin_node_id: expr.node_id,
            origin_span: Some(expr.span.clone()),
            declaration_span: None,
            origin_message: "Schema decode base offset must be a ByteOffset.",
        };
        let base_actual = self.infer_expr(base, Some(&base_expected));
        #[cfg(feature = "typing-oracle")]
        let base_diagnostics = self.diagnostics.len();
        self.check_assignable(
            base,
            &base_expected.ty,
            &base_actual,
            &base_expected,
            "schema_decode_base_offset",
        );

        let Some(signature) = self.environment.schema_decode_step_signature_in_owner(
            schema,
            self.function.module_name.as_deref(),
            self.function.package_name.as_deref(),
        ) else {
            self.push_schema_decode_expression_diagnostic(expr, schema);
            return Type::Unknown;
        };
        #[cfg(feature = "typing-oracle")]
        observe_schema_operation(
            self.observations.as_deref_mut(),
            expr,
            signature,
            input_admitted && self.diagnostics.len() == base_diagnostics,
        );
        signature.return_type.clone()
    }

    pub(in crate::analysis::body) fn push_schema_decode_expression_diagnostic(
        &mut self,
        expr: &Expr,
        schema: &[String],
    ) {
        self.push_schema_operation_expression_diagnostic(
            expr,
            schema,
            SchemaOperation::Decode,
            None,
        );
    }

    pub(in crate::analysis::body) fn infer_schema_encode(
        &mut self,
        expr: &Expr,
        schema: &[String],
        value: &Expr,
    ) -> Type {
        let Some(signature) = self
            .environment
            .schema_encode_signature_in_owner(
                schema,
                self.function.module_name.as_deref(),
                self.function.package_name.as_deref(),
            )
            .cloned()
        else {
            self.infer_expr(value, None);
            self.push_schema_encode_expression_diagnostic(expr, schema);
            return Type::Unknown;
        };
        let Some(value_type) = signature.params.first().cloned() else {
            self.infer_expr(value, None);
            self.push_schema_encode_expression_diagnostic(expr, schema);
            return Type::Unknown;
        };
        let value_expected = ExpectedType {
            ty: value_type,
            source: ExpectedTypeSource::SchemaEncodeParameter,
            origin_node_id: expr.node_id,
            origin_span: Some(expr.span.clone()),
            declaration_span: None,
            origin_message: "Schema encode value must match the schema-local visible record.",
        };
        let value_actual = self.infer_expr(value, Some(&value_expected));
        #[cfg(feature = "typing-oracle")]
        let value_diagnostics = self.diagnostics.len();
        self.check_schema_encode_assignable(
            value,
            &value_expected.ty,
            &value_actual,
            &value_expected,
            "schema_encode_value",
        );
        #[cfg(feature = "typing-oracle")]
        observe_schema_operation(
            self.observations.as_deref_mut(),
            expr,
            &signature,
            self.diagnostics.len() == value_diagnostics,
        );
        signature.return_type
    }

    pub(in crate::analysis::body) fn push_schema_encode_expression_diagnostic(
        &mut self,
        expr: &Expr,
        schema: &[String],
    ) {
        if let Some(unsupported) = self.environment.unsupported_schema_encode_field(
            schema,
            self.function.module_name.as_deref(),
            self.function.package_name.as_deref(),
        ) {
            self.diagnostics
                .push(format_neutral_schema_encode_helper_diagnostic(
                    &unsupported.schema_name,
                    &unsupported.schema_span,
                    &unsupported.field,
                ));
        }
        self.push_schema_operation_expression_diagnostic(
            expr,
            schema,
            SchemaOperation::Encode,
            None,
        );
    }

    pub(in crate::analysis::body) fn infer_schema_validate(
        &mut self,
        expr: &Expr,
        schema: &[String],
        schema_spans: &[SourceSpan],
        value: &Expr,
        base: &Expr,
    ) -> Type {
        let signature = self
            .environment
            .schema_runtime_validation_signature_in_owner(
                schema,
                self.function.module_name.as_deref(),
                self.function.package_name.as_deref(),
            )
            .cloned();
        let value_expected = signature
            .as_ref()
            .and_then(|signature| signature.params.first())
            .cloned()
            .map(|ty| ExpectedType {
                ty,
                source: ExpectedTypeSource::DeclaredParameter,
                origin_node_id: expr.node_id,
                origin_span: Some(expr.span.clone()),
                declaration_span: None,
                origin_message: "Schema validation value must match the erased schema record.",
            });
        let value_actual = self.infer_expr(value, value_expected.as_ref());
        #[cfg(feature = "typing-oracle")]
        let value_diagnostics = self.diagnostics.len();
        if let Some(expected) = &value_expected {
            self.check_assignable(
                value,
                &expected.ty,
                &value_actual,
                expected,
                "schema_validation_value",
            );
        }
        #[cfg(feature = "typing-oracle")]
        let value_admitted = self.diagnostics.len() == value_diagnostics;
        let offset_expected = ExpectedType {
            ty: Type::named("ByteOffset", Vec::new()),
            source: ExpectedTypeSource::DeclaredParameter,
            origin_node_id: expr.node_id,
            origin_span: Some(expr.span.clone()),
            declaration_span: None,
            origin_message: "Schema validation offset must be a ByteOffset.",
        };
        let offset_actual = self.infer_expr(base, Some(&offset_expected));
        #[cfg(feature = "typing-oracle")]
        let offset_diagnostics = self.diagnostics.len();
        self.check_assignable(
            base,
            &offset_expected.ty,
            &offset_actual,
            &offset_expected,
            "schema_validation_offset",
        );
        let Some(signature) = signature else {
            let mut schema_span = schema_spans.first().cloned();
            if let (Some(span), Some(last)) = (&mut schema_span, schema_spans.last()) {
                span.end = last.end;
            }
            self.push_schema_operation_expression_diagnostic(
                expr,
                schema,
                SchemaOperation::Validate,
                schema_span.as_ref(),
            );
            return Type::Unknown;
        };
        #[cfg(feature = "typing-oracle")]
        observe_schema_operation(
            self.observations.as_deref_mut(),
            expr,
            &signature,
            value_admitted && self.diagnostics.len() == offset_diagnostics,
        );
        signature.return_type
    }

    fn push_schema_operation_expression_diagnostic(
        &mut self,
        expr: &Expr,
        schema: &[String],
        operation: SchemaOperation,
        primary_span: Option<&SourceSpan>,
    ) {
        let symbol = if schema.is_empty() {
            "<missing>".to_string()
        } else {
            schema.join("::")
        };
        let current_module = self.function.module_name.as_deref();
        let error = self.environment.schema_reference_error_in_owner(
            schema,
            current_module,
            self.function.package_name.as_deref(),
        );
        #[cfg(feature = "typing-oracle")]
        if !schema.is_empty()
            && let Some(body) = self.observations.as_deref_mut()
        {
            let reason = match error.kind {
                SchemaReferenceErrorKind::Unresolved => "unresolved",
                SchemaReferenceErrorKind::SelectedWithoutHelper => "selected_without_helper",
                SchemaReferenceErrorKind::Private => "private",
                SchemaReferenceErrorKind::WrongKind => "wrong_kind",
                SchemaReferenceErrorKind::Ambiguous => "ambiguous",
            };
            body.schema_selection_failures
                .insert(expr.node_id.as_u32(), reason);
        }
        let (reason, message) =
            schema_operation_failure(operation, &symbol, error.kind, error.resolved_kind);
        let companion_target_module = if error.kind == SchemaReferenceErrorKind::Private {
            self.environment
                .companion_schema_access_target(current_module)
        } else {
            None
        };
        let mut diagnostic = Diagnostic::new(
            format!("schema.{}_expression", operation.metadata().name),
            Severity::Error,
            DiagnosticKind::Type,
            message,
            Some(primary_span.unwrap_or(&expr.span).clone()),
            schema_operation_details(
                expr,
                operation,
                &symbol,
                reason,
                error.resolved_kind,
                current_module,
                companion_target_module,
            ),
        );
        if let Some(target_module) = companion_target_module {
            diagnostic
                .related
                .push(companion_schema_target_related(target_module));
        }
        self.diagnostics.push(diagnostic);
    }
}

#[cfg(feature = "typing-oracle")]
fn observe_schema_operation(
    body: Option<&mut crate::typing_oracle::observations::Body>,
    expr: &Expr,
    signature: &crate::types::signatures::FunctionSignature,
    admitted: bool,
) {
    if let Some(body) = body
        && let Some(operation) =
            crate::typing_oracle::observations::SchemaOperation::resolved(signature, admitted)
    {
        body.schema_operations.insert(expr.node_id, operation);
    }
}
