use super::*;

use std::collections::HashSet;
use std::sync::Arc;

use crate::adt::registry::AdtRegistry;

#[cfg(test)]
thread_local! {
    static RETAINED_VARIANT_DIAGNOSTIC_KEY_VARIANTS: std::cell::Cell<usize> =
        const { std::cell::Cell::new(0) };
}

#[cfg(test)]
pub(crate) fn reset_retained_variant_diagnostic_key_variants() {
    RETAINED_VARIANT_DIAGNOSTIC_KEY_VARIANTS.with(|retained| retained.set(0));
}

#[cfg(test)]
pub(crate) fn take_retained_variant_diagnostic_key_variants() -> usize {
    RETAINED_VARIANT_DIAGNOSTIC_KEY_VARIANTS.with(|retained| retained.replace(0))
}

#[cfg(test)]
fn record_retained_variant_diagnostic_key(ty: &Type) {
    let Type::VariantRefinement { variants, .. } = ty else {
        return;
    };
    RETAINED_VARIANT_DIAGNOSTIC_KEY_VARIANTS.with(|retained| {
        retained.set(retained.get() + variants.len());
    });
}

pub(super) fn variant_mismatch_sets<'a>(
    expected: &'a Type,
    actual: &'a Type,
    adts: &AdtRegistry,
) -> Option<VariantMismatchFacts<'a>> {
    match (expected, actual) {
        (
            Type::VariantRefinement {
                identity: expected_identity,
                args: expected_args,
                variants: expected_variants,
                ..
            },
            Type::VariantRefinement {
                identity: actual_identity,
                args: actual_args,
                variants: actual_variants,
                ..
            },
        ) => {
            if expected_identity != actual_identity
                || !crate::type_relations::named_args_are_assignable_with_registry(
                    expected_identity,
                    expected_args,
                    actual_identity,
                    actual_args,
                    adts,
                )
            {
                return None;
            }
            let expected_variants_set = expected_variants
                .iter()
                .map(String::as_str)
                .collect::<HashSet<_>>();
            let excluded = actual_variants
                .iter()
                .filter(|variant| !expected_variants_set.contains(variant.as_str()))
                .cloned()
                .collect::<Vec<_>>();
            (!excluded.is_empty()).then(|| VariantMismatchFacts {
                expected_variants,
                exclusion: VariantExclusion::Listed(excluded),
            })
        }
        (
            Type::VariantRefinement {
                identity: expected_identity,
                args: expected_args,
                variants,
                ..
            },
            Type::Named {
                identity: actual_identity,
                args: actual_args,
                ..
            },
        ) if expected_identity == actual_identity
            && crate::type_relations::named_args_are_assignable_with_registry(
                expected_identity,
                expected_args,
                actual_identity,
                actual_args,
                adts,
            ) =>
        {
            adts.descriptor_for_type(actual)?;
            Some(VariantMismatchFacts {
                expected_variants: variants,
                exclusion: VariantExclusion::AllExceptExpected,
            })
        }
        _ => None,
    }
}

pub(super) struct NestedVariantMismatch<'a> {
    pub(super) expected: &'a Type,
    pub(super) actual: &'a Type,
    pub(super) facts: VariantMismatchFacts<'a>,
}

enum SchemaEncodeTypeComparison<'a> {
    Assignable,
    VariantMismatch(NestedVariantMismatch<'a>),
    OtherMismatch,
}

pub(super) fn schema_encode_variant_mismatch<'a>(
    expected: &'a Type,
    actual: &'a Type,
    adts: &AdtRegistry,
) -> Option<NestedVariantMismatch<'a>> {
    match compare_schema_encode_types(expected, actual, adts) {
        SchemaEncodeTypeComparison::VariantMismatch(mismatch) => Some(mismatch),
        SchemaEncodeTypeComparison::Assignable | SchemaEncodeTypeComparison::OtherMismatch => None,
    }
}

