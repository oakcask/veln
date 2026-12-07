use super::*;

struct RankedSymbolCandidate {
    type_score: u8,
    distance: usize,
    binding_index: usize,
    binding_type: Type,
}

impl<'a> FunctionChecker<'a> {
    pub(in crate::analysis) fn hole_constraints(
        &self,
        satisfy: Option<&SatisfyClause>,
        expected: Option<&Type>,
    ) -> Vec<JsonValue> {
        let mut constraints = self
            .function
            .contracts
            .iter()
            .map(|contract| {
                JsonValue::object([
                    ("kind", JsonValue::string("contract")),
                    (
                        "clause",
                        JsonValue::string(contract_kind_text(contract.kind)),
                    ),
                    ("text", JsonValue::string(contract.text.clone())),
                    ("validation_status", JsonValue::string("valid_unknown")),
                    (
                        "source_node_id",
                        JsonValue::string(contract.node_id.display("contract")),
                    ),
                ])
            })
            .collect::<Vec<_>>();
        if let Some(satisfy) = satisfy {
            let repair_status = expected
                .and_then(|expected| self.satisfy_repair_constraint(satisfy, expected))
                .filter(|constraint| self.constraint_has_assignable_candidate(expected, constraint))
                .map_or(SATISFY_STATUS_BLOCKED_UNTIL_DISCHARGED, |_| {
                    SATISFY_STATUS_STATICALLY_SATISFIED
                });
            constraints.push(JsonValue::object([
                ("kind", JsonValue::string("satisfy")),
                ("text", JsonValue::string(satisfy.predicate.clone())),
                (
                    "candidate_binding",
                    satisfy
                        .candidate
                        .as_ref()
                        .map_or(JsonValue::Null, JsonValue::string),
                ),
                ("validation_status", JsonValue::string("valid_unknown")),
                ("repair_status", JsonValue::string(repair_status)),
            ]));
        }
        constraints
    }

    pub(super) fn constraint_has_assignable_candidate(
        &self,
        expected: Option<&Type>,
        constraint: &SatisfyRepairConstraint,
    ) -> bool {
        let Some(expected) = expected.filter(|expected| **expected != Type::Unknown) else {
            return false;
        };
        self.effective_visible_bindings()
            .into_iter()
            .any(|(index, ty)| {
                is_assignable_with_registry(expected, &ty, &self.environment.adts)
                    && constraint
                        .reason_for(self.bindings[index].name.as_str())
                        .is_some()
            })
    }

    pub(in crate::analysis) fn candidate_queries(
        &self,
        expected: Option<&Type>,
        hole: &Expr,
        satisfy: Option<&SatisfyClause>,
    ) -> Vec<JsonValue> {
        let Some(expected) = expected.filter(|expected| **expected != Type::Unknown) else {
            return Vec::new();
        };
        let argument_types = self
            .effective_visible_bindings()
            .into_iter()
            .map(|(_, ty)| ty.render())
            .collect::<Vec<_>>()
            .join(", ");
        let repair_constraint =
            satisfy.and_then(|satisfy| self.satisfy_repair_constraint(satisfy, expected));
        let ranked_candidates =
            self.ranked_symbol_candidates(expected, hole, repair_constraint.as_ref());
        let mut query = vec![
            ("kind", JsonValue::string("symbol")),
            (
                "candidate_status",
                JsonValue::string(CANDIDATE_STATUS_QUERY_ONLY),
            ),
            (
                "application_policy",
                JsonValue::string(APPLICATION_POLICY_MANUAL_REVIEW_REQUIRED),
            ),
            (
                "query",
                JsonValue::string(format!("fn({argument_types}) -> {}", expected.render())),
            ),
        ];
        if let Some(satisfy) = satisfy {
            query.push((
                "satisfy_predicate",
                JsonValue::string(satisfy.predicate.clone()),
            ));
            query.push((
                "satisfy_candidate_binding",
                satisfy
                    .candidate
                    .as_ref()
                    .map_or(JsonValue::Null, JsonValue::string),
            ));
        }
        if !ranked_candidates.is_empty() {
            query.push(("candidates", JsonValue::array(ranked_candidates)));
        }
        vec![JsonValue::object(query)]
    }

