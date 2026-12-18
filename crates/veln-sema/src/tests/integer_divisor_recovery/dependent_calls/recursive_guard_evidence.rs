use super::{Fixture, Type, facts};

#[derive(Debug, PartialEq, Eq)]
pub(super) struct RecursiveGuardEvidence {
    wrapper_result: Type,
    refused_divisor_return: bool,
    relay_parameters: Vec<Type>,
    relay_result: Type,
    generic_arguments: Vec<(String, Vec<Type>)>,
    caller_effects: Vec<String>,
}

impl RecursiveGuardEvidence {
    pub(super) fn expected(has_return: bool, refused: bool) -> Self {
        let (wrapper_result, relay_result) = match (has_return, refused) {
            (true, _) => (Type::bool(), Type::bool()),
            (false, true) => (Type::Unknown, Type::int()),
            (false, false) => (Type::Unknown, Type::Unknown),
        };
        let (generic_arguments, caller_effects) = if has_return {
            (
                vec![("keep".into(), vec![Type::bool()])],
                vec!["net".into()],
            )
        } else {
            (vec![], vec![])
        };
        Self {
            wrapper_result,
            refused_divisor_return: refused,
            relay_parameters: vec![relay_result.clone()],
            relay_result,
            generic_arguments,
            caller_effects,
        }
    }

    pub(super) fn observe(fixture: &Fixture) -> Self {
        let wrapper = fixture.environment.function("wrapper").unwrap();
        let relay = fixture.environment.function("relay").unwrap();
        let caller = fixture.environment.function("caller").unwrap();
        let generic_arguments = facts(fixture, "caller")
            .generic
            .values()
            .map(|instance| {
                (
                    instance.target_name.clone(),
                    instance.ordinary_arguments.as_slice().to_vec(),
                )
            })
            .collect();
        Self {
            wrapper_result: wrapper.return_type.clone(),
            refused_divisor_return: wrapper.refused_divisor_return,
            relay_parameters: relay.params.as_slice().to_vec(),
            relay_result: relay.return_type.clone(),
            generic_arguments,
            caller_effects: caller.effects.clone(),
        }
    }
}
