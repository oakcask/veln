use super::divisor_operand_types::OperandEvidence;
use super::*;
use std::cell::OnceCell;
use std::collections::HashSet;

mod constructor_pattern_scan;

use constructor_pattern_scan::collect_constructor_patterns_from_body;
#[cfg(test)]
pub(crate) use constructor_pattern_scan::{
    ConstructorPatternScanWork, reset_constructor_pattern_scan_work,
    take_constructor_pattern_scan_work,
};

#[derive(Clone, Copy)]
struct PatternBindingContext<'a> {
    // None means a selection failed, not that the input itself failed.
    evidence: Option<&'a OperandEvidence>,
    failed_input: bool,
    recover_unknown_bare_constructor: bool,
    check_literal_type: bool,
    direct_refined_match_validation: bool,
}

impl PatternBindingContext<'_> {
    fn with_evidence(self, evidence: Option<&OperandEvidence>) -> PatternBindingContext<'_> {
        PatternBindingContext { evidence, ..self }
    }

    fn binding_evidence(&self, ty: &Type) -> OperandEvidence {
        match self.evidence {
            None => OperandEvidence::unwitnessed(),
            Some(evidence) if evidence.is_empty() && self.failed_input && *ty == Type::Unknown => {
                OperandEvidence::unwitnessed()
            }
            Some(evidence) => evidence.clone(),
        }
    }
}

struct MatchCoverageProgress {
    catches_all: bool,
    covered: Vec<String>,
    invalid_recovery_covered: Vec<String>,
    proving_arms: Vec<(String, SourceSpan)>,
}

fn index_standard_io_provider_state_aliases(
    resolution_uses: &[veln_ast::UseDecl],
) -> HashSet<String> {
    resolution_uses
        .iter()
        .filter_map(|use_decl| {
            constructor_pattern_scan::record_state_import_identity_indexed();
            (use_decl.is_standard_package_import()
                && use_decl.written_name.ends_with("io_provider"))
            .then(|| use_decl.alias.clone())
        })
        .collect()
}

impl<'a> FunctionChecker<'a> {
    pub(super) fn check_unavailable_constructor_patterns(&mut self) {
        let mut patterns = Vec::new();
        collect_constructor_patterns_from_body(&self.function.body, &mut patterns);
        if patterns.is_empty() {
            return;
        }
        let standard_io_provider_state_aliases = OnceCell::new();
        for pattern in patterns {
            let PatternKind::Constructor {
                name, name_spans, ..
            } = &pattern.kind
            else {
                continue;
            };
            if !self.constructor_pattern_is_unavailable(name, &standard_io_provider_state_aliases) {
                continue;
            }
            if let Some(span) = name_spans.last() {
                self.push_unresolved_name(
                    pattern.node_id,
                    span.clone(),
                    &name.join("::"),
                    "constructor",
                );
            }
        }
    }

    fn constructor_pattern_is_unavailable(
        &self,
        name: &[String],
        standard_io_provider_state_aliases: &OnceCell<HashSet<String>>,
    ) -> bool {
        let Some((_, base_segments)) = name.split_last() else {
            return false;
        };
        self.is_standard_io_provider_state_path(base_segments, standard_io_provider_state_aliases)
            || self.constructor_base_has_unavailable_refinement(base_segments)
    }

    fn is_standard_io_provider_state_path(
        &self,
        base_segments: &[String],
        standard_io_provider_state_aliases: &OnceCell<HashSet<String>>,
    ) -> bool {
        let [alias, type_name] = base_segments else {
            return false;
        };
        if type_name != "State" {
            return false;
        }
        if alias == "io_provider"
            && self.function.package_name.as_deref() == Some(veln_stdlib::PACKAGE_NAME)
        {
            return true;
        }
        let standard_io_provider_state_aliases = standard_io_provider_state_aliases
            .get_or_init(|| index_standard_io_provider_state_aliases(&self.resolution_uses));
        constructor_pattern_scan::record_state_import_alias_lookup();
        standard_io_provider_state_aliases.contains(alias)
    }

