mod equality;
mod failure_trace;
pub(crate) use equality::equality_operands_compatible;
mod invariance;
mod presentation;

pub(crate) use failure_trace::{
    AssignabilityFailure, AssignabilityPathSegment, ComparisonDirection,
    assignability_failure_with_registry,
};
pub(crate) use invariance::{invariant_args_match, same_type_identity};
use invariance::{
    invariant_args_match_with_registry, invariant_types_match, same_type_identity_with_registry,
};
pub(crate) use presentation::TypePresentationJoin;
#[cfg(test)]
pub(crate) use presentation::{
    TypePresentationWork, reset_type_presentation_work, take_type_presentation_work,
};

use std::collections::{HashMap, HashSet};

use crate::semantic_model::Type;
use crate::semantic_model::TypeArgs;

#[cfg(test)]
thread_local! {
    static VARIANT_SET_LOOKUPS: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
    static RECORD_FIELD_MATCH_WORK: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
    static ASSIGNABILITY_TRACE_WORK: std::cell::Cell<AssignabilityTraceWork> =
        const { std::cell::Cell::new(AssignabilityTraceWork {
            visited_comparisons: 0,
            max_retained_state: 0,
        }) };
}

#[cfg(test)]
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub(crate) struct AssignabilityTraceWork {
    pub(crate) visited_comparisons: usize,
    pub(crate) max_retained_state: usize,
}

#[cfg(test)]
pub(crate) fn reset_assignability_trace_work() {
    ASSIGNABILITY_TRACE_WORK.with(|work| work.set(AssignabilityTraceWork::default()));
}

#[cfg(test)]
pub(crate) fn take_assignability_trace_work() -> AssignabilityTraceWork {
    ASSIGNABILITY_TRACE_WORK.with(|work| work.replace(AssignabilityTraceWork::default()))
}

#[inline(always)]
fn record_assignability_trace_comparison() {
    #[cfg(test)]
    ASSIGNABILITY_TRACE_WORK.with(|work| {
        let mut current = work.get();
        current.visited_comparisons += 1;
        work.set(current);
    });
}

#[inline(always)]
fn record_assignability_trace_retained_state(retained: usize) {
    #[cfg(test)]
    ASSIGNABILITY_TRACE_WORK.with(|work| {
        let mut current = work.get();
        current.max_retained_state = current.max_retained_state.max(retained);
        work.set(current);
    });
    #[cfg(not(test))]
    let _ = retained;
}

#[cfg(test)]
pub(crate) fn reset_variant_set_lookups() {
    VARIANT_SET_LOOKUPS.with(|lookups| lookups.set(0));
}

#[cfg(test)]
pub(crate) fn take_variant_set_lookups() -> usize {
    VARIANT_SET_LOOKUPS.with(|lookups| lookups.replace(0))
}

#[cfg(test)]
pub(crate) fn reset_record_field_match_work() {
    RECORD_FIELD_MATCH_WORK.with(|work| work.set(0));
}

#[cfg(test)]
pub(crate) fn take_record_field_match_work() -> usize {
    RECORD_FIELD_MATCH_WORK.with(|work| work.replace(0))
}

#[inline(always)]
pub(crate) fn record_field_match_work() {
    #[cfg(test)]
    RECORD_FIELD_MATCH_WORK.with(|work| work.set(work.get() + 1));
}

#[inline(always)]
pub(crate) fn record_variant_set_lookup() {
    #[cfg(test)]
    VARIANT_SET_LOOKUPS.with(|lookups| lookups.set(lookups.get() + 1));
}

use crate::adt::descriptors::{ParameterVarianceLookup, Variance};

// Registry-free comparison is conservative for user-defined type parameters.
// It also supports preserving stable aliases without rebuilding a type registry.
pub(crate) fn is_assignable(expected: &Type, actual: &Type) -> bool {
    Assignability::without_registry().is_assignable(expected, actual)
}

pub(crate) fn is_assignable_with_registry(
    expected: &Type,
    actual: &Type,
    adts: &dyn ParameterVarianceLookup,
) -> bool {
    Assignability::with_registry(adts).is_assignable(expected, actual)
}

pub(crate) fn is_assignable_nested_with_registry(
    expected: &Type,
    actual: &Type,
    adts: &dyn ParameterVarianceLookup,
) -> bool {
    Assignability {
        adts: Some(adts),
        accept_identical_types: false,
    }
    .is_assignable(expected, actual)
}

