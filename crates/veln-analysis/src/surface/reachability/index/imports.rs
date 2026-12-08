use super::*;

#[derive(Clone, Copy)]
enum ImportSelection<'a> {
    Unique(&'a UseDecl),
    Ambiguous,
    Blocked,
}

impl<'a> ImportSelection<'a> {
    fn add(slot: &mut HashMap<String, Self>, key: String, declaration: &'a UseDecl) {
        use std::collections::hash_map::Entry;

        match slot.entry(key) {
            Entry::Vacant(entry) => {
                entry.insert(Self::Unique(declaration));
            }
            Entry::Occupied(mut entry) => {
                entry.insert(Self::Ambiguous);
            }
        }
    }

    fn declaration(self) -> Option<&'a UseDecl> {
        match self {
            Self::Unique(declaration) => Some(declaration),
            Self::Ambiguous | Self::Blocked => None,
        }
    }
}

#[derive(Default)]
struct ModuleImportSelections<'a> {
    normal_exact: HashMap<String, ImportSelection<'a>>,
    normal_qualifier: HashMap<String, ImportSelection<'a>>,
    recovery_exact: HashMap<String, ImportSelection<'a>>,
    recovery_qualifier: HashMap<String, ImportSelection<'a>>,
}

pub(in crate::surface::reachability) struct ImportSelectionIndex<'a> {
    owners: HashMap<ImportOwner, ModuleImportSelections<'a>>,
}

impl<'a> ImportSelectionIndex<'a> {
    pub(super) fn new(
        declarations: &[&'a UseDecl],
        exact_paths: &HashMap<usize, Vec<String>>,
        valid: &[&'a UseDecl],
        invalid: &[InvalidUse<'a>],
        blocked: &BlockedImports,
    ) -> Self {
        #[cfg(test)]
        reachability_counters::record_import_selection_index_build();

        let valid_ids = valid
            .iter()
            .map(|declaration| use_decl_key(declaration))
            .collect::<HashSet<_>>();
        let invalid_ids = invalid
            .iter()
            .map(|invalid| use_decl_key(invalid.declaration))
            .collect::<HashSet<_>>();
        let mut index = Self {
            owners: HashMap::new(),
        };
        for declaration in declarations.iter().copied() {
            #[cfg(test)]
            reachability_counters::record_import_selection_source_visit();
            let declaration_key = use_decl_key(declaration);
            index.add_declaration(
                declaration,
                declaration_key,
                exact_paths,
                &valid_ids,
                &invalid_ids,
            );
        }
        index.block_exact_paths(&blocked.exact_paths);
        index.block_aliases(&blocked.aliases);
        index
    }

    fn add_declaration(
        &mut self,
        declaration: &'a UseDecl,
        declaration_key: usize,
        exact_paths: &HashMap<usize, Vec<String>>,
        valid_ids: &HashSet<usize>,
        invalid_ids: &HashSet<usize>,
    ) {
        let recovery = if valid_ids.contains(&declaration_key) {
            false
        } else if invalid_ids.contains(&declaration_key) {
            true
        } else {
            return;
        };
        let module = self.owner_mut(declaration.resolved_owner());
        let (exact, qualifier) = if recovery {
            (&mut module.recovery_exact, &mut module.recovery_qualifier)
        } else {
            (&mut module.normal_exact, &mut module.normal_qualifier)
        };
        for path in exact_paths.get(&declaration_key).into_iter().flatten() {
            #[cfg(test)]
            reachability_counters::record_import_selection_exact_entry();
            ImportSelection::add(exact, path.clone(), declaration);
        }
        if simple_import_alias_matches(declaration, &declaration.alias) {
            #[cfg(test)]
            reachability_counters::record_import_selection_qualifier_entry();
            ImportSelection::add(qualifier, declaration.alias.clone(), declaration);
        }
    }

    fn block_exact_paths(&mut self, blocked: &BlockedExactImportPaths) {
        for (owner, path) in blocked {
            let module = self.owner_mut(owner.clone());
            module
                .normal_exact
                .insert(path.clone(), ImportSelection::Blocked);
            module
                .recovery_exact
                .entry(path.clone())
                .or_insert(ImportSelection::Blocked);
        }
    }

    fn block_aliases(&mut self, blocked: &BlockedImportAliases) {
        for (owner, alias) in blocked {
            let module = self.owner_mut(owner.clone());
            module
                .normal_qualifier
                .insert(alias.clone(), ImportSelection::Blocked);
            module
                .recovery_qualifier
                .insert(alias.clone(), ImportSelection::Blocked);
        }
    }

    fn owner_mut(&mut self, owner: ImportOwner) -> &mut ModuleImportSelections<'a> {
        self.owners.entry(owner).or_default()
    }

    fn owner(
        &self,
        package: Option<&str>,
        module: Option<&str>,
    ) -> Option<&ModuleImportSelections<'a>> {
        self.owners.get(&ImportOwner {
            package: package.map(str::to_string),
            module: module.map(str::to_string),
        })
    }

    pub(in crate::surface::reachability) fn select(
        &self,
        segments: &[String],
        current_module: Option<&str>,
        current_package: Option<&str>,
        recovery: bool,
    ) -> Option<&'a UseDecl> {
        #[cfg(test)]
        reachability_counters::record_import_selection_lookup(recovery);
        let path = segments.join("::");
        let module = self.owner(current_package, current_module)?;
        let (exact, qualifier) = if recovery {
            (&module.recovery_exact, &module.recovery_qualifier)
        } else {
            (&module.normal_exact, &module.normal_qualifier)
        };
        #[cfg(test)]
        reachability_counters::record_import_selection_probe();
        if let Some(selection) = exact.get(path.as_str()) {
            return selection.declaration();
        }
        #[cfg(test)]
        reachability_counters::record_import_selection_probe();
        qualifier
            .get(path.as_str())
            .copied()
            .and_then(ImportSelection::declaration)
    }
}

