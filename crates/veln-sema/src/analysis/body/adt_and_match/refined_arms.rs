use super::*;

impl<'a> FunctionChecker<'a> {
    pub(super) fn refined_match_arm_plan(
        &self,
        pattern: &Pattern,
        scrutinee_type: &Type,
        coverage: &RefinedMatchCoverage,
    ) -> Option<RefinedMatchArmPlan> {
        match &pattern.kind {
            PatternKind::Constructor {
                name: constructor_name,
                name_spans,
                ..
            } => self.refined_constructor_arm_plan(
                pattern,
                constructor_name,
                name_spans,
                scrutinee_type,
                coverage,
            ),
            PatternKind::Wildcard | PatternKind::Binding(_) => {
                self.refined_catch_all_arm_plan(scrutinee_type, coverage)
            }
            _ => None,
        }
    }

    pub(super) fn refined_constructor_arm_plan(
        &self,
        pattern: &Pattern,
        constructor_name: &[String],
        name_spans: &[SourceSpan],
        scrutinee_type: &Type,
        coverage: &RefinedMatchCoverage,
    ) -> Option<RefinedMatchArmPlan> {
        if !self.match_pattern_is_valid_for_type(pattern, scrutinee_type) {
            return None;
        }
        let (name, identity, type_args) = match scrutinee_type {
            Type::Named {
                name,
                identity,
                args,
            }
            | Type::VariantRefinement {
                name,
                identity,
                args,
                ..
            } => (name, identity, args),
            _ => return None,
        };
        let descriptor = self.environment.adts.descriptor_for_type_prefer_module(
            scrutinee_type,
            self.function.module_name.as_deref(),
        )?;
        let constructor = self.environment.adts.constructor_for_descriptor(
            constructor_name,
            descriptor,
            self.function.module_name.as_deref(),
            &self.resolution_uses,
        )?;
        let variant = constructor.variant.name.clone();
        let variant_rank = coverage.rank(&variant)?;
        let classification = match coverage.slot(variant_rank) {
            None => RefinedConstructorClassification::Impossible,
            Some(RefinedMatchCoverageSlot::Remaining) => RefinedConstructorClassification::Covering,
            Some(RefinedMatchCoverageSlot::Covered) => RefinedConstructorClassification::Redundant,
        };
        let (arm_type, materialized_refinement_variants) =
            if matches!(classification, RefinedConstructorClassification::Impossible) {
                (scrutinee_type.clone(), 0)
            } else {
                record_refined_match_refinement_variants(1);
                (
                    Type::resolved_variant_refinement(
                        name.clone(),
                        identity.clone(),
                        type_args.to_vec(),
                        vec![variant.clone()],
                    ),
                    1,
                )
            };
        Some(RefinedMatchArmPlan {
            arm_type,
            materialized_refinement_variants,
            coverage: RefinedMatchArmCoverage::Constructor {
                variant,
                variant_rank,
                variant_span: name_spans.last()?.clone(),
                classification,
            },
        })
    }

    pub(super) fn refined_catch_all_arm_plan(
        &self,
        scrutinee_type: &Type,
        coverage: &RefinedMatchCoverage,
    ) -> Option<RefinedMatchArmPlan> {
        let (name, identity, type_args) = match scrutinee_type {
            Type::Named {
                name,
                identity,
                args,
            }
            | Type::VariantRefinement {
                name,
                identity,
                args,
                ..
            } => (name, identity, args),
            _ => return None,
        };
        let classification = if coverage.remaining_count == 0 {
            RefinedCatchAllClassification::Redundant
        } else {
            RefinedCatchAllClassification::Covering
        };
        let (arm_type, materialized_refinement_variants) = if coverage.remaining_count == 0
            || coverage.remaining_count == coverage.domain.variants.len()
        {
            (scrutinee_type.clone(), 0)
        } else {
            let remaining_variants = coverage.remaining_variants();
            record_refined_match_refinement_variants(remaining_variants.len());
            let materialized = remaining_variants.len();
            (
                Type::resolved_variant_refinement(
                    name.clone(),
                    identity.clone(),
                    type_args.to_vec(),
                    remaining_variants,
                ),
                materialized,
            )
        };
        Some(RefinedMatchArmPlan {
            arm_type,
            materialized_refinement_variants,
            coverage: RefinedMatchArmCoverage::CatchAll { classification },
        })
    }

    pub(super) fn commit_refined_match_arm(
        &mut self,
        pattern: &Pattern,
        coverage: &mut RefinedMatchCoverage,
        plan: &RefinedMatchArmPlan,
    ) {
        match &plan.coverage {
            RefinedMatchArmCoverage::Constructor {
                variant,
                variant_rank,
                variant_span,
                classification,
            } => self.commit_refined_constructor_arm(
                pattern,
                coverage,
                variant,
                *variant_rank,
                variant_span,
                classification,
            ),
            RefinedMatchArmCoverage::CatchAll { classification } => {
                self.commit_refined_catch_all_arm(pattern, coverage, classification)
            }
        }
    }