    pub(super) fn ranked_symbol_candidates(
        &self,
        expected: &Type,
        hole: &Expr,
        satisfy: Option<&SatisfyRepairConstraint>,
    ) -> Vec<JsonValue> {
        let mut candidates = self
            .effective_visible_bindings()
            .into_iter()
            .rev()
            .enumerate()
            .filter(|(_, (_, ty))| {
                is_assignable_with_registry(expected, ty, &self.environment.adts)
            })
            .map(|(distance, (index, ty))| RankedSymbolCandidate {
                type_score: u8::from(ty != *expected),
                distance,
                binding_index: index,
                binding_type: ty,
            })
            .collect::<Vec<_>>();
        candidates.sort_by(|left, right| {
            left.type_score
                .cmp(&right.type_score)
                .then(left.distance.cmp(&right.distance))
        });
        let mut output = Vec::new();
        for (sorted_index, candidate) in candidates.into_iter().enumerate() {
            let binding = &self.bindings[candidate.binding_index];
            let static_satisfy =
                satisfy.and_then(|constraint| constraint.reason_for(binding.name.as_str()));
            if sorted_index >= 5 && static_satisfy.is_none() {
                continue;
            }
            let rank = output.len() + 1;
            output.push(self.symbol_candidate_json(
                expected,
                hole,
                candidate,
                rank,
                static_satisfy,
                satisfy.is_some(),
            ));
        }
        output
    }

    fn symbol_candidate_json(
        &self,
        expected: &Type,
        hole: &Expr,
        candidate: RankedSymbolCandidate,
        rank: usize,
        static_satisfy: Option<&'static str>,
        has_satisfy: bool,
    ) -> JsonValue {
        let binding = &self.bindings[candidate.binding_index];
        let reason = static_satisfy.unwrap_or(if candidate.type_score == 0 {
            "exact_type_match"
        } else {
            "assignable_type_match"
        });
        let policy = application_policy(static_satisfy.is_some());
        let satisfy_status = candidate_satisfy_status(has_satisfy, static_satisfy.is_some());
        let mut fields = vec![
            ("candidate_id", JsonValue::string(format!("symbol-{rank}"))),
            ("name", JsonValue::string(binding.name.clone())),
            ("type", JsonValue::string(candidate.binding_type.render())),
            ("rank", JsonValue::Number(rank as i64)),
            ("reason", JsonValue::string(reason)),
            ("application_policy", JsonValue::string(policy)),
            (
                "edits",
                JsonValue::array([JsonValue::object([
                    ("kind", JsonValue::string("replace")),
                    ("span", span_json(&hole.span)),
                    ("replacement", JsonValue::string(binding.name.clone())),
                ])]),
            ),
            (
                "target",
                JsonValue::object([
                    ("node_id", JsonValue::string(hole.node_id.display("hole"))),
                    ("span", span_json(&hole.span)),
                ]),
            ),
            (
                "edit_summary",
                JsonValue::string(format!("Replace hole with `{}`", binding.name)),
            ),
            (
                "evidence",
                candidate_evidence(
                    expected,
                    &candidate.binding_type,
                    rank,
                    reason,
                    satisfy_status,
                ),
            ),
            ("known_limits", candidate_known_limits(satisfy_status)),
            (
                "blocking_obligations",
                candidate_blocking_obligations(policy, satisfy_status),
            ),
            (
                "verification_hint",
                JsonValue::object([
                    (
                        "command",
                        JsonValue::string(format!("veln check --json {}", hole.span.file.as_str())),
                    ),
                    ("scope", JsonValue::string("after_applying_candidate_edit")),
                ]),
            ),
            (
                "application_status",
                JsonValue::string(APPLICATION_STATUS_UNAPPLIED),
            ),
        ];
        if let Some(satisfy_status) = satisfy_status {
            fields.push(("satisfy_status", JsonValue::string(satisfy_status)));
        }
        JsonValue::object(fields)
    }