    fn constructor_base_has_unavailable_refinement(&self, base_segments: &[String]) -> bool {
        let base = base_segments.join("::");
        let descriptor = self
            .environment
            .adts
            .descriptor_for_type_path_any_arity(
                &base,
                self.function.module_name.as_deref(),
                &self.resolution_uses,
            )
            .or_else(|| self.imported_constructor_base_descriptor(base_segments));
        descriptor.is_some_and(|descriptor| {
            descriptor.refinement_availability
                == crate::adt::descriptors::VariantRefinementAvailability::Unavailable
        })
    }

    fn imported_constructor_base_descriptor(
        &self,
        base_segments: &[String],
    ) -> Option<&crate::adt::descriptors::AdtDescriptor> {
        let [alias, type_name] = base_segments else {
            return None;
        };
        let import = self
            .resolution_uses
            .iter()
            .find(|use_decl| use_decl.alias == *alias)?;
        let package = import
            .package
            .as_deref()
            .or(import.importing_package.as_deref());
        let identity = package.map_or_else(
            || format!("{}::{type_name}", import.name),
            |package| format!("{package}::{}::{type_name}", import.name),
        );
        self.environment
            .adts
            .descriptors()
            .iter()
            .find(|descriptor| descriptor.identity() == identity)
    }

    pub(super) fn check_match_exhaustiveness(
        &mut self,
        expr: &Expr,
        scrutinee: &Expr,
        scrutinee_type: &Type,
        arms: &[MatchArm],
    ) {
        let Some(domain) = MatchDomain::from_type(
            scrutinee_type,
            self.environment,
            self.function.module_name.as_deref(),
        ) else {
            return;
        };
        let progress = self.match_coverage_progress(&domain, scrutinee_type, arms);
        if progress.catches_all {
            return;
        }
        let Some(missing_case) = self.missing_match_case(
            &domain,
            scrutinee_type,
            &progress.covered,
            &progress.invalid_recovery_covered,
        ) else {
            return;
        };
        self.report_match_non_exhaustive(
            expr,
            scrutinee,
            scrutinee_type,
            missing_case,
            progress.proving_arms,
        );
    }

    fn match_coverage_progress(
        &self,
        domain: &MatchDomain,
        scrutinee_type: &Type,
        arms: &[MatchArm],
    ) -> MatchCoverageProgress {
        let mut covered = Vec::new();
        let mut invalid_recovery_covered = Vec::new();
        let mut proving_arms = Vec::new();
        for arm in arms {
            let coverage = match_pattern_coverage(
                &arm.pattern,
                domain,
                scrutinee_type,
                self.environment,
                self.function.module_name.as_deref(),
                self.function.package_name.as_deref(),
            );
            if coverage.catches_all {
                return MatchCoverageProgress {
                    catches_all: true,
                    covered: Vec::new(),
                    invalid_recovery_covered: Vec::new(),
                    proving_arms: Vec::new(),
                };
            }
            invalid_recovery_covered.extend(invalid_qualified_constructor_recovery_cases(
                &arm.pattern,
                domain,
                scrutinee_type,
                self.environment,
                self.function.module_name.as_deref(),
            ));
            for case in coverage.cases {
                if !covered.contains(&case) {
                    covered.push(case.clone());
                    proving_arms.push((case, arm.pattern.span.clone()));
                }
            }
        }
        MatchCoverageProgress {
            catches_all: false,
            covered,
            invalid_recovery_covered,
            proving_arms,
        }
    }

    fn missing_match_case(
        &self,
        domain: &MatchDomain,
        scrutinee_type: &Type,
        covered: &[String],
        invalid_recovery_covered: &[String],
    ) -> Option<String> {
        let cases = domain.cases(
            scrutinee_type,
            self.environment,
            self.function.module_name.as_deref(),
        );
        cases
            .iter()
            .find(|case| !covered.contains(case) && !invalid_recovery_covered.contains(case))
            .cloned()
    }

