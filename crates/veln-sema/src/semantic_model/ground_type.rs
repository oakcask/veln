use super::{Type, TypeArgs};
use std::ops::Deref;

#[cfg(test)]
thread_local! {
    static VALIDATION_WORK: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

#[cfg(test)]
pub(crate) fn take_validation_work() -> usize {
    VALIDATION_WORK.replace(0)
}

/// An immutable type tree suitable for publication as an accepted fact.
/// Recovery trees remain `Type` and must cross this checked boundary explicitly.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub(crate) struct GroundType(Type);

impl GroundType {
    pub(crate) fn as_type(&self) -> &Type {
        &self.0
    }
    pub(crate) fn into_type(self) -> Type {
        self.0
    }
}

impl Deref for GroundType {
    type Target = Type;
    fn deref(&self) -> &Type {
        &self.0
    }
}

impl PartialEq<Type> for GroundType {
    fn eq(&self, other: &Type) -> bool {
        self.as_type() == other
    }
}
impl PartialEq<GroundType> for Type {
    fn eq(&self, other: &GroundType) -> bool {
        self == other.as_type()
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
    types_are_ground(std::iter::once(ty))
}

pub(crate) fn types_are_ground<'a>(types: impl IntoIterator<Item = &'a Type>) -> bool {
    ground_types_work(types, |_| false).is_some()
}

// Validate owned structure once and shared argument trees once per allocation.
// Alternatives are retained recovery metadata, so they belong to this boundary
// even when the displayed refinement's arguments themselves are concrete.
#[cfg(test)]
fn ground_type_work(ty: &Type) -> Option<usize> {
    ground_types_work(std::iter::once(ty), |_| false)
}

pub(crate) fn type_is_ground_without_parameters(
    ty: &Type,
    is_parameter: impl Fn(&str) -> bool,
) -> bool {
    ground_types_work(std::iter::once(ty), is_parameter).is_some()
}

fn ground_types_work<'a>(
    types: impl IntoIterator<Item = &'a Type>,
    is_parameter: impl Fn(&str) -> bool,
) -> Option<usize> {
    let mut pending = types.into_iter().collect::<Vec<_>>();
    let mut seen_arguments = std::collections::HashSet::new();
    let mut visits = 0;
    while let Some(node) = pending.pop() {
        visits += 1;
        #[cfg(test)]
        VALIDATION_WORK.set(VALIDATION_WORK.get() + 1);
        match node {
            Type::Unknown | Type::InferenceSlot(_) | Type::RecoverySlot(_) => return None,
            Type::Named { identity, args, .. } => {
                if args.is_empty() && is_parameter(identity) {
                    return None;
                }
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
pub(crate) struct GroundArguments(TypeArgs);

impl GroundArguments {
    #[cfg(test)]
    pub(crate) fn as_slice(&self) -> &[Type] {
        self.as_types()
    }

    pub(crate) fn into_type_args(self) -> TypeArgs {
        self.0
    }

    pub(crate) fn as_type_args(&self) -> &TypeArgs {
        &self.0
    }

    pub(crate) fn as_types(&self) -> &[Type] {
        &self.0
    }
}

impl Deref for GroundArguments {
    type Target = [Type];
    fn deref(&self) -> &[Type] {
        self.as_types()
    }
}

#[cfg(test)]
impl<T, const N: usize> PartialEq<[T; N]> for GroundArguments
where
    Type: PartialEq<T>,
{
    fn eq(&self, other: &[T; N]) -> bool {
        self.len() == N && self.iter().zip(other).all(|(a, b)| a == b)
    }
}

#[cfg(test)]
impl<T> PartialEq<Vec<T>> for GroundArguments
where
    Type: PartialEq<T>,
{
    fn eq(&self, other: &Vec<T>) -> bool {
        self.len() == other.len() && self.iter().zip(other).all(|(a, b)| a == b)
    }
}

impl TryFrom<TypeArgs> for GroundArguments {
    type Error = Type;
    fn try_from(types: TypeArgs) -> Result<Self, Self::Error> {
        if types_are_ground(types.iter()) {
            Ok(Self(types))
        } else {
            // Failure-only search retains the original incomplete subtree.
            Err(types.into_iter().find(|ty| !type_is_ground(ty)).unwrap())
        }
    }
}

impl TryFrom<Vec<Type>> for GroundArguments {
    type Error = Type;
    fn try_from(types: Vec<Type>) -> Result<Self, Self::Error> {
        Self::try_from(TypeArgs::from(types))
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
            assert_eq!(
                ground_types_work([&ty, &ty], |_| false),
                Some(2 * depth + 2)
            );
            let shared: TypeArgs = vec![ty.clone(), ty.clone()].into();
            let allocation = shared.allocation_ptr();
            let accepted_arguments = GroundArguments::try_from(shared).unwrap();
            assert_eq!(accepted_arguments.0.allocation_ptr(), allocation);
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
