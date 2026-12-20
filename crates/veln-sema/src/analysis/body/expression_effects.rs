mod schema_operations;

use super::super::companion_diagnostics::{PrivateTarget, private_companion_target_diagnostic};
use super::*;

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

fn performed_operation_arity_diagnostic(
    expr: &Expr,
    operation: &EffectOperationSignature,
    argument_count: usize,
) -> Diagnostic {
    let mut diagnostic = Diagnostic::new(
        "core.call_arity_mismatch",
        Severity::Error,
        DiagnosticKind::Type,
        format!(
            "call expects {} argument(s), but got {}",
            operation.params.len(),
            argument_count
        ),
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
                        JsonValue::Number(operation.params.len() as i64),
                    ),
                    (
                        "actual_argument_count",
                        JsonValue::Number(argument_count as i64),
                    ),
                ]),
            ),
        ]),
    );
    diagnostic.related.push(JsonValue::object([
        ("kind", JsonValue::string("declaration")),
        (
            "message",
            JsonValue::string("Effect operation declared here."),
        ),
        ("span", span_json(&operation.name_span)),
    ]));
    diagnostic
}

fn handler_argument_arity_diagnostic(
    expr: &Expr,
    entry: &veln_ast::HandlerApplication,
    handler: &HandlerSignature,
) -> Diagnostic {
    let mut diagnostic = Diagnostic::new(
        "core.call_arity_mismatch",
        Severity::Error,
        DiagnosticKind::Type,
        format!(
            "call expects {} argument(s), but got {}",
            handler.params.len(),
            entry.args.len()
        ),
        Some(entry.handler_span.clone()),
        JsonValue::object([
            ("phase", JsonValue::string("type")),
            ("node_id", JsonValue::string(expr.node_id.display("expr"))),
            ("reason", JsonValue::string("call_arity_mismatch")),
            (
                "facts",
                JsonValue::object([
                    (
                        "expected_argument_count",
                        JsonValue::Number(handler.params.len() as i64),
                    ),
                    (
                        "actual_argument_count",
                        JsonValue::Number(entry.args.len() as i64),
                    ),
                ]),
            ),
        ]),
    );
    diagnostic.related.push(JsonValue::object([
        ("kind", JsonValue::string("declaration")),
        ("message", JsonValue::string("Handler declared here.")),
        ("span", span_json(&handler.declaration_span)),
    ]));
    diagnostic
}

