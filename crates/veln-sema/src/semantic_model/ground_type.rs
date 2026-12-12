use super::Type;

/// An immutable type tree suitable for publication as an accepted fact.
/// Recovery trees remain `Type` and must cross this checked boundary explicitly.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub(crate) struct GroundType(Type);

impl GroundType {
    pub(crate) fn as_type(&self) -> &Type {
        &self.0
    }
}

impl TryFrom<Type> for GroundType {
    type Error = Type;

    fn try_from(ty: Type) -> Result<Self, Self::Error> {
        if type_is_ground(&ty) {
            Ok(Self(ty))
        } else {
            Err(ty)
        }
    }
}

pub(crate) fn type_is_ground(ty: &Type) -> bool {
    ground_type_work(ty).is_some()
}

// Validate owned structure once and shared argument trees once per allocation.
// Alternatives are retained recovery metadata, so they belong to this boundary
// even when the displayed refinement's arguments themselves are concrete.
fn ground_type_work(ty: &Type) -> Option<usize> {
    let mut pending = vec![ty];
    let mut seen_arguments = std::collections::HashSet::new();
    let mut visits = 0;
    while let Some(node) = pending.pop() {
        visits += 1;
        match node {
            Type::Unknown | Type::InferenceSlot(_) | Type::RecoverySlot(_) => return None,
            Type::Named { args, .. } => {
                if seen_arguments.insert(std::ptr::from_ref(&**args)) {
                    pending.extend(args.iter());
                }
            }
            Type::VariantRefinement {
                args,
                unresolved_alternatives,
                ..
            } => {
                if seen_arguments.insert(std::ptr::from_ref(&**args)) {
                    pending.extend(args.iter());
                }
                for (_, alternatives, _) in unresolved_alternatives {
                    pending.extend(alternatives);
                }
            }
            Type::Record(fields) => pending.extend(fields.iter().map(|(_, ty)| ty)),
            Type::Function {
                params,
                variadic,
                return_type,
                ..
            } => {
                if seen_arguments.insert(std::ptr::from_ref(&**params)) {
                    pending.extend(params.iter());
                }
                pending.extend(variadic.as_deref());
                pending.push(return_type);
            }
        }
    }
    Some(visits)
}

/// An accepted argument list. Its contents are read-only;
/// substitution can borrow it without cloning type trees on every query.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct GroundArguments(Vec<GroundType>);

impl GroundArguments {
    pub(crate) fn iter(&self) -> impl ExactSizeIterator<Item = &Type> + Clone {
        self.0.iter().map(GroundType::as_type)
    }

    pub(crate) fn len(&self) -> usize {
        self.0.len()
    }
}

impl TryFrom<Vec<Type>> for GroundArguments {
    type Error = Type;

    fn try_from(types: Vec<Type>) -> Result<Self, Self::Error> {
        types
            .into_iter()
            .map(GroundType::try_from)
            .collect::<Result<Vec<_>, _>>()
            .map(Self)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn argument_publication_is_all_or_nothing() {
        let accepted = GroundArguments::try_from(vec![Type::int(), Type::string()]).unwrap();
        assert_eq!(accepted.len(), 2);
        assert_eq!(
            accepted.iter().collect::<Vec<_>>(),
            vec![&Type::int(), &Type::string()]
        );
        assert_eq!(
            GroundArguments::try_from(vec![Type::int(), Type::Unknown]),
            Err(Type::Unknown)
        );
        assert!(
            GroundArguments::try_from(Vec::new())
                .unwrap()
                .iter()
                .next()
                .is_none()
        );
    }

    #[test]
    fn validation_visits_shared_argument_dags_linearly() {
        for depth in [16, 32, 64, 128] {
            let mut ty = Type::int();
            for _ in 0..depth {
                ty = Type::named("Pair", vec![ty.clone(), ty]);
            }
            assert_eq!(ground_type_work(&ty), Some(2 * depth + 1));
            let accepted = GroundType::try_from(ty).unwrap();
            assert!(matches!(accepted.as_type(), Type::Named { name, .. } if name == "Pair"));
        }
    }

    #[test]
    fn accepts_concrete_trees_without_mutable_access() {
        let ty = Type::function(
            vec![Type::option(Type::int())],
            Type::Record(vec![("value".into(), Type::string())]),
            vec!["io".into()],
        );
        let accepted = GroundType::try_from(ty.clone()).unwrap();
        assert_eq!(accepted.as_type(), &ty);
    }

    #[test]
    fn rejects_recovery_at_every_type_position_and_returns_original() {
        for recovery in [
            Type::Unknown,
            Type::recovery_slot(7),
            Type::InferenceSlot(7),
        ] {
            let candidates = [
                recovery.clone(),
                Type::option(recovery.clone()),
                Type::Record(vec![("field".into(), recovery.clone())]),
                Type::function(vec![recovery.clone()], Type::int(), vec![]),
                Type::function(vec![], recovery.clone(), vec![]),
                Type::Function {
                    params: vec![].into(),
                    variadic: Some(Box::new(recovery.clone())),
                    return_type: Box::new(Type::int()),
                    effects: vec![],
                },
                Type::VariantRefinement {
                    name: "State".into(),
                    identity: "State".into(),
                    args: vec![].into(),
                    variants: vec!["Ready".into()].into(),
                    unresolved_alternatives: vec![("Other".into(), vec![recovery], "Done".into())],
                },
            ];
            for ty in candidates {
                assert_eq!(GroundType::try_from(ty.clone()), Err(ty));
            }
        }
    }
}