    pub(super) fn satisfy_repair_constraint(
        &self,
        satisfy: &SatisfyClause,
        expected: &Type,
    ) -> Option<SatisfyRepairConstraint> {
        if predicate_has_nonfoldable_remainder_with_remainders(
            &satisfy.predicate,
            &satisfy.remainder_spans,
        ) {
            return None;
        }
        let mut folded_satisfy = satisfy.clone();
        folded_satisfy.predicate =
            predicate_with_folded_literal_remainders(&satisfy.predicate, &satisfy.remainder_spans)?;
        folded_satisfy.remainder_spans.clear();
        let has_float_literal = satisfy
            .predicate_tokens
            .iter()
            .any(|token| token.float_bits.is_some());
        let allow_static_truth =
            !has_float_literal && self.valid_static_satisfy_predicate(satisfy, expected);
        let mut direct_constraint =
            SatisfyRepairConstraint::from_satisfy(&folded_satisfy, allow_static_truth);
        if direct_constraint
            .as_ref()
            .is_some_and(SatisfyRepairConstraint::allows_any_binding)
        {
            return direct_constraint;
        }
        let candidate = satisfy.candidate.as_ref()?;
        let required_predicates = self.satisfy_required_predicates();
        let proof_context = required_predicates
            .as_deref()
            .filter(|_| !has_float_literal)
            .map(RequiredPredicateProofContext::new);
        let allowed_bindings = self.satisfy_allowed_bindings(
            &folded_satisfy,
            candidate,
            allow_static_truth,
            proof_context.as_ref(),
        );
        if let Some(constraint) = &mut direct_constraint {
            constraint.extend_allowed_bindings(allowed_bindings);
            return direct_constraint;
        }
        (!allowed_bindings.is_empty()).then_some(SatisfyRepairConstraint {
            allowed_bindings: Some(allowed_bindings),
            reason: if proof_context.is_some() {
                "satisfy_require_match"
            } else {
                "satisfy_tautology"
            },
        })
    }

    fn satisfy_required_predicates(&self) -> Option<Vec<String>> {
        let required_contracts = self
            .function
            .contracts
            .iter()
            .filter(|contract| contract.kind != ContractKind::Ensure)
            .filter(|contract| {
                matches!(
                    self.validate_contract_predicate(contract),
                    ContractValidation::Valid
                )
            })
            .collect::<Vec<_>>();
        if required_contracts.is_empty()
            || required_contracts.iter().any(|contract| {
                contract
                    .predicate_tokens
                    .iter()
                    .any(|token| token.float_bits.is_some())
            })
        {
            return None;
        }
        Some(
            required_contracts
                .iter()
                .map(|contract| contract.text.clone())
                .collect(),
        )
    }

    fn satisfy_allowed_bindings(
        &self,
        satisfy: &SatisfyClause,
        candidate: &str,
        allow_static_truth: bool,
        proof_context: Option<&RequiredPredicateProofContext<'_>>,
    ) -> Vec<SatisfyAllowedBinding> {
        self.effective_visible_bindings()
            .into_iter()
            .filter_map(|(index, ty)| {
                let binding = &self.bindings[index];
                let replaced = replace_identifier(&satisfy.predicate, candidate, &binding.name);
                let reason = if allow_static_truth
                    && predicate_is_statically_true_with_literal_bounds(&replaced)
                {
                    "satisfy_tautology"
                } else if proof_context.is_some_and(|proof| {
                    proof.guarantees(&replaced)
                        || (ty == Type::int() && proof.guarantees_int_successor(&replaced))
                }) {
                    "satisfy_require_match"
                } else {
                    return None;
                };
                Some(SatisfyAllowedBinding {
                    name: binding.name.clone(),
                    reason,
                })
            })
            .collect()
    }
}
