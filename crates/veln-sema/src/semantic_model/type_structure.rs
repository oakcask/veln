use super::Type;

impl Type {
    // Rebuild one level. Replacement recognition and unresolved-alternative
    // policy belong to the caller, as does recursion through child types.
    pub(crate) fn map_structure(
        &self,
        child: &mut impl FnMut(&Type) -> Type,
        alternatives: &mut impl FnMut(
            &[(String, Vec<Type>, String)],
        ) -> Vec<(String, Vec<Type>, String)>,
    ) -> Type {
        match self {
            Self::InferenceSlot(index) => Self::InferenceSlot(*index),
            Self::RecoverySlot(index) => Self::RecoverySlot(*index),
            Self::Unknown => Self::Unknown,
            Self::Named {
                name,
                identity,
                args,
            } => Self::Named {
                name: name.clone(),
                identity: identity.clone(),
                args: args.iter().map(child).collect(),
            },
            Self::VariantRefinement {
                name,
                identity,
                args,
                variants,
                unresolved_alternatives,
            } => Self::VariantRefinement {
                name: name.clone(),
                identity: identity.clone(),
                args: args.iter().map(child).collect(),
                variants: variants.clone(),
                unresolved_alternatives: alternatives(unresolved_alternatives),
            },
            Self::Record(fields) => Self::Record(
                fields
                    .iter()
                    .map(|(name, ty)| (name.clone(), child(ty)))
                    .collect(),
            ),
            Self::Function {
                params,
                variadic,
                return_type,
                effects,
            } => map_function_structure(params, variadic.as_deref(), return_type, effects, child),
        }
    }
}

fn map_function_structure(
    params: &[Type],
    variadic: Option<&Type>,
    return_type: &Type,
    effects: &[String],
    child: &mut impl FnMut(&Type) -> Type,
) -> Type {
    Type::Function {
        params: params.iter().map(&mut *child).collect(),
        variadic: variadic.map(|ty| Box::new(child(ty))),
        return_type: Box::new(child(return_type)),
        effects: effects.to_vec(),
    }
}
