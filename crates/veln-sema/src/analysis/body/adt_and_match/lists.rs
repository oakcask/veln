use super::*;
use crate::analysis::body::divisor_operand_types::IntBranchEvidence;

impl<'a> FunctionChecker<'a> {
    pub(in crate::analysis::body) fn infer_list(
        &mut self,
        expr: &Expr,
        items: &[Expr],
        expected: Option<&ExpectedType>,
    ) -> Type {
        let diagnostic_count = self.diagnostics.len();
        if items.is_empty()
            && let Some(expected) = expected
            && expected.ty.vec_part().is_some()
            && expected.ty.contains_unknown()
        {
            self.push_ambiguous_empty_collection_type(
                expr.node_id,
                expr.span.clone(),
                "Vec",
                &expected.ty,
            );
        }
        let expected_item = expected
            .and_then(|expected| expected.ty.vec_part())
            .cloned()
            .unwrap_or(Type::Unknown);
        let contextual_item = !expected_item.contains_unknown();
        // Partial parameter context guides dependent members, but its holes
        // must not replace the independently inferred element contribution.
        let mut item_type = if contextual_item {
            expected_item.clone()
        } else {
            Type::Unknown
        };
        let mut joined_items = None;
        let mut element_evidence = IntBranchEvidence::default();
        for item in items {
            self.infer_list_item(
                expr,
                item,
                expected,
                &expected_item,
                contextual_item,
                &mut item_type,
                &mut joined_items,
                &mut element_evidence,
            );
        }
        if let Some(joined) = joined_items {
            let Some(resolved) = joined.resolved_result_type() else {
                return Type::Unknown;
            };
            item_type = resolved;
        }
        let actual = Type::vec(item_type);
        let reported = if let Some(expected) = expected
            && expected.ty.vec_part().is_some()
            && !expected.ty.contains_unknown()
            && (self.diagnostics.len() != diagnostic_count || !actual.contains_variant_refinement())
        {
            expected.ty.clone()
        } else {
            actual
        };
        self.divisor_admission
            .operand_types
            .record_constructed_type(expr.node_id, &reported, &[element_evidence]);
        reported
    }

    #[allow(clippy::too_many_arguments)]
    fn infer_list_item(
        &mut self,
        list: &Expr,
        item: &Expr,
        expected: Option<&ExpectedType>,
        expected_item: &Type,
        contextual_item: bool,
        item_type: &mut Type,
        joined_items: &mut Option<AggregateTypeJoin>,
        evidence: &mut IntBranchEvidence,
    ) {
        let item_expected = self.list_item_expectation(
            list,
            item,
            expected,
            expected_item,
            item_type,
            joined_items,
        );
        let diagnostic_count = self.diagnostics.len();
        self.begin_binding_inference_transaction();
        let actual = self.infer_expr(item, Some(&item_expected));
        self.divisor_admission
            .operand_types
            .observe_result(item.node_id, &actual, evidence);
        let pending = self.diagnostics.len() != diagnostic_count
            && actual.contains_unknown()
            && self.diagnostics[diagnostic_count..]
                .iter()
                .all(|diagnostic| {
                    matches!(
                        diagnostic.id.as_str(),
                        "type.generic_ambiguity" | "type.inference_ambiguous"
                    )
                });
        if self.diagnostics.len() != diagnostic_count && !pending {
            self.rollback_binding_inference_transaction();
            return;
        }
        let inferred_diagnostic_count = self.diagnostics.len();
        let aggregate_actual = if contextual_item {
            inferred_aggregate_member_type_with_expected(
                actual.clone(),
                expected_item,
                &self.environment.adts,
            )
        } else {
            actual.clone()
        };
        let joined =
            self.join_list_item(contextual_item, item_type, joined_items, &aggregate_actual);
        self.check_inferred_list_item(
            item,
            &item_expected,
            &actual,
            &aggregate_actual,
            contextual_item,
            joined,
            joined_items,
        );
        if self.diagnostics.len() != diagnostic_count {
            self.rollback_binding_inference_transaction();
            if !pending || self.diagnostics.len() != inferred_diagnostic_count {
                return;
            }
        } else {
            self.commit_binding_inference_transaction();
        }
        if *item_type == Type::Unknown {
            *item_type = aggregate_actual;
            *joined_items = (!contextual_item)
                .then(|| AggregateTypeJoin::new(&self.environment.adts, item_type))
                .flatten();
        }
    }

    fn list_item_expectation(
        &self,
        list: &Expr,
        item: &Expr,
        expected: Option<&ExpectedType>,
        expected_item: &Type,
        item_type: &Type,
        joined_items: &Option<AggregateTypeJoin>,
    ) -> ExpectedType {
        let inferred_context = match joined_items {
            Some(joined) => joined.expression_admitted_context(
                item,
                &self.environment.adts,
                self.function.module_name.as_deref(),
                &self.resolution_uses,
                &|name| self.projection_local_context(name),
            ),
            None => item_type.clone(),
        };
        let mut item_expected = collection_item_expected(
            if inferred_context == Type::Unknown {
                expected_item.clone()
            } else {
                inferred_context
            },
            expected,
            list.node_id,
            list.span.clone(),
            "Vec element type inferred here.",
        );
        if joined_items.is_some() && item_expected.ty != Type::Unknown {
            item_expected.source = ExpectedTypeSource::AdmittedAggregate;
            item_expected.declaration_span = None;
        }
        item_expected
    }

    #[allow(clippy::too_many_arguments)]
    fn check_inferred_list_item(
        &mut self,
        item: &Expr,
        item_expected: &ExpectedType,
        actual: &Type,
        aggregate_actual: &Type,
        contextual_item: bool,
        joined: bool,
        joined_items: &Option<AggregateTypeJoin>,
    ) {
        let join_failed = !contextual_item && !joined && joined_items.is_some();
        if join_failed {
            let mismatch_context = ExpectedType {
                ty: joined_items
                    .as_ref()
                    .map(AggregateTypeJoin::result_type)
                    .unwrap_or_else(|| item_expected.ty.clone()),
                ..item_expected.clone()
            };
            self.push_inferred_type_mismatch(
                item,
                &mismatch_context.ty,
                actual,
                &mismatch_context,
                "list_element",
            );
        } else if !is_assignable_nested_with_registry(
            &item_expected.ty,
            aggregate_actual,
            &self.environment.adts,
        ) && (contextual_item || !joined)
        {
            self.push_list_item_mismatch(item, item_expected, actual, joined_items);
        }
    }

    fn join_list_item(
        &self,
        contextual_item: bool,
        item_type: &Type,
        joined_items: &mut Option<AggregateTypeJoin>,
        actual: &Type,
    ) -> bool {
        if !contextual_item && joined_items.is_none() && item_type != &Type::Unknown {
            *joined_items = AggregateTypeJoin::new(&self.environment.adts, item_type);
        }
        !contextual_item
            && joined_items
                .as_mut()
                .is_some_and(|joined| joined.try_join(&self.environment.adts, actual))
    }

    fn push_list_item_mismatch(
        &mut self,
        item: &Expr,
        item_expected: &ExpectedType,
        actual: &Type,
        joined_items: &Option<AggregateTypeJoin>,
    ) {
        let mismatch_expected = joined_items
            .as_ref()
            .map(AggregateTypeJoin::result_type)
            .unwrap_or_else(|| item_expected.ty.clone());
        let mismatch_context = ExpectedType {
            ty: mismatch_expected,
            ..item_expected.clone()
        };
        self.check_contextual_assignable_nested(
            item,
            &mismatch_context.ty,
            actual,
            &mismatch_context,
            "list_element",
        );
    }
}
