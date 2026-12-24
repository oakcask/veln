use super::*;
use crate::effects::{HTTP2_JOIN_ARITY, http2_join_signature};
use crate::semantic_model::TypeArgs;
use crate::source_less_lookup::standard_module;
use crate::standard_symbols::HTTP2_JOIN_WITH_NETWORK_CLEANUP;
use veln_ast::NameClass;

struct ResolvedPreludeCall {
    name: String,
    params: Vec<Type>,
    return_type: Type,
}

fn http2_join_arity_diagnostic(expr: &Expr, actual: usize) -> Diagnostic {
    Diagnostic::new(
        "core.call_arity_mismatch",
        Severity::Error,
        DiagnosticKind::Type,
        format!("call expects {HTTP2_JOIN_ARITY} argument(s), but got {actual}"),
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
                        JsonValue::Number(HTTP2_JOIN_ARITY as i64),
                    ),
                    ("actual_argument_count", JsonValue::Number(actual as i64)),
                ]),
            ),
        ]),
    )
}

impl<'a> FunctionChecker<'a> {
    pub(super) fn infer_prelude_call(
        &mut self,
        expr: &Expr,
        callee: &Expr,
        args: &[Expr],
        expected: Option<&ExpectedType>,
    ) -> Option<Type> {
        let ExprKind::NamePath { segments, .. } = &callee.kind else {
            return None;
        };
        let mut resolved = self.resolve_prelude_call(segments, args, expected)?;
        if resolved.name == HTTP2_JOIN_WITH_NETWORK_CLEANUP && args.len() != HTTP2_JOIN_ARITY {
            self.diagnostics
                .push(http2_join_arity_diagnostic(expr, args.len()));
            self.infer_unconstrained_arguments(args);
            return Some(Type::Unknown);
        }
        #[cfg(feature = "typing-oracle")]
        if let Some(body) = &mut self.observations {
            body.prelude_helpers
                .insert(callee.node_id, resolved.name.clone());
        }

        self.record_prelude_call_effects(segments, callee, args.len());
        self.infer_and_check_prelude_arguments(callee, args, &mut resolved);
        Some(resolved.return_type)
    }

    fn resolve_prelude_call(
        &mut self,
        segments: &[String],
        args: &[Expr],
        expected: Option<&ExpectedType>,
    ) -> Option<ResolvedPreludeCall> {
        let (name, params, return_type) = if let [name] = segments {
            if self.bare_name_is_shadowed(name) || self.bare_prelude_import_is_ambiguous(name) {
                return None;
            }
            let input_type = self.prelude_input_type(args, name);
            let (params, return_type) = prelude_signature_with_input(
                name,
                expected.map(|expected| &expected.ty),
                input_type.as_ref(),
            )?;
            (name.clone(), params, return_type)
        } else if let Some((name, params, return_type)) = segments.last().and_then(|name| {
            let input_type = self.prelude_input_type(args, name);
            qualified_prelude_signature_with_input(
                segments,
                expected.map(|expected| &expected.ty),
                input_type.as_ref(),
            )
        }) {
            (name, params, return_type)
        } else {
            segments.last().and_then(|name| {
                let input_type = self.prelude_input_type(args, name);
                qualified_prelude_builtin_signature_with_input_in_package(
                    segments,
                    expected.map(|expected| &expected.ty),
                    input_type.as_ref(),
                    self.function.package_name.as_deref(),
                )
            })?
        };
        Some(ResolvedPreludeCall {
            name,
            params,
            return_type,
        })
    }

    fn prelude_input_type(&mut self, args: &[Expr], name: &str) -> Option<Type> {
        prelude_input_arg(args, name).and_then(|arg| self.shallow_expr_type(arg))
    }

    fn record_prelude_call_effects(
        &mut self,
        segments: &[String],
        callee: &Expr,
        argument_count: usize,
    ) {
        if let Some(origin) = prelude_effect_origin(
            segments,
            callee,
            argument_count,
            self.function.package_name.as_deref(),
        ) {
            for effect in &origin.effects {
                self.inferred_effects.push(EffectUse {
                    effect: effect.clone(),
                    node_id: callee.node_id,
                    span: callee.span.clone(),
                    kind: "direct_call",
                    symbol: origin.symbol.clone(),
                });
            }
        }
    }

