use std::borrow::Cow;
use std::ops::{Deref, DerefMut};
use std::sync::Arc;

mod body_tail_prerequisites;
mod checking_context;
pub(crate) use body_tail_prerequisites::BodyTailPrerequisites;
mod ground_type;
#[cfg(test)]
pub(crate) use ground_type::take_validation_work as take_ground_validation_work;
pub(crate) use ground_type::{
    GroundArguments, GroundType, type_is_ground, type_is_ground_without_parameters,
    types_are_ground,
};
mod result_pattern;
mod result_recovery;
pub(crate) use result_pattern::{apply_result_paths_to_pattern, select_pattern_field};
pub(crate) use result_recovery::{RecoveryJoins, ResultRecovery, ValueRefusal};
#[cfg(test)]
pub(crate) use result_recovery::{take_deferred_work, take_field_work};
mod type_lifecycle;
mod type_structure;

pub(crate) use type_lifecycle::drop_type_iteratively;
#[cfg(test)]
pub(crate) use type_lifecycle::measure_type_clone_nodes;

pub(crate) use checking_context::*;

// Deep admitted inference contexts repeatedly retain suffixes of named types.
// Share those immutable argument trees and detach only when unification writes.
#[derive(Clone, Debug)]
pub(crate) struct TypeArgs(Arc<Vec<Type>>);

impl PartialEq for TypeArgs {
    fn eq(&self, other: &Self) -> bool {
        Arc::ptr_eq(&self.0, &other.0) || self.as_slice() == other.as_slice()
    }
}

impl Eq for TypeArgs {}

impl std::hash::Hash for TypeArgs {
    fn hash<H: std::hash::Hasher>(&self, state: &mut H) {
        self.0.hash(state);
    }
}

impl TypeArgs {
    pub(crate) fn into_vec(self) -> Vec<Type> {
        Arc::try_unwrap(self.0).unwrap_or_else(|args| (*args).clone())
    }

    pub(crate) fn ptr_eq(&self, other: &Self) -> bool {
        Arc::ptr_eq(&self.0, &other.0)
    }

    #[cfg(test)]
    pub(crate) fn allocation_ptr(&self) -> *const Vec<Type> {
        Arc::as_ptr(&self.0)
    }
}

impl From<Vec<Type>> for TypeArgs {
    fn from(args: Vec<Type>) -> Self {
        if args.is_empty() {
            static EMPTY: std::sync::OnceLock<Arc<Vec<Type>>> = std::sync::OnceLock::new();
            return Self(EMPTY.get_or_init(|| Arc::new(Vec::new())).clone());
        }
        Self(Arc::new(args))
    }
}

impl FromIterator<Type> for TypeArgs {
    fn from_iter<T: IntoIterator<Item = Type>>(iter: T) -> Self {
        iter.into_iter().collect::<Vec<_>>().into()
    }
}

impl From<TypeArgs> for Vec<Type> {
    fn from(args: TypeArgs) -> Self {
        args.into_vec()
    }
}

impl PartialEq<Vec<Type>> for TypeArgs {
    fn eq(&self, other: &Vec<Type>) -> bool {
        self.as_slice() == other.as_slice()
    }
}

impl PartialEq<TypeArgs> for Vec<Type> {
    fn eq(&self, other: &TypeArgs) -> bool {
        self.as_slice() == other.as_slice()
    }
}

impl<const N: usize> PartialEq<[Type; N]> for TypeArgs {
    fn eq(&self, other: &[Type; N]) -> bool {
        self.as_slice() == other.as_slice()
    }
}

impl<const N: usize> PartialEq<TypeArgs> for [Type; N] {
    fn eq(&self, other: &TypeArgs) -> bool {
        self.as_slice() == other.as_slice()
    }
}

impl Deref for TypeArgs {
    type Target = Vec<Type>;

    fn deref(&self) -> &Self::Target {
        &self.0
    }
}

