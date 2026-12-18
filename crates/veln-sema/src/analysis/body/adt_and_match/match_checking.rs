use super::*;

impl<'a> FunctionChecker<'a> {
    pub(in crate::analysis::body) fn infer_match(
        &mut self,
        expr: &Expr,
        scrutinee: &Expr,
        arms: &[MatchArm],
        expected: Option<&ExpectedType>,
    ) -> Type {
        let diagnostics_before = self.diagnostics.len();
        let rejected_before = self.rejected_call_applications;
        let (scrutinee_type, failed_scrutinee, stable_place) =
            self.checked_match_scrutinee(expr, scrutinee, arms);
        let mut refined_coverage = stable_place
            .is_some()
            .then(|| self.refined_match_coverage(scrutinee, &scrutinee_type))
            .flatten();
        if arms.is_empty() {
            self.check_match_domain_exhaustiveness(
                expr,
                scrutinee,
                &scrutinee_type,
                arms,
                refined_coverage.as_ref(),
            );
            let ty = expected
                .map(|expected| expected.ty.clone())
                .unwrap_or(Type::Unknown);
            self.record_int_type_evidence(expr.node_id, &ty, false);
            return ty;
        }

        let mut result = ControlFlowResultJoin::new(
            expected
                .filter(|expected| !expected.ty.contains_unknown())
                .map(|expected| expected.ty.clone())
                .unwrap_or(Type::Unknown),
        );
        let result_facts =
            self.expression_result_facts(scrutinee, Some(&scrutinee_type), failed_scrutinee);
        let domain = RefinedMatchDomain {
            result_facts: &result_facts,
            operand_recovery: self
                .divisor_admission
                .operand_types
                .expression_recovery(scrutinee.node_id),
            failed_input: failed_scrutinee,
            ty: &scrutinee_type,
            stable_place,
        };
        for arm in arms {
            self.infer_match_arm(
                expr,
                &domain,
                arm,
                expected,
                &mut result,
                refined_coverage.as_mut(),
            );
        }

        self.check_match_domain_exhaustiveness(
            expr,
            scrutinee,
            &scrutinee_type,
            arms,
            refined_coverage.as_ref(),
        );
        let ty = self.materialize_checked_result(expr, result);
        self.retain_expression_type(expr, &ty, diagnostics_before, rejected_before);
        ty
    }

    fn checked_match_scrutinee(
        &mut self,
        expr: &Expr,
        scrutinee: &Expr,
        arms: &[MatchArm],
    ) -> (Type, bool, Option<StableMatchPlace>) {
        let rejected_before = self.rejected_call_applications;
        let diagnostics_before = self.diagnostics.len();
        let inferred_scrutinee_type = self.infer_match_scrutinee(expr, scrutinee, arms);
        let failed_scrutinee = self.rejected_call_applications != rejected_before
            || self.diagnostics.len() != diagnostics_before;
        let inferred_scrutinee_type = self
            .stable_match_alias_group(scrutinee)
            .map_or(inferred_scrutinee_type, |group| {
                self.alias_group_match_type(group)
            });
        let stable_place = self.stable_match_place(scrutinee);
        let scrutinee_type = match stable_place {
            Some(StableMatchPlace::StablePlace(place)) => {
                self.stable_place_match_type(place, inferred_scrutinee_type)
            }
            _ => inferred_scrutinee_type,
        };
        (scrutinee_type, failed_scrutinee, stable_place)
    }

    fn check_match_domain_exhaustiveness(
        &mut self,
        expr: &Expr,
        scrutinee: &Expr,
        scrutinee_type: &Type,
        arms: &[MatchArm],
        refined_coverage: Option<&RefinedMatchCoverage>,
    ) {
        let uses_refined_match_diagnostics =
            matches!(scrutinee_type, Type::VariantRefinement { .. });
        if uses_refined_match_diagnostics && let Some(coverage) = refined_coverage {
            if let Some(missing_case) = coverage.first_missing_case() {
                let proving_arms = if arms.is_empty() {
                    Vec::new()
                } else {
                    coverage.proving_arms()
                };
                self.report_refined_match_non_exhaustive(
                    expr,
                    scrutinee,
                    scrutinee_type,
                    missing_case,
                    proving_arms,
                );
            }
        } else {
            self.check_match_exhaustiveness(expr, scrutinee, scrutinee_type, arms);
        }
    }

