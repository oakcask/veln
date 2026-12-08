use super::*;

#[derive(Default)]
pub(super) struct ReachableCallees {
    ordered: Vec<ReachableFunction>,
    members: HashSet<ReachableFunction>,
}

impl ReachableCallees {
    pub(super) fn insert(&mut self, callee: ReachableFunction) {
        #[cfg(test)]
        reachability_counters::record_callee_membership();
        if self.members.insert(callee.clone()) {
            self.ordered.push(callee);
        }
    }

    pub(super) fn into_ordered(self) -> Vec<ReachableFunction> {
        self.ordered
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub(super) struct ReachableFunction {
    pub(super) kind: FunctionKind,
    pub(super) name: String,
    pub(super) module_name: Option<String>,
    pub(super) package_name: Option<String>,
    pub(super) node_id: Option<veln_ast::NodeId>,
    pub(super) alias: Option<ReachableFunctionAlias>,
}

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub(super) struct ReachableFunctionAlias {
    pub(super) name: String,
    pub(super) module_name: Option<String>,
    pub(super) package_name: Option<String>,
    pub(super) node_id: veln_ast::NodeId,
}

pub(super) struct FunctionTarget {
    pub(super) name: String,
    pub(super) module_name: Option<String>,
    pub(super) package_name: Option<String>,
    pub(super) target_name: String,
    pub(super) target_module_name: Option<String>,
    pub(super) target_package_name: Option<String>,
    pub(super) target_node_id: veln_ast::NodeId,
    pub(super) visibility: Visibility,
    pub(super) shape: FunctionShape,
    pub(super) bare_importable: bool,
    pub(super) requires_public_import: bool,
    pub(super) recovery: bool,
    pub(super) alias: Option<ReachableFunctionAlias>,
}

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub(super) struct FunctionShape {
    pub(super) fixed_arity: usize,
    pub(super) variadic: Option<String>,
}

pub(super) struct FunctionAliases {
    pub(super) targets: Vec<FunctionTarget>,
    pub(super) dependencies: HashMap<ReachableFunctionAlias, ReachableFunctionAlias>,
}

#[derive(Clone, Copy)]
enum AliasTarget {
    Function(usize),
    Alias(usize),
    Missing,
}

fn alias_identity(alias: &veln_ast::PublicAlias) -> ReachableFunctionAlias {
    ReachableFunctionAlias {
        name: alias.name.clone().unwrap(),
        module_name: alias.module_name.clone(),
        package_name: alias.package_name.clone(),
        node_id: alias.node_id,
    }
}

pub(super) fn function_alias_targets(
    inputs: &ReachabilityInputs<'_>,
    function_targets: &[FunctionTarget],
) -> FunctionAliases {
    let aliases = inputs
        .aliases()
        .filter(|alias| alias.kind == PublicAliasKind::Function && alias.name.is_some())
        .collect::<Vec<_>>();
    let names = alias_target_names(function_targets, &aliases);
    let imports = inputs.import_selections();
    let targets = aliases
        .iter()
        .map(|alias| alias_target(alias, &names, imports, function_targets))
        .collect::<Vec<_>>();
    let terminal = terminal_functions(&targets);
    let mut dependencies = HashMap::new();
    let resolved = aliases
        .iter()
        .enumerate()
        .filter_map(|(index, alias)| {
            let target = &function_targets[terminal[index]?];
            if let AliasTarget::Alias(dependency) = targets[index] {
                dependencies.insert(alias_identity(alias), alias_identity(aliases[dependency]));
            }
            Some(alias_function_target(alias, target))
        })
        .collect();
    FunctionAliases {
        targets: resolved,
        dependencies,
    }
}

pub(super) fn companion_alias_targets_imported_private_function(
    alias: &veln_ast::PublicAlias,
    target: &FunctionTarget,
) -> bool {
    target.visibility != Visibility::Public
        && alias.module_name != target.target_module_name
        && classify_companion_source(alias.span.file.as_str()).is_some()
}

type FunctionTargetKey = (Option<String>, Option<String>, String);
type AliasTargetKey<'a> = (FunctionTargetKey, Option<&'a UseDecl>);

fn alias_target_names(
    function_targets: &[FunctionTarget],
    aliases: &[&veln_ast::PublicAlias],
) -> HashMap<FunctionTargetKey, AliasTarget> {
    let mut names = function_targets
        .iter()
        .enumerate()
        .map(|(index, target)| {
            (
                (
                    target.package_name.clone(),
                    target.module_name.clone(),
                    target.name.clone(),
                ),
                AliasTarget::Function(index),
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
            .or_insert(AliasTarget::Alias(index));
    }
    names
}

fn alias_target(
    alias: &veln_ast::PublicAlias,
    names: &HashMap<FunctionTargetKey, AliasTarget>,
    imports: &ImportSelectionIndex<'_>,
    function_targets: &[FunctionTarget],
) -> AliasTarget {
    let Some((key, import)) = alias_target_key(alias, imports) else {
        return AliasTarget::Missing;
    };
    match names.get(&key).copied().unwrap_or(AliasTarget::Missing) {
        AliasTarget::Function(index)
            if !alias_target_is_visible(alias, &function_targets[index], import) =>
        {
            AliasTarget::Missing
        }
        target => target,
    }
}

fn alias_target_is_visible(
    alias: &veln_ast::PublicAlias,
    target: &FunctionTarget,
    import: Option<&UseDecl>,
) -> bool {
    !target.recovery
        && !companion_alias_targets_imported_private_function(alias, target)
        && import.is_none_or(|import| imported_target_is_visible(target, import))
}

fn alias_target_key<'a>(
    alias: &veln_ast::PublicAlias,
    imports: &'a ImportSelectionIndex<'_>,
) -> Option<AliasTargetKey<'a>> {
    match alias.target.as_slice() {
        [name] => Some((
            (
                alias.package_name.clone(),
                alias.module_name.clone(),
                name.clone(),
            ),
            None,
        )),
        [_, .., name] => {
            let import = imported_use_for_path(
                imports,
                &alias.target[..alias.target.len() - 1],
                alias.module_name.as_deref(),
                alias.package_name.as_deref(),
            )?;
            let target = import.resolved_target();
            Some((
                (target.package, Some(target.module), name.clone()),
                Some(import),
            ))
        }
        _ => None,
    }
}

fn terminal_functions(targets: &[AliasTarget]) -> Vec<Option<usize>> {
    let mut visited = vec![false; targets.len()];
    let mut terminal = vec![None; targets.len()];
    for start in 0..targets.len() {
        let mut path = Vec::new();
        let mut current = AliasTarget::Alias(start);
        let result = loop {
            match current {
                AliasTarget::Function(index) => break Some(index),
                AliasTarget::Missing => break None,
                AliasTarget::Alias(index) if visited[index] => break terminal[index],
                AliasTarget::Alias(index) => {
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

fn alias_function_target(alias: &veln_ast::PublicAlias, target: &FunctionTarget) -> FunctionTarget {
    let name = alias.name.clone().unwrap();
    FunctionTarget {
        recovery: !name.as_bytes().first().is_some_and(u8::is_ascii_lowercase),
        name,
        module_name: alias.module_name.clone(),
        package_name: alias.package_name.clone(),
        target_name: target.target_name.clone(),
        target_module_name: target.target_module_name.clone(),
        target_package_name: target.target_package_name.clone(),
        target_node_id: target.target_node_id,
        visibility: Visibility::Public,
        shape: target.shape.clone(),
        bare_importable: true,
        requires_public_import: false,
        alias: Some(alias_identity(alias)),
    }
}
