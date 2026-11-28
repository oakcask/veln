impl SymbolIndex {
    fn types_named<'a>(&'a self, name: &str) -> impl Iterator<Item = &'a TypeSymbol> {
        self.type_indices_by_name
            .get(name)
            .into_iter()
            .flatten()
            .map(|index| {
                #[cfg(test)]
                record_type_namespace_candidate_visit();
                &self.types[*index]
            })
    }

    fn type_aliases_named<'a>(
        &'a self,
        name: &str,
    ) -> impl Iterator<Item = &'a TypeAliasSymbol> {
        self.type_alias_indices_by_name
            .get(name)
            .into_iter()
            .flatten()
            .map(|index| {
                #[cfg(test)]
                record_type_namespace_candidate_visit();
                &self.type_aliases[*index]
            })
    }

    fn package_type_aliases_named<'a>(
        &'a self,
        name: &str,
    ) -> impl Iterator<Item = &'a TypeAliasSymbol> {
        self.package_type_alias_indices_by_name
            .get(name)
            .into_iter()
            .flatten()
            .map(|index| {
                #[cfg(test)]
                record_type_namespace_candidate_visit();
                &self.type_aliases[*index]
            })
    }

    fn workspace_types_in_module<'a>(
        &'a self,
        module: &str,
        name: &str,
    ) -> impl Iterator<Item = &'a TypeSymbol> {
        self.workspace_type_indices_by_module_and_name
            .get(&(module.to_string(), name.to_string()))
            .into_iter()
            .flatten()
            .map(|index| {
                #[cfg(test)]
                record_type_namespace_candidate_visit();
                &self.types[*index]
            })
    }

    fn workspace_type_aliases_in_module<'a>(
        &'a self,
        module: &str,
        name: &str,
    ) -> impl Iterator<Item = &'a TypeAliasSymbol> {
        self.workspace_type_alias_indices_by_module_and_name
            .get(&(module.to_string(), name.to_string()))
            .into_iter()
            .flatten()
            .map(|index| {
                #[cfg(test)]
                record_type_namespace_candidate_visit();
                &self.type_aliases[*index]
            })
    }

    fn package_type_aliases_in_module<'a>(
        &'a self,
        module: &str,
        name: &str,
    ) -> impl Iterator<Item = &'a TypeAliasSymbol> {
        self.package_type_alias_indices_by_module_and_name
            .get(&(module.to_string(), name.to_string()))
            .into_iter()
            .flatten()
            .map(|index| {
                #[cfg(test)]
                record_type_namespace_candidate_visit();
                &self.type_aliases[*index]
            })
    }

    fn workspace_type_alias_for_reference(
        &self,
        file: &IndexedFile,
        tokens: &[Token],
        token_index: usize,
        name: &str,
    ) -> Option<TypeAliasSymbol> {
        let Some(qualifier) = qualifier_for_token(tokens, token_index) else {
            return self.workspace_type_alias_for_bare_reference(file, name);
        };
        self.workspace_type_alias_for_qualified_reference(file, &qualifier, name)
    }

    fn workspace_type_alias_for_bare_reference(
        &self,
        file: &IndexedFile,
        name: &str,
    ) -> Option<TypeAliasSymbol> {
        if let Some(local) = self.first_local_type_namespace_for_bare_reference(file, name) {
            return match local {
                TypeConflictCandidate::Type(_) => None,
                TypeConflictCandidate::Alias(symbol) if symbol.package.is_none() => Some(symbol),
                TypeConflictCandidate::Alias(_) => None,
            };
        }
        if file.uses.iter().any(|module| {
            self.workspace_types_in_module(module, name)
                .any(|symbol| visible_imported_type_for_bare_reference(file, symbol, name))
        }) || self.types_named(name).any(|symbol| {
            symbol.package.is_some()
                && visible_imported_type_for_bare_reference(file, symbol, name)
        }) {
            return None;
        }
        let workspace_aliases = file.uses.iter().flat_map(|module| {
            self.workspace_type_aliases_in_module(module, name)
        });
        let package_aliases = self.package_type_aliases_named(name).filter(|symbol| {
            visible_imported_type_alias_for_bare_reference(file, symbol, name)
        });
        unique_workspace_type_alias(workspace_aliases.chain(package_aliases))
    }

    fn workspace_type_alias_for_qualified_reference(
        &self,
        file: &IndexedFile,
        qualifier: &str,
        name: &str,
    ) -> Option<TypeAliasSymbol> {
        let qualified_modules = self.qualified_module_candidates(file, qualifier);
        let unique_qualified_modules = qualified_modules
            .iter()
            .map(|identity| identity.module.as_str())
            .collect::<BTreeSet<_>>();
        if unique_qualified_modules.iter().any(|module| {
            self.workspace_types_in_module(module, name)
                .any(|symbol| {
                    visible_type_for_qualified_reference(
                        file,
                        symbol,
                        &qualified_modules,
                        name,
                    )
                })
        }) || self.types_named(name).any(|symbol| {
            symbol.package.is_some()
                && visible_type_for_qualified_reference(file, symbol, &qualified_modules, name)
        }) {
            return None;
        }
        let candidates = unique_qualified_modules.into_iter().flat_map(|module| {
            let workspace_aliases = self.workspace_type_aliases_in_module(module, name).filter(
                |symbol| {
                    visible_type_alias_for_qualified_reference(
                        file,
                        symbol,
                        &qualified_modules,
                        name,
                    )
                },
            );
            let package_aliases = self.package_type_aliases_in_module(module, name).filter(
                |symbol| {
                    visible_type_alias_for_qualified_reference(
                        file,
                        symbol,
                        &qualified_modules,
                        name,
                    )
                },
            );
            workspace_aliases.chain(package_aliases)
        });
        unique_workspace_type_alias(candidates)
    }

    fn schema_alias_selection_blocks_schema_fallback(
        &self,
        file: &IndexedFile,
        tokens: &[Token],
        token_index: usize,
        name: &str,
    ) -> bool {
        let Some(qualifier) = qualifier_for_token(tokens, token_index) else {
            let key = (file.module.clone(), name.to_string());
            #[cfg(test)]
            record_schema_operation_blocker_lookup();
            if self
                .bare_schema_alias_index
                .workspace_alias_declarations
                .contains(&key)
            {
                return true;
            }
            if self.bare_schema_alias_index.workspace_schemas.contains(&key) {
                return false;
            }
            #[cfg(test)]
            record_schema_operation_prelude_lookup();
            return self
                .bare_schema_alias_index
                .standard_prelude_alias_declarations
                .contains(name);
        };
        match self.schema_alias_qualified_workspace_module(file, &qualifier) {
            QualifiedWorkspaceModule::Workspace(module) => {
                self.bare_schema_alias_index
                    .workspace_alias_declarations
                    .contains(&(module, name.to_string()))
            }
            QualifiedWorkspaceModule::External | QualifiedWorkspaceModule::Unresolved => {
                self.schema_alias_module_imports
                    .get(&file.module)
                    .is_some_and(|imports| {
                        imports.raw_external_route_matches_any(&qualifier, |module, package| {
                            self.schema_operation_lookup_index
                                .package_alias_declarations
                                .contains(&(
                                    package.to_string(),
                                    module.to_string(),
                                    name.to_string(),
                                ))
                        })
                    })
            }
            QualifiedWorkspaceModule::Ambiguous => true,
        }
    }

    fn visible_schema_alias_for_bare_reference(
        &self,
        file: &IndexedFile,
        name: &str,
    ) -> Option<NeutralSymbol> {
        let key = (file.module.clone(), name.to_string());
        #[cfg(test)]
        record_schema_operation_blocker_lookup();
        if let Some(alias) = self.bare_schema_alias_index.workspace_aliases.get(&key) {
            return Some(alias.clone());
        }
        // The standard-library prelude is a fallback. A same-named workspace
        // schema must remain visible instead of being replaced by the prelude alias.
        if self.bare_schema_alias_index.workspace_schemas.contains(&key) {
            return None;
        }
        if self
            .bare_schema_alias_index
            .workspace_alias_declarations
            .contains(&key)
        {
            return None;
        }
        #[cfg(test)]
        record_schema_operation_prelude_lookup();
        let candidates = self
            .bare_schema_alias_index
            .standard_prelude_aliases
            .get(name)?;
        let [alias] = candidates.as_slice() else {
            return None;
        };
        Some(alias.clone())
    }

    fn visible_schema_alias_for_qualified_reference(
        &self,
        file: &IndexedFile,
        qualifier: &str,
        name: &str,
    ) -> Option<NeutralSymbol> {
        let qualification = self.schema_alias_qualified_workspace_module(file, qualifier);
        #[cfg(test)]
        record_schema_operation_qualified_target_lookup();
        let candidates = match qualification {
            QualifiedWorkspaceModule::External => {
                let (module, package) = self
                    .schema_alias_module_imports
                    .get(&file.module)?
                    .valid_external_route(qualifier)?;
                self.schema_operation_lookup_index.aliases.packages.get(&(
                    package,
                    module,
                    name.to_string(),
                ))?
            }
            QualifiedWorkspaceModule::Unresolved if qualifier == "prelude" => self
                .bare_schema_alias_index
                .standard_prelude_aliases
                .get(name)?,
            QualifiedWorkspaceModule::Workspace(module) => self
                .schema_operation_lookup_index
                .aliases
                .workspace
                .get(&(module, name.to_string()))?,
            QualifiedWorkspaceModule::Ambiguous | QualifiedWorkspaceModule::Unresolved => {
                return None;
            }
        };
        let [candidate] = candidates.as_slice() else {
            return None;
        };
        #[cfg(test)]
        record_schema_operation_qualified_candidate_visit();
        Some(candidate.clone())
    }

    fn schema_alias_qualified_workspace_module(
        &self,
        file: &IndexedFile,
        qualifier: &str,
    ) -> QualifiedWorkspaceModule {
        schema_qualified_workspace_module(file, qualifier, &self.schema_alias_module_imports)
    }

    fn visible_schema_for_bare_reference(
        &self,
        file: &IndexedFile,
        name: &str,
    ) -> Option<NeutralSymbol> {
        self.schemas.iter().find(|symbol| {
            symbol.name == name && symbol.module == file.module && symbol.package.is_none()
        }).cloned()
    }

    fn visible_external_schema_for_qualified_reference(
        &self,
        file: &IndexedFile,
        qualifier: &str,
        name: &str,
    ) -> Option<NeutralSymbol> {
        let (module, package) = self
            .schema_alias_module_imports
            .get(&file.module)?
            .valid_external_route(qualifier)?;
        #[cfg(test)]
        record_schema_operation_qualified_target_lookup();
        let candidates = self.schema_operation_lookup_index.schemas.packages.get(&(
            package,
            module,
            name.to_string(),
        ))?;
        #[cfg(test)]
        for _ in candidates {
            record_schema_operation_qualified_candidate_visit();
        }
        if let [candidate] = candidates.as_slice() {
            return Some(candidate.clone());
        }
        candidates
            .iter()
            .find(|symbol| symbol.package_origin == Some(PackageOrigin::StandardLibrary))
            .cloned()
    }

    fn visible_type_alias_for_reference(
        &self,
        file: &IndexedFile,
        tokens: &[Token],
        token_index: usize,
        name: &str,
    ) -> Option<TypeAliasSymbol> {
        if is_field_name(tokens, token_index) {
            return None;
        }
        if let Some(qualifier) = qualifier_for_token(tokens, token_index) {
            self.visible_type_alias_for_qualified_reference(file, &qualifier, name)
        } else {
            self.visible_type_alias_for_bare_reference(file, name)
        }
    }

    fn type_namespace_symbol_for_reference(
        &self,
        file: &IndexedFile,
        tokens: &[Token],
        token_index: usize,
        name: &str,
    ) -> Option<Symbol> {
        if is_field_name(tokens, token_index) {
            return None;
        }
        let mut types = self.visible_types_for_reference(file, tokens, token_index, name);
        match types.len() {
            1 => types.pop().map(Symbol::Type),
            0 => self
                .visible_type_alias_for_reference(file, tokens, token_index, name)
                .filter(|symbol| {
                    matches!(
                        symbol.package_origin,
                        Some(PackageOrigin::DirectDependency | PackageOrigin::StandardLibrary)
                    )
                })
                .map(Symbol::TypeAlias),
            _ => None,
        }
    }

    fn visible_types_for_reference(
        &self,
        file: &IndexedFile,
        tokens: &[Token],
        token_index: usize,
        name: &str,
    ) -> Vec<TypeSymbol> {
        if let Some(qualifier) = qualifier_for_token(tokens, token_index) {
            return self.visible_types_for_qualified_reference(file, &qualifier, name);
        }
        self.visible_types_for_bare_reference(file, name)
    }

    fn visible_type_conflict_for_reference(
        &self,
        file: &IndexedFile,
        tokens: &[Token],
        token_index: usize,
        name: &str,
    ) -> Option<TypeConflictCandidate> {
        if let Some(qualifier) = qualifier_for_token(tokens, token_index) {
            return self.first_visible_type_namespace_for_qualified_reference(file, &qualifier, name);
        }
        self.first_visible_type_namespace_for_bare_reference(file, name)
    }

    fn local_type_namespace_conflict(
        &self,
        module: &str,
        name: &str,
    ) -> Option<TypeConflictCandidate> {
        self.types_named(name)
            .find(|symbol| symbol.name == name && symbol.module == module && symbol.package.is_none())
            .cloned()
            .map(TypeConflictCandidate::Type)
            .or_else(|| {
                self.type_aliases_named(name)
                    .find(|symbol| {
                        symbol.name == name && symbol.module == module && symbol.package.is_none()
                    })
                    .cloned()
                    .map(TypeConflictCandidate::Alias)
            })
    }

    fn first_visible_type_namespace_for_bare_reference(
        &self,
        file: &IndexedFile,
        name: &str,
    ) -> Option<TypeConflictCandidate> {
        self.first_local_type_namespace_for_bare_reference(file, name)
            .or_else(|| {
                self.types_named(name)
                    .find(|symbol| visible_imported_type_for_bare_reference(file, symbol, name))
                    .cloned()
                    .map(TypeConflictCandidate::Type)
            })
            .or_else(|| {
                self.type_aliases_named(name)
                    .find(|symbol| visible_imported_type_alias_for_bare_reference(file, symbol, name))
                    .cloned()
                    .map(TypeConflictCandidate::Alias)
            })
    }

    fn first_local_type_namespace_for_bare_reference(
        &self,
        file: &IndexedFile,
        name: &str,
    ) -> Option<TypeConflictCandidate> {
        self.workspace_types_in_module(&file.module, name)
            .next()
            .cloned()
            .map(TypeConflictCandidate::Type)
            .or_else(|| {
                self.workspace_type_aliases_in_module(&file.module, name)
                    .next()
                    .cloned()
                    .map(TypeConflictCandidate::Alias)
            })
    }

    fn first_visible_type_namespace_for_qualified_reference(
        &self,
        file: &IndexedFile,
        qualifier: &str,
        name: &str,
    ) -> Option<TypeConflictCandidate> {
        let qualified_modules = self.qualified_module_candidates(file, qualifier);
        self.types_named(name)
            .find(|symbol| {
                visible_type_for_qualified_reference(file, symbol, &qualified_modules, name)
            })
            .cloned()
            .map(TypeConflictCandidate::Type)
            .or_else(|| {
                self.type_aliases_named(name)
                    .find(|symbol| {
                        visible_type_alias_for_qualified_reference(
                            file,
                            symbol,
                            &qualified_modules,
                            name,
                        )
                    })
                    .cloned()
                    .map(TypeConflictCandidate::Alias)
            })
    }

    fn visible_type_for_bare_reference(
        &self,
        file: &IndexedFile,
        name: &str,
    ) -> Option<TypeSymbol> {
        let mut candidates = self.visible_types_for_bare_reference(file, name);
        let candidate = candidates.pop()?;
        candidates.is_empty().then_some(candidate)
    }

    fn visible_types_for_bare_reference(
        &self,
        file: &IndexedFile,
        name: &str,
    ) -> Vec<TypeSymbol> {
        if let Some(symbol) = self.first_local_type_for_bare_reference(file, name) {
            return vec![symbol.clone()];
        }

        self.types_named(name)
            .filter(|symbol| visible_imported_type_for_bare_reference(file, symbol, name))
            .cloned()
            .collect()
    }

    fn visible_type_alias_for_bare_reference(
        &self,
        file: &IndexedFile,
        name: &str,
    ) -> Option<TypeAliasSymbol> {
        let mut candidates = self.type_aliases_named(name).filter(|symbol| {
            visible_imported_type_alias_for_bare_reference(file, symbol, name)
        });
        let candidate = candidates.next()?;
        candidates.next().is_none().then(|| candidate.clone())
    }

    fn first_local_type_for_bare_reference(
        &self,
        file: &IndexedFile,
        name: &str,
    ) -> Option<&TypeSymbol> {
        self.types_named(name).find(|symbol| {
            symbol.name == name && symbol.module == file.module && symbol.package.is_none()
        })
    }

    fn visible_type_for_qualified_reference(
        &self,
        file: &IndexedFile,
        qualifier: &str,
        name: &str,
    ) -> Option<TypeSymbol> {
        let mut candidates = self.visible_types_for_qualified_reference(file, qualifier, name);
        let candidate = candidates.pop()?;
        candidates.is_empty().then_some(candidate)
    }

    fn visible_types_for_qualified_reference(
        &self,
        file: &IndexedFile,
        qualifier: &str,
        name: &str,
    ) -> Vec<TypeSymbol> {
        let qualified_modules = self.qualified_module_candidates(file, qualifier);
        self.types_named(name)
            .filter(|symbol| {
                visible_type_for_qualified_reference(file, symbol, &qualified_modules, name)
            })
            .map(|symbol| {
                record_explicit_import_alias_member_identity_bytes(
                    symbol.module.len() + symbol.package.as_ref().map_or(0, String::len),
                );
                symbol.clone()
            })
            .collect()
    }

    fn visible_type_alias_for_qualified_reference(
        &self,
        file: &IndexedFile,
        qualifier: &str,
        name: &str,
    ) -> Option<TypeAliasSymbol> {
        let qualified_modules = self.qualified_module_candidates(file, qualifier);
        let mut candidates = self.type_aliases_named(name).filter(|symbol| {
            visible_type_alias_for_qualified_reference(file, symbol, &qualified_modules, name)
        });
        let candidate = candidates.next()?;
        candidates.next().is_none().then(|| {
            record_explicit_import_alias_member_identity_bytes(
                candidate.module.len() + candidate.package.as_ref().map_or(0, String::len),
            );
            candidate.clone()
        })
    }

    fn type_for_constructor_qualifier_token(
        &self,
        file: &IndexedFile,
        tokens: &[Token],
        token_index: usize,
        name: &str,
    ) -> Option<TypeSymbol> {
        let constructor_index = next_path_segment_index(tokens, token_index)?;
        let qualifier = qualifier_for_token(tokens, token_index)
            .map(|prefix| format!("{prefix}::{name}"))
            .unwrap_or_else(|| name.to_string());
        let constructor =
            self.constructor_for_qualified_call(file, &qualifier, &tokens[constructor_index].text)?;
        self.types
            .iter()
            .find(|symbol| {
                symbol.module == constructor.module
                    && symbol.name == constructor.type_name
                    && symbol.package == constructor.package
            })
            .map(|symbol| {
                record_explicit_import_alias_member_identity_bytes(
                    symbol.module.len() + symbol.package.as_ref().map_or(0, String::len),
                );
                symbol.clone()
            })
    }

    fn symbol_for_bare_call(
        &self,
        file: &IndexedFile,
        tokens: &[Token],
        token_index: usize,
        name: &str,
        prepared_scopes: Option<&[FunctionScope]>,
    ) -> Option<Symbol> {
        if let Some(symbol) = self.constructor_for_bare_call(file, name) {
            return Some(Symbol::Constructor(symbol));
        }
        if let Some(symbol) = self.functions.iter().find(|symbol| {
            valid_function_navigation_symbol(symbol)
                && symbol.name == name
                && symbol.module == file.module
                && symbol.package.is_none()
        }) {
            return Some(Symbol::Function(symbol.clone()));
        }
        if prepared_scopes.map_or_else(
            || local_binding_shadows_call_target(tokens, token_index, name),
            |scopes| local_binding_shadows_call_target_in_scopes(scopes, tokens, token_index, name),
        )
            || self.has_visible_non_prelude_imported_function(file, name)
            || self.has_visible_non_prelude_imported_constructor(file, name)
        {
            return None;
        }
        self.functions
            .iter()
            .find(|symbol| {
                valid_function_navigation_symbol(symbol)
                    && symbol.name == name
                    && symbol.standard_prelude
            })
            .cloned()
            .map(Symbol::Function)
    }

    fn symbol_for_qualified_call(
        &self,
        file: &IndexedFile,
        qualifier: &str,
        name: &str,
    ) -> Option<Symbol> {
        if let Some(symbol) = self.constructor_for_qualified_call(file, qualifier, name) {
            return Some(Symbol::Constructor(symbol));
        }
        self.function_for_qualified_call(file, qualifier, name)
            .map(Symbol::Function)
    }

    fn function_for_qualified_call(
        &self,
        file: &IndexedFile,
        qualifier: &str,
        name: &str,
    ) -> Option<FunctionSymbol> {
        self.function_for_qualified_call_ref(file, qualifier, name)
            .map(|symbol| {
                record_explicit_import_alias_member_identity_bytes(
                    symbol.module.len() + symbol.package.as_ref().map_or(0, String::len),
                );
                symbol.clone()
            })
    }

    fn function_for_qualified_call_ref<'a>(
        &'a self,
        file: &IndexedFile,
        qualifier: &str,
        name: &str,
    ) -> Option<&'a FunctionSymbol> {
        let qualified_modules = self.qualified_module_candidates(file, qualifier);
        self.functions
            .iter()
            .find(|symbol| match &symbol.package {
                Some(package) => {
                    valid_function_navigation_symbol(symbol)
                        && symbol.name == name
                        && qualified_modules.iter().any(|module| {
                            qualified_module_matches(
                                module,
                                &symbol.module,
                                Some(package.as_str()),
                            )
                        })
                        && (symbol.standard_prelude
                            || has_external_use(file, &symbol.module, package))
                }
                None => {
                    valid_function_navigation_symbol(symbol)
                        && symbol.name == name
                        && qualified_modules.iter().any(|module| {
                            qualified_module_matches(module, &symbol.module, None)
                        })
                        && file.uses.contains(&symbol.module)
                        && (symbol.public
                            || file
                                .companion_target_module
                                .as_ref()
                                .is_some_and(|target| target == &symbol.module))
                }
            })
    }

    fn function_conflict_for_bare_call(
        &self,
        file: &IndexedFile,
        name: &str,
    ) -> Option<FunctionSymbol> {
        self.functions
            .iter()
            .find(|symbol| {
                valid_function_navigation_symbol(symbol)
                    && symbol.name == name
                    && symbol.module == file.module
                    && symbol.package.is_none()
            })
            .cloned()
            .or_else(|| self.first_visible_imported_function_for_bare_call(file, name))
    }

    fn first_visible_imported_function_for_bare_call(
        &self,
        file: &IndexedFile,
        name: &str,
    ) -> Option<FunctionSymbol> {
        self.functions
            .iter()
            .find(|symbol| visible_imported_function_for_bare_call(file, symbol, name))
            .cloned()
    }

    fn constructor_for_bare_call(
        &self,
        file: &IndexedFile,
        name: &str,
    ) -> Option<ConstructorSymbol> {
        self.local_constructor_for_bare_call(file, name)
            .or_else(|| self.imported_workspace_constructor_for_bare_call(file, name))
            .or_else(|| self.imported_package_constructor_for_bare_call(file, name))
    }

    fn local_constructor_for_bare_call(
        &self,
        file: &IndexedFile,
        name: &str,
    ) -> Option<ConstructorSymbol> {
        self.constructors
            .iter()
            .find(|symbol| {
                symbol.name == name
                    && symbol.package.is_none()
                    && symbol.module == file.module
                    && visible_workspace_constructor_from(file, symbol)
            })
            .cloned()
    }

    fn imported_workspace_constructor_for_bare_call(
        &self,
        file: &IndexedFile,
        name: &str,
    ) -> Option<ConstructorSymbol> {
        self.unique_constructor_matching(|symbol| {
            symbol.name == name
                && !symbol.standard_prelude
                && symbol.package.is_none()
                && symbol.module != file.module
                && (file.uses.contains(&symbol.module)
                    || self.constructor_reexport_visible_from(file, symbol, None))
                && visible_workspace_constructor_from(file, symbol)
        })
    }

    fn imported_package_constructor_for_bare_call(
        &self,
        file: &IndexedFile,
        name: &str,
    ) -> Option<ConstructorSymbol> {
        self.unique_constructor_matching(|symbol| {
            symbol.name == name
                && symbol.public
                && symbol.package.as_ref().is_some_and(|package| {
                    symbol.standard_prelude
                        || file
                            .external_uses
                            .contains(&(symbol.module.clone(), package.clone()))
                })
        })
        .or_else(|| {
            self.unique_constructor_matching(|symbol| {
                symbol.name == name
                    && symbol.public
                    && !symbol.standard_prelude
                    && symbol.package.as_ref().is_some_and(|package| {
                        self.constructor_reexport_visible_from(file, symbol, Some(package))
                    })
            })
            .map(constructor_selected_through_public_alias)
        })
    }

    fn unique_constructor_matching(
        &self,
        predicate: impl Fn(&ConstructorSymbol) -> bool,
    ) -> Option<ConstructorSymbol> {
        let mut candidates = self.constructors.iter().filter(|symbol| predicate(symbol));
        let candidate = candidates.next()?;
        candidates.next().is_none().then(|| {
            record_explicit_import_alias_member_identity_bytes(
                candidate.module.len()
                    + candidate.package.as_ref().map_or(0, String::len)
                    + candidate.type_name.len(),
            );
            candidate.clone()
        })
    }

    fn first_constructor_matching(
        &self,
        predicate: impl Fn(&ConstructorSymbol) -> bool,
    ) -> Option<ConstructorSymbol> {
        self.constructors
            .iter()
            .find(|symbol| predicate(symbol))
            .map(|symbol| {
                record_explicit_import_alias_member_identity_bytes(
                    symbol.module.len()
                        + symbol.package.as_ref().map_or(0, String::len)
                        + symbol.type_name.len(),
                );
                symbol.clone()
            })
    }

    fn constructor_for_qualified_call(
        &self,
        file: &IndexedFile,
        qualifier: &str,
        name: &str,
    ) -> Option<ConstructorSymbol> {
        let qualified_modules = self.qualified_module_candidates(file, qualifier);
        if qualified_modules.is_empty() {
            return None;
        }
        self.workspace_constructor_for_qualified_call(file, qualifier, name, &qualified_modules)
            .or_else(|| {
                self.imported_package_constructor_for_qualified_call(
                    file,
                    name,
                    &qualified_modules,
                )
            })
            .or_else(|| {
                self.reexported_package_constructor_for_qualified_call(
                    file,
                    qualifier,
                    name,
                    &qualified_modules,
                )
            })
    }

    fn workspace_constructor_for_qualified_call(
        &self,
        file: &IndexedFile,
        qualifier: &str,
        name: &str,
        qualified_modules: &[QualifiedModuleIdentity],
    ) -> Option<ConstructorSymbol> {
        self.first_constructor_matching(|symbol| {
            symbol.package.is_none()
                && symbol.name == name
                && qualified_modules
                    .iter()
                    .any(|module| qualified_package_matches(module, None))
                && (qualified_modules
                    .iter()
                    .any(|module| {
                        qualified_package_matches(module, None)
                            && constructor_qualifier_matches(symbol, &module.module)
                    })
                    || (qualifier == symbol.type_name && symbol.module == file.module)
                    || self.workspace_constructor_reexport_qualifier_matches(
                        file, symbol, qualifier,
                    ))
                && (symbol.module == file.module
                    || ((file.uses.contains(&symbol.module)
                        || self.constructor_reexport_visible_from(file, symbol, None))
                        && visible_workspace_constructor_from(file, symbol)))
        })
    }

    fn imported_package_constructor_for_qualified_call(
        &self,
        file: &IndexedFile,
        name: &str,
        qualified_modules: &[QualifiedModuleIdentity],
    ) -> Option<ConstructorSymbol> {
        self.unique_constructor_matching(|symbol| {
            symbol.name == name
                && (qualified_modules.iter().any(|module| {
                    qualified_package_matches(module, symbol.package.as_deref())
                        && constructor_qualifier_matches(symbol, &module.module)
                }) || qualified_modules.iter().any(|module| {
                    qualified_constructor_type_matches(
                        module,
                        &symbol.module,
                        &symbol.type_name,
                        symbol.package.as_deref(),
                    )
                }))
                && match &symbol.package {
                    Some(package) => {
                        symbol.standard_prelude
                            || has_external_use(file, &symbol.module, package)
                    }
                    None => false,
                }
        })
    }

    fn reexported_package_constructor_for_qualified_call(
        &self,
        file: &IndexedFile,
        qualifier: &str,
        name: &str,
        qualified_modules: &[QualifiedModuleIdentity],
    ) -> Option<ConstructorSymbol> {
        self.unique_constructor_matching(|symbol| {
            symbol.name == name
                && symbol.public
                && symbol.package.is_some()
                && qualified_modules
                    .iter()
                    .any(|module| qualified_package_matches(module, symbol.package.as_deref()))
                && self.package_constructor_reexport_qualifier_matches(file, symbol, qualifier)
        })
        .map(constructor_selected_through_public_alias)
    }

    fn has_visible_non_prelude_imported_constructor(&self, file: &IndexedFile, name: &str) -> bool {
        self.constructors.iter().any(|symbol| {
            if symbol.name != name || symbol.standard_prelude {
                return false;
            }
            if symbol.package.is_none() && symbol.module == file.module {
                return false;
            }
            match &symbol.package {
                Some(package) => {
                    symbol.public && has_external_use(file, &symbol.module, package)
                }
                None => {
                    (file.uses.contains(&symbol.module)
                        || self.constructor_reexport_visible_from(file, symbol, None))
                        && visible_workspace_constructor_from(file, symbol)
                }
            }
        })
    }

    fn workspace_constructor_reexport_qualifier_matches(
        &self,
        file: &IndexedFile,
        symbol: &ConstructorSymbol,
        qualifier: &str,
    ) -> bool {
        if symbol.package.is_some() {
            return false;
        }
        self.type_aliases.iter().any(|alias| {
            alias.package.is_none()
                && self.workspace_type_alias_targets_constructor(alias, symbol)
                && ((qualifier == alias.name
                    && (file.module == alias.module || file.uses.contains(&alias.module)))
                    || qualifier == alias.module
                    || qualifier == format!("{}::{}", alias.module, alias.name))
                && (file.uses.contains(&alias.module) || file.module == alias.module)
        })
    }

    fn constructor_reexport_visible_from(
        &self,
        file: &IndexedFile,
        symbol: &ConstructorSymbol,
        package: Option<&String>,
    ) -> bool {
        self.type_aliases.iter().any(|alias| {
            let targets_constructor = if alias.package.is_none() {
                self.workspace_type_alias_targets_constructor(alias, symbol)
            } else {
                type_alias_targets_constructor(alias, symbol)
            };
            if !targets_constructor {
                return false;
            }
            if alias.package.as_ref() != package {
                return false;
            }
            match &alias.package {
                Some(alias_package) => has_external_use(file, &alias.module, alias_package),
                None => file.uses.contains(&alias.module),
            }
        })
    }

    fn package_constructor_reexport_qualifier_matches(
        &self,
        file: &IndexedFile,
        symbol: &ConstructorSymbol,
        qualifier: &str,
    ) -> bool {
        let Some(symbol_package) = symbol.package.as_ref() else {
            return false;
        };
        self.type_aliases.iter().any(|alias| {
            if !type_alias_targets_constructor(alias, symbol) {
                return false;
            }
            if alias.package.as_ref() != Some(symbol_package) {
                return false;
            }
            if !module_or_member_qualifier_matches(&alias.module, &alias.name, qualifier) {
                return false;
            }
            if alias.standard_prelude {
                return true;
            }
            has_external_use(file, &alias.module, symbol_package)
        })
    }

    fn has_visible_non_prelude_imported_function(&self, file: &IndexedFile, name: &str) -> bool {
        self.functions
            .iter()
            .any(|symbol| visible_imported_function_for_bare_call(file, symbol, name))
    }
}

