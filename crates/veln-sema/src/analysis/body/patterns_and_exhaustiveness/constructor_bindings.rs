use super::*;

impl FunctionChecker<'_> {
    pub(in crate::analysis::body) fn constructor_pattern_resolves(&self, name: &[String]) -> bool {
        matches!(
            self.environment.adts.constructor(
                name,
                self.function.module_name.as_deref(),
                &self.resolution_uses,
            ),
            ConstructorLookup::Found(_) | ConstructorLookup::Ambiguous
        )
    }

    pub(in crate::analysis::body) fn constructor_pattern_bindings(
        &mut self,
        pattern: &Pattern,
        name: &[String],
        args: &[Pattern],
        scrutinee_type: &Type,
        direct_refined_match_validation: bool,
    ) -> Vec<PatternBinding> {
        let Some(descriptor) = self.environment.adts.descriptor_for_type_prefer_module(
            scrutinee_type,
            self.function.module_name.as_deref(),
        ) else {
            if scrutinee_type != &Type::Unknown {
                self.report_constructor_pattern_mismatch(pattern, name, scrutinee_type);
            }
            return self.unknown_pattern_bindings(args, direct_refined_match_validation);
        };
        let resolved = self.environment.adts.constructor_for_descriptor(
            name,
            descriptor,
            self.function.module_name.as_deref(),
            &self.resolution_uses,
        );
        if let Some(constructor) = resolved.or_else(|| {
            self.environment
                .quarantined_explicit_import_constructor_for_descriptor_in_owner(
                    name,
                    descriptor,
                    self.function.module_name.as_deref(),
                    self.function.package_name.as_deref(),
                )
        }) {
            return self.resolved_constructor_bindings(
                pattern,
                name,
                args,
                scrutinee_type,
                direct_refined_match_validation,
                constructor,
                resolved,
            );
        }
        if direct_refined_match_validation {
            self.report_unresolved_refined_constructor(pattern, name, scrutinee_type);
        }
        self.report_constructor_pattern_mismatch(pattern, name, scrutinee_type);
        self.unknown_pattern_bindings(args, direct_refined_match_validation)
    }

    #[allow(clippy::too_many_arguments)]
    fn resolved_constructor_bindings(
        &mut self,
        pattern: &Pattern,
        _name: &[String],
        args: &[Pattern],
        scrutinee_type: &Type,
        direct_refined_match_validation: bool,
        constructor: AdtConstructor<'_>,
        resolved: Option<AdtConstructor<'_>>,
    ) -> Vec<PatternBinding> {
        let expected_payload_count = constructor.variant.payload_fields.len();
        if self.divisor_type_evidence.is_some()
            && args.len() == expected_payload_count
            && !self
                .environment
                .adts
                .descriptor_is_quarantined(constructor.descriptor)
        {
            self.observe_divisor_constructor_pattern(pattern, resolved);
        }
        // Recovery may still project known payloads. Do not publish selections
        // within that subtree as resolved match inputs.
        #[cfg(feature = "typing-oracle")]
        let suspended = if self.observed_patterns.is_some()
            && (args.len() != expected_payload_count
                || resolved.is_none()
                || self
                    .environment
                    .adts
                    .descriptor_is_quarantined(constructor.descriptor))
        {
            self.observed_patterns.take()
        } else {
            None
        };
        #[cfg(feature = "typing-oracle")]
        self.observe_selected_constructor_pattern(pattern, _name, args, constructor);
        if direct_refined_match_validation && args.len() != expected_payload_count {
            self.report_constructor_pattern_arity(pattern, constructor, args.len());
        }
        let bindings = args
            .iter()
            .enumerate()
            .flat_map(|(index, pattern)| {
                let ty =
                    adt::payload_type(scrutinee_type, constructor, index).unwrap_or(Type::Unknown);
                self.pattern_bindings_with_recovery(
                    pattern,
                    &ty,
                    false,
                    true,
                    direct_refined_match_validation,
                )
            })
            .collect();
        #[cfg(feature = "typing-oracle")]
        if suspended.is_some() {
            self.observed_patterns = suspended;
        }
        bindings
    }

    #[cfg(feature = "typing-oracle")]
    fn observe_selected_constructor_pattern(
        &mut self,
        pattern: &Pattern,
        name: &[String],
        args: &[Pattern],
        constructor: AdtConstructor<'_>,
    ) {
        if let Some(observed) = &mut self.observed_patterns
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

    fn report_constructor_pattern_arity(
        &mut self,
        pattern: &Pattern,
        constructor: crate::adt::descriptors::AdtConstructor<'_>,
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

    pub(in crate::analysis::body) fn report_constructor_pattern_mismatch(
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

    pub(in crate::analysis::body) fn report_invalid_qualified_constructor_pattern_mismatch(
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
