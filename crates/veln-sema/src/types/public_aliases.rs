use super::signatures::FunctionSignature;
use crate::name_recovery::{NormalImportSelectionIndex, public_alias_has_invalid_target_leaf};
use crate::semantic_model::FunctionKey;
use std::collections::HashMap;
use std::sync::Arc;
use veln_ast::{PublicAlias, PublicAliasKind, SurfaceModule, Visibility};

#[derive(Clone, Copy)]
enum Target {
    Function(usize),
    Alias(usize),
    Missing,
}

// These are declaration shapes for inference and diagnostics. Final environment
// publication seals and classifies them in FunctionSignatureFacts; resolving an
// alias edge alone is not evidence that its parameter/result types are ground.
pub(crate) fn function_alias_declarations(
    module: &SurfaceModule,
    functions: &[FunctionSignature],
) -> Vec<FunctionSignature> {
    function_alias_declarations_with_target_filter(module, functions, |_| true)
}

pub(crate) fn function_alias_declarations_with_target_filter(
    module: &SurfaceModule,
    functions: &[FunctionSignature],
    target_is_publishable: impl Fn(&FunctionSignature) -> bool,
) -> Vec<FunctionSignature> {
    function_alias_targets(module, functions)
        .filter(|(_, target)| target_is_publishable(target))
        .map(|(alias, target)| alias_signature(alias, target))
        .collect()
}

// Keep resolution available before publication filtering: diagnostics must name
// the rejected boundary without making its signature callable.
pub(crate) fn function_alias_targets<'a>(
    module: &'a SurfaceModule,
    functions: &'a [FunctionSignature],
) -> impl Iterator<Item = (&'a PublicAlias, &'a FunctionSignature)> {
    let aliases = module
        .aliases
        .iter()
        .filter(|alias| {
            alias.kind == PublicAliasKind::Function
                && alias.name.as_deref().is_some_and(valid_value_binding_name)
                && !public_alias_has_invalid_target_leaf(
                    module,
                    alias,
                    Some(veln_ast::NameClass::Function),
                )
        })
        .collect::<Vec<_>>();
    if aliases.is_empty() {
        return Vec::new().into_iter();
    }
    let names = alias_target_names(functions, &aliases);
    let imports = aliases
        .iter()
        .any(|alias| alias.target.len() > 1)
        .then(|| NormalImportSelectionIndex::new(module));
    let targets = aliases
        .iter()
        .map(|alias| alias_target(alias, &names, imports.as_ref(), functions))
        .collect::<Vec<_>>();

    let terminal = terminal_functions(&targets);
    aliases
        .into_iter()
        .zip(terminal)
        .filter_map(move |(alias, terminal)| Some((alias, &functions[terminal?])))
        .collect::<Vec<_>>()
        .into_iter()
}

fn valid_value_binding_name(name: &str) -> bool {
    name.as_bytes().first().is_some_and(u8::is_ascii_lowercase)
}

fn alias_target_names(
    functions: &[FunctionSignature],
    aliases: &[&PublicAlias],
) -> HashMap<FunctionKey, Target> {
    let mut names = functions
        .iter()
        .enumerate()
        .map(|(index, function)| {
            (
                (
                    function.package_name.clone(),
                    function.module_name.clone(),
                    function.name.clone(),
                ),
                Target::Function(index),
            )
        })
        .collect::<HashMap<_, _>>();
    for (index, alias) in aliases.iter().enumerate() {
        let target = names
            .entry((
                alias.package_name.clone(),
                alias.module_name.clone(),
                alias.name.clone().unwrap(),
            ))
            .or_insert(Target::Alias(index));
        // A previously admitted snapshot is not the source declaration. Follow
        // its source edge again so rebuilt chains see the current terminal's
        // inferred types/effects instead of retaining an earlier alias clone.
        if matches!(*target, Target::Function(function) if functions[function].alias_declaration.is_some())
        {
            *target = Target::Alias(index);
        }
    }
    names
}

fn alias_target(
    alias: &PublicAlias,
    names: &HashMap<FunctionKey, Target>,
    imports: Option<&NormalImportSelectionIndex<'_>>,
    functions: &[FunctionSignature],
) -> Target {
    let Some((key, imported)) = alias_target_key(alias, imports) else {
        return Target::Missing;
    };
    match names.get(&key).copied().unwrap_or(Target::Missing) {
        Target::Function(index)
            if imported && functions[index].visibility != Visibility::Public =>
        {
            Target::Missing
        }
        target => target,
    }
}

// Resolve identity before callable admission so rejected aliases retain their
// publication dependencies. Visibility and alias validity belong to callers.
pub(crate) fn alias_target_key(
    alias: &PublicAlias,
    imports: Option<&NormalImportSelectionIndex<'_>>,
) -> Option<(FunctionKey, bool)> {
    match alias.target.as_slice() {
        [name] => Some((
            (
                alias.package_name.clone(),
                alias.module_name.clone(),
                name.clone(),
            ),
            false,
        )),
        [_, .., name] => {
            let import = imports?.imported_use_for_path(
                &alias.target[..alias.target.len() - 1],
                alias.module_name.as_deref(),
                alias.package_name.as_deref(),
            )?;
            let target = import.resolved_target();
            Some(((target.package, Some(target.module), name.clone()), true))
        }
        _ => None,
    }
}

fn terminal_functions(targets: &[Target]) -> Vec<Option<usize>> {
    // Resolve each edge once. A visiting node is a cycle, not a scheme. The
    // iterative walk also bounds stack use for long forward alias chains.
    let mut visited = vec![false; targets.len()];
    let mut terminal = vec![None; targets.len()];
    for start in 0..targets.len() {
        let mut path = Vec::new();
        let mut current = Target::Alias(start);
        let result = loop {
            match current {
                Target::Function(index) => break Some(index),
                Target::Missing => break None,
                Target::Alias(index) if visited[index] => break terminal[index],
                Target::Alias(index) => {
                    visited[index] = true;
                    path.push(index);
                    current = targets[index];
                }
            }
        };
        for index in path {
            terminal[index] = result;
        }
    }
    terminal
}

fn alias_signature(alias: &PublicAlias, target: &FunctionSignature) -> FunctionSignature {
    FunctionSignature {
        alias_declaration: Some(
            target
                .alias_declaration
                .clone()
                .unwrap_or_else(|| Arc::new(target.clone())),
        ),
        name: alias.name.clone().unwrap(),
        module_name: alias.module_name.clone(),
        package_name: alias.package_name.clone(),
        visibility: Visibility::Public,
        node_id: alias.node_id,
        span: alias.span.clone(),
        ..target.clone()
    }
}

#[cfg(test)]
#[path = "../tests/generic_alias_publication_eligibility.rs"]
mod publication_eligibility_tests;