    pub(super) fn refined_match_coverage(
        &mut self,
        scrutinee: &Expr,
        scrutinee_type: &Type,
    ) -> Option<RefinedMatchCoverage> {
        let descriptor = self.environment.adts.descriptor_for_type_prefer_module(
            scrutinee_type,
            self.function.module_name.as_deref(),
        )?;
        let declaration_order = self
            .environment
            .adts
            .variant_declaration_order_for_descriptor(descriptor)?;
        // The cache retains the Arc behind this address, so the allocator cannot
        // reuse the key for a different domain during this function check.
        let key = match scrutinee_type {
            Type::Named { .. } => {
                RefinedMatchDomainKey::BaseDeclarationOrder(Arc::as_ptr(&declaration_order) as usize)
            }
            Type::VariantRefinement { variants, .. } => {
                RefinedMatchDomainKey::RefinementVariants(variants.as_ptr() as usize)
            }
            _ => return None,
        };
        let domain = if let Some(domain) = self.refined_match_domains.get(key) {
            Arc::clone(domain)
        } else {
            let domain = new_refined_match_domain(scrutinee_type, declaration_order)?;
            self.refined_match_domains.insert(key, Arc::clone(&domain));
            domain
        };
        RefinedMatchCoverage::new(scrutinee, scrutinee_type, domain, &self.environment.adts)
    }

    pub(super) fn report_refined_match_non_exhaustive(
        &mut self,
        expr: &Expr,
        scrutinee: &Expr,
        scrutinee_type: &Type,
        missing_case: String,
        proving_arms: Vec<(String, SourceSpan)>,
    ) {
        self.report_match_non_exhaustive(
            expr,
            scrutinee,
            scrutinee_type,
            missing_case,
            proving_arms,
        );
    }

    pub(in crate::analysis::body) fn infer_match_scrutinee(
        &mut self,
        expr: &Expr,
        scrutinee: &Expr,
        arms: &[MatchArm],
    ) -> Type {
        let mut prechecked_scrutinee_type = None;
        let pattern_scrutinee_type = match infer_match_scrutinee_type_from_constructor_patterns(
            arms,
            self.function.module_name.as_deref(),
            &self.resolution_uses,
            &self.environment.adts,
        ) {
            MatchScrutineePatternInference::Inferred(ty) => Some(ty),
            MatchScrutineePatternInference::Ambiguous(candidates) => {
                let scrutinee_type = self.infer_expr(scrutinee, None);
                if scrutinee_type.contains_unknown() {
                    self.push_ambiguous_match_scrutinee_type(
                        scrutinee.node_id,
                        scrutinee.span.clone(),
                        candidates,
                    );
                } else {
                    prechecked_scrutinee_type = Some(scrutinee_type);
                }
                None
            }
            MatchScrutineePatternInference::Uninferred => None,
        };
        let scrutinee_expected = pattern_scrutinee_type.as_ref().map(|ty| ExpectedType {
            ty: ty.clone(),
            source: ExpectedTypeSource::Inferred,
            origin_node_id: expr.node_id,
            origin_span: Some(expr.span.clone()),
            declaration_span: None,
            origin_message: "Match constructor patterns inferred the scrutinee type here.",
        });
        prechecked_scrutinee_type
            .unwrap_or_else(|| self.infer_expr(scrutinee, scrutinee_expected.as_ref()))
    }

    pub(super) fn infer_match_arm(
        &mut self,
        match_expr: &Expr,
        domain: &RefinedMatchDomain<'_>,
        arm: &MatchArm,
        expected: Option<&ExpectedType>,
        result: &mut ControlFlowResultJoin,
        refined_coverage: Option<&mut RefinedMatchCoverage>,
    ) {
        let scope = self.begin_match_arm_scope();
        let (pattern_bindings_admitted, arm_plan) =
            self.prepare_match_arm_pattern(domain, arm, refined_coverage);
        self.bind_pattern_result_facts(domain.result_facts, &arm.pattern, scope.saved_bindings);
        self.divisor_admission.operand_types.bind_pattern(
            &arm.pattern,
            &mut self.bindings[scope.saved_bindings..],
            &domain.operand_recovery,
            domain.failed_input || !pattern_bindings_admitted,
        );
        self.push_match_arm_binding_refinement(
            domain.stable_place,
            &arm.pattern,
            domain.ty,
            pattern_bindings_admitted,
            arm_plan.as_ref(),
        );
        let retained_refinement_variants = arm_plan
            .as_ref()
            .map_or(0, |plan| plan.materialized_refinement_variants);
        drop(arm_plan);
        retain_refined_match_refinement_variants(retained_refinement_variants);
        self.infer_match_arm_result(match_expr, arm, expected, result);

        self.end_match_arm_scope(scope, retained_refinement_variants);
    }