fn index_schema_alias_module_imports(
    files: &[IndexedFile],
) -> BTreeMap<String, SchemaAliasModuleImports> {
    let mut collected = BTreeMap::<
        String,
        (BTreeSet<String>, Vec<WorkspaceImport>, Vec<ExternalImport>),
    >::new();
    for file in files.iter().filter(|file| workspace_navigation_file(file)) {
        let (workspace_imports, validated_workspace_imports, external_imports) =
            collected.entry(file.module.clone()).or_default();
        workspace_imports.extend(file.uses.iter().cloned());
        validated_workspace_imports.extend(file.workspace_imports.iter().cloned());
        #[cfg(test)]
        record_schema_alias_import_index_entries(file.schema_alias_external_imports.len());
        external_imports.extend(file.schema_alias_external_imports.iter().cloned());
    }
    collected
        .into_iter()
        .map(|(module, (workspace_imports, validated_workspace_imports, external_imports))| {
            (
                module,
                SchemaAliasModuleImports::new(
                    workspace_imports,
                    validated_workspace_imports,
                    external_imports,
                ),
            )
        })
        .collect()
}

fn schema_qualified_workspace_module(
    file: &IndexedFile,
    qualifier: &str,
    module_imports: &BTreeMap<String, SchemaAliasModuleImports>,
) -> QualifiedWorkspaceModule {
    if file.module == qualifier {
        return QualifiedWorkspaceModule::Workspace(qualifier.to_string());
    }

    let Some(imports) = module_imports.get(&file.module) else {
        return QualifiedWorkspaceModule::Unresolved;
    };
    let exact_external_imports = imports.external_imports_by_module.get(qualifier);
    let has_exact_workspace_module = imports.workspace_imports.contains(qualifier);
    if has_exact_workspace_module && exact_external_imports.is_some_and(|set| !set.is_empty()) {
        return QualifiedWorkspaceModule::Ambiguous;
    }
    if has_exact_workspace_module {
        return QualifiedWorkspaceModule::Workspace(qualifier.to_string());
    }
    if exact_external_imports.is_some_and(|set| set.len() == 1) {
        return QualifiedWorkspaceModule::External;
    }
    if exact_external_imports.is_some_and(|set| set.len() > 1) {
        return QualifiedWorkspaceModule::Ambiguous;
    }

    let workspace_modules = imports.workspace_imports_by_alias.get(qualifier);
    let external_module_count = imports
        .external_imports_by_alias
        .get(qualifier)
        .map_or(0, BTreeSet::len);
    match (
        workspace_modules.map(BTreeSet::len).unwrap_or(0),
        external_module_count,
    ) {
        (1, 0) => QualifiedWorkspaceModule::Workspace(
            workspace_modules
                .and_then(|modules| modules.iter().next())
                .cloned()
                .expect("one workspace module is present"),
        ),
        (0, 1) => QualifiedWorkspaceModule::External,
        (0, 0) => QualifiedWorkspaceModule::Unresolved,
        _ => QualifiedWorkspaceModule::Ambiguous,
    }
}