fn compare_schema_encode_types<'a>(
    expected: &'a Type,
    actual: &'a Type,
    adts: &AdtRegistry,
) -> SchemaEncodeTypeComparison<'a> {
    if is_assignable_with_registry(expected, actual, adts) {
        return SchemaEncodeTypeComparison::Assignable;
    }
    if let Some(facts) = variant_mismatch_sets(expected, actual, adts) {
        return SchemaEncodeTypeComparison::VariantMismatch(NestedVariantMismatch {
            expected,
            actual,
            facts,
        });
    }
    match (expected, actual) {
        (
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
        ) if schema_encode_container_arity(expected_name) == Some(expected_args.len())
            && expected_name == actual_name
            && expected_identity == actual_identity
            && expected_args.len() == actual_args.len() =>
        {
            compare_schema_encode_children(expected_args.iter().zip(actual_args), adts)
        }
        (Type::Record(expected_fields), Type::Record(actual_fields)) => {
            let mut comparisons = Vec::with_capacity(expected_fields.len());
            for (expected_name, expected_ty) in expected_fields {
                let Some((_, actual_ty)) = actual_fields
                    .iter()
                    .find(|(actual_name, _)| actual_name == expected_name)
                else {
                    return SchemaEncodeTypeComparison::OtherMismatch;
                };
                comparisons.push((expected_ty, actual_ty));
            }
            compare_schema_encode_children(comparisons, adts)
        }
        _ => SchemaEncodeTypeComparison::OtherMismatch,
    }
}

fn compare_schema_encode_children<'a>(
    children: impl IntoIterator<Item = (&'a Type, &'a Type)>,
    adts: &AdtRegistry,
) -> SchemaEncodeTypeComparison<'a> {
    let mut nested_mismatch = None;
    for (expected, actual) in children {
        match compare_schema_encode_types(expected, actual, adts) {
            SchemaEncodeTypeComparison::Assignable => {}
            SchemaEncodeTypeComparison::VariantMismatch(mismatch) => {
                nested_mismatch.get_or_insert(mismatch);
            }
            SchemaEncodeTypeComparison::OtherMismatch => {
                return SchemaEncodeTypeComparison::OtherMismatch;
            }
        }
    }
    nested_mismatch.map_or(
        SchemaEncodeTypeComparison::Assignable,
        SchemaEncodeTypeComparison::VariantMismatch,
    )
}

fn schema_encode_container_arity(name: &str) -> Option<usize> {
    match name {
        "Option" | "List" | "Vec" => Some(1),
        "Dict" | "Result" => Some(2),
        _ => None,
    }
}

pub(super) fn variant_mismatch_diagnostic(
    expr: &Expr,
    constraint: &'static str,
    actual_text: &DiagnosticText,
    expected: &ExpectedVariantDiagnosticFacts,
    exclusion: &VariantExclusionDiagnosticFacts,
) -> Diagnostic {
    let mut diagnostic = Diagnostic::new_text(
        "type.variant_mismatch",
        Severity::Error,
        DiagnosticKind::Type,
        exclusion.primary_message.clone(),
        Some(expr.span.clone()),
        JsonValue::object([
            ("phase", JsonValue::string("type_check")),
            ("node_id", JsonValue::string(expr.node_id.display("expr"))),
            ("actual_type", JsonValue::text(actual_text.clone())),
            (
                "expected_type",
                JsonValue::text(expected.rendered_type.clone()),
            ),
            ("expected_variants", expected.expected_variants.clone()),
            ("excluded_variants", exclusion.excluded_variants.clone()),
            ("constraint", JsonValue::string(constraint)),
        ]),
    );
    diagnostic.related.push(JsonValue::object([
        ("kind", JsonValue::string("variant_exclusion")),
        ("message", JsonValue::text(exclusion.message.clone())),
        ("span", span_json(&expr.span)),
    ]));
    diagnostic
}

pub(super) struct VariantMismatchFacts<'a> {
    pub(super) expected_variants: &'a [String],
    pub(super) exclusion: VariantExclusion,
}

pub(super) enum VariantExclusion {
    Listed(Vec<String>),
    AllExceptExpected,
}

#[derive(Default)]
pub(crate) struct VariantDiagnosticInterner {
    rendered_types: HashMap<Type, DiagnosticText>,
    expected: HashMap<Type, Arc<ExpectedVariantDiagnosticFacts>>,
    exclusions: HashMap<(usize, Type), Arc<VariantExclusionDiagnosticFacts>>,
}