impl DerefMut for TypeArgs {
    fn deref_mut(&mut self) -> &mut Self::Target {
        Arc::make_mut(&mut self.0)
    }
}

impl IntoIterator for TypeArgs {
    type Item = Type;
    type IntoIter = std::vec::IntoIter<Type>;

    fn into_iter(self) -> Self::IntoIter {
        self.into_vec().into_iter()
    }
}

impl<'a> IntoIterator for &'a TypeArgs {
    type Item = &'a Type;
    type IntoIter = std::slice::Iter<'a, Type>;

    fn into_iter(self) -> Self::IntoIter {
        self.iter()
    }
}

impl<'a> IntoIterator for &'a mut TypeArgs {
    type Item = &'a mut Type;
    type IntoIter = std::slice::IterMut<'a, Type>;

    fn into_iter(self) -> Self::IntoIter {
        self.iter_mut()
    }
}

#[derive(Debug, PartialEq, Eq, Hash)]
pub(crate) enum Type {
    Unknown,
    RecoverySlot(usize),
    // A call-local ordinary constraint variable, never a declaration binder.
    // It must be solved before crossing a ground publication boundary.
    InferenceSlot(usize),
    Named {
        name: Cow<'static, str>,
        identity: Cow<'static, str>,
        args: TypeArgs,
    },
    VariantRefinement {
        name: Cow<'static, str>,
        identity: Cow<'static, str>,
        args: TypeArgs,
        variants: Arc<[String]>,
        unresolved_alternatives: Vec<(String, Vec<Type>, String)>,
    },
    Record(Vec<(String, Type)>),
    Function {
        params: TypeArgs,
        variadic: Option<Box<Type>>,
        return_type: Box<Type>,
        effects: Vec<String>,
    },
}

impl Type {
    pub(crate) const COMPILER_OPTION_IDENTITY: &'static str = "internal:compiler::Option";
    pub(crate) const COMPILER_RESULT_IDENTITY: &'static str = "internal:compiler::Result";
    pub(crate) const COMPILER_LIST_IDENTITY: &'static str = "internal:compiler::List";
    pub(crate) const COMPILER_VEC_IDENTITY: &'static str = "internal:compiler:Vec";
    pub(crate) const COMPILER_DICT_IDENTITY: &'static str = "internal:compiler:Dict";
    pub(crate) const COMPILER_PATH_IDENTITY: &'static str = "internal:compiler::Path";

    pub(crate) fn contains_unknown(&self) -> bool {
        match self {
            Self::InferenceSlot(_) => true,
            Self::RecoverySlot(_) => false,
            Self::Unknown => true,
            Self::Named { args, .. } | Self::VariantRefinement { args, .. } => {
                args.iter().any(Self::contains_unknown)
            }
            Self::Record(fields) => fields.iter().any(|(_, ty)| ty.contains_unknown()),
            Self::Function {
                params,
                variadic,
                return_type,
                ..
            } => {
                params.iter().any(Self::contains_unknown)
                    || variadic.as_deref().is_some_and(Self::contains_unknown)
                    || return_type.contains_unknown()
            }
        }
    }

    pub(crate) fn contains_variant_refinement(&self) -> bool {
        match self {
            Self::InferenceSlot(_) | Self::RecoverySlot(_) => false,
            Self::VariantRefinement { .. } => true,
            Self::Named { args, .. } => args.iter().any(Self::contains_variant_refinement),
            Self::Record(fields) => fields
                .iter()
                .any(|(_, ty)| ty.contains_variant_refinement()),
            Self::Function {
                params,
                variadic,
                return_type,
                ..
            } => {
                params.iter().any(Self::contains_variant_refinement)
                    || variadic
                        .as_deref()
                        .is_some_and(Self::contains_variant_refinement)
                    || return_type.contains_variant_refinement()
            }
            Self::Unknown => false,
        }
    }

