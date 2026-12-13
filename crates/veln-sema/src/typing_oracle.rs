//! Repository comparison adapter. Keep the semantic model private.
use crate::adt::registry::AdtRegistry;
use crate::semantic_model::Type;
use crate::type_relations::is_assignable_with_registry;

#[derive(Clone)]
pub enum Sample {
    Int,
    String,
    Unit,
    State,
    Ready,
    Closed,
    Signal(&'static [&'static str]),
    Function(Vec<Sample>, Option<Box<Sample>>, Box<Sample>),
    Option(Box<Sample>),
    Source(&'static str, Box<Sample>),
}

impl Sample {
    fn resolve(&self) -> Type {
        const STATE: &str = "demo::states::State";
        match self {
            Self::Int => Type::int(),
            Self::String => Type::string(),
            Self::Unit => Type::unit(),
            Self::State => Type::resolved_named("State", STATE, vec![]),
            Self::Ready | Self::Closed => Type::resolved_variant_refinement(
                "State",
                STATE,
                vec![],
                vec![
                    if matches!(self, Self::Ready) {
                        "Ready"
                    } else {
                        "Closed"
                    }
                    .into(),
                ],
            ),
            Self::Signal([]) => Type::resolved_named("Signal", "demo::states::Signal", vec![]),
            Self::Signal(variants) => Type::resolved_variant_refinement(
                "Signal",
                "demo::states::Signal",
                vec![],
                variants.iter().map(|v| (*v).into()).collect(),
            ),
            Self::Source(name, arg) => {
                Type::resolved_named(*name, format!("demo::states::{name}"), vec![arg.resolve()])
            }
            Self::Function(inputs, rest, result) => {
                let params = inputs.iter().map(Self::resolve).collect::<Vec<_>>();
                match rest {
                    Some(t) => {
                        Type::variadic_function(params, t.resolve(), result.resolve(), vec![])
                    }
                    None => Type::function(params, result.resolve(), vec![]),
                }
            }
            Self::Option(inner) => Type::option(inner.resolve()),
        }
    }
}

pub struct Universe {
    adts: AdtRegistry,
    types: Vec<Type>,
}

impl Universe {
    pub fn new(samples: &[Sample]) -> Self {
        let declarations = "type State\n  Ready\n  Closed\nend\n\
                            type Signal\n  Amber\n  Green\n  Red\nend\n\
                            type Producer<T>\n  Produced(T)\nend\n\
                            type Consumer<T>\n  Consumed(fn(T) -> ())\nend\n\
                            type Fixed<T>\n  Out(T)\n  In(fn(T) -> ())\nend\n\
                            type Ignored<T>\n  Nothing\nend\n\
                            type Twice<T>\n  Nested(fn(fn(T) -> ()) -> ())\nend\n";
        let parsed = veln_syntax::parse(&veln_source::SourceFile::new("states.veln", declarations));
        assert!(parsed.diagnostics.is_empty(), "{:?}", parsed.diagnostics);
        let mut module = veln_ast::lower_surface_ast(&parsed.tree);
        for declaration in &mut module.types {
            declaration.module_name = Some("states".into());
            declaration.package_name = Some("demo".into());
        }
        let base = AdtRegistry::from_validated_source_less_descriptors(vec![]).unwrap();
        Self {
            adts: AdtRegistry::from_module_with_base(&module, &base),
            types: samples.iter().map(Sample::resolve).collect(),
        }
    }

    pub fn assignable(&self, actual: usize, expected: usize) -> bool {
        is_assignable_with_registry(&self.types[expected], &self.types[actual], &self.adts)
    }

    pub fn variance(&self, name: &str) -> &'static str {
        use crate::adt::descriptors::Variance;
        match self
            .adts
            .parameter_variances_for_identity(&format!("demo::states::{name}"), 1)
        {
            Some([Variance::Covariant]) => "covariant",
            Some([Variance::Contravariant]) => "contravariant",
            Some([Variance::Invariant]) => "invariant",
            Some([Variance::Irrelevant]) => "irrelevant",
            _ => panic!("no unique unary variance for {name}"),
        }
    }

    pub fn exact(&self, a: usize, b: usize) -> bool {
        crate::type_relations::invariant_args_match(&self.types[a..=a], &self.types[b..=b])
    }

    pub fn bounds(&self, a: usize, b: usize) -> [Option<usize>; 2] {
        crate::aggregate_type_join::oracle_bounds(&self.adts, [&self.types[a], &self.types[b]]).map(
            |result| {
                result.map(|ty| {
                    self.types
                        .iter()
                        .position(|t| t == &ty)
                        .unwrap_or_else(|| panic!("bound outside sample for {a},{b}: {ty:?}"))
                })
            },
        )
    }
}

mod rows;
pub use rows::Row;

pub mod observations;
mod observed_shape;
pub use observed_shape::Shape;
