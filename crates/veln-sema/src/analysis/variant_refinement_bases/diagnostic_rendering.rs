use super::*;

#[cfg(test)]
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub(crate) struct DiagnosticRecordRenderWork {
    pub(crate) index_insertions: usize,
    pub(crate) pairing_lookups: usize,
    pub(crate) result_reordering_lookups: usize,
}

#[cfg(test)]
thread_local! {
    static DIAGNOSTIC_RECORD_RENDER_WORK: std::cell::Cell<DiagnosticRecordRenderWork> =
        const { std::cell::Cell::new(DiagnosticRecordRenderWork {
            index_insertions: 0,
            pairing_lookups: 0,
            result_reordering_lookups: 0,
        }) };
}

#[cfg(test)]
pub(crate) fn reset_diagnostic_record_render_work() {
    DIAGNOSTIC_RECORD_RENDER_WORK.set(DiagnosticRecordRenderWork::default());
}

#[cfg(test)]
pub(crate) fn take_diagnostic_record_render_work() -> DiagnosticRecordRenderWork {
    DIAGNOSTIC_RECORD_RENDER_WORK.replace(DiagnosticRecordRenderWork::default())
}

enum DiagnosticRecordRenderOperation {
    IndexInsertion,
    PairingLookup,
    ResultReorderingLookup,
}

fn record_diagnostic_record_render_work(operation: DiagnosticRecordRenderOperation) {
    #[cfg(test)]
    DIAGNOSTIC_RECORD_RENDER_WORK.set({
        let mut work = DIAGNOSTIC_RECORD_RENDER_WORK.get();
        match operation {
            DiagnosticRecordRenderOperation::IndexInsertion => work.index_insertions += 1,
            DiagnosticRecordRenderOperation::PairingLookup => work.pairing_lookups += 1,
            DiagnosticRecordRenderOperation::ResultReorderingLookup => {
                work.result_reordering_lookups += 1;
            }
        }
        work
    });
    #[cfg(not(test))]
    let _ = operation;
}

pub(super) fn variant_refinement_base_renders(expected: &Type, actual: &Type) -> (String, String) {
    let (
        Type::Named {
            name: expected_name,
            identity: expected_identity,
            args: expected_args,
        }
        | Type::VariantRefinement {
            name: expected_name,
            identity: expected_identity,
            args: expected_args,
            ..
        },
        Type::Named {
            name: actual_name,
            identity: actual_identity,
            args: actual_args,
        }
        | Type::VariantRefinement {
            name: actual_name,
            identity: actual_identity,
            args: actual_args,
            ..
        },
    ) = (expected, actual)
    else {
        unreachable!("successfully instantiated refinement has a named ADT base")
    };
    let (expected_name, actual_name) =
        if expected_name == actual_name && expected_identity != actual_identity {
            (expected_identity.as_ref(), actual_identity.as_ref())
        } else {
            (expected_name.as_ref(), actual_name.as_ref())
        };
    let mut expected_arguments = Vec::with_capacity(expected_args.len());
    let mut actual_arguments = Vec::with_capacity(actual_args.len());
    for (index, expected_argument) in expected_args.iter().enumerate() {
        if let Some(actual_argument) = actual_args.get(index) {
            let (expected_render, actual_render) =
                diagnostic_type_renders((expected_argument, actual_argument));
            expected_arguments.push(expected_render);
            actual_arguments.push(actual_render);
        } else {
            expected_arguments.push(expected_argument.render());
        }
    }
    actual_arguments.extend(
        actual_args
            .iter()
            .skip(expected_args.len())
            .map(Type::render),
    );
    let expected_render = if expected_arguments.is_empty() {
        expected_name.to_string()
    } else {
        format!("{expected_name}<{}>", expected_arguments.join(", "))
    };
    let actual_render = if actual_arguments.is_empty() {
        actual_name.to_string()
    } else {
        format!("{actual_name}<{}>", actual_arguments.join(", "))
    };
    (expected_render, actual_render)
}

fn diagnostic_type_renders(expected: (&Type, &Type)) -> (String, String) {
    let (expected, actual) = expected;
    diagnostic_named_type_renders(expected, actual)
        .or_else(|| diagnostic_variant_type_renders(expected, actual))
        .or_else(|| diagnostic_record_type_renders(expected, actual))
        .or_else(|| diagnostic_function_type_renders(expected, actual))
        .unwrap_or_else(|| (expected.render(), actual.render()))
}

fn diagnostic_named_type_renders(expected: &Type, actual: &Type) -> Option<(String, String)> {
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
        ) if expected_args.len() == actual_args.len() => {
            let (expected_name, actual_name) = diagnostic_type_names(
                expected_name,
                expected_identity,
                actual_name,
                actual_identity,
            );
            let (expected_arguments, actual_arguments) =
                diagnostic_type_arguments(expected_args, actual_args);
            if expected_arguments.is_empty() && expected_name == "Unit" && actual_name == "Unit" {
                Some(("()".to_string(), "()".to_string()))
            } else {
                Some((
                    diagnostic_type_application(expected_name, &expected_arguments),
                    diagnostic_type_application(actual_name, &actual_arguments),
                ))
            }
        }
        _ => None,
    }
}