pub(in crate::surface::reachability) fn blocked_exact_import_paths(
    declarations: &[&UseDecl],
    exact_paths: &HashMap<usize, Vec<String>>,
    invalid_segments_by_file: &HashMap<veln_source::SourcePath, Vec<&veln_ast::InvalidName>>,
    invalid_alias_spans: &InvalidNameSpans,
    duplicate_targets: &HashSet<usize>,
) -> BlockedExactImportPaths {
    let mut groups = HashMap::<(ImportOwner, String), (usize, bool)>::new();
    for declaration in declarations.iter().copied().filter(|declaration| {
        declaration.origin == veln_ast::UseOrigin::Source && !declaration.recovered
    }) {
        let module_path_is_valid = invalid_segments_by_file
            .get(&declaration.span.file)
            .is_none_or(|candidates| {
                invalid_segments_in_span(candidates, &declaration.span).is_empty()
            });
        let invalid_alias = declaration
            .alias_span
            .as_ref()
            .is_some_and(|span| invalid_alias_spans.contains(&span_key(span)));
        let duplicate_target = duplicate_targets.contains(&use_decl_key(declaration));
        let quarantined = !is_valid_use(
            declaration,
            module_path_is_valid,
            invalid_alias,
            duplicate_target,
        );
        for path in exact_paths
            .get(&use_decl_key(declaration))
            .into_iter()
            .flatten()
            .cloned()
        {
            let group = groups
                .entry((declaration.resolved_owner(), path))
                .or_default();
            group.0 += 1;
            group.1 |= quarantined;
        }
    }
    groups
        .into_iter()
        .filter_map(|(path, (count, quarantined))| (count != 1 || quarantined).then_some(path))
        .collect()
}

pub(in crate::surface::reachability) fn blocked_import_aliases(
    declarations: &[&UseDecl],
) -> BlockedImportAliases {
    let mut groups = HashMap::<(ImportOwner, String), (usize, bool)>::new();
    for declaration in declarations.iter().copied().filter(|declaration| {
        declaration.origin == veln_ast::UseOrigin::Source
            && !declaration.recovered
            && !has_reserved_alias(declaration)
    }) {
        let group = groups
            .entry((declaration.resolved_owner(), declaration.alias.clone()))
            .or_default();
        group.0 += 1;
        group.1 |= declaration.has_explicit_alias();
    }
    groups
        .into_iter()
        .filter_map(|(alias, (count, has_explicit))| (count > 1 && has_explicit).then_some(alias))
        .collect()
}

