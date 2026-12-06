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

type ResolvedHandler = Option<(String, Vec<String>, String)>;

struct ResolvedPerformedOperation {
    effect: String,
    operation: EffectOperationSignature,
}

fn find_performed_operation(
    effect: &EffectSignature,
    operation_name: &str,
) -> Result<ResolvedPerformedOperation, String> {
    let effect_name = effect.qualified_name.clone();
    effect
        .operations
        .iter()
        .find(|operation| operation.name == operation_name)
        .cloned()
        .map(|operation| ResolvedPerformedOperation {
            effect: effect_name.clone(),
            operation,
        })
        .ok_or(effect_name)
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
        SchemaReferenceErrorKind::Unresolved => "unresolved_schema",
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
    pub(in crate::analysis) fn infer_expr(
        &mut self,
        expr: &Expr,
        expected: Option<&ExpectedType>,
    ) -> Type {
        if let Some(inferred) = self.infer_atomic_expr(expr, expected) {
            return inferred;
        }
        match &expr.kind {
            ExprKind::Call { callee, args } => self.infer_call(expr, callee, args, expected),
            ExprKind::Perform {
                effect,
                effect_span,
                operation,
                operation_span,
                args,
            } => self.infer_perform(expr, effect, effect_span, operation, operation_span, args),
            ExprKind::Handle { body, entries } => self.infer_handle(expr, body, entries, expected),
            ExprKind::SchemaDecode {
                schema,
                input,
                base,
            } => self.infer_schema_decode(expr, schema, input, base),
            ExprKind::SchemaEncode { schema, value } => {
                self.infer_schema_encode(expr, schema, value)
            }
            ExprKind::SchemaValidate {
                schema,
                schema_spans,
                value,
                base,
            } => self.infer_schema_validate(expr, schema, schema_spans, value, base),
            ExprKind::FieldAccess {
                base,
                field,
                field_span,
            } => self.infer_field_access(expr, base, field, field_span),
            ExprKind::Try {
                expr: inner,
                question_span,
            } => self.infer_try_with_defer_restriction(expr, inner, question_span, expected),
            ExprKind::Record(fields) => self.infer_record(expr, fields, expected),
            ExprKind::Dict(entries) => self.infer_dict(expr, entries, expected),
            ExprKind::List(items) => self.infer_list(expr, items, expected),
            ExprKind::Match { scrutinee, arms } => {
                self.infer_match(expr, scrutinee, arms, expected)
            }
            ExprKind::If {
                condition,
                then_branch,
                else_if_branches,
                else_branch,
            } => self.infer_if(
                expr,
                condition,
                then_branch,
                else_if_branches,
                else_branch,
                expected,
            ),
            ExprKind::Begin { body, .. } | ExprKind::BranchBody { body, .. } => {
                self.infer_begin_body(body, expected)
            }
            ExprKind::Prefix { op, expr } => self.infer_prefix(*op, expr, expected),
            ExprKind::Binary { op, left, right } => self.infer_binary(*op, left, right, expected),
            ExprKind::Missing
            | ExprKind::Hole { .. }
            | ExprKind::NamePath { .. }
            | ExprKind::StringLiteral(_)
            | ExprKind::IntLiteral(_)
            | ExprKind::FloatLiteral { .. }
            | ExprKind::BoolLiteral(_)
            | ExprKind::Unit
            | ExprKind::TypeApply { .. } => unreachable!("atomic expression handled above"),
        }
    }

    fn infer_atomic_expr(&mut self, expr: &Expr, expected: Option<&ExpectedType>) -> Option<Type> {
        match &expr.kind {
            ExprKind::Missing => Some(Type::Unknown),
            ExprKind::Hole { name, satisfy } => {
                if let Some(satisfy) = satisfy {
                    self.check_satisfy_clause(expr, satisfy, expected);
                }
                self.push_hole_diagnostic(expr, name.as_deref(), satisfy.as_ref(), expected);
                Some(
                    expected
                        .map(|expected| expected.ty.clone())
                        .unwrap_or(Type::Unknown),
                )
            }
            ExprKind::NamePath { segments, .. } => {
                Some(self.infer_name_path(segments, expr, expected))
            }
            ExprKind::StringLiteral(_) => Some(Type::string()),
            ExprKind::IntLiteral(_) => Some(Type::int()),
            ExprKind::FloatLiteral { .. } => Some(Type::float()),
            ExprKind::BoolLiteral(_) => Some(Type::bool()),
            ExprKind::Unit => Some(Type::unit()),
            ExprKind::TypeApply { .. } => Some(Type::Unknown),
            _ => None,
        }
    }

    fn infer_try_with_defer_restriction(
        &mut self,
        expr: &Expr,
        inner: &Expr,
        question_span: &SourceSpan,
        expected: Option<&ExpectedType>,
    ) -> Type {
        if let Some(block_span) = self.defer_blocks.last().cloned() {
            self.push_defer_restriction_diagnostic(DeferRestrictionDiagnostic {
                id: "defer.propagation",
                message: "deferred block cannot use `?`".to_string(),
                node_id: expr.node_id.display("expr"),
                span: question_span.clone(),
                reason: "result_propagation",
                repair: "Handle the `Result` inside the deferred block instead of propagating it with `?`.",
                repair_span: block_span,
            });
        }
        self.infer_try(expr, inner, expected)
    }

    fn resolve_performed_operation(
        &mut self,
        expr: &Expr,
        effect_path: &[String],
        effect_span: &SourceSpan,
        operation_name: &str,
        operation_span: &SourceSpan,
        args: &[Expr],
    ) -> Option<ResolvedPerformedOperation> {
        match self.environment.resolve_user_effect_path_in_owner(
            effect_path,
            self.function.module_name.as_deref(),
            self.function.package_name.as_deref(),
        ) {
            UserEffectPathResolution::Found(effect) => {
                match find_performed_operation(effect, operation_name) {
                    Ok(resolved) => Some(resolved),
                    Err(effect_name) => {
                        self.infer_unconstrained_arguments(args);
                        self.diagnostics.push(Diagnostic::new(
                            "effect.unknown_operation",
                            Severity::Error,
                            DiagnosticKind::Effect,
                            format!("effect `{effect_name}` has no operation `{operation_name}`"),
                            Some(operation_span.clone()),
                            effect_details(expr.node_id.display("expr"), "perform_expression"),
                        ));
                        None
                    }
                }
            }
            UserEffectPathResolution::PrivateCompanionTargetMismatch { effect, access } => {
                self.infer_unconstrained_arguments(args);
                self.diagnostics
                    .push(private_companion_effect_target_diagnostic(
                        expr.node_id.display("expr"),
                        "perform_expression",
                        &effect_path.join("::"),
                        effect,
                        access,
                        effect_span.clone(),
                    ));
                None
            }
            UserEffectPathResolution::QuarantinedImportTarget => {
                self.infer_unconstrained_arguments(args);
                None
            }
            UserEffectPathResolution::Missing => {
                self.infer_unconstrained_arguments(args);
                self.diagnostics.push(Diagnostic::new(
                    "effect.unknown",
                    Severity::Error,
                    DiagnosticKind::Effect,
                    format!("performed effect `{}` is not known", effect_path.join("::")),
                    Some(effect_span.clone()),
                    effect_details(expr.node_id.display("expr"), "perform_expression"),
                ));
                None
            }
        }
    }

    pub(super) fn infer_perform(
        &mut self,
        expr: &Expr,
        effect_path: &[String],
        effect_span: &SourceSpan,
        operation_name: &str,
        operation_span: &SourceSpan,
        args: &[Expr],
    ) -> Type {
        let Some(resolved) = self.resolve_performed_operation(
            expr,
            effect_path,
            effect_span,
            operation_name,
            operation_span,
            args,
        ) else {
            return Type::Unknown;
        };
        let effect_name = resolved.effect;
        let operation = resolved.operation;

        let origin = CallOrigin {
            node_id: operation.node_id,
            span: operation.name_span.clone(),
            declaration_span: Some(operation.name_span.clone()),
            symbol: format!("{effect_name}::{operation_name}"),
            effects: vec![effect_name.clone()],
            schema_encode: false,
        };
        self.check_call_arguments(args, &operation.params, None, &origin);
        self.inferred_effects.push(EffectUse {
            effect: effect_name,
            node_id: expr.node_id,
            span: expr.span.clone(),
            kind: "perform_expression",
            symbol: origin.symbol,
        });
        operation.return_type.clone()
    }

    pub(super) fn infer_handle(
        &mut self,
        expr: &Expr,
        body: &Expr,
        entries: &[veln_ast::HandlerApplication],
        expected: Option<&ExpectedType>,
    ) -> Type {
        let before_handle = self.inferred_effects.len();
        let (resolved, argument_effects) = self.infer_handler_entries(expr, entries, before_handle);
        let body_ty = self.infer_expr(body, expected);
        let retained = self.inferred_effects.split_off(before_handle);
        self.inferred_effects.extend(Self::retain_handler_effects(
            expr,
            entries,
            resolved,
            argument_effects,
            retained,
        ));
        body_ty
    }

    fn infer_handler_entries(
        &mut self,
        expr: &Expr,
        entries: &[veln_ast::HandlerApplication],
        before_handle: usize,
    ) -> (Vec<ResolvedHandler>, Vec<Vec<EffectUse>>) {
        let mut resolved = Vec::with_capacity(entries.len());
        let mut argument_effects = Vec::with_capacity(entries.len());
        for entry in entries {
            resolved.push(self.infer_handler_entry(expr, entry));
            argument_effects.push(self.inferred_effects.split_off(before_handle));
        }
        (resolved, argument_effects)
    }

    fn infer_handler_entry(
        &mut self,
        expr: &Expr,
        entry: &veln_ast::HandlerApplication,
    ) -> ResolvedHandler {
        let resolution = self.environment.handler_path_in_owner(
            &entry.handler,
            self.function.module_name.as_deref(),
            self.function.package_name.as_deref(),
        );
        match resolution {
            HandlerPathResolution::Found(handler) => {
                let handler = handler.clone();
                self.check_call_arguments(
                    &entry.args,
                    &handler.params,
                    None,
                    &CallOrigin {
                        node_id: expr.node_id,
                        span: entry.handler_span.clone(),
                        declaration_span: None,
                        symbol: handler.qualified_name.clone(),
                        effects: handler.effects.clone(),
                        schema_encode: false,
                    },
                );
                Some((handler.effect, handler.effects, handler.qualified_name))
            }
            HandlerPathResolution::PrivateCompanionTargetMismatch { handler, access } => {
                self.infer_unconstrained_arguments(&entry.args);
                self.diagnostics
                    .push(private_companion_handler_target_diagnostic(
                        expr.node_id.display("expr"),
                        "handle_expression",
                        &entry.handler.join("::"),
                        handler,
                        access,
                        entry.handler_span.clone(),
                    ));
                None
            }
            HandlerPathResolution::QuarantinedImportTarget => {
                self.infer_unconstrained_arguments(&entry.args);
                None
            }
            HandlerPathResolution::Missing => {
                self.infer_unconstrained_arguments(&entry.args);
                self.diagnostics.push(Diagnostic::new(
                    "handler.unknown",
                    Severity::Error,
                    DiagnosticKind::Effect,
                    format!("handler `{}` is not known", entry.handler.join("::")),
                    Some(entry.handler_span.clone()),
                    effect_details(expr.node_id.display("expr"), "handle_expression"),
                ));
                None
            }
        }
    }

    fn retain_handler_effects(
        expr: &Expr,
        entries: &[veln_ast::HandlerApplication],
        resolved: Vec<ResolvedHandler>,
        argument_effects: Vec<Vec<EffectUse>>,
        body_effects: Vec<EffectUse>,
    ) -> Vec<EffectUse> {
        let mut first_handler_by_effect = HashMap::new();
        for (index, resolution) in resolved.iter().enumerate() {
            if let Some((handled_effect, _, _)) = resolution {
                first_handler_by_effect
                    .entry(handled_effect.clone())
                    .or_insert(index);
            }
        }

        let mut retained = Vec::new();
        let mut retain_at = |effect_use: EffectUse, index: usize| {
            record_ordered_handler_effect_work();
            if !first_handler_by_effect
                .get(effect_use.effect.as_str())
                .is_some_and(|first_handler| *first_handler < index)
            {
                retained.push(effect_use);
            }
        };

        for (index, effects) in argument_effects.into_iter().enumerate() {
            for effect_use in effects {
                retain_at(effect_use, index);
            }
        }
        for effect_use in body_effects {
            retain_at(effect_use, resolved.len());
        }
        for (index, resolution) in resolved.into_iter().enumerate().rev() {
            if let Some((_, handler_effects, symbol)) = resolution {
                for effect in handler_effects {
                    retain_at(
                        EffectUse {
                            effect,
                            node_id: expr.node_id,
                            span: entries[index].handler_span.clone(),
                            kind: "handle_expression",
                            symbol: symbol.clone(),
                        },
                        index,
                    );
                }
            }
        }
        retained
    }

    pub(super) fn infer_schema_decode(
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
        self.check_assignable(
            input,
            &input_expected.ty,
            &input_actual,
            &input_expected,
            "schema_decode_input",
        );

        let base_expected = ExpectedType {
            ty: Type::named("ByteOffset", Vec::new()),
            source: ExpectedTypeSource::DeclaredParameter,
            origin_node_id: expr.node_id,
            origin_span: Some(expr.span.clone()),
            declaration_span: None,
            origin_message: "Schema decode base offset must be a ByteOffset.",
        };
        let base_actual = self.infer_expr(base, Some(&base_expected));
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
        signature.return_type.clone()
    }

    pub(super) fn push_schema_decode_expression_diagnostic(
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

    pub(super) fn infer_schema_encode(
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
        self.check_schema_encode_assignable(
            value,
            &value_expected.ty,
            &value_actual,
            &value_expected,
            "schema_encode_value",
        );
        signature.return_type
    }

    pub(super) fn push_schema_encode_expression_diagnostic(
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

    pub(super) fn infer_schema_validate(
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
        if let Some(expected) = &value_expected {
            self.check_assignable(
                value,
                &expected.ty,
                &value_actual,
                expected,
                "schema_validation_value",
            );
        }
        let offset_expected = ExpectedType {
            ty: Type::named("ByteOffset", Vec::new()),
            source: ExpectedTypeSource::DeclaredParameter,
            origin_node_id: expr.node_id,
            origin_span: Some(expr.span.clone()),
            declaration_span: None,
            origin_message: "Schema validation offset must be a ByteOffset.",
        };
        let offset_actual = self.infer_expr(base, Some(&offset_expected));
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
