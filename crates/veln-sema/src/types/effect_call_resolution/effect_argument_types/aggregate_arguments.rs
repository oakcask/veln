use super::*;

// Keep element queries in this read-only context, just like record fields.
// Falling back to private body inference would copy every visible binding for
// every list argument and every contextual retry.
pub(super) fn type_for_effect_list(
    items: &[Expr],
    expected: &Type,
    context: &ExprEffectContext<'_>,
) -> Option<Type> {
    let element = expected.vec_part().unwrap_or(&Type::Unknown);
    if !element.contains_unknown() {
        for item in items {
            let actual = type_for_effect_call_argument(item, element, context)?;
            if !crate::type_relations::is_assignable_with_registry(element, &actual, context.adts) {
                return None;
            }
        }
        return Some(Type::vec(element.clone()));
    }
    let mut result = Type::Unknown;
    let mut joined: Option<crate::aggregate_type_join::AggregateTypeJoin> = None;
    for item in items {
        let actual = type_for_effect_call_argument(item, element, context)?;
        if let Some(joined) = joined.as_mut() {
            if !joined.try_join(context.adts, &actual) {
                return None;
            }
        } else if result == Type::Unknown {
            // Unknown is not a join domain. Scalars use exact equality;
            // records and ADTs initialize a structural join from real evidence.
            joined = crate::aggregate_type_join::AggregateTypeJoin::new(context.adts, &actual);
            result = actual;
        } else if actual != result && actual != Type::Unknown {
            return None;
        }
    }
    match joined {
        Some(joined) => joined.resolved_result_type().map(Type::vec),
        None => Some(Type::vec(result)),
    }
}

pub(super) fn type_for_effect_record(
    fields: &[veln_ast::RecordField],
    expected: &Type,
    context: &ExprEffectContext<'_>,
) -> Option<Type> {
    if fields.is_empty()
        && let Some(dictionary) =
            empty_record_dictionary_context(&Type::Record(Vec::new()), Some(expected))
    {
        return Some(dictionary.clone());
    }
    if !record_fields_are_unique(fields) {
        return None;
    }
    let expected_fields = match expected {
        Type::Record(fields) => fields.as_slice(),
        Type::Unknown => &[],
        _ => return None,
    };
    type_for_effect_record_fields(fields, expected_fields, context)
}

fn type_for_effect_record_fields(
    fields: &[veln_ast::RecordField],
    expected_fields: &[(String, Type)],
    context: &ExprEffectContext<'_>,
) -> Option<Type> {
    // Query all fields regardless of order. In a refused evaluation each
    // independent field can still supply a bound; a refused field supplies
    // only the label, never a diagnostic recovery type.
    let refused = std::cell::Cell::new(false);
    let mut field_context = context.clone();
    field_context.divisor_refusal = Some(&refused);
    let mut divisor_refused = false;
    let mut accepted = true;
    let mut actual = Vec::with_capacity(fields.len());
    for field in fields {
        let expected_field = expected_fields
            .iter()
            .find(|(name, _)| name == &field.name)
            .map_or(&Type::Unknown, |(_, ty)| ty);
        let typed = effect_call_argument_evidence(&field.expr, expected_field, &field_context);
        let field_refused = refused.replace(false);
        let field_accepted = typed.as_ref().is_some_and(|field| field.accepted);
        divisor_refused |= field_refused;
        accepted &= field_accepted && !field_refused;
        let ty = typed
            .filter(|_| field_accepted || field_refused)
            .map_or(Type::Unknown, |field| field.ty);
        actual.push((field.name.clone(), ty));
    }
    notify_divisor_refusal(context, divisor_refused);
    if !accepted && let Some(incomplete) = context.incomplete_argument {
        incomplete.set(true);
    }
    (accepted || divisor_refused).then_some(Type::Record(actual))
}
