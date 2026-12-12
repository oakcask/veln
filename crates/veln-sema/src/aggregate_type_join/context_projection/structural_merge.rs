use super::*;

pub(super) fn into_owned_type(ty: Rc<Type>) -> Type {
    match Rc::try_unwrap(ty) {
        Ok(ty) => ty,
        Err(ty) => clone_context_type(ty.as_ref()),
    }
}

pub(super) fn merge_projected_type_holes(current: &mut Rc<Type>, projected: &Rc<Type>) {
    if Rc::ptr_eq(current, projected) {
        record_shared_context_reuse();
        return;
    }
    if projected.as_ref() == &Type::Unknown {
        return;
    }
    if current.as_ref() == &Type::Unknown {
        *current = Rc::clone(projected);
        return;
    }
    if Rc::strong_count(current) > 1 {
        *current = Rc::new(clone_context_type(current.as_ref()));
    }
    let current = Rc::get_mut(current).expect("the projected accumulator is uniquely owned");
    merge_projected_type_slots(current, projected.as_ref());
}

fn merge_projected_type_slots(slot: &mut Type, projected: &Type) {
    let mut pending = vec![(slot, projected)];
    while let Some((slot, projected)) = pending.pop() {
        if projected == &Type::Unknown {
            continue;
        }
        match slot {
            Type::InferenceSlot(_) | Type::RecoverySlot(_) => {},
            slot @ Type::Unknown => *slot = clone_context_type(projected),
            Type::Named { .. } | Type::VariantRefinement { .. } => {
                queue_projected_adt_slots(slot, projected, &mut pending);
            }
            Type::Record(fields) => {
                let Type::Record(projected_fields) = projected else {
                    continue;
                };
                queue_projected_record_slots(fields, projected_fields, &mut pending);
            }
            Type::Function { .. } => {
                queue_projected_function_slots(slot, projected, &mut pending);
            }
        }
    }
}

fn queue_projected_adt_slots<'slot, 'projected>(
    slot: &'slot mut Type,
    projected: &'projected Type,
    pending: &mut Vec<(&'slot mut Type, &'projected Type)>,
) {
    // Named slots accept only named projections; refinements accept either ADT shape.
    if matches!(slot, Type::Named { .. }) && !matches!(projected, Type::Named { .. }) {
        return;
    }
    let Some(projected) = adt_type_parts(projected) else {
        return;
    };
    let (Type::Named {
        name,
        identity,
        args,
    }
    | Type::VariantRefinement {
        name,
        identity,
        args,
        ..
    }) = slot
    else {
        return;
    };
    if args.len() == projected.args.len()
        && crate::type_relations::same_type_identity(
            name,
            identity,
            projected.name,
            projected.identity,
        )
    {
        pending.extend(args.iter_mut().zip(projected.args.iter()));
    }
}

fn queue_projected_function_slots<'slot, 'projected>(
    slot: &'slot mut Type,
    projected: &'projected Type,
    pending: &mut Vec<(&'slot mut Type, &'projected Type)>,
) {
    let (
        Type::Function {
            params,
            variadic,
            return_type,
            ..
        },
        Type::Function {
            params: projected_params,
            variadic: projected_variadic,
            return_type: projected_return,
            ..
        },
    ) = (slot, projected)
    else {
        return;
    };
    if params.len() != projected_params.len() || variadic.is_some() != projected_variadic.is_some()
    {
        return;
    }
    record_structural_merge_probes(params.len() + usize::from(variadic.is_some()) + 1);
    pending.extend(params.iter_mut().zip(projected_params));
    if let (Some(slot), Some(projected)) = (variadic.as_deref_mut(), projected_variadic.as_deref())
    {
        pending.push((slot, projected));
    }
    pending.push((return_type, projected_return));
}

fn queue_projected_record_slots<'slot, 'projected>(
    fields: &'slot mut [(String, Type)],
    projected_fields: &'projected [(String, Type)],
    pending: &mut Vec<(&'slot mut Type, &'projected Type)>,
) {
    let mut projected_by_name = HashMap::with_capacity(projected_fields.len());
    for (name, projected) in projected_fields {
        projected_by_name.entry(name.as_str()).or_insert(projected);
    }
    record_structural_merge_probes(projected_fields.len());
    for (name, slot) in fields {
        record_structural_merge_probes(1);
        if let Some(projected) = projected_by_name.get(name.as_str()) {
            pending.push((slot, *projected));
        }
    }
}

pub(super) fn payload_projection_contexts(
    constructor: AdtConstructor<'_>,
    payload_count: usize,
    expected_args: &[Type],
) -> (Vec<Vec<usize>>, Vec<Type>) {
    let mut affected = Vec::with_capacity(payload_count);
    let mut payload_contexts = Vec::with_capacity(payload_count);
    for index in 0..payload_count {
        let mut indices = HashSet::new();
        adt::visit_type_arg_indices_from_payload(constructor, index, |type_index| {
            record_context_classification_work(1);
            indices.insert(type_index);
        });
        let mut indices = indices.into_iter().collect::<Vec<_>>();
        indices.sort_unstable();
        affected.push(indices);
        record_payload_template_materialization(constructor, index);
        payload_contexts.push(
            adt::payload_type_with_resolved_args(constructor, index, |type_index| {
                clone_context_type(&expected_args[type_index])
            })
            .unwrap_or(Type::Unknown),
        );
    }
    (affected, payload_contexts)
}

pub(super) fn mark_provided(provided: &mut [bool], affected: &[usize]) {
    for index in affected {
        provided[*index] = true;
    }
}

pub(super) fn merge_payload_projection(
    constructor: AdtConstructor<'_>,
    payload_index: usize,
    projected: &Type,
    required_args: &mut [Type],
) {
    adt::visit_type_arg_contributions_from_payload(
        constructor,
        payload_index,
        projected,
        |type_index, required| {
            merge_projected_type_slots(&mut required_args[type_index], required);
        },
    );
}

pub(super) fn restore_unprovided(
    required_args: &mut [Type],
    expected_args: &[Type],
    provided: Vec<bool>,
) {
    for (index, was_provided) in provided.into_iter().enumerate() {
        if !was_provided {
            required_args[index] = clone_context_type(&expected_args[index]);
        }
    }
}

pub(super) fn replace_adt_args(ty: &Type, args: Vec<Type>) -> Type {
    record_context_materialization(1);
    match ty {
        Type::Named { name, identity, .. } => {
            Type::resolved_named(name.clone(), identity.clone(), args)
        }
        Type::VariantRefinement {
            name,
            identity,
            variants,
            unresolved_alternatives,
            ..
        } => Type::VariantRefinement {
            name: name.clone(),
            identity: identity.clone(),
            args: args.into(),
            variants: variants.clone(),
            unresolved_alternatives: unresolved_alternatives.clone(),
        },
        _ => Type::Unknown,
    }
}