    pub(super) fn report_match_non_exhaustive(
        &mut self,
        expr: &Expr,
        scrutinee: &Expr,
        scrutinee_type: &Type,
        missing_case: String,
        proving_arms: Vec<(String, SourceSpan)>,
    ) {
        let mut diagnostic = Diagnostic::new(
            "type.match_non_exhaustive",
            Severity::Error,
            DiagnosticKind::Type,
            format!("match is missing case {missing_case}"),
            Some(expr.span.clone()),
            JsonValue::object([
                ("phase", JsonValue::string("type")),
                ("node_id", JsonValue::string(expr.node_id.display("match"))),
                ("scrutinee_type", JsonValue::string(scrutinee_type.render())),
                ("missing_case", JsonValue::string(missing_case)),
                ("constraint", JsonValue::string("match_exhaustiveness")),
            ]),
        );
        diagnostic.related.push(JsonValue::object([
            ("kind", JsonValue::string("scrutinee_type")),
            (
                "message",
                JsonValue::string(format!("Scrutinee has type `{}`.", scrutinee_type.render())),
            ),
            ("span", span_json(&scrutinee.span)),
        ]));
        for (case, span) in proving_arms {
            diagnostic.related.push(JsonValue::object([
                ("kind", JsonValue::string("covered_case")),
                (
                    "message",
                    JsonValue::string(format!("This arm covers {case}.")),
                ),
                ("span", span_json(&span)),
            ]));
        }
        self.diagnostics.push(diagnostic);
    }

    pub(super) fn let_pattern_bindings(
        &mut self,
        pattern: &Pattern,
        scrutinee_type: &Type,
        evidence: &OperandEvidence,
        failed_input: bool,
    ) -> Vec<PatternBinding> {
        self.pattern_bindings_with_recovery(
            pattern,
            scrutinee_type,
            PatternBindingContext {
                evidence: Some(evidence),
                failed_input,
                recover_unknown_bare_constructor: true,
                check_literal_type: false,
                direct_refined_match_validation: false,
            },
        )
    }

    pub(super) fn match_pattern_bindings(
        &mut self,
        pattern: &Pattern,
        scrutinee_type: &Type,
        evidence: &OperandEvidence,
        failed_input: bool,
        direct_refined_match_validation: bool,
    ) -> Vec<PatternBinding> {
        self.pattern_bindings_with_recovery(
            pattern,
            scrutinee_type,
            PatternBindingContext {
                evidence: Some(evidence),
                failed_input,
                recover_unknown_bare_constructor: false,
                check_literal_type: false,
                direct_refined_match_validation,
            },
        )
    }

    fn pattern_bindings_with_recovery(
        &mut self,
        pattern: &Pattern,
        scrutinee_type: &Type,
        context: PatternBindingContext<'_>,
    ) -> Vec<PatternBinding> {
        match &pattern.kind {
            PatternKind::Wildcard => Vec::new(),
            PatternKind::StringLiteral(_)
            | PatternKind::IntLiteral(_)
            | PatternKind::FloatLiteral { .. }
            | PatternKind::BoolLiteral(_)
            | PatternKind::Unit => {
                if context.check_literal_type {
                    self.check_literal_or_unit_pattern_type(pattern, scrutinee_type);
                }
                Vec::new()
            }
            PatternKind::Binding(name) => vec![PatternBinding {
                name: name.clone(),
                ty: scrutinee_type.clone(),
                operand_evidence: context.binding_evidence(scrutinee_type),
                node_id: pattern.node_id,
                span: pattern.span.clone(),
            }],
            PatternKind::Record(fields) => {
                self.record_pattern_bindings(pattern, fields, scrutinee_type, context)
            }
            PatternKind::Constructor { name, args, .. } => {
                if invalid_qualified_constructor_pattern(name) {
                    self.report_invalid_qualified_constructor_pattern_mismatch(
                        pattern,
                        name,
                        scrutinee_type,
                    );
                    return self.unknown_pattern_bindings(args, context);
                }
                if context.recover_unknown_bare_constructor
                    && let [binding] = name.as_slice()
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
                self.constructor_pattern_bindings(pattern, name, args, scrutinee_type, context)
            }
        }
    }

