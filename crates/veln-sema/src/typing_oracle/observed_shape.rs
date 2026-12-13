//! A structural view, rather than a pretty-printed type that loses identity.
use super::observations::ObservedType;
use crate::semantic_model::Type;

pub enum Shape<'a> {
    Named {
        identity: &'a str,
        name: &'a str,
        args: Vec<Shape<'a>>,
    },
    Refined {
        base: Box<Shape<'a>>,
        variants: &'a [String],
        unresolved: Vec<(&'a str, Vec<Shape<'a>>, &'a str)>,
    },
    Record(Vec<(&'a str, Shape<'a>)>),
    Function {
        params: Vec<Shape<'a>>,
        rest: Option<Box<Shape<'a>>>,
        result: Box<Shape<'a>>,
        effects: &'a [String],
    },
}
impl ObservedType {
    pub fn shape(&self) -> Shape<'_> {
        shape(self.0.as_type())
    }
}
fn shapes(types: &[Type]) -> Vec<Shape<'_>> {
    types.iter().map(shape).collect()
}
fn shape(ty: &Type) -> Shape<'_> {
    match ty {
        Type::Named {
            name,
            identity,
            args,
        } => Shape::Named {
            identity,
            name,
            args: shapes(args),
        },
        Type::VariantRefinement {
            name,
            identity,
            args,
            variants,
            unresolved_alternatives,
        } => Shape::Refined {
            base: Box::new(Shape::Named {
                identity,
                name,
                args: shapes(args),
            }),
            variants,
            unresolved: unresolved_alternatives
                .iter()
                .map(|(n, ts, v)| (n.as_str(), shapes(ts), v.as_str()))
                .collect(),
        },
        Type::Record(fields) => {
            Shape::Record(fields.iter().map(|(n, t)| (n.as_str(), shape(t))).collect())
        }
        Type::Function {
            params,
            variadic,
            return_type,
            effects,
        } => Shape::Function {
            params: shapes(params),
            rest: variadic.as_deref().map(shape).map(Box::new),
            result: Box::new(shape(return_type)),
            effects,
        },
        Type::Unknown | Type::InferenceSlot(_) | Type::RecoverySlot(_) => {
            unreachable!("observations contain only ground types")
        }
    }
}
