use super::divisor_operand_types::IntBranchEvidence;
use super::*;

mod operator_diagnostics;
mod operators;

impl<'a> FunctionChecker<'a> {
    pub(super) fn infer_record(
        &mut self,
        expr: &Expr,
        fields: &[RecordField],
        expected: Option<&ExpectedType>,
    ) -> Type {
        if let Some(empty_dict_type) = self.infer_empty_record_as_dict(expr, fields, expected) {
            return empty_dict_type;
        }
        let mut actual_fields = Vec::new();
        let mut selected_recovery = Vec::new();
        let mut seen_fields = BTreeMap::<String, (String, SourceSpan)>::new();
        for field in fields {
            let first = self.check_duplicate_record_field(field, &mut seen_fields);
            let ty = self.infer_record_field(field, expected);
            if first {
                let evidence = self
                    .divisor_admission
                    .operand_types
                    .expression(field.expr.node_id);
                if !evidence.is_empty() {
                    selected_recovery.push((field.name.clone(), evidence));
                }
            }
            actual_fields.push((field.name.clone(), ty));
        }
        self.divisor_admission
            .operand_types
            .record_fields(expr.node_id, selected_recovery);
        let actual = Type::Record(actual_fields);
        if let Some(expected) = expected
            && let Type::Record(required) = &expected.ty
            // Field checks only visit supplied labels. Keep the actual shape
            // for the enclosing assignment if a required label is absent.
            && required.iter().all(|(name, _)| seen_fields.contains_key(name))
            && !expected.ty.contains_unknown()
        {
            self.divisor_admission.operand_types.retain_reported_shape(
                expr.node_id,
                &actual,
                &expected.ty,
            );
            expected.ty.clone()
        } else {
            actual
        }
    }

    fn infer_empty_record_as_dict(
        &mut self,
        expr: &Expr,
        fields: &[RecordField],
        expected: Option<&ExpectedType>,
    ) -> Option<Type> {
        let expected =
            expected.filter(|expected| fields.is_empty() && expected.ty.dict_parts().is_some())?;
        if expected.ty.contains_unknown() {
            self.push_ambiguous_empty_collection_type(
                expr.node_id,
                expr.span.clone(),
                "Dict",
                &expected.ty,
            );
        }
        self.divisor_admission
            .operand_types
            .record_constructed_type(expr.node_id, &expected.ty, &[]);
        Some(expected.ty.clone())
    }

    fn check_duplicate_record_field(
        &mut self,
        field: &RecordField,
        seen_fields: &mut BTreeMap<String, (String, SourceSpan)>,
    ) -> bool {
        if let Some((first_node_id, first_span)) = seen_fields.get(&field.name) {
            self.diagnostics.push(duplicate_name_diagnostic(
                &field.name,
                "record_field",
                "record field",
                field.node_id.display("field"),
                field.span.clone(),
                first_node_id.clone(),
                first_span,
            ));
            false
        } else {
            seen_fields.insert(
                field.name.clone(),
                (field.node_id.display("field"), field.span.clone()),
            );
            true
        }
    }

    fn infer_record_field(&mut self, field: &RecordField, expected: Option<&ExpectedType>) -> Type {
        let field_expected = record_field_expected(field, expected);
        let actual = self.infer_expr(&field.expr, field_expected.as_ref());
        let aggregate_actual = field_expected.as_ref().map_or_else(
            || actual.clone(),
            |expected| {
                inferred_aggregate_member_type_with_expected(
                    actual.clone(),
                    &expected.ty,
                    &self.environment.adts,
                )
            },
        );
        self.divisor_admission.operand_types.retain_reported_shape(
            field.expr.node_id,
            &actual,
            &aggregate_actual,
        );
        if let Some(field_expected) = &field_expected {
            if matches!(
                field_expected.source,
                ExpectedTypeSource::SchemaEncodeParameter
            ) {
                self.check_schema_encode_assignable(
                    &field.expr,
                    &field_expected.ty,
                    &aggregate_actual,
                    field_expected,
                    "record_field",
                );
            } else {
                self.check_assignable_nested(
                    &field.expr,
                    &field_expected.ty,
                    &aggregate_actual,
                    field_expected,
                    "record_field",
                );
            }
        }
        aggregate_actual
    }