    fn infer_and_check_prelude_arguments(
        &mut self,
        callee: &Expr,
        args: &[Expr],
        resolved: &mut ResolvedPreludeCall,
    ) {
        for (index, arg) in args.iter().enumerate() {
            let task_handle = if index == 0 && resolved.name == HTTP2_JOIN_WITH_NETWORK_CLEANUP {
                // Infer the handle without a result-derived expectation, even
                // when the shallow query did not resolve the item type.
                let actual = self.infer_expr(arg, None);
                (resolved.params, resolved.return_type) = http2_join_signature(Some(&actual));
                Some(actual)
            } else {
                None
            };
            let Some(param_type) = resolved.params.get(index) else {
                self.infer_expr(arg, None);
                continue;
            };
            let expected = ExpectedType {
                ty: param_type.clone(),
                source: ExpectedTypeSource::Inferred,
                origin_node_id: callee.node_id,
                origin_span: Some(callee.span.clone()),
                declaration_span: None,
                origin_message: "Prelude helper parameter type inferred here.",
            };
            let actual = task_handle.unwrap_or_else(|| self.infer_expr(arg, Some(&expected)));
            self.check_prelude_argument_assignable(&resolved.name, index, arg, &expected, &actual);
        }
    }

    pub(super) fn diagnose_method_call(
        &mut self,
        expr: &Expr,
        callee: &Expr,
        args: &[Expr],
    ) -> Option<Type> {
        if let ExprKind::FieldAccess {
            base,
            field,
            field_span,
        } = &callee.kind
        {
            self.infer_expr(base, None);
            self.infer_unconstrained_arguments(args);
            let mut diagnostic = Diagnostic::new(
                "type.method_call",
                Severity::Error,
                DiagnosticKind::Type,
                "method call syntax is not supported",
                Some(field_span.clone()),
                JsonValue::object([
                    ("phase", JsonValue::string("type")),
                    ("node_id", JsonValue::string(expr.node_id.display("expr"))),
                    ("expected", JsonValue::string("function_call")),
                    ("actual", JsonValue::string("method_call")),
                    ("constraint", JsonValue::string("call_target")),
                    ("method", JsonValue::string(field.clone())),
                ]),
            );
            diagnostic.related.push(JsonValue::object([
                ("kind", JsonValue::string("call_style")),
                (
                    "message",
                    JsonValue::string(
                        "Use a named function call with the receiver as an explicit argument.",
                    ),
                ),
                ("span", span_json(&callee.span)),
            ]));
            self.diagnostics.push(diagnostic);
            return Some(Type::Unknown);
        }
        None
    }

    pub(super) fn infer_unresolved_call(&mut self, callee: &Expr, args: &[Expr]) -> Type {
        if let Some((segments, type_args)) = callee.callee_name_path_and_type_args()
            && !known_concurrency_type_arg_overflow(segments, type_args)
        {
            let recovered = matches!(segments, [name] if self
            .environment
                .local_call_recovery_candidate_count_in_owner(
                    name,
                    self.function.module_name.as_deref(),
                    self.function.package_name.as_deref(),
                    args.len(),
                )
                + self.invalid_local_callable_recovery_count(name)
                == 1);
            let recovered = recovered
                || self
                    .environment
                    .quarantined_import_call_recovery_candidate_count(
                        segments,
                        self.function.module_name.as_deref(),
                        self.function.package_name.as_deref(),
                        args.len(),
                    )
                    == 1;
            let recovered = recovered
                || self
                    .environment
                    .quarantined_import_constructor_recovery_candidate_count_in_owner(
                        segments,
                        self.function.module_name.as_deref(),
                        self.function.package_name.as_deref(),
                        Some(args.len()),
                    )
                    == 1;
            if !recovered && !self.call_target_has_invalid_cased_recovery(callee, args.len()) {
                let symbol = segments.join("::");
                self.push_unresolved_name(
                    callee.node_id,
                    callee.span.clone(),
                    &symbol,
                    "call_target",
                );
            }
        }
        self.infer_unconstrained_arguments(args);
        Type::Unknown
    }

    fn call_target_has_invalid_cased_recovery(&self, callee: &Expr, arg_count: usize) -> bool {
        match &callee.kind {
            ExprKind::NamePath {
                segments,
                segment_spans,
            } => self.corrected_invalid_call_target_resolves(segments, segment_spans, arg_count),
            ExprKind::TypeApply { callee, .. } => {
                self.call_target_has_invalid_cased_recovery(callee, arg_count)
            }
            _ => false,
        }
    }