impl SchemaAliasModuleImports {
    fn new(
        workspace_imports: BTreeSet<String>,
        validated_workspace_imports: Vec<WorkspaceImport>,
        external_imports: Vec<ExternalImport>,
    ) -> Self {
        let mut indexed = Self::from_workspace_imports(
            workspace_imports,
            &validated_workspace_imports,
        );
        let duplicate_counts = schema_alias_import_duplicate_counts(&external_imports);
        let handler_duplicate_counts = handler_import_duplicate_counts(&external_imports);
        for import in external_imports {
            indexed.index_external_import(import, &duplicate_counts, &handler_duplicate_counts);
        }
        indexed
    }

    fn from_workspace_imports(
        workspace_imports: BTreeSet<String>,
        validated_workspace_imports: &[WorkspaceImport],
    ) -> Self {
        let raw_workspace_imports_by_alias =
            workspace_imports_by_alias(validated_workspace_imports);
        let valid_workspace_import_records =
            valid_workspace_import_records(validated_workspace_imports);
        let valid_workspace_imports = valid_workspace_import_records
            .iter()
            .map(|import| import.module.clone())
            .collect::<BTreeSet<_>>();
        let valid_workspace_imports_by_alias =
            workspace_imports_by_alias(&valid_workspace_import_records);
        let parse_clean_workspace_import_records =
            parse_clean_workspace_import_records(validated_workspace_imports);
        let parse_clean_workspace_imports = parse_clean_workspace_import_records
            .iter()
            .map(|import| import.module.clone())
            .collect();
        let parse_clean_workspace_imports_by_alias =
            workspace_imports_by_alias(&parse_clean_workspace_import_records);
        let parse_clean_workspace_explicit_import_aliases = parse_clean_workspace_import_records
            .iter()
            .filter(|import| !import.bare_exports)
            .map(|import| import.alias.clone())
            .collect();
        Self {
            workspace_imports,
            workspace_imports_by_alias: raw_workspace_imports_by_alias,
            valid_workspace_imports,
            valid_workspace_imports_by_alias,
            parse_clean_workspace_imports,
            parse_clean_workspace_imports_by_alias,
            parse_clean_workspace_explicit_import_aliases,
            ..Self::default()
        }
    }