    pub(super) fn infer_dict(
        &mut self,
        expr: &Expr,
        entries: &[DictEntry],
        expected: Option<&ExpectedType>,
    ) -> Type {
        let diagnostic_count = self.diagnostics.len();
        self.check_ambiguous_empty_dict(expr, entries, expected);
        let (expected_key, expected_value) = expected
            .and_then(|expected| expected.ty.dict_parts())
            .map_or((Type::Unknown, Type::Unknown), |(key, value)| {
                (key.clone(), value.clone())
            });
        let contextual_key = expected_key != Type::Unknown;
        let contextual_value = expected_value != Type::Unknown;
        let mut key_type = expected_key.clone();
        let mut value_type = expected_value.clone();
        let mut joined_keys = None;
        let mut joined_values = None;
        let [mut key_evidence, mut value_evidence] =
            [IntBranchEvidence::default(), IntBranchEvidence::default()];
        for entry in entries {
            key_type = self.infer_dict_member(
                &entry.key,
                &key_type,
                &mut joined_keys,
                &expected_key,
                contextual_key,
                expected,
                expr,
                "Dict key type inferred here.",
                "dict_key",
                &mut key_evidence,
            );
            value_type = self.infer_dict_member(
                &entry.value,
                &value_type,
                &mut joined_values,
                &expected_value,
                contextual_value,
                expected,
                expr,
                "Dict value type inferred here.",
                "dict_value",
                &mut value_evidence,
            );
        }
        if let Some(joined) = joined_keys {
            let Some(resolved) = joined.resolved_result_type() else {
                return Type::Unknown;
            };
            key_type = resolved;
        }
        if let Some(joined) = joined_values {
            let Some(resolved) = joined.resolved_result_type() else {
                return Type::Unknown;
            };
            value_type = resolved;
        }
        let reported = self.materialize_dict_type(
            key_type,
            value_type,
            expected,
            self.diagnostics.len() != diagnostic_count,
        );
        self.divisor_admission
            .operand_types
            .record_constructed_type(expr.node_id, &reported, &[key_evidence, value_evidence]);
        reported
    }

    fn check_ambiguous_empty_dict(
        &mut self,
        expr: &Expr,
        entries: &[DictEntry],
        expected: Option<&ExpectedType>,
    ) {
        if let Some(expected) = expected
            && entries.is_empty()
            && expected.ty.dict_parts().is_some()
            && expected.ty.contains_unknown()
        {
            self.push_ambiguous_empty_collection_type(
                expr.node_id,
                expr.span.clone(),
                "Dict",
                &expected.ty,
            );
        }
    }

    fn materialize_dict_type(
        &self,
        key_type: Type,
        value_type: Type,
        expected: Option<&ExpectedType>,
        diagnostics_changed: bool,
    ) -> Type {
        let actual = Type::dict(key_type, value_type);
        expected
            .filter(|expected| {
                expected.ty.dict_parts().is_some()
                    && !expected.ty.contains_unknown()
                    && (diagnostics_changed || !actual.contains_variant_refinement())
            })
            .map_or(actual, |expected| expected.ty.clone())
    }