    fn corrected_invalid_call_target_resolves(
        &self,
        segments: &[String],
        segment_spans: &[SourceSpan],
        arg_count: usize,
    ) -> bool {
        if self.corrected_recorded_invalid_call_target_resolves(segments, segment_spans, arg_count)
        {
            return true;
        }
        if self.corrected_module_or_function_segment_resolves(segments, arg_count) {
            return true;
        }
        self.corrected_type_qualified_constructor_resolves(segments, arg_count)
    }

    fn corrected_module_or_function_segment_resolves(
        &self,
        segments: &[String],
        arg_count: usize,
    ) -> bool {
        if segments.len() < 2 {
            return false;
        }
        for index in 0..segments.len() {
            if !segments[index]
                .as_bytes()
                .first()
                .is_some_and(u8::is_ascii_uppercase)
            {
                continue;
            }
            let mut corrected = segments.to_vec();
            corrected[index] = lowercase_initial(&segments[index]);
            if self.corrected_call_target_resolves(&corrected, arg_count) {
                return true;
            }
        }
        false
    }

    fn corrected_call_target_resolves(&self, corrected: &[String], arg_count: usize) -> bool {
        self.environment
            .function_path_for_value_in_owner(
                corrected,
                self.function.module_name.as_deref(),
                self.function.package_name.as_deref(),
            )
            .is_some()
            || self
                .environment
                .quarantined_import_call_recovery_candidate_count(
                    corrected,
                    self.function.module_name.as_deref(),
                    self.function.package_name.as_deref(),
                    arg_count,
                )
                == 1
    }

    fn corrected_recorded_invalid_call_target_resolves(
        &self,
        segments: &[String],
        segment_spans: &[SourceSpan],
        arg_count: usize,
    ) -> bool {
        let Some(invalid) = self.environment.invalid_cased_path_segment(
            segments,
            segment_spans,
            &self.function.span,
        ) else {
            return false;
        };
        let Some(index) = invalid.segment_index else {
            return false;
        };
        let mut corrected = segments.to_vec();
        corrected[index] = corrected_initial_for_class(&invalid.name, invalid.class);
        self.environment
            .function_path_for_value_in_owner(
                &corrected,
                self.function.module_name.as_deref(),
                self.function.package_name.as_deref(),
            )
            .is_some()
            || matches!(
                self.environment.adts.constructor(
                    &corrected,
                    self.function.module_name.as_deref(),
                    &self.resolution_uses,
                ),
                ConstructorLookup::Found(_)
            )
            || self
                .environment
                .quarantined_import_call_recovery_candidate_count(
                    &corrected,
                    self.function.module_name.as_deref(),
                    self.function.package_name.as_deref(),
                    arg_count,
                )
                == 1
            || self
                .environment
                .quarantined_import_constructor_recovery_candidate_count_in_owner(
                    &corrected,
                    self.function.module_name.as_deref(),
                    self.function.package_name.as_deref(),
                    Some(arg_count),
                )
                == 1
            || qualified_prelude_signature(&corrected, None).is_some()
            || qualified_prelude_builtin_signature_with_input_in_package(
                &corrected,
                None,
                None,
                self.function.package_name.as_deref(),
            )
            .is_some()
            || self.corrected_prelude_constructor_resolves(&corrected)
    }

    fn corrected_type_qualified_constructor_resolves(
        &self,
        segments: &[String],
        arg_count: usize,
    ) -> bool {
        if segments.len() < 2 {
            return false;
        }
        let type_index = segments.len() - 2;
        if segments[type_index]
            .as_bytes()
            .first()
            .is_some_and(u8::is_ascii_uppercase)
        {
            return false;
        }
        let mut corrected = segments.to_vec();
        corrected[type_index] = uppercase_initial(&segments[type_index]);
        matches!(
            self.environment.adts.constructor(
                &corrected,
                self.function.module_name.as_deref(),
                &self.resolution_uses,
            ),
            ConstructorLookup::Found(_)
        ) || self
            .environment
            .quarantined_import_constructor_recovery_candidate_count_in_owner(
                &corrected,
                self.function.module_name.as_deref(),
                self.function.package_name.as_deref(),
                Some(arg_count),
            )
            == 1
    }

    fn corrected_prelude_constructor_resolves(&self, corrected: &[String]) -> bool {
        let [module, constructor @ ..] = corrected else {
            return false;
        };
        module == standard_module()
            && matches!(
                self.environment.adts.constructor(
                    constructor,
                    self.function.module_name.as_deref(),
                    &self.resolution_uses,
                ),
                ConstructorLookup::Found(_)
            )
    }