    fn index_external_import(
        &mut self,
        import: ExternalImport,
        duplicate_counts: &BTreeMap<(String, String, String), usize>,
        handler_duplicate_counts: &BTreeMap<(String, String), usize>,
    ) {
        #[cfg(test)]
        record_schema_alias_import_index_entries(1);
        let identity = (import.module.clone(), import.package.clone());
        self.external_imports_by_module
            .entry(import.module.clone())
            .or_default()
            .insert(identity.clone());
        self.external_imports_by_alias
            .entry(import.alias.clone())
            .or_default()
            .insert(identity.clone());
        self.index_valid_external_import(&import, &identity, duplicate_counts);
        self.index_parse_clean_handler_external_import(&import);
        self.index_valid_handler_external_import(import, handler_duplicate_counts);
    }

    fn index_parse_clean_handler_external_import(&mut self, import: &ExternalImport) {
        if !import.syntax_valid {
            return;
        }
        let identity = canonical_handler_external_identity(&import.module, &import.package);
        for exact_path in handler_external_exact_paths(&import.module, &import.package) {
            self.parse_clean_handler_external_imports_by_module
                .entry(exact_path)
                .or_default()
                .insert(identity.clone());
        }
        self.parse_clean_handler_external_imports_by_alias
            .entry(import.alias.clone())
            .or_default()
            .insert(identity);
    }