impl<'a> FunctionChecker<'a> {
    pub(in crate::analysis) fn infer_expr(
        &mut self,
        expr: &Expr,
        expected: Option<&ExpectedType>,
    ) -> Type {
        #[cfg(feature = "typing-oracle")]
        let previous = self.observations.as_mut().map(|body| {
            std::mem::replace(
                &mut body.current_call,
                matches!(expr.kind, ExprKind::Call { .. }).then_some(expr.node_id),
            )
        });
        let before = (self.diagnostics.len(), self.rejected_call_applications);
        let ty = if self.cyclic_argument_replay != Some(expr.node_id)
            && self.environment.has_cyclic_effect_argument(
                expr,
                expected.map(|e| &e.ty),
                self.function,
            ) {
            self.infer_cyclic_effect_argument(expr, expected)
        } else {
            #[cfg(test)]
            crate::call_resolution::generic::inference_work::record_checker_visit();
            if let Some(inferred) = self.infer_atomic_expr(expr, expected) {
                inferred
            } else {
                match &expr.kind {
                    ExprKind::Call { callee, args } => {
                        let ty = self.infer_call(expr, callee, args, expected);
                        #[cfg(test)]
                        super::call_observations::record(expr, &ty);
                        ty
                    }
                    ExprKind::Perform {
                        effect,
                        effect_span,
                        operation,
                        operation_span,
                        args,
                    } => self.infer_perform(
                        expr,
                        effect,
                        effect_span,
                        operation,
                        operation_span,
                        args,
                    ),
                    ExprKind::Handle { body, entries } => {
                        self.infer_handle(expr, body, entries, expected)
                    }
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
                    } => {
                        self.infer_try_with_defer_restriction(expr, inner, question_span, expected)
                    }
                    ExprKind::Record(_) | ExprKind::Dict(_) | ExprKind::List(_) => {
                        self.infer_constructed_aggregate(expr, expected)
                    }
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
                    ExprKind::Prefix { .. } | ExprKind::Binary { .. } => {
                        self.infer_numeric_operator(expr, expected)
                    }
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
        };
        if let Some(facts) = self.divisor_type_evidence.as_mut() {
            let local = match &expr.kind {
                ExprKind::NamePath { segments, .. } => match segments.as_slice() {
                    [name] => self
                        .binding_positions
                        .get(name)
                        .and_then(|indices| indices.last())
                        .copied(),
                    _ => None,
                },
                _ => None,
            };
            facts.observe(
                expr,
                &ty,
                local,
                before != (self.diagnostics.len(), self.rejected_call_applications),
                &self.environment.adts,
            );
        }
        #[cfg(feature = "typing-oracle")]
        if let Some(body) = self.observations.as_mut() {
            body.expression(expr, expected.map(|e| &e.ty), &ty);
            body.current_call = previous.flatten();
        }
        ty
    }

    fn infer_constructed_aggregate(
        &mut self,
        expr: &Expr,
        expected: Option<&ExpectedType>,
    ) -> Type {
        let diagnostics_before = self.diagnostics.len();
        let rejected_before = self.rejected_call_applications;
        let ty = match &expr.kind {
            ExprKind::Record(fields) => self.infer_record(expr, fields, expected),
            ExprKind::Dict(entries) => self.infer_dict(expr, entries, expected),
            ExprKind::List(items) => self.infer_list(expr, items, expected),
            _ => unreachable!("aggregate dispatcher received another expression kind"),
        };
        // An unconstrained empty record can still complete as a dictionary
        // through a later local use; its structural shape is not a final fact.
        if !matches!((&expr.kind, &ty), (ExprKind::Record(fields), Type::Record(actual)) if fields.is_empty() && actual.is_empty())
        {
            self.retain_expression_type(expr, &ty, diagnostics_before, rejected_before);
        }
        ty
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

    #[inline(never)]
    fn infer_cyclic_effect_argument(
        &mut self,
        expr: &Expr,
        expected: Option<&ExpectedType>,
    ) -> Type {
        // Only a retained feedback comparison needs this extra query frame.
        // Ordinary/generated numeric expressions keep the direct recursive path.
        let previous = self.cyclic_argument_replay.replace(expr.node_id);
        let diagnostics_before = self.diagnostics.len();
        let actual = self.infer_expr(expr, expected);
        self.cyclic_argument_replay = previous;
        // A more specific nested comparison already reports this rejected
        // value. Do not replay its aggregate witness into a second cascade.
        if self.diagnostics[diagnostics_before..]
            .iter()
            .any(|d| d.id == "type.mismatch")
        {
            return actual;
        }
        self.environment
            .cyclic_effect_argument(expr, expected.map(|e| &e.ty), &actual, self.function)
            .cloned()
            .unwrap_or(actual)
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
                self.diagnostics.push(private_companion_target_diagnostic(
                    expr.node_id.display("expr"),
                    "perform_expression",
                    &effect_path.join("::"),
                    PrivateTarget::Effect(effect),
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
            #[cfg(feature = "typing-oracle")]
            runtime_declaration: false,
            #[cfg(feature = "typing-oracle")]
            declaration_package: None,
            #[cfg(feature = "typing-oracle")]
            fixed_alias: None,
            #[cfg(feature = "typing-oracle")]
            schema_callable: None,
            node_id: operation.node_id,
            span: operation.name_span.clone(),
            declaration_span: Some(operation.name_span.clone()),
            symbol: format!("{effect_name}::{operation_name}"),
            effects: vec![effect_name.clone()],
            schema_encode: false,
        };
        if args.len() != operation.params.len() {
            self.diagnostics.push(performed_operation_arity_diagnostic(
                expr,
                &operation,
                args.len(),
            ));
        }
        let _admission = self.check_call_arguments(args, &operation.params, None, &origin);
        #[cfg(feature = "typing-oracle")]
        if let Some(body) = self.observations.as_mut() {
            use crate::typing_oracle::observations::{EffectSignatureGap, Performed};
            if let Some(selection) =
                Performed::resolved(&effect_name, &operation, _admission.is_some())
            {
                body.performed.insert(expr.node_id, selection);
                body.operation_signature_gaps.remove(&expr.node_id);
            } else {
                body.performed.remove(&expr.node_id);
                body.operation_signature_gaps.insert(
                    expr.node_id,
                    EffectSignatureGap::for_signature(operation.quarantined_signature),
                );
            }
        }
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
        for (position, entry) in entries.iter().enumerate() {
            resolved.push(self.infer_handler_entry(expr, entry, position));
            argument_effects.push(self.inferred_effects.split_off(before_handle));
        }
        (resolved, argument_effects)
    }

    fn infer_handler_entry(
        &mut self,
        expr: &Expr,
        entry: &veln_ast::HandlerApplication,
        _position: usize,
    ) -> ResolvedHandler {
        let resolution = self.environment.handler_path_in_owner(
            &entry.handler,
            self.function.module_name.as_deref(),
            self.function.package_name.as_deref(),
        );
        #[cfg(feature = "typing-oracle")]
        use crate::typing_oracle::observations::{
            EffectSignatureGap, HandlerEntryObservation, HandlerSelectionFailure, SelectedHandler,
        };
        #[cfg(feature = "typing-oracle")]
        if let Some(body) = self.observations.as_mut() {
            let key = (expr.node_id, _position);
            let failure = match &resolution {
                HandlerPathResolution::Found(_) => None,
                HandlerPathResolution::PrivateCompanionTargetMismatch { .. } => {
                    Some(HandlerSelectionFailure::PrivateCompanionTarget)
                }
                HandlerPathResolution::QuarantinedImportTarget => {
                    Some(HandlerSelectionFailure::QuarantinedImportTarget)
                }
                HandlerPathResolution::Missing => Some(HandlerSelectionFailure::Unresolved),
            };
            if let Some(failure) = failure {
                body.handler_entries
                    .insert(key, HandlerEntryObservation::Unselected(failure));
            } else {
                body.handler_entries.remove(&key);
            }
        }
        match resolution {
            HandlerPathResolution::Found(handler) => {
                let handler = handler.clone();
                if entry.args.len() != handler.params.len() {
                    self.diagnostics
                        .push(handler_argument_arity_diagnostic(expr, entry, &handler));
                }
                let _admission = self.check_call_arguments(
                    &entry.args,
                    &handler.params,
                    None,
                    &CallOrigin {
                        #[cfg(feature = "typing-oracle")]
                        runtime_declaration: false,
                        #[cfg(feature = "typing-oracle")]
                        declaration_package: None,
                        #[cfg(feature = "typing-oracle")]
                        fixed_alias: None,
                        #[cfg(feature = "typing-oracle")]
                        schema_callable: None,
                        node_id: expr.node_id,
                        span: entry.handler_span.clone(),
                        declaration_span: None,
                        symbol: handler.qualified_name.clone(),
                        effects: handler.effects.clone(),
                        schema_encode: false,
                    },
                );
                #[cfg(feature = "typing-oracle")]
                if let Some(body) = self.observations.as_mut() {
                    let observation =
                        match SelectedHandler::from_signature(&handler, _admission.is_some()) {
                            Some(selected) => HandlerEntryObservation::Selected(selected),
                            None => HandlerEntryObservation::UnavailableSignature(
                                EffectSignatureGap::for_signature(handler.quarantined_signature),
                            ),
                        };
                    body.handler_entries
                        .insert((expr.node_id, _position), observation);
                }
                Some((handler.effect, handler.effects, handler.qualified_name))
            }
            HandlerPathResolution::PrivateCompanionTargetMismatch { handler, access } => {
                self.infer_unconstrained_arguments(&entry.args);
                self.diagnostics.push(private_companion_target_diagnostic(
                    expr.node_id.display("expr"),
                    "handle_expression",
                    &entry.handler.join("::"),
                    PrivateTarget::Handler(handler),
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
}