    pub(crate) fn recovery_slot(index: usize) -> Self {
        Self::RecoverySlot(index)
    }

    pub(crate) fn named(name: impl Into<String>, args: Vec<Type>) -> Self {
        let name = Self::type_symbol(name.into());
        Self::Named {
            identity: name.clone(),
            name,
            args: args.into(),
        }
    }

    pub(crate) fn path() -> Self {
        Self::static_named("Path", Self::COMPILER_PATH_IDENTITY, Vec::new())
    }

    pub(crate) fn resolved_named(
        name: impl Into<String>,
        identity: impl Into<String>,
        args: Vec<Type>,
    ) -> Self {
        Self::Named {
            name: Self::type_symbol(name.into()),
            identity: Self::type_symbol(identity.into()),
            args: args.into(),
        }
    }

    pub(crate) fn variant_refinement(
        name: impl Into<String>,
        args: Vec<Type>,
        variants: Vec<String>,
    ) -> Self {
        let name = Self::type_symbol(name.into());
        Self::VariantRefinement {
            identity: name.clone(),
            name,
            args: args.into(),
            variants: variants.into(),
            unresolved_alternatives: Vec::new(),
        }
    }

    pub(crate) fn resolved_variant_refinement(
        name: impl Into<String>,
        identity: impl Into<String>,
        args: Vec<Type>,
        variants: Vec<String>,
    ) -> Self {
        Self::VariantRefinement {
            name: Self::type_symbol(name.into()),
            identity: Self::type_symbol(identity.into()),
            args: args.into(),
            variants: variants.into(),
            unresolved_alternatives: Vec::new(),
        }
    }

    pub(crate) fn resolved_variant_refinement_shared(
        name: impl Into<String>,
        identity: impl Into<String>,
        args: Vec<Type>,
        variants: Arc<[String]>,
    ) -> Self {
        Self::VariantRefinement {
            name: Self::type_symbol(name.into()),
            identity: Self::type_symbol(identity.into()),
            args: args.into(),
            variants,
            unresolved_alternatives: Vec::new(),
        }
    }

    pub(crate) fn unresolved_variant_union(
        name: String,
        args: Vec<Type>,
        variants: Vec<String>,
        unresolved_alternatives: Vec<(String, Vec<Type>, String)>,
    ) -> Self {
        let name = Self::type_symbol(name);
        Self::VariantRefinement {
            identity: name.clone(),
            name,
            args: args.into(),
            variants: variants.into(),
            unresolved_alternatives,
        }
    }

    fn static_named(name: &'static str, identity: &'static str, args: Vec<Type>) -> Self {
        Self::Named {
            name: Cow::Borrowed(name),
            identity: Cow::Borrowed(identity),
            args: args.into(),
        }
    }