    fn index_valid_external_import(
        &mut self,
        import: &ExternalImport,
        identity: &(String, String),
        duplicate_counts: &BTreeMap<(String, String, String), usize>,
    ) {
        let duplicate_key = (
            import.module.clone(),
            import.package.clone(),
            import.alias.clone(),
        );
        if import.syntax_valid && duplicate_counts.get(&duplicate_key) == Some(&1) {
            self.valid_external_imports_by_module
                .entry(import.module.clone())
                .or_default()
                .insert(identity.clone());
            self.valid_external_imports_by_alias
                .entry(import.alias.clone())
                .or_default()
                .insert(identity.clone());
        }
    }

    fn index_valid_handler_external_import(
        &mut self,
        import: ExternalImport,
        handler_duplicate_counts: &BTreeMap<(String, String), usize>,
    ) {
        let handler_identity = canonical_handler_external_identity(&import.module, &import.package);
        let handler_duplicate_key = handler_identity.clone();
        if import.syntax_valid
            && handler_duplicate_counts.get(&handler_duplicate_key) == Some(&1)
        {
            for exact_path in handler_external_exact_paths(&import.module, &import.package) {
                self.handler_external_imports_by_module
                    .entry(exact_path)
                    .or_default()
                    .insert(handler_identity.clone());
            }
            self.handler_external_imports_by_alias
                .entry(import.alias)
                .or_default()
                .insert(handler_identity);
        }
    }