fn push_assignable_nested_pair<'a>(
    expected: &'a Type,
    actual: &'a Type,
    adts: Option<&dyn ParameterVarianceLookup>,
    pending: &mut Vec<(&'a Type, &'a Type)>,
) -> bool {
    match (expected, actual) {
        (
            Type::VariantRefinement {
                name: expected_name,
                identity: expected_identity,
                args: expected_args,
                variants: expected_variants,
                ..
            },
            Type::VariantRefinement {
                name: actual_name,
                identity: actual_identity,
                args: actual_args,
                variants: actual_variants,
                ..
            },
        ) => push_assignable_variant_refinement(
            VariantAssignableParts {
                named: NamedAssignableParts {
                    name: expected_name,
                    identity: expected_identity,
                    args: expected_args,
                },
                variants: expected_variants,
            },
            VariantAssignableParts {
                named: NamedAssignableParts {
                    name: actual_name,
                    identity: actual_identity,
                    args: actual_args,
                },
                variants: actual_variants,
            },
            adts,
            pending,
        ),
        (
            Type::Named {
                name: expected_name,
                identity: expected_identity,
                args: expected_args,
            },
            Type::VariantRefinement {
                name: actual_name,
                identity: actual_identity,
                args: actual_args,
                ..
            },
        )
        | (
            Type::Named {
                name: expected_name,
                identity: expected_identity,
                args: expected_args,
            },
            Type::Named {
                name: actual_name,
                identity: actual_identity,
                args: actual_args,
            },
        ) => push_assignable_named_type(
            NamedAssignableParts {
                name: expected_name,
                identity: expected_identity,
                args: expected_args,
            },
            NamedAssignableParts {
                name: actual_name,
                identity: actual_identity,
                args: actual_args,
            },
            adts,
            pending,
        ),
        (Type::Record(expected_fields), Type::Record(actual_fields)) => {
            push_assignable_record_fields(expected_fields, actual_fields, pending)
        }
        (
            Type::Function {
                params: expected_params,
                variadic: expected_variadic,
                return_type: expected_return,
                effects: expected_effects,
            },
            Type::Function {
                params: actual_params,
                variadic: actual_variadic,
                return_type: actual_return,
                effects: actual_effects,
            },
        ) => push_assignable_function_parts(
            FunctionAssignableParts {
                params: expected_params,
                variadic: expected_variadic,
                return_type: expected_return,
                effects: expected_effects,
            },
            FunctionAssignableParts {
                params: actual_params,
                variadic: actual_variadic,
                return_type: actual_return,
                effects: actual_effects,
            },
            pending,
        ),
        _ => false,
    }
}

#[derive(Clone, Copy)]
struct NamedAssignableParts<'a> {
    name: &'a str,
    identity: &'a str,
    args: &'a TypeArgs,
}

#[derive(Clone, Copy)]
struct VariantAssignableParts<'a> {
    named: NamedAssignableParts<'a>,
    variants: &'a [String],
}

#[derive(Clone, Copy)]
struct FunctionAssignableParts<'a> {
    params: &'a [Type],
    variadic: &'a Option<Box<Type>>,
    return_type: &'a Type,
    effects: &'a [String],
}

fn push_assignable_variant_refinement<'a>(
    expected: VariantAssignableParts<'a>,
    actual: VariantAssignableParts<'a>,
    adts: Option<&dyn ParameterVarianceLookup>,
    pending: &mut Vec<(&'a Type, &'a Type)>,
) -> bool {
    let expected_variants = expected
        .variants
        .iter()
        .map(String::as_str)
        .collect::<HashSet<_>>();
    same_type_identity_with_registry(
        expected.named.name,
        expected.named.identity,
        actual.named.name,
        actual.named.identity,
        adts,
    ) && actual.variants.iter().all(|variant| {
        record_variant_set_lookup();
        expected_variants.contains(variant.as_str())
    }) && push_assignable_named_args(
        expected.named.identity,
        expected.named.args,
        actual.named.identity,
        actual.named.args,
        adts,
        pending,
    )
}

fn push_assignable_named_type<'a>(
    expected: NamedAssignableParts<'a>,
    actual: NamedAssignableParts<'a>,
    adts: Option<&dyn ParameterVarianceLookup>,
    pending: &mut Vec<(&'a Type, &'a Type)>,
) -> bool {
    same_type_identity_with_registry(
        expected.name,
        expected.identity,
        actual.name,
        actual.identity,
        adts,
    ) && push_assignable_named_args(
        expected.identity,
        expected.args,
        actual.identity,
        actual.args,
        adts,
        pending,
    )
}

fn push_assignable_record_fields<'a>(
    expected_fields: &'a [(String, Type)],
    actual_fields: &'a [(String, Type)],
    pending: &mut Vec<(&'a Type, &'a Type)>,
) -> bool {
    let actual_by_name = index_record_fields(actual_fields);
    for (expected_name, expected_ty) in expected_fields {
        let Some(actual_ty) = indexed_record_field(&actual_by_name, expected_name) else {
            return false;
        };
        pending.push((expected_ty, actual_ty));
    }
    true
}

fn push_assignable_function_parts<'a>(
    expected: FunctionAssignableParts<'a>,
    actual: FunctionAssignableParts<'a>,
    pending: &mut Vec<(&'a Type, &'a Type)>,
) -> bool {
    if expected.params.len() != actual.params.len()
        || expected.variadic.is_some() != actual.variadic.is_some()
        || !effects_are_assignable(expected.effects, actual.effects)
    {
        return false;
    }
    pending.push((expected.return_type, actual.return_type));
    if let (Some(expected), Some(actual)) =
        (expected.variadic.as_deref(), actual.variadic.as_deref())
    {
        pending.push((actual, expected));
    }
    pending.extend(
        expected
            .params
            .iter()
            .zip(actual.params)
            .map(|(expected, actual)| (actual, expected)),
    );
    true
}

