use super::*;
use crate::adt::registry::AdtRegistry;
use crate::effect_rows::{instantiate_effect_rows_in_type, solve_call_bound_effect_row};

impl CyclicEffectArgument {
    pub(crate) fn rejects(&self, adts: &AdtRegistry) -> bool {
        match self.row.as_deref() {
            Some(row) => {
                let substitutions =
                    solve_call_bound_effect_row(Some(row), [(&self.expected, &self.actual)]);
                let expected = instantiate_effect_rows_in_type(&self.expected, &substitutions);
                !crate::type_relations::is_assignable_with_registry(&expected, &self.actual, adts)
            }
            None => !crate::type_relations::is_assignable_with_registry(
                &self.expected,
                &self.actual,
                adts,
            ),
        }
    }
}

// A row bound is shared across arguments. Observe/replay the actual tuple as
// one comparison, before solving it, not independently synthesized callback
// effects or an expected type derived from a different argument snapshot.
// The record is only a positional container for real parameter/actual pairs.
// Its ordinary structure and the unsolved parameter context stay exact.
// All consumers anchor at the first evaluated argument (also the piped input).
// The key distinguishes this tuple from that argument's expression witness.
// A zero-argument call has no callback comparison to observe.
#[allow(clippy::too_many_arguments)]
pub(crate) fn replay_row_comparisons(
    expr: &Expr,
    row: Option<&str>,
    comparisons: &mut [(&Type, Type)],
    module: Option<&str>,
    package: Option<&str>,
    retained: &CyclicEffectArguments,
    observations: Option<&std::sync::Mutex<EffectArgumentObservations>>,
    adts: &AdtRegistry,
) -> bool {
    let Some(row) = row else { return false };
    if retained.is_empty() && observations.is_none() {
        return false;
    }
    let site = ExplicitCallSite::row_comparison(expr, module, package);
    if observations.is_none() && !retained.contains_key(&site) {
        return false;
    }
    if !comparisons_contain_callbacks(comparisons) {
        return false;
    }
    let expected = comparison_tuple(comparisons, false);
    let actual = comparison_tuple(comparisons, true);
    // Replayed per-argument evidence is not a new real tuple observation.
    if let Some(observations) =
        observations.filter(|_| comparisons_are_unmasked_evidence(comparisons, row, adts))
    {
        observe_row_comparison(observations, &site, row, &expected, &actual);
    }
    let Some(witness) = retained.get(&site).into_iter().flatten().find(|witness| {
        witness.row.as_deref() == Some(row)
            && witness.expected == expected
            && same_callable_shape(&witness.actual, &actual)
            && witness.rejects(adts)
    }) else {
        return false;
    };
    let Type::Record(fields) = &witness.actual else {
        unreachable!()
    };
    for ((_, actual), (_, witnessed)) in comparisons.iter_mut().zip(fields) {
        *actual = witnessed.clone();
    }
    true
}

fn comparison_tuple(comparisons: &[(&Type, Type)], actual: bool) -> Type {
    Type::Record(
        comparisons
            .iter()
            .enumerate()
            .map(|(index, (expected, ty))| {
                (
                    index.to_string(),
                    if actual {
                        ty.clone()
                    } else {
                        (*expected).clone()
                    },
                )
            })
            .collect(),
    )
}

fn comparisons_are_unmasked_evidence(
    comparisons: &[(&Type, Type)],
    row: &str,
    adts: &AdtRegistry,
) -> bool {
    // A per-argument witness always fails its masked expected context.
    comparisons.iter().all(|(expected, actual)| {
        let masked = crate::effect_rows::mask_call_bound_effect_row(expected, row);
        crate::type_relations::is_assignable_with_registry(&masked, actual, adts)
    })
}

fn observe_row_comparison(
    observations: &std::sync::Mutex<EffectArgumentObservations>,
    site: &ExplicitCallSite,
    row: &str,
    expected: &Type,
    actual: &Type,
) {
    let mut observations = observations.lock().unwrap();
    let arguments = observations.arguments.entry(site.clone()).or_default();
    if !arguments.iter().any(|old| {
        old.row.as_deref() == Some(row) && &old.expected == expected && &old.actual == actual
    }) {
        arguments.push(CyclicEffectArgument {
            expected: expected.clone(),
            actual: actual.clone(),
            row: Some(row.to_owned()),
        });
    }
}

fn comparisons_contain_callbacks(comparisons: &[(&Type, Type)]) -> bool {
    comparisons
        .iter()
        .any(|(expected, _)| contains_callable(expected))
        && comparisons
            .iter()
            .any(|(_, actual)| contains_callable(actual))
}