pub(super) struct ExpectedVariantDiagnosticFacts {
    cache_id: usize,
    rendered_type: DiagnosticText,
    expected_variants: JsonValue,
    joined_variants: DiagnosticText,
}

pub(super) struct VariantExclusionDiagnosticFacts {
    excluded_variants: JsonValue,
    primary_message: DiagnosticText,
    message: DiagnosticText,
}

impl VariantDiagnosticInterner {
    pub(super) fn rendered_type(&mut self, ty: &Type) -> DiagnosticText {
        self.rendered_types
            .entry(ty.clone())
            .or_insert_with(|| DiagnosticText::from(ty.render()))
            .clone()
    }

    pub(super) fn expected_facts(
        &mut self,
        expected: &Type,
        variants: &[String],
    ) -> Arc<ExpectedVariantDiagnosticFacts> {
        if let Some(facts) = self.expected.get(expected) {
            return facts.clone();
        }
        let facts = Arc::new(ExpectedVariantDiagnosticFacts {
            cache_id: self.expected.len(),
            rendered_type: self.rendered_type(expected),
            expected_variants: JsonValue::shared(JsonValue::array(
                variants.iter().cloned().map(JsonValue::string),
            )),
            joined_variants: DiagnosticText::from(variants.join(", ")),
        });
        self.expected.insert(expected.clone(), facts.clone());
        #[cfg(test)]
        record_retained_variant_diagnostic_key(expected);
        facts
    }

    pub(super) fn exclusion_facts(
        &mut self,
        actual: &Type,
        exclusion: &VariantExclusion,
        actual_text: &DiagnosticText,
        expected_facts: &ExpectedVariantDiagnosticFacts,
    ) -> Arc<VariantExclusionDiagnosticFacts> {
        let key = (expected_facts.cache_id, actual.clone());
        if let Some(facts) = self.exclusions.get(&key) {
            return facts.clone();
        }
        let facts = Arc::new(variant_exclusion_facts(
            exclusion,
            actual_text,
            expected_facts,
        ));
        self.exclusions.insert(key, facts.clone());
        #[cfg(test)]
        record_retained_variant_diagnostic_key(actual);
        facts
    }
}

fn variant_exclusion_facts(
    exclusion: &VariantExclusion,
    actual_text: &DiagnosticText,
    expected_facts: &ExpectedVariantDiagnosticFacts,
) -> VariantExclusionDiagnosticFacts {
    match exclusion {
        VariantExclusion::Listed(variants) => {
            let joined = DiagnosticText::from(variants.join(", "));
            VariantExclusionDiagnosticFacts {
                excluded_variants: JsonValue::shared(JsonValue::object([
                    ("form", JsonValue::string("listed")),
                    (
                        "variants",
                        JsonValue::array(variants.iter().cloned().map(JsonValue::string)),
                    ),
                ])),
                primary_message: variant_mismatch_message(actual_text, expected_facts),
                message: DiagnosticText::parts([
                    DiagnosticText::from("Excluded variants: "),
                    joined,
                    DiagnosticText::from("."),
                ]),
            }
        }
        VariantExclusion::AllExceptExpected => VariantExclusionDiagnosticFacts {
            excluded_variants: JsonValue::shared(JsonValue::object([
                ("form", JsonValue::string("all_except_expected")),
                ("variants", JsonValue::array(std::iter::empty())),
            ])),
            primary_message: variant_mismatch_message(actual_text, expected_facts),
            message: DiagnosticText::parts([
                DiagnosticText::from("Excluded variants: every `"),
                actual_text.clone(),
                DiagnosticText::from("` variant except "),
                expected_facts.joined_variants.clone(),
                DiagnosticText::from("."),
            ]),
        },
    }
}

fn variant_mismatch_message(
    actual: &DiagnosticText,
    expected: &ExpectedVariantDiagnosticFacts,
) -> DiagnosticText {
    DiagnosticText::parts([
        DiagnosticText::from("value of type `"),
        actual.clone(),
        DiagnosticText::from("` is not assignable to variant type `"),
        expected.rendered_type.clone(),
        DiagnosticText::from("`"),
    ])
}
