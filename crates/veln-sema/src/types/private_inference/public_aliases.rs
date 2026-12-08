use super::*;
use std::collections::HashMap;
use std::sync::Arc;

#[derive(Clone, Copy)]
enum Target {
    Function(usize),
    Alias(usize),
    Missing,
}

pub(crate) fn function_alias_signatures(
    module: &SurfaceModule,
    functions: &[FunctionSignature],
) -> Vec<FunctionSignature> {
    function_alias_signatures_with_target_filter(module, functions, |_| true)
}

pub(crate) fn function_alias_signatures_with_target_filter(
    module: &SurfaceModule,
    functions: &[FunctionSignature],
    target_is_publishable: impl Fn(&FunctionSignature) -> bool,
) -> Vec<FunctionSignature> {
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
        return Vec::new();
    }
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
        names
            .entry((
                alias.package_name.clone(),
                alias.module_name.clone(),
                alias.name.clone().unwrap(),
            ))
            .or_insert(Target::Alias(index));
    }
    let imports = aliases
        .iter()
        .any(|alias| alias.target.len() > 1)
        .then(|| crate::name_recovery::NormalImportSelectionIndex::new(module));
    let targets = aliases
        .iter()
        .map(|alias| {
            let (key, imported) = match alias.target.as_slice() {
                [name] => (
                    (
                        alias.package_name.clone(),
                        alias.module_name.clone(),
                        name.clone(),
                    ),
                    false,
                ),
                [_, .., name] => {
                    let Some(import) = imports.as_ref().and_then(|imports| {
                        imports.imported_use_for_path(
                            &alias.target[..alias.target.len() - 1],
                            alias.module_name.as_deref(),
                            alias.package_name.as_deref(),
                        )
                    }) else {
                        return Target::Missing;
                    };
                    let target = import.resolved_target();
                    ((target.package, Some(target.module), name.clone()), true)
                }
                _ => return Target::Missing,
            };
            match names.get(&key).copied().unwrap_or(Target::Missing) {
                Target::Function(index)
                    if imported && functions[index].visibility != Visibility::Public =>
                {
                    Target::Missing
                }
                target => target,
            }
        })
        .collect::<Vec<_>>();

    // Resolve each edge once. A visiting node is a cycle, not a scheme. The
    // iterative walk also bounds stack use for long forward alias chains.
    let mut visited = vec![false; aliases.len()];
    let mut terminal = vec![None; aliases.len()];
    for start in 0..aliases.len() {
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
    aliases
        .into_iter()
        .zip(terminal)
        .filter_map(|(alias, terminal)| {
            let target = &functions[terminal?];
            if !target_is_publishable(target) {
                return None;
            }
            Some(FunctionSignature {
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
            })
        })
        .collect()
}