    fn record_pattern_bindings(
        &mut self,
        pattern: &Pattern,
        fields: &[PatternField],
        scrutinee_type: &Type,
        context: PatternBindingContext<'_>,
    ) -> Vec<PatternBinding> {
        let mut bindings = Vec::new();
        let mut seen_fields = BTreeMap::<String, (String, SourceSpan)>::new();
        for field in fields {
            let seen = seen_fields.get(&field.name);
            let first_occurrence = seen.is_none();
            if let Some((first_node_id, first_span)) = seen {
                self.diagnostics.push(duplicate_name_diagnostic(
                    &field.name,
                    "record_field",
                    "record pattern field",
                    field.node_id.display("field"),
                    field.span.clone(),
                    first_node_id.clone(),
                    first_span,
                ));
            } else {
                seen_fields.insert(
                    field.name.clone(),
                    (field.node_id.display("field"), field.span.clone()),
                );
            }
            let (field_type, has_field) =
                self.record_pattern_field_type(pattern, field, scrutinee_type);
            let selected = context
                .evidence
                .filter(|_| first_occurrence && has_field)
                .map(|evidence| evidence.field(&field.name));
            bindings.extend(self.pattern_bindings_with_recovery(
                &field.pattern,
                &field_type,
                context.with_evidence(selected.as_ref()),
            ));
        }
        bindings
    }

    pub(super) fn constructor_pattern_resolves(&self, name: &[String]) -> bool {
        matches!(
            self.environment.adts.constructor(
                name,
                self.function.module_name.as_deref(),
                &self.resolution_uses,
            ),
            ConstructorLookup::Found(_) | ConstructorLookup::Ambiguous
        )
    }

    fn record_pattern_field_type(
        &mut self,
        pattern: &Pattern,
        field: &PatternField,
        scrutinee_type: &Type,
    ) -> (Type, bool) {
        if let Some(field_type) = scrutinee_type.record_field(&field.name) {
            return (field_type.clone(), true);
        }
        if scrutinee_type != &Type::Unknown {
            self.diagnostics.push(Diagnostic::new(
                "type.field_missing",
                Severity::Error,
                DiagnosticKind::Type,
                format!(
                    "type `{}` has no field `{}`",
                    scrutinee_type.render(),
                    field.name
                ),
                Some(field.span.clone()),
                type_details(
                    field.node_id.display("field"),
                    format!("record field `{}`", field.name),
                    scrutinee_type.render(),
                    "record_pattern",
                    "inferred_expression",
                    "record_pattern",
                    [
                        self.function.node_id.display("fn"),
                        pattern.node_id.display("pattern"),
                    ],
                ),
            ));
        }
        (Type::Unknown, false)
    }

    fn constructor_pattern_bindings(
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
            if scrutinee_type != &Type::Unknown {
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
        if let Some(constructor) = resolved.or_else(|| {
            self.environment
                .quarantined_explicit_import_constructor_for_descriptor_in_owner(
                    name,
                    descriptor,
                    self.function.module_name.as_deref(),
                    self.function.package_name.as_deref(),
                )
        }) {
            let expected_payload_count = constructor.variant.payload_fields.len();
            let resolved_shape = resolved.is_some()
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
            if let Some(observed) = &mut self.observed_patterns
                && name.len() > 1
                && !args.is_empty()
                && let Some(selected) =
                    crate::typing_oracle::observations::SelectedPattern::resolved(
                        constructor,
                        &self.environment.adts,
                    )
            {
                observed.push((pattern.node_id, selected));
            }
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
            let bindings = args
                .iter()
                .enumerate()
                .flat_map(|(index, pattern)| {
                    let ty = adt::payload_type(scrutinee_type, constructor, index)
                        .unwrap_or(Type::Unknown);
                    let selected = context
                        .evidence
                        .filter(|_| valid_selection)
                        .map(|evidence| {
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
                .collect();
            #[cfg(feature = "typing-oracle")]
            if suspended.is_some() {
                self.observed_patterns = suspended;
            }
            return bindings;
        }
        if context.direct_refined_match_validation {
            self.report_unresolved_refined_constructor(pattern, name, scrutinee_type);
        }
        self.report_constructor_pattern_mismatch(pattern, name, scrutinee_type);
        self.unknown_pattern_bindings(args, context)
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

    fn check_literal_or_unit_pattern_type(&mut self, pattern: &Pattern, expected: &Type) {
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

    pub(super) fn report_constructor_pattern_mismatch(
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

    pub(super) fn report_invalid_qualified_constructor_pattern_mismatch(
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