    pub(super) fn begin_match_arm_scope(&mut self) -> MatchArmScope {
        let scope = MatchArmScope {
            saved_bindings: self.bindings.len(),
            saved_invalid_binding_recoveries: self.invalid_binding_recoveries.len(),
            saved_alias_refinement_frames: self.alias_refinement_frame_count(),
            saved_stable_place_refinement_frames: self.stable_place_refinement_frame_count(),
        };
        self.local_name_scopes.push(Vec::new());
        scope
    }

    pub(super) fn prepare_match_arm_pattern(
        &mut self,
        domain: &RefinedMatchDomain<'_>,
        arm: &MatchArm,
        refined_coverage: Option<&mut RefinedMatchCoverage>,
    ) -> (bool, Option<RefinedMatchArmPlan>) {
        let direct_refined_match_validation =
            refined_coverage.is_some() && matches!(domain.ty, Type::VariantRefinement { .. });
        let arm_plan = refined_coverage
            .as_deref()
            .and_then(|coverage| self.refined_match_arm_plan(&arm.pattern, domain.ty, coverage));
        let pattern_type = arm_plan.as_ref().map_or(domain.ty, |plan| &plan.arm_type);
        let complete_alias_group = match domain.stable_place {
            Some(StableMatchPlace::AliasGroup(group)) => Some(group),
            _ => None,
        };
        let complete_stable_place = match domain.stable_place {
            Some(StableMatchPlace::StablePlace(place)) => Some(place),
            _ => None,
        };
        let pattern_bindings_admitted = self.declare_match_pattern_bindings(
            &arm.pattern,
            pattern_type,
            direct_refined_match_validation,
            complete_alias_group,
            complete_stable_place,
        );
        if pattern_bindings_admitted
            && let (Some(coverage), Some(plan)) = (refined_coverage, arm_plan.as_ref())
        {
            self.commit_refined_match_arm(&arm.pattern, coverage, plan);
        }
        (pattern_bindings_admitted, arm_plan)
    }

    pub(super) fn push_match_arm_binding_refinement(
        &mut self,
        stable_place: Option<StableMatchPlace>,
        pattern: &Pattern,
        scrutinee_type: &Type,
        pattern_bindings_admitted: bool,
        arm_plan: Option<&RefinedMatchArmPlan>,
    ) {
        if !pattern_bindings_admitted {
            return;
        }
        let Some(stable_place) = stable_place else {
            return;
        };
        let refinement = arm_plan
            .map(|plan| plan.arm_type.clone())
            .or_else(|| self.unplanned_match_binding_refinement(pattern, scrutinee_type));
        let Some(refinement) = refinement else {
            return;
        };
        match stable_place {
            StableMatchPlace::AliasGroup(group) => {
                self.push_alias_group_refinement(group, refinement)
            }
            StableMatchPlace::StablePlace(place) => {
                self.push_stable_place_refinement(place, refinement)
            }
        }
    }

    pub(super) fn end_match_arm_scope(
        &mut self,
        scope: MatchArmScope,
        retained_refinement_variants: usize,
    ) {
        self.restore_stable_place_refinement_frames(scope.saved_stable_place_refinement_frames);
        self.restore_alias_refinement_frames(scope.saved_alias_refinement_frames);
        self.truncate_bindings(scope.saved_bindings);
        release_refined_match_refinement_variants(retained_refinement_variants);
        self.invalid_binding_recoveries
            .truncate(scope.saved_invalid_binding_recoveries);
        for (name, previous) in self.local_name_scopes.pop().expect("match arm name frame") {
            if let Some(previous) = previous {
                self.local_names.insert(name, previous);
            } else {
                self.local_names.remove(&name);
            }
        }
    }

    pub(super) fn unplanned_match_binding_refinement(
        &self,
        pattern: &Pattern,
        scrutinee_type: &Type,
    ) -> Option<Type> {
        let Type::Named {
            name: type_name,
            identity,
            args: type_args,
        } = scrutinee_type
        else {
            return None;
        };

        let PatternKind::Constructor { name, args, .. } = &pattern.kind else {
            return None;
        };
        if invalid_qualified_constructor_pattern(name) {
            return None;
        }
        let descriptor = self.environment.adts.descriptor_for_type_prefer_module(
            scrutinee_type,
            self.function.module_name.as_deref(),
        )?;
        let constructor = self.environment.adts.constructor_for_descriptor(
            name,
            descriptor,
            self.function.module_name.as_deref(),
            &self.resolution_uses,
        )?;
        if args.len() != constructor.variant.payload_fields.len() {
            return None;
        }
        if !args.iter().enumerate().all(|(index, pattern)| {
            adt::payload_type(scrutinee_type, constructor, index)
                .is_some_and(|ty| self.match_pattern_is_valid_for_type(pattern, &ty))
        }) {
            return None;
        }
        Some(Type::resolved_variant_refinement(
            type_name.clone(),
            identity.clone(),
            type_args.to_vec(),
            vec![constructor.variant.name.clone()],
        ))
    }