pub(in crate::surface::reachability) fn duplicate_import_targets(
    declarations: &[&UseDecl],
    modules: &[&SurfaceModule],
) -> (HashSet<usize>, HashMap<usize, String>) {
    let corrected = declarations
        .iter()
        .map(|declaration| declaration.corrected_target_case())
        .collect::<Vec<_>>();
    let declared = if corrected.iter().any(Option::is_some) {
        declared_module_targets(modules)
    } else {
        HashSet::new()
    };
    let mut groups = HashMap::<UseTarget, Vec<usize>>::new();
    let mut corrected_names = HashMap::new();
    for (declaration, corrected) in declarations.iter().copied().zip(corrected) {
        if declaration.origin != veln_ast::UseOrigin::Source || declaration.recovered {
            continue;
        }
        let target =
            corrected_import_target(declaration, corrected, &declared, &mut corrected_names);
        groups
            .entry(target)
            .or_default()
            .push(use_decl_key(declaration));
    }
    let duplicates = groups
        .into_values()
        .filter(|indices| indices.len() > 1)
        .flatten()
        .collect::<HashSet<_>>();
    corrected_names.retain(|index, _| duplicates.contains(index));
    (duplicates, corrected_names)
}

fn declared_module_targets<'a>(
    modules: &[&'a SurfaceModule],
) -> HashSet<(Option<&'a str>, &'a str)> {
    let mut targets = HashSet::new();
    for module in modules {
        extend_import_and_callable_targets(&mut targets, module);
        extend_type_and_data_targets(&mut targets, module);
    }
    targets
}

fn extend_import_and_callable_targets<'a>(
    targets: &mut HashSet<(Option<&'a str>, &'a str)>,
    module: &'a SurfaceModule,
) {
    extend_declared_module_targets(
        targets,
        module.uses.iter().map(|declaration| {
            (
                declaration.importing_package.as_deref(),
                declaration.module_name.as_deref(),
            )
        }),
    );
    extend_declared_module_targets(
        targets,
        module.aliases.iter().map(|declaration| {
            (
                declaration.package_name.as_deref(),
                declaration.module_name.as_deref(),
            )
        }),
    );
    extend_declared_module_targets(
        targets,
        module.effects.iter().map(|declaration| {
            (
                declaration.package_name.as_deref(),
                declaration.module_name.as_deref(),
            )
        }),
    );
    extend_declared_module_targets(
        targets,
        module.handlers.iter().map(|declaration| {
            (
                declaration.package_name.as_deref(),
                declaration.module_name.as_deref(),
            )
        }),
    );
}

fn extend_type_and_data_targets<'a>(
    targets: &mut HashSet<(Option<&'a str>, &'a str)>,
    module: &'a SurfaceModule,
) {
    extend_declared_module_targets(
        targets,
        module.types.iter().map(|declaration| {
            (
                declaration.package_name.as_deref(),
                declaration.module_name.as_deref(),
            )
        }),
    );
    extend_declared_module_targets(
        targets,
        module.schemas.iter().map(|declaration| {
            (
                declaration.package_name.as_deref(),
                declaration.module_name.as_deref(),
            )
        }),
    );
    extend_declared_module_targets(
        targets,
        module.module_values.iter().map(|declaration| {
            (
                declaration.package_name.as_deref(),
                declaration.module_name.as_deref(),
            )
        }),
    );
    extend_declared_module_targets(
        targets,
        module.functions.iter().map(|declaration| {
            (
                declaration.package_name.as_deref(),
                declaration.module_name.as_deref(),
            )
        }),
    );
}

fn extend_declared_module_targets<'a>(
    targets: &mut HashSet<(Option<&'a str>, &'a str)>,
    declarations: impl IntoIterator<Item = (Option<&'a str>, Option<&'a str>)>,
) {
    targets.extend(
        declarations
            .into_iter()
            .filter_map(|(package, name)| name.map(|name| (package, name))),
    );
}

