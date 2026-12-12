use super::*;

impl TypeEnvironment {
    pub(crate) fn quarantine_module_values(&mut self, invalid: &BTreeSet<ModuleValueIdentity>) {
        crate::analysis::record_module_value_exposure_rebuild(
            self.module_values.len() + self.uses.len(),
        );
        for value in &mut self.module_values {
            value.available = value.declaration.name.as_ref().is_some_and(|name| {
                !invalid.contains(&(
                    value.declaration.package_name.clone(),
                    value.declaration.module_name.clone(),
                    name.clone(),
                ))
            });
        }
        self.rebuild_module_value_exposures();
    }

    pub(crate) fn set_module_value_availability(
        &mut self,
        identity: &ModuleValueIdentity,
        available: bool,
    ) -> BTreeSet<ModuleValueOwner> {
        let Some(ModuleValueIndex::Unique(index)) = self.module_values_by_identity.get(identity)
        else {
            return BTreeSet::new();
        };
        let value = &mut self.module_values[*index];
        if value.available == available {
            return BTreeSet::new();
        }
        value.available = available;
        crate::analysis::record_module_value_availability_update();
        if value.declaration.visibility == Visibility::Public {
            if available {
                self.public_module_value_identities.insert(identity.clone());
            } else {
                self.public_module_value_identities.remove(identity);
            }
        }
        self.bare_module_value_cache = Arc::new(std::sync::RwLock::new(HashMap::new()));
        self.module_value_import_owners
            .get(&(identity.0.clone(), identity.1.clone()))
            .cloned()
            .unwrap_or_default()
    }

    pub(super) fn rebuild_module_value_exposures(&mut self) {
        self.public_module_value_identities =
            facts::public_module_value_identities(&self.module_values);
        self.qualified_module_value_imports =
            facts::qualified_module_value_import_index(&self.uses);
        let indexes = facts::bare_module_value_indexes(
            &self.module_values,
            &self.functions,
            &self.unpublished_functions,
            &self.uses,
        );
        self.bare_module_value_exports = indexes.module_values;
        self.bare_function_exports = indexes.functions;
        self.bare_module_value_import_targets = indexes.targets_by_owner;
        self.module_value_import_owners = indexes.owners_by_target;
        self.representative_bare_module_value_imports = indexes.representative_imports;
        self.bare_module_value_cache = Arc::new(std::sync::RwLock::new(HashMap::new()));
    }

    pub(crate) fn module_value_path_in_owner(
        &self,
        segments: &[String],
        current_module: Option<&str>,
        current_package: Option<&str>,
    ) -> ModuleValueLookup<'_> {
        let Some((name, _)) = segments.split_last() else {
            return ModuleValueLookup::Missing;
        };
        if let Some(value) =
            self.same_owner_module_value(segments, name, current_module, current_package)
        {
            return value;
        }

        if segments.len() == 1 {
            return self.bare_module_value_in_owner(name, current_module, current_package);
        }