    pub(super) fn infer_field_access(
        &mut self,
        expr: &Expr,
        base: &Expr,
        field: &str,
        field_span: &SourceSpan,
    ) -> Type {
        let base_type = self.infer_expr(base, None);
        if let Some(field_type) = base_type.record_field(field) {
            if self.active_stable_place_refinements()
                && let Some(place) = self.inferred_stable_field_place(expr, base, field)
                && let Some(refinement) = self.stable_place_refinement(place)
            {
                return transparent_alias_presented_type(field_type, refinement);
            }
            return field_type.clone();
        }
        if base_type == Type::Unknown {
            return Type::Unknown;
        }
        let mut diagnostic = Diagnostic::new(
            "type.field_missing",
            Severity::Error,
            DiagnosticKind::Type,
            format!("type `{}` has no field `{field}`", base_type.render()),
            Some(field_span.clone()),
            type_details(
                expr.node_id.display("expr"),
                format!("record field `{field}`"),
                base_type.render(),
                "field_access",
                "inferred_expression",
                "field_access",
                [
                    self.function.node_id.display("fn"),
                    base.node_id.display("expr"),
                ],
            ),
        );
        diagnostic.related.push(JsonValue::object([
            ("kind", JsonValue::string("field_base")),
            (
                "message",
                JsonValue::string(format!(
                    "Field access base has type `{}`.",
                    base_type.render()
                )),
            ),
            ("span", span_json(&base.span)),
        ]));
        self.diagnostics.push(diagnostic);
        Type::Unknown
    }

    pub(super) fn call_signature(
        &self,
        callee: &Expr,
        expected: Option<&Type>,
        evidence: crate::call_resolution::CallArgumentEvidence<'_, Type>,
    ) -> Option<(TypeArgs, Option<Type>, Type, CallOrigin)> {
        // Name-path resolution only consults an unqualified callee binding.
        // Do not clone every live local for each unrelated declared call.
        let effective_bindings = match &callee.kind {
            ExprKind::NamePath { segments, .. } => match segments.as_slice() {
                [name] => self
                    .visible_binding_index(name)
                    .map(|index| (index, self.binding_type(index))),
                _ => None,
            },
            _ => None,
        };
        let bindings = effective_bindings
            .iter()
            .map(|(index, ty)| crate::call_resolution::TypeBinding {
                name: &self.bindings[*index].name,
                ty,
                schema_encode_callable: self.bindings[*index].schema_encode_callable,
            })
            .collect::<Vec<_>>();
        let explicit = crate::call_resolution::generic::explicit_function(
            callee,
            self.function,
            self.environment,
        )
        .is_some();
        let signature = if explicit {
            if matches!(callee.callee_name_path(), Some([name]) if self.visible_binding_index(name).is_some())
            {
                return None;
            }
            crate::call_resolution::generic::type_signature(callee, self.function, self.environment)
        } else {
            crate::call_resolution::type_call_signature(
                callee,
                expected,
                evidence,
                &bindings,
                crate::call_resolution::CallResolutionContext {
                    environment: self.environment,
                    current_module: self.function.module_name.as_deref(),
                    current_package: self.function.package_name.as_deref(),
                },
            )
        }?;
        Some((
            signature.params,
            signature.variadic,
            signature.return_type,
            signature.origin,
        ))
    }

    pub(super) fn bare_call_is_ambiguous(&self, callee: &Expr) -> bool {
        let ExprKind::NamePath { segments, .. } = &callee.kind else {
            return false;
        };
        let [name] = segments.as_slice() else {
            return false;
        };
        if self.bare_name_is_shadowed(name) {
            return false;
        }
        if self.bare_prelude_import_is_ambiguous(name) {
            return true;
        }
        matches!(
            self.environment.unqualified_function_in_owner(
                name,
                self.function.module_name.as_deref(),
                self.function.package_name.as_deref(),
            ),
            FunctionLookup::Ambiguous
        )
    }

    pub(super) fn bare_name_is_shadowed(&self, name: &str) -> bool {
        self.bindings
            .iter()
            .rev()
            .any(|binding| binding.name == name)
            || matches!(
                self.environment
                    .unqualified_function_in_owner(
                        name,
                        self.function.module_name.as_deref(),
                        self.function.package_name.as_deref(),
                    ),
                FunctionLookup::Found(function)
                    if function.module_name.as_deref() == self.function.module_name.as_deref()
            )
    }