pub(super) fn invalid_import_names<'a>(
    modules: &[&'a SurfaceModule],
) -> (
    HashMap<veln_source::SourcePath, Vec<&'a veln_ast::InvalidName>>,
    InvalidNameSpans,
) {
    let mut segments_by_file = HashMap::<_, Vec<_>>::new();
    let mut alias_spans = HashSet::new();
    for invalid in modules.iter().flat_map(|module| &module.invalid_names) {
        if invalid.class != veln_ast::NameClass::Module {
            continue;
        }
        match invalid.occurrence {
            veln_ast::NameOccurrence::PathSegment => segments_by_file
                .entry(invalid.span.file.clone())
                .or_default()
                .push(invalid),
            veln_ast::NameOccurrence::Declaration => {
                alias_spans.insert(span_key(&invalid.span));
            }
            _ => {}
        }
    }
    for segments in segments_by_file.values_mut() {
        segments.sort_by_key(|invalid| invalid.span.start.offset);
    }
    (segments_by_file, alias_spans)
}

pub(super) fn classify_use_declarations<'a>(
    declarations: &[&'a UseDecl],
    invalid_segments_by_file: &HashMap<veln_source::SourcePath, Vec<&'a veln_ast::InvalidName>>,
    invalid_alias_spans: &InvalidNameSpans,
    duplicate_targets: &HashSet<usize>,
    blocked_aliases: &BlockedImportAliases,
) -> (Vec<&'a UseDecl>, Vec<InvalidUse<'a>>) {
    let mut valid = Vec::new();
    let mut invalid = Vec::new();
    for declaration in declarations.iter().copied() {
        let module_path_segments = invalid_segments_by_file
            .get(&declaration.span.file)
            .map(|candidates| invalid_segments_in_span(candidates, &declaration.span))
            .unwrap_or_default();
        let duplicate_target = declaration.origin == veln_ast::UseOrigin::Source
            && !declaration.recovered
            && duplicate_targets.contains(&use_decl_key(declaration));
        let invalid_alias = declaration
            .alias_span
            .as_ref()
            .is_some_and(|span| invalid_alias_spans.contains(&span_key(span)));
        if is_valid_use(
            declaration,
            module_path_segments.is_empty(),
            invalid_alias,
            duplicate_target,
        ) {
            valid.push(declaration);
        } else if !module_path_segments.is_empty()
            && !blocked_aliases.contains(&(declaration.resolved_owner(), declaration.alias.clone()))
            && !duplicate_target
        {
            invalid.push(InvalidUse {
                declaration,
                module_path_segments,
            });
        }
    }
    (valid, invalid)
}

fn is_valid_use(
    declaration: &UseDecl,
    module_path_is_valid: bool,
    invalid_alias: bool,
    duplicate_target: bool,
) -> bool {
    module_path_is_valid
        && !invalid_alias
        && !declaration.recovered
        && !has_reserved_alias(declaration)
        && !duplicate_target
}

fn has_reserved_alias(declaration: &UseDecl) -> bool {
    declaration.has_explicit_alias() && declaration.alias == "prelude"
}

pub(in crate::surface::reachability) fn span_key(
    span: &SourceSpan,
) -> (veln_source::SourcePath, usize, usize) {
    (span.file.clone(), span.start.offset, span.end.offset)
}

fn invalid_segments_in_span<'a>(
    candidates: &[&'a veln_ast::InvalidName],
    span: &SourceSpan,
) -> Vec<&'a veln_ast::InvalidName> {
    let start = candidates.partition_point(|invalid| invalid.span.start.offset < span.start.offset);
    let end = candidates.partition_point(|invalid| invalid.span.start.offset <= span.end.offset);
    candidates[start..end]
        .iter()
        .copied()
        .filter(|invalid| {
            #[cfg(test)]
            reachability_counters::record_invalid_import_candidate_scan();
            span_contains(span, &invalid.span)
        })
        .collect()
}

fn corrected_import_target(
    declaration: &UseDecl,
    corrected: Option<String>,
    declared: &HashSet<(Option<&str>, &str)>,
    corrected_names: &mut HashMap<usize, String>,
) -> UseTarget {
    let mut target = declaration.resolved_target();
    if let Some(corrected) = corrected
        && declared.contains(&(target.package.as_deref(), corrected.as_str()))
    {
        target.module.clone_from(&corrected);
        corrected_names.insert(use_decl_key(declaration), corrected);
    }
    target
}
