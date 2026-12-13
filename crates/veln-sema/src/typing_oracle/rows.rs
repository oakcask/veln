//! Closed resolved row vocabulary shared with the repository driver.
use super::*;
use crate::call_resolution::generic::oracle_substitute;
use crate::effect_rows::{
    call_bound_effect_row, instantiate_effect_rows, instantiate_effect_rows_in_type,
    solve_call_bound_effect_row,
};
use crate::types::admission::admit;

const FORMAL: &str = "apply::E";
const ENTRIES: [&str; 4] = [
    "left::io::Log",
    "right::io::Log",
    "...caller::E",
    "...apply::E",
];

#[derive(Clone, Copy)]
pub struct Row(pub u8);

impl Row {
    fn effects(self) -> Vec<String> {
        assert!(self.0 < 12);
        ENTRIES
            .iter()
            .enumerate()
            .filter(|(i, _)| self.0 & (1 << i) != 0)
            .map(|(_, name)| String::from(*name))
            .collect()
    }

    fn encode(entries: &[String]) -> Self {
        let mut bits = 0;
        for entry in entries {
            let bit = 1
                << ENTRIES
                    .iter()
                    .position(|&e| e == entry)
                    .expect("unknown effect");
            assert_eq!(bits & bit, 0, "duplicate effect {entry}");
            bits |= bit;
        }
        Self(bits)
    }

    fn callback(self, argument: Type) -> Type {
        Type::function(vec![argument], Type::string(), self.effects())
    }

    pub fn included_in(self, expected: Self) -> bool {
        crate::type_relations::is_assignable(
            &expected.callback(Type::int()),
            &self.callback(Type::int()),
        )
    }

    pub fn compose(self, other: Self) -> Self {
        let mut effects = self.effects();
        crate::types::oracle_extend_effects(&mut effects, &other.effects());
        Self::encode(&effects)
    }

    pub fn substitute(self, solution: Self) -> Self {
        Self::encode(&instantiate_effect_rows(
            &self.effects(),
            &vec![(FORMAL.to_owned(), solution.effects())],
        ))
    }
}

impl Universe {
    /// Two positive callback positions and a negative occurrence under a
    /// consumer. The latter checks the candidate but cannot supply a lower bound.
    pub fn solve_row(
        &self,
        prefix: Row,
        constraints: Option<(Row, Row, Row)>,
    ) -> Option<(Row, Row)> {
        let parameter = Type::resolved_named("T", "apply::T", vec![]);
        let invocation = Row(prefix.0 | 8);
        let formal = invocation.callback(parameter.clone());
        let consumer = |ty| Type::function(vec![ty], Type::unit(), vec![]);
        let mut pairs = vec![];
        if let Some((a, b, upper)) = constraints {
            for row in [a, b] {
                pairs.push((formal.clone(), row.callback(Type::int())));
            }
            pairs.push((
                consumer(Row(8).callback(parameter)),
                consumer(upper.callback(Type::int())),
            ));
        }
        let fixed = pairs
            .iter()
            .map(|(expected, _)| oracle_substitute(expected, "apply::T", &Type::int()))
            .collect::<Vec<_>>();
        let comparisons = || fixed.iter().zip(pairs.iter().map(|(_, actual)| actual));
        // The no-argument case binds E exclusively in the returned callback.
        let result = oracle_substitute(&formal, "apply::T", &Type::int());
        let effects = constraints.map_or_else(Vec::new, |_| invocation.effects());
        let binder = call_bound_effect_row(&fixed, None, &result, &effects);
        let solution = solve_call_bound_effect_row(binder.as_deref(), comparisons());
        let proof = admit(true, true, comparisons(), &solution, &self.adts)?;
        let [(_, selected)] = proof.rows().as_slice() else {
            panic!("missing checked row")
        };
        let returned = instantiate_effect_rows_in_type(&result, proof.rows());
        let output = Row::encode(
            returned
                .function_effects()
                .expect("missing result callback"),
        );
        if constraints.is_some() {
            let call = instantiate_effect_rows(&effects, proof.rows());
            assert_eq!(output.0, Row::encode(&call).0, "call and result disagree");
        }
        Some((Row::encode(selected), output))
    }
}
