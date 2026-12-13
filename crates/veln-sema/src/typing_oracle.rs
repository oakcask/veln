//! Repository comparison adapter. Keep the semantic model private.
use crate::semantic_model::Type;
use crate::type_relations::is_assignable;

#[derive(Clone)]
pub enum Sample {
    Int,
    String,
    Unit,
    State,
    Ready,
    Closed,
    Option(Box<Sample>),
}

impl Sample {
    fn resolve(&self) -> Type {
        const STATE: &str = "demo::states::State";
        match self {
            Self::Int => Type::int(),
            Self::String => Type::string(),
            Self::Unit => Type::unit(),
            Self::State => Type::resolved_named("State", STATE, vec![]),
            Self::Ready | Self::Closed => Type::VariantRefinement {
                name: "State".into(),
                identity: STATE.into(),
                args: vec![].into(),
                variants: vec![
                    if matches!(self, Self::Ready) {
                        "Ready"
                    } else {
                        "Closed"
                    }
                    .to_owned(),
                ]
                .into(),
                unresolved_alternatives: vec![],
            },
            Self::Option(inner) => Type::option(inner.resolve()),
        }
    }

    pub fn assignable_to(&self, expected: &Self) -> bool {
        is_assignable(&expected.resolve(), &self.resolve())
    }
}
