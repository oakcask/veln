use super::*;

pub(super) fn infer_private_list_type(
    items: &[Expr],
    expected: Option<&Type>,
    context: &mut PrivateSignatureInferContext<'_, '_>,
) -> PrivateExprInference {
    let failure_count = *context.failures;
    let mut item_type = expected
        .and_then(Type::vec_part)
        .cloned()
        .unwrap_or(Type::Unknown);
    // Admitted context completes holes; it must not fix the type of
    // independently inferred members or suppress their aggregate join.
    let has_context = !context.expected_is_admitted && !type_has_unknown(&item_type);
    let mut joined_items = None;
    for item in items {
        infer_private_aggregate_component(
            item,
            has_context,
            &mut item_type,
            &mut joined_items,
            true,
            context,
        );
    }
    if let Some(joined) = joined_items {
        let Some(resolved) = joined.resolved_result_type() else {
            return PrivateExprInference {
                ty: Type::Unknown,
                may_contribute: false,
                accepted: false,
            };
        };
        item_type = resolved;
    }
    PrivateExprInference {
        ty: Type::vec(item_type),
        may_contribute: *context.failures == failure_count,
        accepted: context.accepted,
    }
}

pub(super) fn infer_private_dict_type(
    entries: &[DictEntry],
    expected: Option<&Type>,
    context: &mut PrivateSignatureInferContext<'_, '_>,
) -> PrivateExprInference {
    let failure_count = *context.failures;
    let (mut key_type, mut value_type) = expected
        .and_then(Type::dict_parts)
        .map_or((Type::Unknown, Type::Unknown), |(key, value)| {
            (key.clone(), value.clone())
        });
    let mut joined_keys = None;
    let mut joined_values = None;
    let has_key_context = !context.expected_is_admitted && !type_has_unknown(&key_type);
    let has_value_context = !context.expected_is_admitted && !type_has_unknown(&value_type);
    for entry in entries {
        infer_private_aggregate_component(
            &entry.key,
            has_key_context,
            &mut key_type,
            &mut joined_keys,
            true,
            context,
        );
        infer_private_aggregate_component(
            &entry.value,
            has_value_context,
            &mut value_type,
            &mut joined_values,
            true,
            context,
        );
    }
    if let Some(joined) = joined_keys {
        let Some(resolved) = joined.resolved_result_type() else {
            return PrivateExprInference {
                ty: Type::Unknown,
                may_contribute: false,
                accepted: false,
            };
        };
        key_type = resolved;
    }
    if let Some(joined) = joined_values {
        let Some(resolved) = joined.resolved_result_type() else {
            return PrivateExprInference {
                ty: Type::Unknown,
                may_contribute: false,
                accepted: false,
            };
        };
        value_type = resolved;
    }
    PrivateExprInference {
        ty: Type::dict(key_type, value_type),
        may_contribute: *context.failures == failure_count,
        accepted: context.accepted,
    }
}

fn infer_private_aggregate_component(
    expr: &Expr,
    has_context: bool,
    component_type: &mut Type,
    joined_components: &mut Option<crate::aggregate_type_join::AggregateTypeJoin>,
    context_dependent_only: bool,
    context: &mut PrivateSignatureInferContext<'_, '_>,
) {
    context.bindings.begin_inference_transaction();
    let inferred_context = private_aggregate_component_context(
        expr,
        component_type,
        joined_components.as_ref(),
        context_dependent_only,
        context,
    );
    let admitted_context = !has_context
        && context_dependent_only
        && (context.expected_is_admitted || joined_components.is_some())
        && inferred_context != Type::Unknown;
    let actual = if admitted_context {
        context.infer_admitted_outcome(expr, &inferred_context)
    } else {
        context.infer_outcome(expr, item_type_unknown_as_none(&inferred_context))
    };
    if !actual.may_contribute {
        context.bindings.rollback_inference_transaction();
        return;
    }
    let actual = actual.ty;
    let actual = if has_context {
        inferred_private_aggregate_member_type(actual, component_type, context.adts)
    } else {
        actual
    };
    initialize_private_aggregate_join(
        has_context,
        component_type,
        joined_components,
        context_dependent_only,
        context.adts,
    );
    let joined = !has_context
        && joined_components
            .as_mut()
            .is_some_and(|joined| joined.try_join(context.adts, &actual));
    if private_aggregate_component_rejected(
        has_context,
        joined_components.is_some(),
        joined,
        &inferred_context,
        &actual,
        context.adts,
    ) {
        *context.failures += 1;
        context.bindings.rollback_inference_transaction();
        return;
    }
    if !joined && *component_type == Type::Unknown {
        *component_type = actual;
        initialize_private_aggregate_join(
            has_context,
            component_type,
            joined_components,
            context_dependent_only,
            context.adts,
        );
    }
    context.bindings.commit_inference_transaction();
}

fn private_aggregate_component_context(
    expr: &Expr,
    component_type: &Type,
    joined_components: Option<&crate::aggregate_type_join::AggregateTypeJoin>,
    context_dependent_only: bool,
    context: &PrivateSignatureInferContext<'_, '_>,
) -> Type {
    match joined_components {
        Some(joined) if context_dependent_only => joined.expression_admitted_context(
            expr,
            context.adts,
            context.current_module,
            context.uses,
            &|name| context.projection_local_context(name),
        ),
        Some(joined) => joined.inference_type(),
        None if context_dependent_only && type_has_unknown(component_type) => Type::Unknown,
        None => component_type.clone(),
    }
}

fn initialize_private_aggregate_join(
    has_context: bool,
    component_type: &Type,
    joined_components: &mut Option<crate::aggregate_type_join::AggregateTypeJoin>,
    context_dependent_only: bool,
    adts: &AdtRegistry,
) {
    if !has_context
        && joined_components.is_none()
        && (!context_dependent_only || component_type != &Type::Unknown)
    {
        *joined_components =
            crate::aggregate_type_join::AggregateTypeJoin::new(adts, component_type);
    }
}

fn private_aggregate_component_rejected(
    has_context: bool,
    has_join: bool,
    joined: bool,
    inferred_context: &Type,
    actual: &Type,
    adts: &AdtRegistry,
) -> bool {
    if !has_context && has_join {
        return !joined;
    }
    inferred_context != &Type::Unknown
        && !crate::type_relations::is_assignable_nested_with_registry(
            inferred_context,
            actual,
            adts,
        )
}

pub(crate) fn infer_private_record_type(
    fields: &[RecordField],
    expected: Option<&Type>,
    context: &mut PrivateSignatureInferContext<'_, '_>,
) -> Type {
    if fields.is_empty()
        && let Some(expected) = expected
        && expected.dict_parts().is_some()
    {
        return expected.clone();
    }
    Type::Record(
        fields
            .iter()
            .map(|field| {
                let field_expected =
                    expected.and_then(|expected| expected.record_field(&field.name));
                let actual = context.infer(&field.expr, field_expected);
                let actual = match field_expected {
                    Some(expected) => {
                        inferred_private_aggregate_member_type(actual, expected, context.adts)
                    }
                    None => actual,
                };
                (field.name.clone(), actual)
            })
            .collect(),
    )
}

pub(super) fn inferred_private_aggregate_member_type(
    ty: Type,
    expected: &Type,
    adts: &AdtRegistry,
) -> Type {
    if expected != &Type::Unknown
        && !type_has_unknown(expected)
        && crate::type_relations::is_assignable_with_registry(expected, &ty, adts)
    {
        expected.clone()
    } else {
        ty
    }
}
