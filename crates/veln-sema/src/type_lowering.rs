use veln_core::CoreType;

use crate::semantic_model::Type;

pub(crate) fn core_type(ty: &Type) -> CoreType {
    match ty {
        Type::InferenceSlot(_) | Type::RecoverySlot(_) => CoreType::Unknown,
        Type::Unknown => CoreType::Unknown,
        Type::Named { name, args, .. } => {
            CoreType::named(name.clone(), args.iter().map(core_type).collect())
        }
        Type::VariantRefinement {
            name,
            identity,
            args,
            ..
        } => {
            let canonical_name = identity.rsplit("::").next().unwrap_or(name);
            CoreType::named(canonical_name, args.iter().map(core_type).collect())
        }
        Type::Record(fields) => CoreType::Record(
            fields
                .iter()
                .map(|(name, ty)| (name.clone(), core_type(ty)))
                .collect(),
        ),
        Type::Function {
            params,
            variadic,
            return_type,
            effects,
        } => CoreType::Function {
            params: params.iter().map(core_type).collect(),
            variadic: variadic.as_deref().map(core_type).map(Box::new),
            return_type: Box::new(core_type(return_type)),
            effects: effects.clone(),
        },
    }
}