    fn valid_external_route(&self, qualifier: &str) -> Option<(String, String)> {
        #[cfg(test)]
        record_schema_alias_import_route_lookup();
        if self.external_imports_by_module.contains_key(qualifier) {
            return unique_external_route(
                self.valid_external_imports_by_module.get(qualifier)?,
                None,
            );
        }
        let (alias, suffix) = split_import_qualifier(qualifier);
        unique_external_route(self.valid_external_imports_by_alias.get(alias)?, suffix)
    }

    fn valid_handler_external_route(&self, qualifier: &str) -> Option<(String, String)> {
        if self
            .handler_external_imports_by_module
            .contains_key(qualifier)
        {
            return self.valid_handler_external_exact_route(qualifier);
        }
        let (alias, suffix) = split_import_qualifier(qualifier);
        unique_external_route(self.handler_external_imports_by_alias.get(alias)?, suffix)
    }

    fn valid_handler_external_exact_route(&self, qualifier: &str) -> Option<(String, String)> {
        unique_external_route(
            self.handler_external_imports_by_module.get(qualifier)?,
            None,
        )
    }

    fn parse_clean_handler_external_exact_route_exists(&self, qualifier: &str) -> bool {
        self.parse_clean_handler_external_imports_by_module
            .contains_key(qualifier)
    }

