use super::*;
use crate::aggregate_type_join::ConstructorTypeArgConstraints;

impl FunctionChecker<'_> {
    pub(in crate::analysis::body) fn observe_divisor_constructor_result(
        &mut self,
        expr: &Expr,
        args: &[Expr],
        selected: AdtConstructor<'_>,
        admitted: Option<&Type>,
    ) {
        let Some(facts) = &mut self.divisor_type_evidence else {
            return;
        };
        let adts = &self.environment.adts;
        let arguments: Vec<_> = args.iter().map(|arg| facts.get(arg)).collect();
        let whole_type = admitted
            .filter(|ty| payloads_are_compatible(ty, selected, &arguments, adts))
            .cloned()
            .or_else(|| typed_construction(selected, &arguments, adts));
        let payloads = arguments
            .into_iter()
            .enumerate()
            .map(|(index, argument)| {
                let declared = adt::payload_type_with_resolved_args(selected, index, |_| Type::Unknown);
                let expected = whole_type.as_ref().and_then(|ty| adt::payload_type(ty, selected, index));
                if let Some(expected) = expected.or(declared).filter(crate::semantic_model::type_is_ground) {
                    return checked_payload(argument, &expected, adts);
                }
                // A sole unconstrained generic payload determines its own type.
                // Keep independently established field projections even if a
                // missing or conflicting field prevents a whole constructed type.
                if matches!(selected.variant.payload_fields.as_slice(), [field] if matches!(field.ty, AdtPayloadType::TypeParameter(_))) {
                    argument
                } else {
                    Evidence::Missing
                }
            })
            .collect();
        let ConstructorSelection { identity, variant } = selected.into();
        facts.constructor_results.insert(
            expr.node_id,
            Evidence::Constructor(Arc::new(ConstructorEvidence {
                identity,
                variants: BTreeMap::from([(variant, payloads)]),
                whole_type,
            })),
        );
    }
}

// Re-run only the type rule on the independently established payloads. The
// application stays rejected: this local solver commits neither binding writes
// nor call facts, and is never seeded with an inferred recovery result.
fn typed_construction(
    selected: AdtConstructor<'_>,
    arguments: &[Evidence],
    adts: &AdtRegistry,
) -> Option<Type> {
    let mut parameters = ConstructorTypeArgConstraints::new(selected);
    for (index, argument) in arguments.iter().enumerate() {
        parameters
            .contribute_payload(
                selected,
                index,
                argument.collection_type()?.as_ref(),
                None,
                adts,
            )
            .ok()?;
    }
    let ty = adt::refined_constructed_type_from_args(selected, &parameters.finish(None, selected));
    (crate::semantic_model::type_is_ground(&ty)
        && payloads_are_compatible(&ty, selected, arguments, adts))
    .then_some(ty)
}

fn payloads_are_compatible(
    ty: &Type,
    selected: AdtConstructor<'_>,
    arguments: &[Evidence],
    adts: &AdtRegistry,
) -> bool {
    arguments.iter().enumerate().all(|(index, argument)| {
        adt::payload_type(ty, selected, index)
            .zip(argument.collection_type())
            .is_some_and(|(expected, actual)| payload_is_compatible(&expected, &actual, adts))
    })
}

fn checked_payload(argument: Evidence, expected: &Type, adts: &AdtRegistry) -> Evidence {
    match argument.collection_type() {
        Some(actual) if payload_is_compatible(expected, &actual, adts) => {
            if actual.as_ref() == expected {
                // Preserve nested projection evidence when there is no widening.
                argument
            } else {
                Evidence::from_type(expected)
            }
        }
        _ => Evidence::Missing,
    }
}

fn payload_is_compatible(expected: &Type, actual: &Type, adts: &AdtRegistry) -> bool {
    crate::semantic_model::type_is_ground(expected)
        && (is_assignable_nested_with_registry(expected, actual, adts)
            || crate::adt::unification::is_direct_variant_carrier(expected, actual))
}
