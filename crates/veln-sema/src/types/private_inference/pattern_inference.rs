use super::*;
use std::collections::HashMap;

pub(crate) fn infer_match_scrutinee_type_from_constructor_patterns(
    arms: &[MatchArm],
    current_module: Option<&str>,
    uses: &[UseDecl],
    adts: &AdtRegistry,
) -> MatchScrutineePatternInference {
    let mut inferred: Option<(AdtConstructor<'_>, Vec<Type>)> = None;

    for arm in arms {
        let PatternKind::Constructor { name, args, .. } = &arm.pattern.kind else {
            continue;
        };
        if invalid_qualified_constructor_pattern(name) {
            continue;
        }
        let candidates = adts.constructor_candidates(name, current_module, uses);
        if candidates.is_empty() {
            continue;
        }
        let descriptor_names = unique_constructor_descriptor_names(&candidates);
        if descriptor_names.len() != 1 {
            return MatchScrutineePatternInference::Ambiguous(descriptor_names);
        }
        let constructor = candidates[0];
        if let Some((previous, _)) = &inferred {
            if !same_constructor_descriptor(previous, &constructor) {
                let mut names = unique_constructor_descriptor_names(&[*previous, constructor]);
                names.sort();
                return MatchScrutineePatternInference::Ambiguous(names);
            }
        } else {
            inferred = Some((
                constructor,
                vec![Type::Unknown; constructor.descriptor.type_parameters.len()],
            ));
        }
        let Some((_, type_args)) = &mut inferred else {
            continue;
        };
        for (index, pattern) in args.iter().enumerate() {
            let Some(pattern_type) =
                infer_pattern_type_from_constructor_patterns(pattern, current_module, uses, adts)
            else {
                continue;
            };
            adt::merge_type_args_from_payload(type_args, constructor, index, &pattern_type);
        }
    }

    match inferred {
        Some((constructor, type_args)) => MatchScrutineePatternInference::Inferred(
            adt::constructed_type_from_args(constructor, &type_args),
        ),
        None => MatchScrutineePatternInference::Uninferred,
    }
}

pub(crate) fn invalid_qualified_constructor_pattern(name: &[String]) -> bool {
    name.len() > 1
        && name
            .last()
            .and_then(|name| name.as_bytes().first())
            .is_some_and(u8::is_ascii_lowercase)
}

pub(crate) fn infer_pattern_type_from_constructor_patterns(
    pattern: &Pattern,
    current_module: Option<&str>,
    uses: &[UseDecl],
    adts: &AdtRegistry,
) -> Option<Type> {
    match &pattern.kind {
        PatternKind::StringLiteral(_) => Some(Type::string()),
        PatternKind::IntLiteral(_) => Some(Type::int()),
        PatternKind::FloatLiteral { .. } => Some(Type::float()),
        PatternKind::BoolLiteral(_) => Some(Type::bool()),
        PatternKind::Unit => Some(Type::unit()),
        PatternKind::Record(fields) => Some(Type::Record(
            fields
                .iter()
                .map(|field| {
                    (
                        field.name.clone(),
                        infer_pattern_type_from_constructor_patterns(
                            &field.pattern,
                            current_module,
                            uses,
                            adts,
                        )
                        .unwrap_or(Type::Unknown),
                    )
                })
                .collect(),
        )),
        PatternKind::Constructor { name, args, .. } => {
            infer_constructor_pattern_type(name, args, current_module, uses, adts)
        }
        PatternKind::Wildcard | PatternKind::Binding(_) => None,
    }
}

fn infer_constructor_pattern_type(
    name: &[String],
    args: &[Pattern],
    current_module: Option<&str>,
    uses: &[UseDecl],
    adts: &AdtRegistry,
) -> Option<Type> {
    if invalid_qualified_constructor_pattern(name) {
        return None;
    }
    let candidates = adts.constructor_candidates(name, current_module, uses);
    let [constructor] = candidates.as_slice() else {
        return None;
    };
    let mut type_args = vec![Type::Unknown; constructor.descriptor.type_parameters.len()];
    for (index, pattern) in args.iter().enumerate() {
        let Some(pattern_type) =
            infer_pattern_type_from_constructor_patterns(pattern, current_module, uses, adts)
        else {
            continue;
        };
        adt::merge_type_args_from_payload(&mut type_args, *constructor, index, &pattern_type);
    }
    Some(adt::constructed_type_from_args(*constructor, &type_args))
}

pub(crate) fn unique_constructor_descriptor_names(
    constructors: &[AdtConstructor<'_>],
) -> Vec<String> {
    let mut names = Vec::new();
    for constructor in constructors {
        let name = constructor.descriptor.diagnostic_name.clone();
        if !names.contains(&name) {
            names.push(name);
        }
    }
    names
}

pub(crate) fn same_constructor_descriptor(
    left: &AdtConstructor<'_>,
    right: &AdtConstructor<'_>,
) -> bool {
    left.descriptor.identity() == right.descriptor.identity()
        && left.descriptor.type_parameters.len() == right.descriptor.type_parameters.len()
}

// Private instance checking and both effect traversals must introduce the
// same monomorphic arm bindings. Pattern payloads use the
// scrutinee's resolved ADT owner and arguments, never new quantifiers.
pub(crate) fn collect_typed_pattern_bindings(
    pattern: &veln_ast::Pattern,
    ty: &Type,
    current_module: Option<&str>,
    uses: &[UseDecl],
    adts: &AdtRegistry,
    bindings: &mut PrivateBindings,
) {
    collect_private_pattern_bindings(pattern, ty, current_module, uses, adts, bindings, false);
}

// Let may replace a captured declaration; match arms never have that exception.
// Both collectors resolve payloads through the scrutinee's nominal owner.
pub(crate) fn collect_typed_let_pattern_bindings(
    pattern: &Pattern,
    ty: &Type,
    current_module: Option<&str>,
    uses: &[UseDecl],
    adts: &AdtRegistry,
    bindings: &mut PrivateBindings,
) {
    collect_private_pattern_bindings(pattern, ty, current_module, uses, adts, bindings, true);
}

fn collect_private_pattern_bindings(
    pattern: &Pattern,
    ty: &Type,
    current_module: Option<&str>,
    uses: &[UseDecl],
    adts: &AdtRegistry,
    bindings: &mut PrivateBindings,
    allow_captured_shadow: bool,
) {
    match &pattern.kind {
        PatternKind::Constructor { name, args, .. } => {
            let constructor = adts
                .descriptor_for_type_prefer_module(ty, current_module)
                .and_then(|descriptor| {
                    adts.constructor_for_descriptor(name, descriptor, current_module, uses)
                });
            for (index, pattern) in args.iter().enumerate() {
                let payload = constructor
                    .and_then(|constructor| {
                        crate::adt::type_operations::payload_type(ty, constructor, index)
                    })
                    .unwrap_or(Type::Unknown);
                collect_private_pattern_bindings(
                    pattern,
                    &payload,
                    current_module,
                    uses,
                    adts,
                    bindings,
                    allow_captured_shadow,
                );
            }
        }
        PatternKind::Record(fields) => {
            for field in fields {
                collect_private_pattern_bindings(
                    &field.pattern,
                    ty.record_field(&field.name).unwrap_or(&Type::Unknown),
                    current_module,
                    uses,
                    adts,
                    bindings,
                    allow_captured_shadow,
                );
            }
        }
        // Rejected names do not shadow the enclosing value during recovery.
        PatternKind::Binding(name)
            if bindings.visible_index(name).is_some()
                && !(allow_captured_shadow && bindings.can_bind_let_pattern(name, pattern)) => {}
        _ => collect_pattern_bindings(pattern, ty, bindings),
    }
}

// Binding and wildcard subpatterns do not test their inputs. Structural
// patterns need the carrier, then only the child values their subpatterns test.
pub(super) fn pattern_selection_is_refused(
    pattern: &Pattern,
    fact: &crate::semantic_model::ResultRecovery,
) -> bool {
    if !fact.has_recovery() {
        return false;
    }
    match &pattern.kind {
        PatternKind::Binding(_) | PatternKind::Wildcard => false,
        _ if fact.is_whole() => true,
        PatternKind::Record(fields) => fields
            .iter()
            .any(|field| pattern_selection_is_refused(&field.pattern, &fact.field(&field.name))),
        PatternKind::Constructor { args, .. } => args.iter().enumerate().any(|(index, arg)| {
            pattern_selection_is_refused(arg, &private_payload_constraints(fact, index))
        }),
        _ => true,
    }
}

// Typed pattern collection can omit invalid names. Match by the newly created
// binding name, not by assuming a one-to-one ordinal mapping with the pattern.
pub(super) fn apply_result_recovery_to_pattern(
    pattern: &Pattern,
    recovery: &crate::semantic_model::ResultRecovery,
    bindings: &mut [Binding],
) {
    if recovery.has_recovery() {
        apply_private_result_fact_to_pattern(pattern, recovery, bindings, |binding, fact| {
            binding.private_recovery_only = fact.clone();
        });
    }
}

pub(super) fn apply_selected_constraints_to_pattern(
    pattern: &Pattern,
    constraints: Option<&crate::semantic_model::ResultRecovery>,
    bindings: &mut [Binding],
) {
    if let Some(constraints) = constraints
        && constraints.has_recovery()
    {
        apply_private_result_fact_to_pattern(pattern, constraints, bindings, |binding, fact| {
            binding.private_selected_constraints = Some(fact.clone());
        });
    }
}

fn apply_private_result_fact_to_pattern(
    pattern: &Pattern,
    fact: &crate::semantic_model::ResultRecovery,
    bindings: &mut [Binding],
    store: impl Fn(&mut Binding, &crate::semantic_model::ResultRecovery),
) {
    let mut by_name = bindings
        .iter_mut()
        .map(|binding| (binding.name.clone(), binding))
        .collect::<HashMap<_, _>>();
    fn apply(
        pattern: &Pattern,
        fact: &crate::semantic_model::ResultRecovery,
        by_name: &mut HashMap<String, &mut Binding>,
        store: &impl Fn(&mut Binding, &crate::semantic_model::ResultRecovery),
    ) {
        match &pattern.kind {
            PatternKind::Binding(name) => {
                if let Some(binding) = by_name.get_mut(name) {
                    store(binding, fact);
                }
            }
            PatternKind::Record(fields) => {
                for field in fields {
                    apply(&field.pattern, &fact.field(&field.name), by_name, store);
                }
            }
            PatternKind::Constructor { args, .. } => {
                for (index, arg) in args.iter().enumerate() {
                    apply(
                        arg,
                        &private_payload_constraints(fact, index),
                        by_name,
                        store,
                    );
                }
            }
            _ => {}
        }
    }
    apply(pattern, fact, &mut by_name, &store);
}