    fn valid_handler_external_alias_route_after_blocked(
        &self,
        qualifier: &str,
    ) -> Option<(String, String)> {
        if self.parse_clean_handler_external_exact_route_exists(qualifier) {
            return None;
        }
        let (alias, suffix) = split_import_qualifier(qualifier);
        if self.parse_clean_workspace_imports.contains(qualifier)
            || self
                .parse_clean_workspace_imports_by_alias
                .contains_key(alias)
            || self
                .parse_clean_workspace_explicit_import_aliases
                .contains(alias)
        {
            return None;
        }
        let eligible_routes = self.handler_external_imports_by_alias.get(alias)?;
        let route = unique_external_route(eligible_routes, suffix)?;
        let has_other_parse_clean_alias_route = self
            .parse_clean_handler_external_imports_by_alias
            .get(alias)
            .is_some_and(|routes| routes.iter().any(|candidate| !eligible_routes.contains(candidate)));
        (!has_other_parse_clean_alias_route).then_some(route)
    }

    fn raw_external_route_matches_any(
        &self,
        qualifier: &str,
        mut predicate: impl FnMut(&str, &str) -> bool,
    ) -> bool {
        if let Some(routes) = self.external_imports_by_module.get(qualifier) {
            return routes.iter().any(|(module, package)| predicate(module, package));
        }
        let (alias, suffix) = split_import_qualifier(qualifier);
        self.external_imports_by_alias
            .get(alias)
            .is_some_and(|routes| {
                routes.iter().any(|(module, package)| {
                    predicate(&append_module_suffix(module, suffix), package)
                })
            })
    }
}

