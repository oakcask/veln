use super::*;

impl FunctionChecker<'_> {
    pub(super) fn constructor_pattern_bindings(
        &mut self,
        pattern: &Pattern,
        name: &[String],
        args: &[Pattern],
        scrutinee_type: &Type,
        context: PatternBindingContext<'_>,
    ) -> Vec<PatternBinding> {
        if invalid_qualified_constructor_pattern(name) {
            self.report_invalid_qualified_constructor_pattern_mismatch(
                pattern,
                name,
                scrutinee_type,
            );
            return self.unknown_pattern_bindings(args, context);
        }
        if context.recover_unknown_bare_constructor
            && let [binding] = name
            && args.is_empty()
            && invalid_value_binding_name(binding)
            && !self.constructor_pattern_resolves(name)
        {
            return vec![PatternBinding {
                name: binding.clone(),
                ty: scrutinee_type.clone(),
                operand_evidence: OperandEvidence::unwitnessed(),
                node_id: pattern.node_id,
                span: pattern.span.clone(),
            }];
        }
        self.bind_constructor_pattern_payloads(pattern, name, args, scrutinee_type, context)
    }

    fn constructor_pattern_resolves(&self, name: &[String]) -> bool {
        matches!(
            self.environment.adts.constructor(
                name,
                self.function.module_name.as_deref(),
                &self.resolution_uses,
            ),
            ConstructorLookup::Found(_) | ConstructorLookup::Ambiguous
        )
    }

    fn bind_constructor_pattern_payloads(
        &mut self,
        pattern: &Pattern,
        name: &[String],
        args: &[Pattern],
        scrutinee_type: &Type,
        context: PatternBindingContext<'_>,
    ) -> Vec<PatternBinding> {
        let Some(descriptor) = self.environment.adts.descriptor_for_type_prefer_module(
            scrutinee_type,
            self.function.module_name.as_deref(),
        ) else {
            if scrutinee_type == &Type::Unknown {
                if let Some(written) = context.evidence.and_then(OperandEvidence::written_nominal) {
                    let mut bindings = Vec::new();
                    if self
                        .diagnostic_pattern_bindings(pattern, written, &mut bindings)
                        .is_some()
                    {
                        let mut names = std::collections::HashSet::new();
                        if bindings.iter().all(|binding| {
                            valid_value_binding_name(&binding.name) && names.insert(&binding.name)
                        }) {
                            return bindings;
                        }
                    }
                }
            } else {
                self.report_constructor_pattern_mismatch(pattern, name, scrutinee_type);
            }
            return self.unknown_pattern_bindings(args, context);
        };
        let resolved = self.environment.adts.constructor_for_descriptor(
            name,
            descriptor,
            self.function.module_name.as_deref(),
            &self.resolution_uses,
        );
        let Some(constructor) = resolved.or_else(|| {
            self.environment
                .quarantined_explicit_import_constructor_for_descriptor_in_owner(
                    name,
                    descriptor,
                    self.function.module_name.as_deref(),
                    self.function.package_name.as_deref(),
                )
        }) else {
            if context.direct_refined_match_validation {
                self.report_unresolved_refined_constructor(pattern, name, scrutinee_type);
            }
            self.report_constructor_pattern_mismatch(pattern, name, scrutinee_type);
            return self.unknown_pattern_bindings(args, context);
        };
        self.bind_known_constructor_payloads(
            pattern,
            args,
            scrutinee_type,
            context,
            constructor,
            resolved.is_some(),
        )
    }

    // Select evidence only. If any part of the pattern does not fit, discard
    // this tentative selection and use the ordinary Unknown recovery bindings.
    fn diagnostic_pattern_bindings(
        &self,
        pattern: &Pattern,
        ty: &Type,
        bindings: &mut Vec<PatternBinding>,
    ) -> Option<()> {
        match &pattern.kind {
            PatternKind::Binding(name) => bindings.push(PatternBinding {
                name: name.clone(),
                ty: Type::Unknown,
                operand_evidence: OperandEvidence::diagnostic_pattern_payload(ty),
                node_id: pattern.node_id,
                span: pattern.span.clone(),
            }),
            PatternKind::Constructor { name, args, .. } => {
                let module = self.function.module_name.as_deref();
                let descriptor = self
                    .environment
                    .adts
                    .descriptor_for_type_prefer_module(ty, module)?;
                let constructor = self.environment.adts.constructor_for_descriptor(
                    name,
                    descriptor,
                    module,
                    &self.resolution_uses,
                )?;
                if invalid_qualified_constructor_pattern(name)
                    || self.environment.adts.descriptor_is_quarantined(descriptor)
                    || args.len() != constructor.variant.payload_fields.len()
                    || matches!(ty, Type::VariantRefinement { variants, .. }
                        if !variants.contains(&constructor.variant.name))
                {
                    return None;
                }
                for (index, child) in args.iter().enumerate() {
                    let payload = adt::payload_type(ty, constructor, index)?;
                    self.diagnostic_pattern_bindings(child, &payload, bindings)?;
                }
            }
            PatternKind::Record(fields) => {
                let mut seen = std::collections::HashSet::new();
                for field in fields {
                    if !seen.insert(&field.name) {
                        return None;
                    }
                    self.diagnostic_pattern_bindings(
                        &field.pattern,
                        ty.record_field(&field.name)?,
                        bindings,
                    )?;
                }
            }
            PatternKind::Wildcard => {}
            _ => {
                if literal_or_unit_pattern_is_compatible(pattern, ty, &self.environment.adts)
                    != Some(true)
                {
                    return None;
                }
            }
        }
        Some(())
    }

    fn bind_known_constructor_payloads(
        &mut self,
        pattern: &Pattern,
        args: &[Pattern],
        scrutinee_type: &Type,
        context: PatternBindingContext<'_>,
        constructor: AdtConstructor<'_>,
        resolved: bool,
    ) -> Vec<PatternBinding> {
        let expected_payload_count = constructor.variant.payload_fields.len();
        let resolved_shape = resolved
            && args.len() == expected_payload_count
            && !self
                .environment
                .adts
                .descriptor_is_quarantined(constructor.descriptor);
        // Recovery may still project known payloads. Do not publish selections
        // within that subtree as resolved match inputs.
        #[cfg(feature = "typing-oracle")]
        let suspended = if self.observed_patterns.is_some() && !resolved_shape {
            self.observed_patterns.take()
        } else {
            None
        };
        #[cfg(feature = "typing-oracle")]
        self.observe_constructor_pattern(pattern, constructor);
        if context.direct_refined_match_validation && args.len() != expected_payload_count {
            self.report_constructor_pattern_arity(pattern, constructor, args.len());
        }
        let valid_selection = resolved_shape
            && match scrutinee_type {
                Type::VariantRefinement { variants, .. } => {
                    variants.contains(&constructor.variant.name)
                }
                _ => true,
            };
        let bindings = self.project_constructor_pattern_payloads(
            args,
            scrutinee_type,
            constructor,
            context.with_evidence(context.evidence.filter(|_| valid_selection)),
        );
        #[cfg(feature = "typing-oracle")]
        if suspended.is_some() {
            self.observed_patterns = suspended;
        }
        bindings
    }

    #[cfg(feature = "typing-oracle")]
    fn observe_constructor_pattern(&mut self, pattern: &Pattern, constructor: AdtConstructor<'_>) {
        if let Some(observed) = &mut self.observed_patterns
            && let PatternKind::Constructor { name, args, .. } = &pattern.kind
            && name.len() > 1
            && !args.is_empty()
            && let Some(selected) = crate::typing_oracle::observations::SelectedPattern::resolved(
                constructor,
                &self.environment.adts,
            )
        {
            observed.push((pattern.node_id, selected));
        }
    }

    fn project_constructor_pattern_payloads(
        &mut self,
        args: &[Pattern],
        scrutinee_type: &Type,
        constructor: AdtConstructor<'_>,
        context: PatternBindingContext<'_>,
    ) -> Vec<PatternBinding> {
        args.iter()
            .enumerate()
            .flat_map(|(index, pattern)| {
                let ty =
                    adt::payload_type(scrutinee_type, constructor, index).unwrap_or(Type::Unknown);
                let selected = context.evidence.map(|evidence| {
                    evidence.constructor_payload(constructor, index, scrutinee_type, &ty)
                });
                self.pattern_bindings_with_recovery(
                    pattern,
                    &ty,
                    PatternBindingContext {
                        recover_unknown_bare_constructor: false,
                        check_literal_type: true,
                        ..context.with_evidence(selected.as_ref())
                    },
                )
            })
            .collect()
    }

    fn report_constructor_pattern_arity(
        &mut self,
        pattern: &Pattern,
        constructor: AdtConstructor<'_>,
        actual_payload_count: usize,
    ) {
        let expected_payload_count = constructor.variant.payload_fields.len();
        self.diagnostics.push(Diagnostic::new(
            "type.constructor_pattern_arity",
            Severity::Error,
            DiagnosticKind::Type,
            format!(
                "constructor pattern expects {expected_payload_count} payload(s), but got {actual_payload_count}"
            ),
            Some(pattern.span.clone()),
            JsonValue::object([
                (
                    "constructor",
                    JsonValue::string(format!(
                        "{}::{}",
                        constructor.descriptor.type_name, constructor.variant.name
                    )),
                ),
                (
                    "expected_payload_count",
                    JsonValue::Number(expected_payload_count as i64),
                ),
                (
                    "actual_payload_count",
                    JsonValue::Number(actual_payload_count as i64),
                ),
            ]),
        ));
    }

    fn report_unresolved_refined_constructor(
        &mut self,
        pattern: &Pattern,
        name: &[String],
        scrutinee_type: &Type,
    ) {
        if !matches!(scrutinee_type, Type::VariantRefinement { .. })
            || invalid_qualified_constructor_pattern(name)
            || !matches!(
                self.environment.adts.constructor(
                    name,
                    self.function.module_name.as_deref(),
                    &self.resolution_uses,
                ),
                ConstructorLookup::Missing
            )
        {
            return;
        }
        let PatternKind::Constructor { name_spans, .. } = &pattern.kind else {
            return;
        };
        let Some(span) = name_spans.last() else {
            return;
        };
        self.push_unresolved_name(
            pattern.node_id,
            span.clone(),
            &name.join("::"),
            "constructor",
        );
    }

    fn unknown_pattern_bindings(
        &mut self,
        patterns: &[Pattern],
        context: PatternBindingContext<'_>,
    ) -> Vec<PatternBinding> {
        patterns
            .iter()
            .flat_map(|pattern| {
                self.pattern_bindings_with_recovery(
                    pattern,
                    &Type::Unknown,
                    PatternBindingContext {
                        evidence: None,
                        recover_unknown_bare_constructor: false,
                        check_literal_type: false,
                        ..context
                    },
                )
            })
            .collect()
    }

    pub(super) fn check_literal_or_unit_pattern_type(
        &mut self,
        pattern: &Pattern,
        expected: &Type,
    ) {
        if expected == &Type::Unknown
            || literal_or_unit_pattern_is_compatible(pattern, expected, &self.environment.adts)
                != Some(false)
        {
            return;
        }
        let Some(actual) = literal_or_unit_pattern_type(pattern) else {
            return;
        };
        self.diagnostics.push(Diagnostic::new(
            "type.mismatch",
            Severity::Error,
            DiagnosticKind::Type,
            format!(
                "expected `{}`, but found `{}`",
                expected.render(),
                actual.render()
            ),
            Some(pattern.span.clone()),
            type_details(
                pattern.node_id.display("pattern"),
                expected.render(),
                actual.render(),
                "constructor_payload",
                "literal_pattern",
                "constructor_payload_pattern",
                [
                    self.function.node_id.display("fn"),
                    pattern.node_id.display("pattern"),
                ],
            ),
        ));
    }

    fn report_constructor_pattern_mismatch(
        &mut self,
        pattern: &Pattern,
        name: &[String],
        scrutinee_type: &Type,
    ) {
        let ConstructorLookup::Found(constructor) = self.environment.adts.constructor(
            name,
            self.function.module_name.as_deref(),
            &self.resolution_uses,
        ) else {
            return;
        };
        self.report_constructor_type_mismatch(pattern, scrutinee_type, constructor);
    }

    fn report_invalid_qualified_constructor_pattern_mismatch(
        &mut self,
        pattern: &Pattern,
        name: &[String],
        scrutinee_type: &Type,
    ) {
        let Some(descriptor) = self.environment.adts.descriptor_for_type_prefer_module(
            scrutinee_type,
            self.function.module_name.as_deref(),
        ) else {
            return;
        };
        let Some(recovered) = initial_uppercase_qualified_constructor_name(name) else {
            return;
        };
        if self
            .environment
            .adts
            .constructor_for_descriptor(
                &recovered,
                descriptor,
                self.function.module_name.as_deref(),
                &self.resolution_uses,
            )
            .is_some()
        {
            return;
        }
        let ConstructorLookup::Found(constructor) = self.environment.adts.constructor(
            &recovered,
            self.function.module_name.as_deref(),
            &self.resolution_uses,
        ) else {
            return;
        };
        self.report_constructor_type_mismatch(pattern, scrutinee_type, constructor);
    }

    fn report_constructor_type_mismatch(
        &mut self,
        pattern: &Pattern,
        scrutinee_type: &Type,
        constructor: AdtConstructor<'_>,
    ) {
        let actual = adt::constructed_type_from_args(
            constructor,
            &vec![Type::Unknown; constructor.descriptor.type_parameters.len()],
        );
        self.diagnostics.push(Diagnostic::new(
            "type.mismatch",
            Severity::Error,
            DiagnosticKind::Type,
            format!(
                "expected `{}`, but found `{}`",
                scrutinee_type.render(),
                actual.render()
            ),
            Some(pattern.span.clone()),
            type_details(
                pattern.node_id.display("pattern"),
                scrutinee_type.render(),
                actual.render(),
                "inferred_expression",
                "constructor_pattern",
                "constructor_pattern",
                [
                    self.function.node_id.display("fn"),
                    pattern.node_id.display("pattern"),
                ],
            ),
        ));
    }
}