    pub(super) fn commit_refined_constructor_arm(
        &mut self,
        pattern: &Pattern,
        coverage: &mut RefinedMatchCoverage,
        variant: &str,
        variant_rank: usize,
        variant_span: &SourceSpan,
        classification: &RefinedConstructorClassification,
    ) {
        match classification {
            RefinedConstructorClassification::Covering => {
                record_refined_match_coverage_work(1);
                coverage.cover_rank(variant_rank, pattern.span.clone());
                coverage.remaining_count -= 1;
            }
            RefinedConstructorClassification::Impossible => {
                if coverage.reports_refined_diagnostics {
                    self.push_match_impossible_variant(coverage, variant, variant_span);
                }
            }
            RefinedConstructorClassification::Redundant => {
                if !coverage.reports_refined_diagnostics {
                    return;
                }
                let (reason, related_span, related_message) =
                    if let Some(span) = &coverage.preceding_catch_all {
                        (
                            "preceding_catch_all",
                            span,
                            "This preceding valid catch-all arm takes precedence.".to_string(),
                        )
                    } else {
                        record_refined_match_coverage_work(1);
                        let span = coverage
                            .covered
                            .get(&variant_rank)
                            .expect("redundant variant must have a covering arm");
                        (
                            "duplicate_variant",
                            span,
                            format!("This preceding arm first covered `{variant}`."),
                        )
                    };
                self.push_match_redundant_arm(
                    pattern,
                    coverage,
                    Some(variant),
                    reason,
                    [(related_span, related_message)],
                );
            }
        }
    }

    pub(super) fn commit_refined_catch_all_arm(
        &mut self,
        pattern: &Pattern,
        coverage: &mut RefinedMatchCoverage,
        classification: &RefinedCatchAllClassification,
    ) {
        if matches!(classification, RefinedCatchAllClassification::Covering) {
            coverage.remaining_count = 0;
            coverage.preceding_catch_all = Some(pattern.span.clone());
            return;
        }
        if coverage.reports_refined_diagnostics {
            self.push_redundant_refined_catch_all(pattern, coverage);
        }
        if coverage.preceding_catch_all.is_none() {
            coverage.preceding_catch_all = Some(pattern.span.clone());
        }
    }

    pub(super) fn push_redundant_refined_catch_all(
        &mut self,
        pattern: &Pattern,
        coverage: &RefinedMatchCoverage,
    ) {
        if let Some(span) = &coverage.preceding_catch_all {
            self.push_match_redundant_arm(
                pattern,
                coverage,
                None,
                "preceding_catch_all",
                [(
                    span,
                    "This preceding valid catch-all arm takes precedence.".to_string(),
                )],
            );
            return;
        }
        let related = coverage
            .covered_order
            .iter()
            .filter_map(|rank| {
                record_refined_match_coverage_work(1);
                let span = coverage.covered.get(rank)?;
                let variant = coverage
                    .domain
                    .declaration_order
                    .name(*rank)
                    .expect("refined match rank belongs to its ADT");
                Some((span, format!("This preceding arm covered `{variant}`.")))
            })
            .collect::<Vec<_>>();
        self.push_match_redundant_arm(pattern, coverage, None, "complete_prior_coverage", related);
    }

    pub(super) fn push_match_impossible_variant(
        &mut self,
        coverage: &RefinedMatchCoverage,
        variant: &str,
        variant_span: &SourceSpan,
    ) {
        let facts = coverage.diagnostic_facts();
        record_refined_match_diagnostic_retained_bytes(variant.len());
        let mut diagnostic = Diagnostic::new(
            "type.match_impossible_variant",
            Severity::Error,
            DiagnosticKind::Type,
            format!("variant `{variant}` is excluded by the refined match domain"),
            Some(variant_span.clone()),
            JsonValue::object([
                ("scrutinee_type", facts.scrutinee_type.clone()),
                ("arm_variant", JsonValue::string(variant)),
            ]),
        );
        diagnostic.related.push(JsonValue::object([
            ("kind", JsonValue::string("refinement_source")),
            (
                "message",
                JsonValue::text(facts.refinement_source_message.clone()),
            ),
            ("span", span_json(&facts.scrutinee_span)),
        ]));
        let mut adt_declaration = vec![
            ("kind", JsonValue::string("adt_declaration")),
            (
                "message",
                JsonValue::text(facts.adt_declaration_message.clone()),
            ),
        ];
        if let Some(span) = &facts.adt_declaration_span {
            adt_declaration.push(("span", span_json(span)));
        }
        diagnostic.related.push(JsonValue::object(adt_declaration));
        self.diagnostics.push(diagnostic);
    }

    pub(super) fn push_match_redundant_arm<'b>(
        &mut self,
        pattern: &Pattern,
        coverage: &RefinedMatchCoverage,
        variant: Option<&str>,
        reason: &'static str,
        related: impl IntoIterator<Item = (&'b SourceSpan, String)>,
    ) {
        let facts = coverage.diagnostic_facts();
        let arm_pattern = render_match_pattern(pattern);
        record_refined_match_diagnostic_retained_bytes(
            arm_pattern.len() + variant.map_or(0, str::len),
        );
        let mut diagnostic = Diagnostic::new(
            "type.match_redundant_arm",
            Severity::Error,
            DiagnosticKind::Type,
            "match arm has no remaining variant to cover",
            Some(pattern.span.clone()),
            JsonValue::object([
                ("scrutinee_type", facts.scrutinee_type.clone()),
                ("arm_pattern", JsonValue::string(arm_pattern)),
                (
                    "arm_variant",
                    variant.map_or(JsonValue::Null, JsonValue::string),
                ),
                ("reason", JsonValue::string(reason)),
            ]),
        );
        for (span, message) in related {
            diagnostic.related.push(JsonValue::object([
                ("kind", JsonValue::string("preceding_arm")),
                ("message", JsonValue::string(message)),
                ("span", span_json(span)),
            ]));
        }
        self.diagnostics.push(diagnostic);
    }
}
