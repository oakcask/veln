use super::*;
use crate::semantic_model::ResultRecovery;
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
            let constructor = PatternResultContext {
                current_module,
                uses,
                adts,
            }
            .constructor(name, ty);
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

#[derive(Clone, Copy)]
pub(crate) struct PatternResultContext<'a> {
    pub(crate) current_module: Option<&'a str>,
    pub(crate) uses: &'a [UseDecl],
    pub(crate) adts: &'a AdtRegistry,
}

impl<'a> PatternResultContext<'a> {
    fn constructor(self, name: &[String], ty: &Type) -> Option<AdtConstructor<'a>> {
        let descriptor = self
            .adts
            .descriptor_for_type_prefer_module(ty, self.current_module)?;
        self.adts
            .constructor_for_descriptor(name, descriptor, self.current_module, self.uses)
    }
}

// Binding and wildcard subpatterns do not test their inputs. Structural
// patterns need the carrier, then only the child values their subpatterns test.
pub(super) fn pattern_selection_refusal(
    pattern: &Pattern,
    ty: &Type,
    fact: &ResultRecovery,
    context: PatternResultContext<'_>,
) -> ResultRecovery {
    if !fact.has_recovery() {
        return ResultRecovery::default();
    }
    match &pattern.kind {
        PatternKind::Binding(_) | PatternKind::Wildcard => ResultRecovery::default(),
        _ if fact.is_whole() => fact.clone(),
        PatternKind::Record(fields) => required_pattern_inputs(fields.iter().map(|field| {
            pattern_selection_refusal(
                &field.pattern,
                ty.record_field(&field.name).unwrap_or(&Type::Unknown),
                &fact.field(&field.name),
                context,
            )
        })),
        PatternKind::Constructor { name, args, .. } => {
            let Some(constructor) = context.constructor(name, ty) else {
                return ResultRecovery::default();
            };
            let owner = constructor.descriptor.identity();
            let variant = &constructor.variant.name;
            required_pattern_inputs(args.iter().enumerate().map(|(index, arg)| {
                let fact = private_payload_constraints(fact, &owner, variant, index);
                if !fact.has_recovery() {
                    return fact;
                }
                pattern_selection_refusal(
                    arg,
                    &adt::payload_type(ty, constructor, index).unwrap_or(Type::Unknown),
                    &fact,
                    context,
                )
            }))
        }
        _ => fact.required(),
    }
}

fn required_pattern_inputs(inputs: impl Iterator<Item = ResultRecovery>) -> ResultRecovery {
    let mut refusal = ResultRecovery::default();
    for input in inputs {
        if input.has_divisor_refusal() {
            return input;
        }
        refusal = refusal.union(&input);
    }
    refusal
}

// The untyped callback traversal collects only record and name bindings.
pub(super) fn apply_result_recovery_to_pattern(
    pattern: &Pattern,
    recovery: &crate::semantic_model::ResultRecovery,
    bindings: &mut [Binding],
) {
    apply_pattern_result_facts(
        pattern,
        &Type::Unknown,
        Some(recovery),
        None,
        bindings,
        None,
    );
}

pub(super) fn apply_selected_constraints_to_pattern(
    pattern: &Pattern,
    constraints: Option<&crate::semantic_model::ResultRecovery>,
    bindings: &mut [Binding],
) {
    apply_pattern_result_facts(pattern, &Type::Unknown, None, constraints, bindings, None);
}

// Typed pattern collection can omit invalid names. Match by the newly created
// binding name, not by assuming a one-to-one ordinal mapping with the pattern.
pub(super) fn apply_pattern_result_facts(
    pattern: &Pattern,
    ty: &Type,
    recovery: Option<&ResultRecovery>,
    constraints: Option<&ResultRecovery>,
    bindings: &mut [Binding],
    context: Option<PatternResultContext<'_>>,
) {
    let recovery = recovery.filter(|fact| fact.has_recovery());
    let constraints = constraints.filter(|fact| fact.has_recovery());
    if bindings.is_empty() || (recovery.is_none() && constraints.is_none()) {
        return;
    }
    let mut by_name = bindings
        .iter_mut()
        .map(|binding| (binding.name.clone(), binding))
        .collect::<HashMap<_, _>>();
    propagate_pattern_result_facts(pattern, ty, recovery, constraints, &mut by_name, context);
}

fn propagate_pattern_result_facts(
    pattern: &Pattern,
    ty: &Type,
    recovery: Option<&ResultRecovery>,
    constraints: Option<&ResultRecovery>,
    by_name: &mut HashMap<String, &mut Binding>,
    context: Option<PatternResultContext<'_>>,
) {
    match &pattern.kind {
        PatternKind::Binding(name) => {
            if let Some(binding) = by_name.get_mut(name) {
                if let Some(recovery) = recovery {
                    binding.private_recovery_only = recovery.clone();
                }
                if let Some(constraints) = constraints {
                    binding.private_selected_constraints = Some(constraints.clone());
                }
            }
        }
        PatternKind::Record(fields) => {
            for field in fields {
                propagate_pattern_result_facts(
                    &field.pattern,
                    ty.record_field(&field.name).unwrap_or(&Type::Unknown),
                    recovery.map(|fact| fact.field(&field.name)).as_ref(),
                    constraints.map(|fact| fact.field(&field.name)).as_ref(),
                    by_name,
                    context,
                );
            }
        }
        PatternKind::Constructor { name, args, .. } => {
            let Some(constructor) = context.and_then(|context| context.constructor(name, ty))
            else {
                return;
            };
            let owner = constructor.descriptor.identity();
            let variant = &constructor.variant.name;
            for (index, arg) in args.iter().enumerate() {
                let payload_fact = |fact: &ResultRecovery| {
                    private_payload_constraints(fact, &owner, variant, index)
                };
                propagate_pattern_result_facts(
                    arg,
                    &adt::payload_type(ty, constructor, index).unwrap_or(Type::Unknown),
                    recovery.map(payload_fact).as_ref(),
                    constraints.map(payload_fact).as_ref(),
                    by_name,
                    context,
                );
            }
        }
        _ => {}
    }
}