    fn type_symbol(value: String) -> Cow<'static, str> {
        let known = match value.as_str() {
            "Bool" => "Bool",
            "Int" => "Int",
            "Float" => "Float",
            "String" => "String",
            "Unit" => "Unit",
            "Path" => "Path",
            "Option" => "Option",
            "Result" => "Result",
            "List" => "List",
            "Vec" => "Vec",
            "Dict" => "Dict",
            Self::COMPILER_OPTION_IDENTITY => Self::COMPILER_OPTION_IDENTITY,
            Self::COMPILER_RESULT_IDENTITY => Self::COMPILER_RESULT_IDENTITY,
            Self::COMPILER_LIST_IDENTITY => Self::COMPILER_LIST_IDENTITY,
            Self::COMPILER_VEC_IDENTITY => Self::COMPILER_VEC_IDENTITY,
            Self::COMPILER_DICT_IDENTITY => Self::COMPILER_DICT_IDENTITY,
            Self::COMPILER_PATH_IDENTITY => Self::COMPILER_PATH_IDENTITY,
            _ => return Cow::Owned(value),
        };
        Cow::Borrowed(known)
    }

    pub(crate) fn bool() -> Self {
        Self::static_named("Bool", "Bool", Vec::new())
    }

    pub(crate) fn int() -> Self {
        Self::static_named("Int", "Int", Vec::new())
    }

    pub(crate) fn float() -> Self {
        Self::static_named("Float", "Float", Vec::new())
    }

    pub(crate) fn string() -> Self {
        Self::static_named("String", "String", Vec::new())
    }

    pub(crate) fn unit() -> Self {
        Self::static_named("Unit", "Unit", Vec::new())
    }

    pub(crate) fn wall_time() -> Self {
        Self::Record(vec![
            ("unix_seconds".to_string(), Self::int()),
            ("nanosecond".to_string(), Self::int()),
        ])
    }

    pub(crate) fn source_location() -> Self {
        Self::Record(vec![
            ("package".to_string(), Self::string()),
            ("module".to_string(), Self::string()),
            ("file".to_string(), Self::string()),
            ("start_line".to_string(), Self::int()),
            ("start_column".to_string(), Self::int()),
            ("start_offset".to_string(), Self::int()),
            ("end_line".to_string(), Self::int()),
            ("end_column".to_string(), Self::int()),
            ("end_offset".to_string(), Self::int()),
        ])
    }

    pub(crate) fn option(value: Type) -> Self {
        Self::static_named("Option", Self::COMPILER_OPTION_IDENTITY, vec![value])
    }

    pub(crate) fn result(value: Type, error: Type) -> Self {
        Self::static_named("Result", Self::COMPILER_RESULT_IDENTITY, vec![value, error])
    }

    pub(crate) fn list(item: Type) -> Self {
        Self::static_named("List", Self::COMPILER_LIST_IDENTITY, vec![item])
    }

    pub(crate) fn vec(item: Type) -> Self {
        Self::static_named("Vec", Self::COMPILER_VEC_IDENTITY, vec![item])
    }

    pub(crate) fn dict(key: Type, value: Type) -> Self {
        Self::static_named("Dict", Self::COMPILER_DICT_IDENTITY, vec![key, value])
    }

    pub(crate) fn function(
        params: impl Into<TypeArgs>,
        return_type: Type,
        effects: Vec<String>,
    ) -> Self {
        Self::Function {
            params: params.into(),
            variadic: None,
            return_type: Box::new(return_type),
            effects,
        }
    }

    pub(crate) fn variadic_function(
        params: impl Into<TypeArgs>,
        variadic: Type,
        return_type: Type,
        effects: Vec<String>,
    ) -> Self {
        Self::Function {
            params: params.into(),
            variadic: Some(Box::new(variadic)),
            return_type: Box::new(return_type),
            effects,
        }
    }

    pub(crate) fn render(&self) -> String {
        match self {
            Self::InferenceSlot(_) | Self::RecoverySlot(_) => String::new(),
            Self::Unknown => "unknown".to_string(),
            Self::Named { name, args, .. } if name == "Unit" && args.is_empty() => "()".to_string(),
            Self::Named { name, args, .. } => render_named_type(name, args),
            Self::VariantRefinement {
                name,
                args,
                variants,
                ..
            } => render_variant_refinement(name, args, variants),
            Self::Record(fields) => render_record_type(fields),
            Self::Function {
                params,
                variadic,
                return_type,
                effects,
            } => render_function_type(params, variadic.as_deref(), return_type, effects),
        }
    }

    pub(crate) fn vec_part(&self) -> Option<&Type> {
        match self {
            Self::Named { identity, args, .. }
                if Self::is_compiler_vec_identity(identity) && args.len() == 1 =>
            {
                Some(&args[0])
            }
            _ => None,
        }
    }

    pub(crate) fn is_compiler_vec_identity(identity: &str) -> bool {
        identity == Self::COMPILER_VEC_IDENTITY
    }

    pub(crate) fn is_compiler_dict_identity(identity: &str) -> bool {
        identity == Self::COMPILER_DICT_IDENTITY
    }

    pub(crate) fn is_compiler_covariant_identity(identity: &str) -> bool {
        Self::compiler_covariant_name(identity).is_some()
    }

    pub(crate) fn compiler_covariant_name(identity: &str) -> Option<&'static str> {
        match identity {
            Self::COMPILER_OPTION_IDENTITY => Some("Option"),
            Self::COMPILER_RESULT_IDENTITY => Some("Result"),
            Self::COMPILER_LIST_IDENTITY => Some("List"),
            Self::COMPILER_VEC_IDENTITY => Some("Vec"),
            Self::COMPILER_DICT_IDENTITY => Some("Dict"),
            _ => None,
        }
    }

    pub(crate) fn dict_parts(&self) -> Option<(&Type, &Type)> {
        match self {
            Self::Named { identity, args, .. }
                if Self::is_compiler_dict_identity(identity) && args.len() == 2 =>
            {
                Some((&args[0], &args[1]))
            }
            _ => None,
        }
    }

    pub(crate) fn record_field(&self, field_name: &str) -> Option<&Type> {
        match self {
            Self::Record(fields) => fields
                .iter()
                .find_map(|(name, ty)| (name == field_name).then_some(ty)),
            _ => None,
        }
    }

    pub(crate) fn function_parts(&self) -> Option<(&[Type], &Type)> {
        match self {
            Self::Function {
                params,
                variadic,
                return_type,
                ..
            } if variadic.is_none() => Some((params, return_type)),
            _ => None,
        }
    }

    pub(crate) fn callable_parts(&self) -> Option<(&TypeArgs, Option<&Type>, &Type)> {
        match self {
            Self::Function {
                params,
                variadic,
                return_type,
                ..
            } => Some((params, variadic.as_deref(), return_type)),
            _ => None,
        }
    }

    pub(crate) fn function_effects(&self) -> Option<&[String]> {
        match self {
            Self::Function { effects, .. } => Some(effects),
            _ => None,
        }
    }
}