fn push_assignable_named_args<'a>(
    expected_identity: &str,
    expected_args: &'a TypeArgs,
    actual_identity: &str,
    actual_args: &'a TypeArgs,
    adts: Option<&dyn ParameterVarianceLookup>,
    pending: &mut Vec<(&'a Type, &'a Type)>,
) -> bool {
    let compiler_variance = match (
        Type::is_compiler_covariant_identity(expected_identity),
        Type::is_compiler_covariant_identity(actual_identity),
    ) {
        (true, true) => Some(Variance::Covariant),
        (true, false) | (false, true) => return false,
        (false, false) => None,
    };
    if expected_args.len() != actual_args.len() {
        return false;
    }
    if expected_args.ptr_eq(actual_args) {
        return true;
    }
    if expected_identity != actual_identity {
        return invariant_args_match_with_registry(expected_args, actual_args, adts);
    }
    let registry_variances = adts.and_then(|adts| {
        adts.parameter_variances_for_identity(expected_identity, expected_args.len())
    });
    for (index, (expected, actual)) in expected_args.iter().zip(actual_args).enumerate() {
        let variance = compiler_variance
            .or_else(|| registry_variances.and_then(|variances| variances.get(index).copied()))
            .unwrap_or(Variance::Invariant);
        match variance {
            Variance::Covariant => pending.push((expected, actual)),
            Variance::Contravariant => pending.push((actual, expected)),
            Variance::Invariant if !invariant_types_match(expected, actual, adts) => return false,
            Variance::Invariant | Variance::Irrelevant => {}
        }
    }
    true
}

#[derive(Clone, Copy)]
struct Assignability<'a> {
    adts: Option<&'a dyn ParameterVarianceLookup>,
    // Ordinary assignment accepts identical recovery types, including records
    // with duplicate fields. Nested constraint admission instead validates their
    // structure. Keep that boundary while sharing all comparison rules.
    accept_identical_types: bool,
}

impl<'a> Assignability<'a> {
    fn without_registry() -> Self {
        Self {
            adts: None,
            accept_identical_types: true,
        }
    }

    fn with_registry(adts: &'a dyn ParameterVarianceLookup) -> Self {
        Self {
            adts: Some(adts),
            accept_identical_types: true,
        }
    }

    fn is_assignable(self, expected: &Type, actual: &Type) -> bool {
        self.check_pending(vec![(expected, actual)])
    }

    fn check_pending<'b>(self, mut pending: Vec<(&'b Type, &'b Type)>) -> bool {
        while let Some((expected, actual)) = pending.pop() {
            if matches!(expected, Type::Unknown)
                || matches!(actual, Type::Unknown)
                || (self.accept_identical_types && expected == actual)
            {
                continue;
            }
            if !push_assignable_nested_pair(expected, actual, self.adts, &mut pending) {
                return false;
            }
        }
        true
    }

    fn named_args_are_assignable(
        self,
        expected_identity: &str,
        expected_args: &TypeArgs,
        actual_identity: &str,
        actual_args: &TypeArgs,
    ) -> bool {
        let mut pending = Vec::new();
        push_assignable_named_args(
            expected_identity,
            expected_args,
            actual_identity,
            actual_args,
            self.adts,
            &mut pending,
        ) && self.check_pending(pending)
    }
}

pub(crate) fn named_args_are_assignable_with_registry(
    expected_identity: &str,
    expected_args: &TypeArgs,
    actual_identity: &str,
    actual_args: &TypeArgs,
    adts: &dyn ParameterVarianceLookup,
) -> bool {
    Assignability::with_registry(adts).named_args_are_assignable(
        expected_identity,
        expected_args,
        actual_identity,
        actual_args,
    )
}

pub(crate) fn record_fields_match_by_name(
    expected: &[(String, Type)],
    actual: &[(String, Type)],
    mut types_match: impl FnMut(&Type, &Type) -> bool,
) -> bool {
    if expected.len() != actual.len() {
        return false;
    }
    let actual_by_name = index_record_fields(actual);
    expected.iter().all(|(name, expected_ty)| {
        indexed_record_field(&actual_by_name, name)
            .is_some_and(|actual_ty| types_match(expected_ty, actual_ty))
    })
}

fn index_record_fields(fields: &[(String, Type)]) -> HashMap<&str, &Type> {
    let mut fields_by_name = HashMap::with_capacity(fields.len());
    for (name, ty) in fields {
        record_field_match_work();
        fields_by_name.entry(name.as_str()).or_insert(ty);
    }
    fields_by_name
}

fn indexed_record_field<'a>(
    fields_by_name: &HashMap<&str, &'a Type>,
    name: &str,
) -> Option<&'a Type> {
    record_field_match_work();
    fields_by_name.get(name).copied()
}

fn effects_are_assignable(expected: &[String], actual: &[String]) -> bool {
    actual
        .iter()
        .all(|effect| expected.iter().any(|expected| expected == effect))
}

#[cfg(test)]
mod assignability_tests;