fn workspace_import_duplicate_counts(
    imports: &[WorkspaceImport],
) -> BTreeMap<(String, String), usize> {
    imports.iter().fold(BTreeMap::new(), |mut counts, import| {
        *counts
            .entry((import.module.clone(), import.alias.clone()))
            .or_default() += 1;
        counts
    })
}

fn valid_workspace_import_records(imports: &[WorkspaceImport]) -> Vec<WorkspaceImport> {
    let duplicate_counts = workspace_import_duplicate_counts(imports);
    imports
        .iter()
        .filter(|import| {
            import.syntax_valid
                && duplicate_counts.get(&(import.module.clone(), import.alias.clone())) == Some(&1)
        })
        .cloned()
        .collect()
}

fn parse_clean_workspace_import_records(imports: &[WorkspaceImport]) -> Vec<WorkspaceImport> {
    imports
        .iter()
        .filter(|import| import.syntax_valid)
        .cloned()
        .collect()
}

fn workspace_imports_by_alias(
    workspace_imports: &[WorkspaceImport],
) -> BTreeMap<String, BTreeSet<String>> {
    workspace_imports.iter().fold(
        BTreeMap::<String, BTreeSet<String>>::new(),
        |mut by_alias, import| {
            if import.bare_exports {
                by_alias
                    .entry(import.alias.clone())
                    .or_default()
                    .insert(import.module.clone());
            }
            by_alias
        },
    )
}

fn schema_alias_import_duplicate_counts(
    external_imports: &[ExternalImport],
) -> BTreeMap<(String, String, String), usize> {
    external_imports.iter().fold(
        BTreeMap::<(String, String, String), usize>::new(),
        |mut counts, import| {
            #[cfg(test)]
            record_schema_alias_import_index_entries(1);
            *counts
                .entry((
                    import.module.clone(),
                    import.package.clone(),
                    import.alias.clone(),
                ))
                .or_default() += 1;
            counts
        },
    )
}

fn handler_import_duplicate_counts(
    external_imports: &[ExternalImport],
) -> BTreeMap<(String, String), usize> {
    external_imports
        .iter()
        .filter(|import| import.syntax_valid)
        .fold(BTreeMap::new(), |mut counts, import| {
            *counts
                .entry(canonical_handler_external_identity(
                    &import.module,
                    &import.package,
                ))
                .or_default() += 1;
            counts
        })
}

fn canonical_handler_external_identity(module: &str, package: &str) -> (String, String) {
    let module = if package == "std" && !module.starts_with("std::") {
        format!("std::{module}")
    } else {
        module.to_string()
    };
    (module, package.to_string())
}

fn handler_external_exact_paths(module: &str, package: &str) -> BTreeSet<String> {
    let (canonical_module, _) = canonical_handler_external_identity(module, package);
    let mut paths = BTreeSet::from([module.to_string(), canonical_module.clone()]);
    if package == "std"
        && let Some(relative) = canonical_module.strip_prefix("std::")
    {
        paths.insert(relative.to_string());
    }
    paths
}

fn split_import_qualifier(qualifier: &str) -> (&str, Option<&str>) {
    qualifier
        .split_once("::")
        .map_or((qualifier, None), |(alias, suffix)| (alias, Some(suffix)))
}

fn unique_external_route(
    routes: &BTreeSet<(String, String)>,
    suffix: Option<&str>,
) -> Option<(String, String)> {
    let (module, package) = routes.iter().next()?;
    (routes.len() == 1).then(|| (append_module_suffix(module, suffix), package.clone()))
}

fn append_module_suffix(module: &str, suffix: Option<&str>) -> String {
    suffix.map_or_else(|| module.to_string(), |suffix| format!("{module}::{suffix}"))
}

fn unique_workspace_type_alias<'a>(
    mut candidates: impl Iterator<Item = &'a TypeAliasSymbol>,
) -> Option<TypeAliasSymbol> {
    let candidate = candidates.next()?;
    if candidate.package.is_some() || candidates.next().is_some() {
        return None;
    }
    Some(candidate.clone())
}

enum QualifiedWorkspaceModule {
    Workspace(String),
    External,
    Ambiguous,
    Unresolved,
}

fn constructor_selected_through_public_alias(mut symbol: ConstructorSymbol) -> ConstructorSymbol {
    symbol.declaration_kind = SymbolDeclarationKind::PublicAlias;
    symbol
}

fn visible_imported_function_for_bare_call(
    file: &IndexedFile,
    symbol: &FunctionSymbol,
    name: &str,
) -> bool {
    if !valid_function_navigation_symbol(symbol) || symbol.name != name || symbol.standard_prelude {
        return false;
    }
    if symbol.package.is_none() && symbol.module == file.module {
        return false;
    }
    if symbol.package.is_none() && !symbol.public {
        return false;
    }
    match &symbol.package {
        Some(package) => file
            .external_uses
            .contains(&(symbol.module.clone(), package.clone())),
        None => file.uses.contains(&symbol.module),
    }
}

fn valid_function_navigation_symbol(symbol: &FunctionSymbol) -> bool {
    !symbol.invalid_declaration_name
}