    #[allow(clippy::too_many_arguments)]
    fn infer_dict_member(
        &mut self,
        item: &Expr,
        current_type: &Type,
        joined_type: &mut Option<AggregateTypeJoin>,
        contextual_type: &Type,
        has_contextual_type: bool,
        expected: Option<&ExpectedType>,
        dict_expr: &Expr,
        origin_message: &'static str,
        constraint: &'static str,
        evidence: &mut IntBranchEvidence,
    ) -> Type {
        let item_expected = self.dict_member_expected(
            item,
            current_type,
            joined_type.as_ref(),
            contextual_type,
            expected,
            dict_expr,
            origin_message,
        );
        let item_diagnostic_count = self.diagnostics.len();
        self.begin_binding_inference_transaction();
        let actual = self.infer_expr(item, Some(&item_expected));
        self.divisor_admission
            .operand_types
            .observe_result(item.node_id, &actual, evidence);
        if self.diagnostics.len() != item_diagnostic_count {
            self.rollback_binding_inference_transaction();
            return current_type.clone();
        }
        let aggregate = dict_member_aggregate_type(
            &actual,
            contextual_type,
            has_contextual_type,
            &self.environment.adts,
        );
        let joined =
            self.join_dict_member(current_type, joined_type, &aggregate, has_contextual_type);
        self.check_dict_member(
            item,
            &item_expected,
            &actual,
            &aggregate,
            joined_type.as_ref(),
            has_contextual_type,
            joined,
            constraint,
        );
        if self.diagnostics.len() != item_diagnostic_count {
            self.rollback_binding_inference_transaction();
            return current_type.clone();
        }
        self.commit_binding_inference_transaction();
        if current_type == &Type::Unknown {
            if !has_contextual_type {
                *joined_type = AggregateTypeJoin::new(&self.environment.adts, &aggregate);
            }
            aggregate
        } else {
            current_type.clone()
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn dict_member_expected(
        &self,
        item: &Expr,
        current_type: &Type,
        joined_type: Option<&AggregateTypeJoin>,
        contextual_type: &Type,
        expected: Option<&ExpectedType>,
        dict_expr: &Expr,
        origin_message: &'static str,
    ) -> ExpectedType {
        let item_type = if contextual_type != &Type::Unknown {
            contextual_type.clone()
        } else if let Some(joined) = joined_type {
            joined.expression_admitted_context(
                item,
                &self.environment.adts,
                self.function.module_name.as_deref(),
                &self.resolution_uses,
                &|name| self.projection_local_context(name),
            )
        } else if current_type.contains_unknown() {
            Type::Unknown
        } else {
            current_type.clone()
        };
        let admitted = contextual_type == &Type::Unknown
            && joined_type.is_some()
            && item_type != Type::Unknown;
        let mut expected = collection_item_expected(
            item_type,
            expected,
            dict_expr.node_id,
            dict_expr.span.clone(),
            origin_message,
        );
        if admitted {
            expected.source = ExpectedTypeSource::AdmittedAggregate;
            expected.declaration_span = None;
        }
        expected
    }

    fn join_dict_member(
        &self,
        current_type: &Type,
        joined_type: &mut Option<AggregateTypeJoin>,
        aggregate: &Type,
        has_contextual_type: bool,
    ) -> bool {
        if has_contextual_type {
            return false;
        }
        if joined_type.is_none() && current_type != &Type::Unknown {
            *joined_type = AggregateTypeJoin::new(&self.environment.adts, current_type);
        }
        joined_type
            .as_mut()
            .is_some_and(|joined| joined.try_join(&self.environment.adts, aggregate))
    }

    #[allow(clippy::too_many_arguments)]
    fn check_dict_member(
        &mut self,
        item: &Expr,
        item_expected: &ExpectedType,
        actual: &Type,
        aggregate: &Type,
        joined_type: Option<&AggregateTypeJoin>,
        has_contextual_type: bool,
        joined: bool,
        constraint: &'static str,
    ) {
        if (!has_contextual_type && joined)
            || (joined_type.is_none()
                && is_assignable_nested_with_registry(
                    &item_expected.ty,
                    aggregate,
                    &self.environment.adts,
                ))
            || (has_contextual_type
                && is_assignable_nested_with_registry(
                    &item_expected.ty,
                    aggregate,
                    &self.environment.adts,
                ))
        {
            return;
        }
        let mismatch_expected = joined_type
            .map(AggregateTypeJoin::result_type)
            .unwrap_or_else(|| item_expected.ty.clone());
        let mismatch_context = ExpectedType {
            ty: mismatch_expected,
            ..item_expected.clone()
        };
        if !has_contextual_type && joined_type.is_some() {
            self.push_inferred_type_mismatch(
                item,
                &mismatch_context.ty,
                actual,
                &mismatch_context,
                constraint,
            );
        } else {
            self.check_contextual_assignable_nested(
                item,
                &mismatch_context.ty,
                actual,
                &mismatch_context,
                constraint,
            );
        }
    }
}

fn dict_member_aggregate_type(
    actual: &Type,
    contextual_type: &Type,
    has_contextual_type: bool,
    adts: &crate::adt::registry::AdtRegistry,
) -> Type {
    if has_contextual_type {
        inferred_aggregate_member_type_with_expected(actual.clone(), contextual_type, adts)
    } else {
        actual.clone()
    }
}

fn record_field_expected(
    field: &RecordField,
    expected: Option<&ExpectedType>,
) -> Option<ExpectedType> {
    expected
        .and_then(|expected| expected.ty.record_field(&field.name))
        .cloned()
        .map(|ty| ExpectedType {
            ty,
            source: expected.map_or(ExpectedTypeSource::Unknown, |expected| expected.source),
            origin_node_id: expected.map_or(field.node_id, |expected| expected.origin_node_id),
            origin_span: expected.and_then(|expected| expected.origin_span.clone()),
            declaration_span: expected.and_then(|expected| expected.declaration_span.clone()),
            origin_message: expected.map_or("Expected type inferred here.", |expected| {
                expected.origin_message
            }),
        })
}