    pub(super) fn invalid_local_binding_recovery_count(&self, name: &str) -> usize {
        self.invalid_binding_recoveries
            .iter()
            .filter(|recovery| recovery.name == name)
            .count()
    }

    pub(super) fn invalid_local_callable_recovery_count(&self, name: &str) -> usize {
        self.invalid_binding_recoveries
            .iter()
            .filter(|recovery| {
                recovery.name == name && matches!(recovery.ty, Type::Function { .. })
            })
            .count()
    }

    pub(super) fn push_invalid_binding_recovery(&mut self, binding: PatternBinding) {
        self.invalid_binding_recoveries
            .push(InvalidBindingRecovery {
                name: binding.name,
                ty: binding.ty,
            });
    }

    pub(super) fn bare_prelude_import_is_ambiguous(&self, name: &str) -> bool {
        let candidates = self
            .environment
            .unqualified_function_import_candidates(name, self.function.module_name.as_deref());
        let has_source_prelude = candidates
            .iter()
            .any(|candidate| candidate.module_name.as_deref() == Some("std::prelude"));
        if has_source_prelude {
            candidates
                .iter()
                .any(|candidate| candidate.module_name.as_deref() != Some("std::prelude"))
        } else {
            prelude_symbol(name).is_some() && !candidates.is_empty()
        }
    }

    pub(super) fn push_ambiguous_unqualified_function_import(
        &mut self,
        node_id: NodeId,
        span: SourceSpan,
        name: &str,
        namespace: &'static str,
    ) {
        let mut diagnostic = Diagnostic::new(
            "name.ambiguous",
            Severity::Error,
            DiagnosticKind::Name,
            format!("ambiguous {namespace} `{name}`"),
            Some(span),
            JsonValue::object([
                ("phase", JsonValue::string("name")),
                ("node_id", JsonValue::string(node_id.display("name"))),
                ("symbol", JsonValue::string(name)),
                ("namespace", JsonValue::string(namespace)),
                ("resolution_status", JsonValue::string("ambiguous")),
            ]),
        );
        self.add_function_import_candidates(&mut diagnostic, name);
        let source_prelude_is_listed = self
            .environment
            .unqualified_function_import_candidates(name, self.function.module_name.as_deref())
            .iter()
            .any(|candidate| candidate.module_name.as_deref() == Some("std::prelude"));
        if prelude_symbol(name).is_some() && !source_prelude_is_listed {
            diagnostic.related.push(JsonValue::object([
                ("kind", JsonValue::string("import_candidate")),
                (
                    "message",
                    JsonValue::string(format!(
                        "The standard prelude exports `{name}`; use `prelude::{name}` to select it.",
                    )),
                ),
            ]));
        }
        self.diagnostics.push(diagnostic);
    }
    fn add_function_import_candidates(&self, diagnostic: &mut Diagnostic, name: &str) {
        for candidate in self
            .environment
            .unqualified_function_import_candidates(name, self.function.module_name.as_deref())
        {
            let Some(module_name) = candidate.module_name.as_deref() else {
                continue;
            };
            let Some(use_decl) = self.environment.uses.iter().find(|use_decl| {
                use_decl.name == module_name && use_decl.module_name == self.function.module_name
            }) else {
                continue;
            };
            diagnostic.related.push(JsonValue::object([
                ("kind", JsonValue::string("import_candidate")),
                (
                    "message",
                    JsonValue::string(format!(
                        "Imported module `{module_name}` exports `{name}`; use `{}::{name}` to select it.",
                        use_decl.alias
                    )),
                ),
                ("span", span_json(&use_decl.span)),
            ]));
        }
    }
}

fn corrected_initial_for_class(name: &str, class: NameClass) -> String {
    match class {
        NameClass::Type | NameClass::Constructor => uppercase_initial(name),
        NameClass::Module | NameClass::Function | NameClass::ValueBinding => {
            lowercase_initial(name)
        }
    }
}

fn uppercase_initial(name: &str) -> String {
    let Some((_, first)) = name.char_indices().next() else {
        return String::new();
    };
    let rest = &name[first.len_utf8()..];
    first.to_ascii_uppercase().to_string() + rest
}

fn lowercase_initial(name: &str) -> String {
    let Some((_, first)) = name.char_indices().next() else {
        return String::new();
    };
    let rest = &name[first.len_utf8()..];
    first.to_ascii_lowercase().to_string() + rest
}
