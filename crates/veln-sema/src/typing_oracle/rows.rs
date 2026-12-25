//! Closed resolved row vocabulary shared with the repository driver.
use super::*;
use crate::call_resolution::generic::oracle_substitute;
use crate::effect_rows::{
    EffectRowSubstitutions, call_bound_effect_row, instantiate_effect_rows,
    instantiate_effect_rows_in_type, solve_call_bound_effect_row,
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

struct RowCall {
    expected_actual_pairs: Vec<(Type, Type)>,
    substituted_expected: Vec<Type>,
    result: Type,
    call_effects: Vec<String>,
    has_arguments: bool,
}

impl RowCall {
    fn new(prefix: Row, constraints: Option<(Row, Row, Row)>) -> Self {
        let parameter = Type::resolved_named("T", "apply::T", vec![]);
        let invocation = Row(prefix.0 | 8);
        let formal = invocation.callback(parameter.clone());
        let expected_actual_pairs = row_constraint_pairs(&formal, parameter, constraints);
        let substituted_expected = expected_actual_pairs
            .iter()
            .map(|(expected, _)| oracle_substitute(expected, "apply::T", &Type::int()))
            .collect();
        // With no arguments, E is bound exclusively by the returned callback.
        let result = oracle_substitute(&formal, "apply::T", &Type::int());
        let call_effects = constraints.map_or_else(Vec::new, |_| invocation.effects());
        Self {
            expected_actual_pairs,
            substituted_expected,
            result,
            call_effects,
            has_arguments: constraints.is_some(),
        }
    }

    fn comparisons(&self) -> impl Iterator<Item = (&Type, &Type)> {
        self.substituted_expected
            .iter()
            .zip(self.expected_actual_pairs.iter().map(|(_, actual)| actual))
    }

    fn decode(&self, rows: &EffectRowSubstitutions) -> (Row, Row) {
        let [(_, selected)] = rows.as_slice() else {
            panic!("missing checked row")
        };
        let returned = instantiate_effect_rows_in_type(&self.result, rows);
        let output = Row::encode(
            returned
                .function_effects()
                .expect("missing result callback"),
        );
        if self.has_arguments {
            let call = instantiate_effect_rows(&self.call_effects, rows);
            assert_eq!(output.0, Row::encode(&call).0, "call and result disagree");
        }
        (Row::encode(selected), output)
    }
}

fn row_constraint_pairs(
    formal: &Type,
    parameter: Type,
    constraints: Option<(Row, Row, Row)>,
) -> Vec<(Type, Type)> {
    let Some((a, b, upper)) = constraints else {
        return vec![];
    };
    let consumer = |ty| Type::function(vec![ty], Type::unit(), vec![]);
    let mut pairs = [a, b]
        .into_iter()
        .map(|row| (formal.clone(), row.callback(Type::int())))
        .collect::<Vec<_>>();
    pairs.push((
        consumer(Row(8).callback(parameter)),
        consumer(upper.callback(Type::int())),
    ));
    pairs
}

impl Universe {
    /// Two positive callback positions and a negative occurrence under a
    /// consumer. The latter checks the candidate but cannot supply a lower bound.
    pub fn solve_row(
        &self,
        prefix: Row,
        constraints: Option<(Row, Row, Row)>,
    ) -> Option<(Row, Row)> {
        let call = RowCall::new(prefix, constraints);
        let binder = call_bound_effect_row(
            &call.substituted_expected,
            None,
            &call.result,
            &call.call_effects,
        );
        let solution = solve_call_bound_effect_row(binder.as_deref(), call.comparisons());
        let proof = admit(true, true, call.comparisons(), &solution, &self.adts)?;
        Some(call.decode(proof.rows()))
    }
}
