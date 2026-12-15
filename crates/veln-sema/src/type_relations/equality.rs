use super::*;

// Equality compares a common value shape, not a width-erased record or two
// declarations that merely share a name. Variant restrictions may differ.
pub(crate) fn equality_operands_compatible(
    left: &Type,
    right: &Type,
    adts: &dyn ParameterVarianceLookup,
) -> bool {
    if matches!(left, Type::Function { .. }) || matches!(right, Type::Function { .. }) {
        return false;
    }
    let mut pending = vec![(left, right)];
    while let Some((left, right)) = pending.pop() {
        if matches!(
            left,
            Type::Unknown | Type::InferenceSlot(_) | Type::RecoverySlot(_)
        ) || matches!(
            right,
            Type::Unknown | Type::InferenceSlot(_) | Type::RecoverySlot(_)
        ) {
            continue;
        }
        if let (Some((left_id, left_args)), Some((right_id, right_args))) =
            (nominal_parts(left), nominal_parts(right))
        {
            if left_id != right_id || left_args.len() != right_args.len() {
                return false;
            }
            let builtin_covariant = Type::is_compiler_covariant_identity(left_id);
            let variances = adts.parameter_variances_for_identity(left_id, left_args.len());
            for (i, (a, b)) in left_args.iter().zip(right_args).enumerate() {
                if builtin_covariant || variances.is_some_and(|vs| vs[i] == Variance::Covariant) {
                    pending.push((a, b));
                } else if !invariant_types_match(a, b, Some(adts)) {
                    return false;
                }
            }
        } else if let (Type::Record(left_fields), Type::Record(right_fields)) = (left, right) {
            if left_fields.len() != right_fields.len() {
                return false;
            }
            let other: HashMap<_, _> = right_fields.iter().map(|(name, ty)| (name, ty)).collect();
            for (name, ty) in left_fields {
                let Some(peer) = other.get(name) else {
                    return false;
                };
                pending.push((ty, peer));
            }
        } else if !invariant_types_match(left, right, Some(adts)) {
            return false;
        }
    }
    true
}

fn nominal_parts(ty: &Type) -> Option<(&str, &[Type])> {
    match ty {
        Type::Named { identity, args, .. } | Type::VariantRefinement { identity, args, .. } => {
            Some((identity, args))
        }
        _ => None,
    }
}
