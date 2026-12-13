//! The final argument-admission boundary, after phase-local evidence gathering.
//!
//! A complete representation is not evidence that an expression was accepted.
//! Callers retain responsibility for owner/recursive selection and for gathering
//! argument provenance under their own inference transaction. This module alone
//! combines that provenance with arity and substituted assignability.
use crate::adt::registry::AdtRegistry;
use crate::effect_rows::{EffectRowSubstitutions, instantiate_effect_rows_in_type};
use crate::semantic_model::Type;

/// Immutable proof of argument admission. No constructor exists outside this module.
#[derive(Clone, Debug)]
pub(crate) struct Admission {
    rows: EffectRowSubstitutions,
}

impl std::ops::Deref for Admission {
    type Target = EffectRowSubstitutions;
    fn deref(&self) -> &Self::Target {
        self.rows()
    }
}

impl Admission {
    pub(crate) fn rows(&self) -> &EffectRowSubstitutions {
        &self.rows
    }
}

pub(crate) fn admit<'a>(
    arity_matches: bool,
    evidence_accepted: bool,
    comparisons: impl Iterator<Item = (&'a Type, &'a Type)>,
    rows: &EffectRowSubstitutions,
    adts: &AdtRegistry,
) -> Option<Admission> {
    (arity_matches
        && evidence_accepted
        && comparisons.into_iter().all(|(expected, actual)| {
            crate::type_relations::is_assignable_with_registry(
                &instantiate_effect_rows_in_type(expected, rows),
                actual,
                adts,
            )
        }))
    .then(|| Admission { rows: rows.clone() })
}

// Keep the old decision beside the shared predicate during migration. Different
// inference epochs may legitimately have different evidence; compare each
// consumer's decision under its actual inputs, never equate unrelated snapshots.
#[cfg(test)]
pub(crate) fn assert_agreement(consumer: &'static str, old: bool, new: &Option<Admission>) {
    assert_eq!(
        old,
        new.is_some(),
        "argument admission disagrees in {consumer}"
    );
}

#[cfg(test)]
mod tests;