    pub(super) fn match_pattern_is_valid_for_type(
        &self,
        pattern: &Pattern,
        expected: &Type,
    ) -> bool {
        match &pattern.kind {
            PatternKind::Constructor { name, args, .. } => {
                if invalid_qualified_constructor_pattern(name) {
                    return false;
                }
                let Some(descriptor) = self.environment.adts.descriptor_for_type_prefer_module(
                    expected,
                    self.function.module_name.as_deref(),
                ) else {
                    return false;
                };
                let Some(constructor) = self.environment.adts.constructor_for_descriptor(
                    name,
                    descriptor,
                    self.function.module_name.as_deref(),
                    &self.resolution_uses,
                ) else {
                    return false;
                };
                args.len() == constructor.variant.payload_fields.len()
                    && args.iter().enumerate().all(|(index, pattern)| {
                        adt::payload_type(expected, constructor, index)
                            .is_some_and(|ty| self.match_pattern_is_valid_for_type(pattern, &ty))
                    })
            }
            PatternKind::Record(fields) => self.match_record_pattern_is_valid(fields, expected),
            PatternKind::Wildcard | PatternKind::Binding(_) => true,
            PatternKind::StringLiteral(_)
            | PatternKind::IntLiteral(_)
            | PatternKind::FloatLiteral { .. }
            | PatternKind::BoolLiteral(_)
            | PatternKind::Unit => {
                literal_or_unit_pattern_is_compatible(pattern, expected, &self.environment.adts)
                    .unwrap_or(false)
            }
        }
    }

    fn match_record_pattern_is_valid(
        &self,
        fields: &[veln_ast::PatternField],
        expected: &Type,
    ) -> bool {
        let Type::Record(expected_fields) = expected else {
            return false;
        };
        let mut expected_by_name = HashMap::with_capacity(expected_fields.len());
        for (name, ty) in expected_fields {
            expected_by_name.entry(name.as_str()).or_insert(ty);
        }
        let mut seen_fields = BTreeSet::new();
        fields.iter().all(|field| {
            seen_fields.insert(field.name.as_str())
                && expected_by_name
                    .get(field.name.as_str())
                    .is_some_and(|ty| self.match_pattern_is_valid_for_type(&field.pattern, ty))
        })
    }

    pub(in crate::analysis::body) fn declare_match_pattern_bindings(
        &mut self,
        pattern: &Pattern,
        scrutinee_type: &Type,
        direct_refined_match_validation: bool,
        complete_alias_group: Option<usize>,
        complete_stable_place: Option<usize>,
    ) -> bool {
        let complete_binding = match &pattern.kind {
            PatternKind::Binding(name) => Some(name.as_str()),
            _ => None,
        };
        let mut all_admitted = true;
        let diagnostics_before = self.diagnostics.len();
        let mut completed = Vec::new();
        #[cfg(feature = "typing-oracle")]
        if self.observations.is_some()
            && matches!(
                pattern.kind,
                PatternKind::Constructor { .. } | PatternKind::Record(_)
            )
        {
            self.observed_patterns = Some(Vec::new());
        }
        for binding in self.pattern_bindings_with_recovery(
            pattern,
            scrutinee_type,
            false,
            false,
            direct_refined_match_validation,
        ) {
            if !valid_value_binding_name(&binding.name) {
                self.push_invalid_binding_recovery(binding);
                all_admitted = false;
                continue;
            }
            if !self.declare_local_name(
                &binding.name,
                binding.node_id.display("pattern"),
                binding.span,
                "pattern binding",
                false,
            ) {
                all_admitted = false;
                continue;
            }
            let binding_type = binding.ty;
            if let Ok(ty) = crate::semantic_model::GroundType::try_from(binding_type.clone()) {
                completed.push((binding.node_id, ty));
            }
            let mut admitted = Binding::new(binding.name, binding_type.clone());
            admitted.transparent_alias_group = if complete_binding == Some(admitted.name.as_str()) {
                if complete_stable_place.is_some() {
                    None
                } else {
                    complete_alias_group
                        .or_else(|| self.fresh_transparent_alias_group(binding_type.clone()))
                }
            } else {
                self.fresh_transparent_alias_group(binding_type)
            };
            if complete_binding == Some(admitted.name.as_str()) {
                admitted.stable_place = complete_stable_place;
            }
            self.push_binding(admitted);
        }
        #[cfg(feature = "typing-oracle")]
        let observed = self.observed_patterns.take();
        if all_admitted && self.diagnostics.len() == diagnostics_before {
            #[cfg(feature = "typing-oracle")]
            for (node_id, selected) in observed.into_iter().flatten() {
                let previous = self
                    .checked_call_types
                    .selected_patterns
                    .insert(node_id, selected);
                if !self.binding_inference_transactions.is_empty() {
                    self.binding_inference_changes
                        .push(BindingInferenceChange::SelectedPattern { node_id, previous });
                }
            }
            for (node_id, ty) in completed {
                let previous = self.checked_call_types.pattern_bindings.insert(node_id, ty);
                if !self.binding_inference_transactions.is_empty() {
                    self.binding_inference_changes
                        .push(BindingInferenceChange::PatternBinding { node_id, previous });
                }
            }
        }
        all_admitted
    }