        self.qualified_module_value_in_owner(segments, name, current_module, current_package)
    }

    pub(crate) fn module_value_ambiguity_candidates(
        &self,
        segments: &[String],
        current_module: Option<&str>,
        current_package: Option<&str>,
    ) -> Vec<ModuleValueAmbiguityCandidate> {
        let Some((name, _)) = segments.split_last() else {
            return Vec::new();
        };
        if segments.len() > 1 {
            let module_path = segments[..segments.len() - 1].join("::");
            return self.qualified_module_value_ambiguity_candidates(
                ResolvedImportOwner {
                    package: current_package.map(str::to_owned),
                    module: current_module.map(str::to_owned),
                },
                module_path,
            );
        }

        let owner = (
            current_package.map(str::to_owned),
            current_module.map(str::to_owned),
        );
        self.bare_module_value_ambiguity_candidates(name, owner)
    }

    pub(super) fn qualified_module_value_ambiguity_candidates(
        &self,
        owner: ResolvedImportOwner,
        module_path: String,
    ) -> Vec<ModuleValueAmbiguityCandidate> {
        let Some(QualifiedModuleValueImportSelection::Ambiguous(imports)) = self
            .qualified_module_value_imports
            .get(&(owner, module_path))
        else {
            return Vec::new();
        };
        imports
            .iter()
            .map(|use_decl| {
                let target = use_decl.resolved_target();
                ModuleValueAmbiguityCandidate {
                    kind: ModuleValueAmbiguityCandidateKind::ImportTarget,
                    package_name: target.package,
                    module_name: target.module,
                    alias: if use_decl.alias.is_empty() {
                        use_decl.written_name.clone()
                    } else {
                        use_decl.alias.clone()
                    },
                    span: use_decl.span.clone(),
                }
            })
            .collect()
    }

    pub(super) fn bare_module_value_ambiguity_candidates(
        &self,
        name: &str,
        owner: ModuleValueOwner,
    ) -> Vec<ModuleValueAmbiguityCandidate> {
        let key = (owner.0.clone(), owner.1.clone(), name.to_owned());
        let Some(exposure) = self.materialize_bare_module_value_exposure(&key) else {
            return Vec::new();
        };
        let mut candidates = Vec::new();
        let module_values = exposure.active.into_iter().map(|identity| {
            (
                (identity.0, identity.1),
                ModuleValueAmbiguityCandidateKind::ModuleValue,
            )
        });
        let functions = exposure
            .function_candidates
            .into_iter()
            .map(|target| (target, ModuleValueAmbiguityCandidateKind::Function));
        for (target, kind) in module_values.chain(functions) {
            if let Some(candidate) = self.bare_ambiguity_candidate(&owner, target, kind) {
                candidates.push(candidate);
            }
        }
        candidates.sort_by(|left, right| {
            (
                &left.package_name,
                &left.module_name,
                left.kind,
                &left.alias,
                left.span.start.offset,
            )
                .cmp(&(
                    &right.package_name,
                    &right.module_name,
                    right.kind,
                    &right.alias,
                    right.span.start.offset,
                ))
        });
        candidates
    }

    pub(super) fn bare_ambiguity_candidate(
        &self,
        owner: &ModuleValueOwner,
        target: ModuleValueTarget,
        kind: ModuleValueAmbiguityCandidateKind,
    ) -> Option<ModuleValueAmbiguityCandidate> {
        let use_decl = self.ambiguity_import_for_target(owner, &target)?;
        Some(ModuleValueAmbiguityCandidate {
            kind,
            package_name: target.0,
            module_name: target.1.unwrap_or_default(),
            alias: use_decl.alias.clone(),
            span: use_decl.span.clone(),
        })
    }

    pub(super) fn ambiguity_import_for_target(
        &self,
        owner: &ModuleValueOwner,
        target: &ModuleValueTarget,
    ) -> Option<&UseDecl> {
        record_module_value_ambiguity_candidate_provenance_visit();
        self.representative_bare_module_value_imports
            .get(&(owner.clone(), target.clone()))
    }

    pub(crate) fn module_value_dependency_in_owner(
        &self,
        segments: &[String],
        current_module: Option<&str>,
        current_package: Option<&str>,
    ) -> Option<ModuleValueDependency> {
        if let [name] = segments
            && self
                .same_owner_module_value(segments, name, current_module, current_package)
                .is_none()
            && !self.functions_named(name).any(|function| {
                function.module_name.as_deref() == current_module
                    && function.package_name.as_deref() == current_package
            })
        {
            let owner = (
                current_package.map(str::to_owned),
                current_module.map(str::to_owned),
            );
            if self.bare_module_value_import_targets.contains_key(&owner) {
                return Some(ModuleValueDependency::BareExposure((
                    owner.0,
                    owner.1,
                    name.clone(),
                )));
            }
        }
        self.module_value_dependency_identity_in_owner(segments, current_module, current_package)
            .map(ModuleValueDependency::Identity)
    }

    pub(crate) fn module_value_candidates_for_bare_exposure(
        &self,
        key: &BareModuleValueExposureIdentity,
    ) -> BTreeSet<ModuleValueIdentity> {
        // Include unavailable and ambiguous candidates: either transition can
        // change the declaration selected by the logical exposure.
        self.materialize_bare_module_value_exposure(key)
            .map(|exposure| exposure.candidates)
            .unwrap_or_default()
    }

    pub(crate) fn module_value_dependency_identity_in_owner(
        &self,
        segments: &[String],
        current_module: Option<&str>,
        current_package: Option<&str>,
    ) -> Option<ModuleValueIdentity> {
        let (name, _) = segments.split_last()?;
        if self.same_module_value_path_matches_in_owner(segments, current_module, current_package) {
            let identity = (
                current_package.map(str::to_owned),
                current_module.map(str::to_owned),
                name.clone(),
            );
            match self.module_values_by_identity.get(&identity) {
                Some(ModuleValueIndex::Unique(_)) => return Some(identity),
                Some(ModuleValueIndex::Collision) => return None,
                None => {}
            }
        }
        if segments.len() == 1 {
            return self.bare_module_value_dependency_identity(
                name,
                current_module,
                current_package,
            );
        }

        self.qualified_module_value_dependency_identity(
            segments,
            name,
            current_module,
            current_package,
        )
    }

    pub(super) fn bare_module_value_dependency_identity(
        &self,
        name: &str,
        current_module: Option<&str>,
        current_package: Option<&str>,
    ) -> Option<ModuleValueIdentity> {
        if self.functions_named(name).any(|function| {
            function.module_name.as_deref() == current_module
                && function.package_name.as_deref() == current_package
        }) {
            return None;
        }
        let key = (
            current_package.map(str::to_owned),
            current_module.map(str::to_owned),
            name.to_owned(),
        );
        let exposure = self.materialize_bare_module_value_exposure(&key)?;
        if !exposure.function_candidates.is_empty() {
            return None;
        }
        let identity = if exposure.active.len() == 1 {
            exposure.active.into_iter().next()
        } else if exposure.active.is_empty() && exposure.candidates.len() == 1 {
            exposure.candidates.into_iter().next()
        } else {
            None
        };
        identity.filter(|identity| {
            matches!(
                self.module_values_by_identity.get(identity),
                Some(ModuleValueIndex::Unique(_))
            )
        })
    }

    pub(super) fn qualified_module_value_dependency_identity(
        &self,
        segments: &[String],
        name: &str,
        current_module: Option<&str>,
        current_package: Option<&str>,
    ) -> Option<ModuleValueIdentity> {
        let module_path = segments[..segments.len() - 1].join("::");
        let owner = veln_ast::ResolvedImportOwner {
            package: current_package.map(str::to_owned),
            module: current_module.map(str::to_owned),
        };
        let key = (owner, module_path);
        if self.blocked_exact_module_value_imports.contains(&key)
            && !self.exact_module_value_imports.contains(&key)
        {
            return None;
        }
        let QualifiedModuleValueImportSelection::Unique(use_decl) =
            self.qualified_module_value_imports.get(&key)?
        else {
            return None;
        };
        let identity = (
            use_decl.resolved_target().package,
            Some(use_decl.name.clone()),
            name.to_owned(),
        );
        let ModuleValueIndex::Unique(index) = self.module_values_by_identity.get(&identity)? else {
            return None;
        };
        let value = &self.module_values[*index];
        (value.declaration.visibility == Visibility::Public
            || self.companion_private_module_value_access_allowed(
                use_decl,
                current_module,
                current_package,
            ))
        .then_some(identity)
    }

    pub(super) fn same_owner_module_value<'a>(
        &'a self,
        segments: &[String],
        name: &str,
        current_module: Option<&str>,
        current_package: Option<&str>,
    ) -> Option<ModuleValueLookup<'a>> {
        self.same_module_value_path_matches_in_owner(segments, current_module, current_package)
            .then(|| {
                self.module_values_by_identity.get(&(
                    current_package.map(str::to_owned),
                    current_module.map(str::to_owned),
                    name.to_owned(),
                ))
            })
            .flatten()
            .map(|index| self.module_value_at_index(*index))
    }

    pub(super) fn bare_module_value_in_owner(
        &self,
        name: &str,
        current_module: Option<&str>,
        current_package: Option<&str>,
    ) -> ModuleValueLookup<'_> {
        if self.functions_named(name).any(|function| {
            function.module_name.as_deref() == current_module
                && function.package_name.as_deref() == current_package
        }) {
            return ModuleValueLookup::Missing;
        }
        let key = (
            current_package.map(str::to_owned),
            current_module.map(str::to_owned),
            name.to_owned(),
        );
        record_bare_module_value_cache_probe();
        let cached_selection = {
            let cache = self
                .bare_module_value_cache
                .read()
                .expect("bare module value cache read");
            cache.get(&key).map(Self::select_bare_module_value_exposure)
        };
        let selection = if let Some(selection) = cached_selection {
            selection
        } else {
            let Some(exposure) = self.materialize_bare_module_value_exposure(&key) else {
                record_bare_module_value_result_selection();
                return ModuleValueLookup::Missing;
            };
            let selection = Self::select_bare_module_value_exposure(&exposure);
            record_bare_module_value_cache_entry();
            self.bare_module_value_cache
                .write()
                .expect("bare module value cache write")
                .insert(key, exposure);
            selection
        };
        record_bare_module_value_result_selection();
        match selection {
            BareModuleValueSelection::Missing => ModuleValueLookup::Missing,
            BareModuleValueSelection::Ambiguous => ModuleValueLookup::Ambiguous,
            BareModuleValueSelection::Available(identity) => self
                .module_values_by_identity
                .get(&identity)
                .map_or(ModuleValueLookup::Missing, |index| {
                    self.module_value_at_index(*index)
                }),
        }
    }

    pub(super) fn select_bare_module_value_exposure(
        exposure: &BareModuleValueExposure,
    ) -> BareModuleValueSelection {
        if exposure.active.len() > 1
            || (!exposure.function_candidates.is_empty() && !exposure.active.is_empty())
        {
            BareModuleValueSelection::Ambiguous
        } else if let Some(identity) = exposure.active.first() {
            BareModuleValueSelection::Available(identity.clone())
        } else {
            BareModuleValueSelection::Missing
        }
    }

    pub(super) fn materialize_bare_module_value_exposure(
        &self,
        key: &BareModuleValueKey,
    ) -> Option<BareModuleValueExposure> {
        let owner = (key.0.clone(), key.1.clone());
        let targets = self.bare_module_value_import_targets.get(&owner)?;
        let mut exposure = BareModuleValueExposure {
            candidates: BTreeSet::new(),
            active: BTreeSet::new(),
            function_candidates: BTreeSet::new(),
        };
        record_bare_module_value_selection();
        if let Some(exports) = self.bare_module_value_exports.get(&key.2) {
            if exports.len() <= targets.len() {
                for (target, identity) in exports {
                    record_bare_module_value_candidate_target_check();
                    if targets.contains(target) {
                        self.add_bare_module_value_candidate(&mut exposure, identity);
                    }
                }
            } else {
                for target in targets {
                    record_bare_module_value_candidate_target_check();
                    if let Some(identity) = exports.get(target) {
                        self.add_bare_module_value_candidate(&mut exposure, identity);
                    }
                }
            }
        }
        exposure.function_candidates = self.bare_function_candidates(&key.2, targets);
        (!exposure.candidates.is_empty()).then_some(exposure)
    }

    fn bare_function_candidates(
        &self,
        name: &str,
        targets: &BTreeSet<ModuleValueTarget>,
    ) -> BTreeSet<ModuleValueTarget> {
        let mut candidates = BTreeSet::new();
        if let Some(exports) = self.bare_function_exports.get(name) {
            if exports.len() <= targets.len() {
                for target in exports {
                    record_bare_module_value_candidate_target_check();
                    if targets.contains(target) {
                        candidates.insert(target.clone());
                    }
                }
            } else {
                for target in targets {
                    record_bare_module_value_candidate_target_check();
                    if exports.contains(target) {
                        candidates.insert(target.clone());
                    }
                }
            }
        }
        candidates
    }

    pub(super) fn add_bare_module_value_candidate(
        &self,
        exposure: &mut BareModuleValueExposure,
        identity: &ModuleValueIdentity,
    ) {
        record_bare_module_value_materialized_exposure();
        exposure.candidates.insert(identity.clone());
        if self.public_module_value_identities.contains(identity) {
            exposure.active.insert(identity.clone());
        }
    }

    pub(super) fn qualified_module_value_in_owner(
        &self,
        segments: &[String],
        name: &str,
        current_module: Option<&str>,
        current_package: Option<&str>,
    ) -> ModuleValueLookup<'_> {
        let module_path = segments[..segments.len() - 1].join("::");
        let owner = veln_ast::ResolvedImportOwner {
            package: current_package.map(str::to_string),
            module: current_module.map(str::to_string),
        };
        let key = (owner, module_path);
        record_qualified_module_value_selection_work();
        let exact_path_is_blocked = self.blocked_exact_module_value_imports.contains(&key);
        record_qualified_module_value_selection_work();
        let selection = self.qualified_module_value_imports.get(&key);
        if exact_path_is_blocked && !self.exact_module_value_imports.contains(&key) {
            return ModuleValueLookup::Missing;
        }
        // A blocked exact path with selectable package-distinct exact targets remains
        // ambiguous. Without one, return above instead of using an implicit or local
        // fallback.
        let Some(selection) = selection else {
            return ModuleValueLookup::Missing;
        };
        let use_decl = match selection {
            QualifiedModuleValueImportSelection::Unique(use_decl) => use_decl,
            QualifiedModuleValueImportSelection::Ambiguous(_) => {
                return ModuleValueLookup::Ambiguous;
            }
        };
        record_qualified_module_value_selection_work();
        let Some(index) = self.visible_module_value_index_for_use(
            use_decl,
            name,
            current_module,
            current_package,
        ) else {
            return ModuleValueLookup::Missing;
        };
        self.module_value_at_index(index)
    }

    pub(super) fn visible_module_value_index_for_use(
        &self,
        use_decl: &UseDecl,
        name: &str,
        current_module: Option<&str>,
        current_package: Option<&str>,
    ) -> Option<ModuleValueIndex> {
        let identity = (
            use_decl.resolved_target().package,
            Some(use_decl.name.clone()),
            name.to_owned(),
        );
        let index = *self.module_values_by_identity.get(&identity)?;
        let private_access = self.companion_private_module_value_access_allowed(
            use_decl,
            current_module,
            current_package,
        );
        record_qualified_module_value_visibility_work();
        let available = match index {
            ModuleValueIndex::Unique(index) => self.module_values[index].available,
            ModuleValueIndex::Collision => false,
        };
        let visible = available
            && (self.public_module_value_identities.contains(&identity) || private_access);
        visible.then_some(index)
    }

    pub(super) fn module_value_at_index(&self, index: ModuleValueIndex) -> ModuleValueLookup<'_> {
        match index {
            ModuleValueIndex::Unique(index) => {
                let value = &self.module_values[index];
                if value.available {
                    match PublishedModuleValueSignature::try_from(value) {
                        Ok(value) => ModuleValueLookup::Available(value),
                        Err(value) => ModuleValueLookup::Recovery(value),
                    }
                } else {
                    ModuleValueLookup::Unavailable
                }
            }
            ModuleValueIndex::Collision => ModuleValueLookup::Unavailable,
        }
    }

    pub(super) fn companion_private_module_value_access_allowed(
        &self,
        use_decl: &UseDecl,
        current_module: Option<&str>,
        current_package: Option<&str>,
    ) -> bool {
        let current_owner = ResolvedImportOwner {
            package: current_package.map(str::to_owned),
            module: current_module.map(str::to_owned),
        };
        let resolved_target = use_decl.resolved_target();
        let imported_target = ResolvedImportOwner {
            package: resolved_target.package,
            module: Some(resolved_target.module),
        };
        self.companion_module_value_access_targets
            .get(&current_owner)
            .is_some_and(|allowed_target| allowed_target == &imported_target)
    }

    pub(crate) fn resolves_available_module_value_alias_target(
        &self,
        segments: &[String],
        current_module: Option<&str>,
        current_package: Option<&str>,
    ) -> bool {
        matches!(
            self.module_value_path_in_owner(segments, current_module, current_package),
            ModuleValueLookup::Available(_)
        )
    }

    pub(crate) fn same_module_value_path_matches_in_owner(
        &self,
        segments: &[String],
        current_module: Option<&str>,
        current_package: Option<&str>,
    ) -> bool {
        let Some((_, qualifier)) = segments.split_last() else {
            return false;
        };
        if qualifier.is_empty() {
            return true;
        }
        let Some(module) = current_module else {
            return false;
        };
        let qualifier = qualifier.join("::");
        record_qualified_module_value_same_owner_work();
        let key = (
            veln_ast::ResolvedImportOwner {
                package: current_package.map(str::to_string),
                module: current_module.map(str::to_string),
            },
            qualifier.clone(),
        );
        if self.blocked_exact_module_value_imports.contains(&key)
            || self.exact_module_value_imports.contains(&key)
        {
            return false;
        }
        qualifier == module
            || (!qualifier.contains("::") && module.rsplit("::").next() == Some(qualifier.as_str()))
    }
}