fn diagnostic_variant_type_renders(expected: &Type, actual: &Type) -> Option<(String, String)> {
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
        ) if expected_args.len() == actual_args.len() => {
            let (expected_name, actual_name) = diagnostic_type_names(
                expected_name,
                expected_identity,
                actual_name,
                actual_identity,
            );
            let (expected_arguments, actual_arguments) =
                diagnostic_type_arguments(expected_args, actual_args);
            let expected_base = diagnostic_type_application(expected_name, &expected_arguments);
            let actual_base = diagnostic_type_application(actual_name, &actual_arguments);
            Some((
                expected_variants
                    .iter()
                    .map(|variant| format!("{expected_base}::{variant}"))
                    .collect::<Vec<_>>()
                    .join(" | "),
                actual_variants
                    .iter()
                    .map(|variant| format!("{actual_base}::{variant}"))
                    .collect::<Vec<_>>()
                    .join(" | "),
            ))
        }
        _ => None,
    }
}

struct FieldPair<'a> {
    actual: &'a Type,
    rendered_actual: Option<String>,
}

fn diagnostic_record_field_pairs<'a>(
    expected_fields: &[(String, Type)],
    actual_fields: &'a [(String, Type)],
) -> Option<HashMap<&'a str, FieldPair<'a>>> {
    let mut pairs_by_name = HashMap::with_capacity(actual_fields.len());
    for (name, actual) in actual_fields {
        record_diagnostic_record_render_work(DiagnosticRecordRenderOperation::IndexInsertion);
        pairs_by_name.entry(name.as_str()).or_insert(FieldPair {
            actual,
            rendered_actual: None,
        });
    }

    for (name, _) in expected_fields {
        record_diagnostic_record_render_work(DiagnosticRecordRenderOperation::PairingLookup);
        pairs_by_name.get(name.as_str())?;
    }

    Some(pairs_by_name)
}

fn diagnostic_record_type_renders(expected: &Type, actual: &Type) -> Option<(String, String)> {
    let (Type::Record(expected_fields), Type::Record(actual_fields)) = (expected, actual) else {
        return None;
    };
    if expected_fields.len() != actual_fields.len() {
        return None;
    }

    let mut pairs_by_name = diagnostic_record_field_pairs(expected_fields, actual_fields)?;

    let mut rendered_expected_fields = Vec::with_capacity(expected_fields.len());
    for (name, expected) in expected_fields {
        record_diagnostic_record_render_work(DiagnosticRecordRenderOperation::PairingLookup);
        let pair = pairs_by_name.get_mut(name.as_str())?;
        let (rendered_expected, rendered_actual) = diagnostic_type_renders((expected, pair.actual));
        if pair.rendered_actual.is_none() {
            pair.rendered_actual = Some(rendered_actual);
        }
        rendered_expected_fields.push(format!("{name}: {rendered_expected}"));
    }

    let mut rendered_actual_fields = Vec::with_capacity(actual_fields.len());
    for (name, _) in actual_fields {
        record_diagnostic_record_render_work(
            DiagnosticRecordRenderOperation::ResultReorderingLookup,
        );
        let rendered_actual = pairs_by_name.get(name.as_str())?.rendered_actual.as_ref()?;
        rendered_actual_fields.push(format!("{name}: {rendered_actual}"));
    }

    Some((
        format!("{{{}}}", rendered_expected_fields.join(", ")),
        format!("{{{}}}", rendered_actual_fields.join(", ")),
    ))
}

fn diagnostic_function_type_renders(expected: &Type, actual: &Type) -> Option<(String, String)> {
    match (expected, actual) {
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
        ) if expected_params.len() == actual_params.len()
            && expected_variadic.is_some() == actual_variadic.is_some() =>
        {
            let (mut expected_params, mut actual_params): (Vec<_>, Vec<_>) = expected_params
                .iter()
                .zip(actual_params)
                .map(diagnostic_type_renders)
                .unzip();
            if let (Some(expected), Some(actual)) = (expected_variadic, actual_variadic) {
                let (expected, actual) = diagnostic_type_renders((expected, actual));
                expected_params.push(format!("...{expected}"));
                actual_params.push(format!("...{actual}"));
            }
            let (expected_return, actual_return) =
                diagnostic_type_renders((expected_return, actual_return));
            let expected_effects = if expected_effects.is_empty() {
                String::new()
            } else {
                format!(" effects [{}]", expected_effects.join(", "))
            };
            let actual_effects = if actual_effects.is_empty() {
                String::new()
            } else {
                format!(" effects [{}]", actual_effects.join(", "))
            };
            Some((
                format!(
                    "fn({}) -> {expected_return}{expected_effects}",
                    expected_params.join(", ")
                ),
                format!(
                    "fn({}) -> {actual_return}{actual_effects}",
                    actual_params.join(", ")
                ),
            ))
        }
        _ => None,
    }
}

fn diagnostic_type_names<'a>(
    expected_name: &'a str,
    expected_identity: &'a str,
    actual_name: &'a str,
    actual_identity: &'a str,
) -> (&'a str, &'a str) {
    if expected_name == actual_name && expected_identity != actual_identity {
        (
            if TypeParameterIdentityContext::is_identity(expected_identity) {
                expected_name
            } else {
                expected_identity
            },
            if TypeParameterIdentityContext::is_identity(actual_identity) {
                actual_name
            } else {
                actual_identity
            },
        )
    } else {
        (expected_name, actual_name)
    }
}

fn diagnostic_type_arguments(expected: &[Type], actual: &[Type]) -> (Vec<String>, Vec<String>) {
    expected
        .iter()
        .zip(actual)
        .map(diagnostic_type_renders)
        .unzip()
}

fn diagnostic_type_application(name: &str, arguments: &[String]) -> String {
    if arguments.is_empty() {
        name.to_string()
    } else {
        format!("{name}<{}>", arguments.join(", "))
    }
}