    pub(super) fn infer_match_arm_result(
        &mut self,
        match_expr: &Expr,
        arm: &MatchArm,
        expected: Option<&ExpectedType>,
        result: &mut ControlFlowResultJoin,
    ) {
        self.infer_control_flow_result(
            match_expr,
            &arm.expr,
            expected,
            result,
            "Match result type inferred here.",
            "match_arm",
        );
    }

    pub(in crate::analysis::body) fn infer_if(
        &mut self,
        expr: &Expr,
        condition: &Expr,
        then_branch: &Expr,
        else_if_branches: &[IfBranch],
        else_branch: &Option<Box<Expr>>,
        expected: Option<&ExpectedType>,
    ) -> Type {
        let diagnostics_before = self.diagnostics.len();
        let rejected_before = self.rejected_call_applications;
        self.check_if_condition(expr, condition);
        let unit_expected = ExpectedType {
            ty: Type::unit(),
            source: ExpectedTypeSource::ImplicitUnitFallback,
            origin_node_id: expr.node_id,
            origin_span: Some(expr.span.clone()),
            declaration_span: None,
            origin_message: "An if without a final `else` requires unit-valued branches.",
        };
        let expected = if else_branch.is_none() {
            Some(&unit_expected)
        } else {
            expected
        };

        let mut result = ControlFlowResultJoin::new(
            expected
                .filter(|expected| !expected.ty.contains_unknown())
                .map(|expected| expected.ty.clone())
                .unwrap_or(Type::Unknown),
        );
        self.infer_if_branch(expr, then_branch, expected, &mut result);
        for branch in else_if_branches {
            self.check_if_condition(expr, &branch.condition);
            self.infer_if_branch(expr, &branch.expr, expected, &mut result);
        }
        if let Some(else_branch) = else_branch {
            self.infer_if_branch(expr, else_branch, expected, &mut result);
        }
        let ty = self.materialize_checked_result(expr, result);
        self.retain_expression_type(expr, &ty, diagnostics_before, rejected_before);
        ty
    }
}

fn new_refined_match_domain(
    scrutinee_type: &Type,
    declaration_order: Arc<VariantDeclarationOrder>,
) -> Option<Arc<RefinedMatchDomainFacts>> {
    let (variants, owned_variant_slots): (Arc<[String]>, usize) = match scrutinee_type {
        Type::Named { .. } => {
            let variants = (0..declaration_order.len())
                .map(|rank| {
                    declaration_order
                        .name(rank)
                        .expect("ADT variant rank")
                        .to_string()
                })
                .collect::<Vec<_>>()
                .into();
            (variants, declaration_order.len())
        }
        Type::VariantRefinement { variants, .. } => (Arc::clone(variants), 0),
        _ => return None,
    };
    let mut ranks = HashSet::with_capacity(variants.len());
    for variant in variants.iter() {
        record_refined_match_coverage_work(1);
        ranks.insert(declaration_order.rank(variant)?);
    }
    record_refined_match_slots_allocated(ranks.capacity());
    record_refined_match_slots_allocated(owned_variant_slots);
    retain_refined_match_domain_handle();
    Some(Arc::new(RefinedMatchDomainFacts {
        declaration_order,
        variants: Arc::clone(&variants),
        ranks,
        owned_variant_slots,
    }))
}