fn render_named_type(name: &str, args: &[Type]) -> String {
    if args.is_empty() {
        name.to_string()
    } else {
        format!("{name}<{}>", render_type_list(args))
    }
}

fn render_variant_refinement(name: &str, args: &[Type], variants: &[String]) -> String {
    let base = render_named_type(name, args);
    variants
        .iter()
        .map(|variant| format!("{base}::{variant}"))
        .collect::<Vec<_>>()
        .join(" | ")
}

fn render_record_type(fields: &[(String, Type)]) -> String {
    let fields = fields
        .iter()
        .map(|(name, ty)| format!("{name}: {}", ty.render()))
        .collect::<Vec<_>>()
        .join(", ");
    format!("{{{fields}}}")
}

fn render_function_type(
    params: &[Type],
    variadic: Option<&Type>,
    return_type: &Type,
    effects: &[String],
) -> String {
    let mut rendered_params = params.iter().map(Type::render).collect::<Vec<_>>();
    if let Some(variadic) = variadic {
        rendered_params.push(format!("...{}", variadic.render()));
    }
    let effects = if effects.is_empty() {
        String::new()
    } else {
        format!(" effects [{}]", effects.join(", "))
    };
    format!(
        "fn({}) -> {}{effects}",
        rendered_params.join(", "),
        return_type.render()
    )
}

fn render_type_list(types: &[Type]) -> String {
    types
        .iter()
        .map(Type::render)
        .collect::<Vec<_>>()
        .join(", ")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn contains_unknown_traverses_variadic_function_type_position() {
        let function = Type::Function {
            params: vec![Type::bool()].into(),
            variadic: Some(Box::new(Type::Unknown)),
            return_type: Box::new(Type::unit()),
            effects: Vec::new(),
        };

        assert!(function.contains_unknown());
        assert!(!Type::option(Type::string()).contains_unknown());
    }
}
