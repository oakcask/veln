impl SymbolIndex {
    fn workspace_type_alias_for_rename(
        &self,
        position: &SourcePosition,
    ) -> Option<(TypeAliasSymbol, SourceSpan)> {
        let file = self
            .files
            .iter()
            .find(|file| file.source.path() == &position.source)?;
        if file.navigation_isolated {
            return None;
        }
        let offset = offset_for_position(file.source.text(), position)?;
        let (token_index, token) = identifier_token_at(&file.tokens, offset)?;
        let selection = file.source.span(token.range);
        let name = token.text.as_str();
        let alias = self.type_alias_declared_at(name, &selection).or_else(|| {
            if file
                .variant_refinement_final_range_by_base_range
                .contains_key(&(token.range.start, token.range.end))
            {
                match self.variant_refinement_base_for_selection(
                    file,
                    &file.tokens,
                    token_index,
                    name,
                ) {
                    Some(Symbol::TypeAlias(alias)) => Some(alias),
                    _ => None,
                }
            } else if is_type_reference_token(file, name, &selection) {
                self.workspace_type_alias_for_reference(file, &file.tokens, token_index, name)
            } else {
                self.workspace_type_alias_for_constructor_qualifier_token(
                    file,
                    &file.tokens,
                    token_index,
                    name,
                )
            }
        })?;
        Some((alias, selection))
    }

    fn symbol_for_selection(
        &self,
        file: &IndexedFile,
        tokens: &[Token],
        token_index: usize,
        name: &str,
        selection: &SourceSpan,
        prepared_scopes: Option<&[FunctionScope]>,
    ) -> Option<SelectedNavigationSymbol> {
        if let Some(symbol) =
            handler_operation_clause_symbol(file, tokens, token_index, name, selection)
        {
            return Some(SelectedNavigationSymbol::bare(Symbol::Local(symbol)));
        }
        if is_handler_operation_clause_operation_name(tokens, token_index) {
            return self
                .operation_for_handler_clause(file, &tokens[token_index])
                .map(Symbol::EffectOperation)
                .map(SelectedNavigationSymbol::bare);
        }
        if is_handler_reference_token(file, token_index) {
            return self
                .handler_for_reference(file, tokens, token_index, name)
                .map(Symbol::Handler)
                .map(SelectedNavigationSymbol::bare);
        }
        if is_handler_application_leaf_candidate(tokens, token_index) {
            return None;
        }
        self.declaration_symbol_for_selection(file, tokens, token_index, name, selection)
            .or_else(|| self.bare_nullary_constructor_pattern_symbol(file, tokens, token_index, name))
            .or_else(|| {
                qualifier_for_token(tokens, token_index).and_then(|_| {
                    self.module_value_for_selection(name, selection)
                        .map(Symbol::ModuleValue)
                        .map(SelectedNavigationSymbol::bare)
                })
            })
            .or_else(|| {
                self.local_or_recovery_declaration_symbol(
                    file,
                    tokens,
                    token_index,
                    name,
                    selection,
                    prepared_scopes,
                )
            })
            .or_else(|| {
                self.non_declaration_symbol_for_selection(
                    file,
                    tokens,
                    token_index,
                    name,
                    selection,
                    prepared_scopes,
                )
            })
    }

    fn bare_nullary_constructor_pattern_symbol(
        &self,
        file: &IndexedFile,
        tokens: &[Token],
        token_index: usize,
        name: &str,
    ) -> Option<SelectedNavigationSymbol> {
        is_bare_nullary_constructor_pattern(tokens, token_index)
            .then(|| self.constructor_symbol_for_call(file, tokens, token_index, name))
            .flatten()
            .map(Symbol::Constructor)
            .map(SelectedNavigationSymbol::bare)
    }

    fn declaration_symbol_for_selection(
        &self,
        file: &IndexedFile,
        tokens: &[Token],
        token_index: usize,
        name: &str,
        selection: &SourceSpan,
    ) -> Option<SelectedNavigationSymbol> {
        self.declared_item_symbol(name, selection)
            .or_else(|| {
                self.neutral_role_symbol_for_selection(file, tokens, token_index, name, selection)
            })
            .map(SelectedNavigationSymbol::bare)
    }

    fn declared_item_symbol(&self, name: &str, selection: &SourceSpan) -> Option<Symbol> {
        self.module_value_for_selection(name, selection)
            .filter(|symbol| same_span(&symbol.declaration.span, selection))
            .map(Symbol::ModuleValue)
            .or_else(|| self.function_declared_at(name, selection)
            .map(Symbol::Function)
            .or_else(|| self.type_declared_at(name, selection).map(Symbol::Type))
            .or_else(|| {
                self.constructor_declared_at(name, selection)
                    .map(Symbol::Constructor)
            }))
    }

    fn local_or_recovery_declaration_symbol(
        &self,
        file: &IndexedFile,
        tokens: &[Token],
        token_index: usize,
        name: &str,
        selection: &SourceSpan,
        prepared_scopes: Option<&[FunctionScope]>,
    ) -> Option<SelectedNavigationSymbol> {
        self.local_binding_symbol_for_selection(file, tokens, token_index, name, prepared_scopes)
            .map(|symbol| SelectedNavigationSymbol::bare(Symbol::Local(symbol)))
            .or_else(|| {
                self.recovery_declared_at(file, tokens, token_index, name, selection)
                    .map(|symbol| SelectedNavigationSymbol::bare(Symbol::Recovery(symbol)))
            })
    }

    fn local_binding_symbol_for_selection(
        &self,
        file: &IndexedFile,
        tokens: &[Token],
        token_index: usize,
        name: &str,
        prepared_scopes: Option<&[FunctionScope]>,
    ) -> Option<LocalSymbol> {
        if is_field_name(tokens, token_index) {
            return None;
        }
        let owned_scopes;
        let scopes = match prepared_scopes {
            Some(scopes) => scopes,
            None => {
                owned_scopes = function_scopes(tokens);
                &owned_scopes
            }
        };
        let scope = scopes.iter().find(|scope| {
            let offset = tokens[token_index].range.start;
            offset >= scope.body_start && offset < scope.end
        })?;
        let shadow = if is_local_binding_name(tokens, token_index) {
            // A declaration can have no visible uses (for example a tail let
            // immediately before `else` or `end`). Select its own identity,
            // rather than looking for a binding visible inside its initializer.
            scope
                .local_bindings_by_name
                .get(name)
                .into_iter()
                .flatten()
                .map(|index| &scope.local_bindings[*index])
                .find(|binding| {
                    binding.declaration_start == tokens[token_index].range.start
                        && binding.declaration_end == tokens[token_index].range.end
                })
                .map(ScopeShadow::LocalBinding)?
        } else {
            scope.shadowing_binding(name, tokens, token_index)?
        };
        if matches!(shadow, ScopeShadow::LocalBinding(binding) if !binding.navigation_supported) {
            return None;
        }
        let (declaration_start, declaration_end) = shadow.declaration_range();
        let (scope_start, scope_end) = match shadow {
            ScopeShadow::FunctionBinding(_) => (scope.body_start, scope.end),
            ScopeShadow::LocalBinding(binding) => (binding.start, binding.end),
        };
        let declaration = file
            .source
            .span(TextRange::new(declaration_start, declaration_end));
        if is_invalid_declaration_name(file, &declaration) {
            return None;
        }
        Some(LocalSymbol {
            name: name.to_string(),
            declaration,
            scope_file: file.source.path().as_str().to_string(),
            scope_start,
            scope_end,
            declaration_scope_start: scope.body_start,
            declaration_scope_end: scope.end,
            kind: LocalSymbolKind::ValueBinding,
        })
    }

    fn neutral_role_symbol_for_selection(
        &self,
        file: &IndexedFile,
        tokens: &[Token],
        token_index: usize,
        name: &str,
        selection: &SourceSpan,
    ) -> Option<Symbol> {
        self.neutral_declaration_symbol(name, selection)
            .or_else(|| self.neutral_reference_symbol(file, tokens, token_index, name))
    }

    fn neutral_declaration_symbol(&self, name: &str, selection: &SourceSpan) -> Option<Symbol> {
        self.schema_alias_declared_at(name, selection)
            .map(Symbol::SchemaAlias)
            .or_else(|| self.schema_declared_at(name, selection).map(Symbol::Schema))
            .or_else(|| self.effect_declared_at(name, selection).map(Symbol::Effect))
            .or_else(|| self.handler_declared_at(name, selection).map(Symbol::Handler))
            .or_else(|| {
                self.operation_declared_at(name, selection)
                    .map(Symbol::EffectOperation)
            })
    }

    fn neutral_reference_symbol(
        &self,
        file: &IndexedFile,
        tokens: &[Token],
        token_index: usize,
        name: &str,
    ) -> Option<Symbol> {
        let token = &tokens[token_index];
        if file
            .effect_operation_ranges
            .contains(&(token.range.start, token.range.end))
        {
            return self
                .operation_for_qualified_perform(file, tokens, token_index, name)
                .map(Symbol::EffectOperation);
        }
        if is_schema_operation_path_leaf_candidate_token(tokens, token_index) {
            if !workspace_navigation_file(file) {
                return None;
            }
            if let Some(alias) =
                self.schema_alias_for_reference(file, tokens, token_index, name)
            {
                return Some(Symbol::SchemaAlias(alias));
            }
            if self.schema_alias_selection_blocks_schema_fallback(
                file,
                tokens,
                token_index,
                name,
            ) {
                return None;
            }
            return self
                .schema_for_reference(file, tokens, token_index, name)
                .map(Symbol::Schema);
        }
        if is_schema_composition_path_leaf_token(tokens, token_index) {
            return self.schema_composition_symbol_at(file, &tokens[token_index]);
        }
        if is_effect_reference_token(file, token_index) {
            return self
                .effect_for_reference(file, tokens, token_index, name)
                .map(Symbol::Effect);
        }
        if is_handler_reference_token(file, token_index) {
            return self
                .handler_for_reference(file, tokens, token_index, name)
                .map(Symbol::Handler);
        }
        None
    }

    fn non_declaration_symbol_for_selection(
        &self,
        file: &IndexedFile,
        tokens: &[Token],
        token_index: usize,
        name: &str,
        selection: &SourceSpan,
        prepared_scopes: Option<&[FunctionScope]>,
    ) -> Option<SelectedNavigationSymbol> {
        let token = &tokens[token_index];
        if let Some(alias) = self.import_alias_for_selection(file, token, name, selection) {
            return Some(SelectedNavigationSymbol::bare(Symbol::ImportAlias(alias)));
        }
        if line_tokens_before(tokens, token_index)
            .iter()
            .any(|token| token.kind == TokenKind::Use)
        {
            return None;
        }
        if let Some(symbol) = self.module_value_for_selection(name, selection) {
            return Some(SelectedNavigationSymbol::bare(Symbol::ModuleValue(symbol)));
        }
        if file
            .variant_refinement_final_ranges
            .contains(&(token.range.start, token.range.end))
        {
            return self
                .variant_refinement_constructor_for_selection(file, token)
                .map(Symbol::Constructor)
                .map(SelectedNavigationSymbol::bare);
        }
        if file
            .variant_refinement_final_range_by_base_range
            .contains_key(&(token.range.start, token.range.end))
        {
            return self
                .variant_refinement_base_for_selection(file, tokens, token_index, name)
                .map(SelectedNavigationSymbol::bare);
        }
        if let Some(symbol) =
            self.qualified_segment_selection(file, tokens, token_index, name, selection)
        {
            return Some(symbol);
        }
        if is_qualified_path_token(tokens, token_index)
            && !is_call_target_token(tokens, token_index)
            && !file.token_is_constructor_reference(token_index)
        {
            return self
                .qualified_function_value_selection(file, tokens, token_index, name)
                .map(SelectedNavigationSymbol::bare);
        }
        if is_call_target_token(tokens, token_index) {
            self.call_target_selection(file, tokens, token_index, name, prepared_scopes)
        } else {
            self.non_call_target_selection(file, tokens, token_index, name, selection)
        }
    }

    fn import_alias_for_selection(
        &self,
        file: &IndexedFile,
        token: &Token,
        name: &str,
        selection: &SourceSpan,
    ) -> Option<ImportAliasSymbol> {
        let declaration = self.import_aliases.iter().find(|alias| {
            alias.name == name && same_span(&alias.declaration.span, selection)
        });
        if let Some(alias) = declaration {
            return Some(alias.clone());
        }
        let declaration = file
            .explicit_import_alias_occurrences
            .get(&(token.range.start, token.range.end))?;
        self.import_aliases
            .iter()
            .find(|alias| alias.name == name && alias.declaration.span == *declaration)
            .cloned()
    }

    fn qualified_segment_selection(
        &self,
        file: &IndexedFile,
        tokens: &[Token],
        token_index: usize,
        name: &str,
        selection: &SourceSpan,
    ) -> Option<SelectedNavigationSymbol> {
        let segment = self.classified_qualified_segment(file, tokens, token_index, name, selection)?;
        segment.clone().into_selected_symbol().or_else(|| {
            self.unique_recovery_for_role(file, tokens, token_index, name, segment.segment.role)
                .map(|symbol| SelectedNavigationSymbol {
                    symbol: Symbol::Recovery(symbol),
                    classified_path_segment: Some(segment.segment),
                })
        })
    }

    fn non_call_target_selection(
        &self,
        file: &IndexedFile,
        tokens: &[Token],
        token_index: usize,
        name: &str,
        selection: &SourceSpan,
    ) -> Option<SelectedNavigationSymbol> {
        self.type_reference_selection(file, tokens, token_index, name, selection)
            .or_else(|| {
                self.recovery_type_reference_selection(file, tokens, token_index, name, selection)
            })
            .or_else(|| self.bare_nullary_constructor_selection(file, tokens, token_index, name))
            .or_else(|| self.bare_prelude_function_value_selection(file, tokens, token_index, name))
            .or_else(|| self.recovery_value_binding_selection(file, tokens, token_index, name))
    }

    fn bare_prelude_function_value_selection(
        &self,
        file: &IndexedFile,
        tokens: &[Token],
        token_index: usize,
        name: &str,
    ) -> Option<SelectedNavigationSymbol> {
        is_bare_function_value_token(tokens, token_index)
            .then(|| self.symbol_for_bare_call(file, tokens, token_index, name, None))
            .flatten()
            .filter(|symbol| {
                matches!(symbol, Symbol::Function(function) if function.standard_prelude)
            })
            .map(SelectedNavigationSymbol::bare)
    }

    fn call_target_selection(
        &self,
        file: &IndexedFile,
        tokens: &[Token],
        token_index: usize,
        name: &str,
        prepared_scopes: Option<&[FunctionScope]>,
    ) -> Option<SelectedNavigationSymbol> {
        let Some(qualifier) = qualifier_for_token(tokens, token_index) else {
            return self.bare_call_selection(file, tokens, token_index, name, prepared_scopes);
        };
        self.symbol_for_qualified_call(file, &qualifier, name)
            .map(SelectedNavigationSymbol::bare)
    }

    fn bare_call_selection(
        &self,
        file: &IndexedFile,
        tokens: &[Token],
        token_index: usize,
        name: &str,
        prepared_scopes: Option<&[FunctionScope]>,
    ) -> Option<SelectedNavigationSymbol> {
        self.local_binding_symbol_for_selection(file, tokens, token_index, name, prepared_scopes)
            .map(|symbol| SelectedNavigationSymbol::bare(Symbol::Local(symbol)))
            .or_else(|| self.symbol_for_bare_call(file, tokens, token_index, name, prepared_scopes)
            .map(SelectedNavigationSymbol::bare)
            .or_else(|| {
                (!self.bare_call_recovery_blocked(file, tokens, token_index, name, prepared_scopes))
                    .then(|| self.recovery_bare_call_selection(file, tokens, token_index, name))
                    .flatten()
            }))
    }

    fn qualified_function_value_selection(
        &self,
        file: &IndexedFile,
        tokens: &[Token],
        token_index: usize,
        name: &str,
    ) -> Option<Symbol> {
        name.chars()
            .next()
            .is_some_and(|initial| initial.is_ascii_lowercase())
            .then(|| {
                self.qualified_call_symbol(
                    file,
                    tokens,
                    token_index,
                    name,
                    SymbolIndex::function_symbol,
                )
            })
            .flatten()
            .filter(|symbol| symbol.package.is_some() || symbol.public)
            .map(Symbol::Function)
    }

    fn type_reference_selection(
        &self,
        file: &IndexedFile,
        tokens: &[Token],
        token_index: usize,
        name: &str,
        selection: &SourceSpan,
    ) -> Option<SelectedNavigationSymbol> {
        is_type_reference_token(file, name, selection)
            .then(|| self.type_namespace_symbol_for_reference(file, tokens, token_index, name))
            .flatten()
            .map(SelectedNavigationSymbol::bare)
    }

    fn recovery_type_reference_selection(
        &self,
        file: &IndexedFile,
        tokens: &[Token],
        token_index: usize,
        name: &str,
        selection: &SourceSpan,
    ) -> Option<SelectedNavigationSymbol> {
        is_type_reference_token_named(file, name, selection)
            .then(|| self.unique_recovery_for_role(file, tokens, token_index, name, NameClass::Type))
            .flatten()
            .map(Symbol::Recovery)
            .map(SelectedNavigationSymbol::bare)
    }

    fn recovery_bare_call_selection(
        &self,
        file: &IndexedFile,
        tokens: &[Token],
        token_index: usize,
        name: &str,
    ) -> Option<SelectedNavigationSymbol> {
        self.unique_recovery_for_roles(
            file,
            tokens,
            token_index,
            name,
            &[
                NameClass::Constructor,
                NameClass::Function,
                NameClass::ValueBinding,
            ],
        )
        .map(Symbol::Recovery)
        .map(SelectedNavigationSymbol::bare)
    }

    fn bare_nullary_constructor_selection(
        &self,
        file: &IndexedFile,
        tokens: &[Token],
        token_index: usize,
        name: &str,
    ) -> Option<SelectedNavigationSymbol> {
        file.token_is_constructor_reference(token_index)
            .then(|| self.constructor_symbol_for_call(file, tokens, token_index, name))
            .flatten()
            .map(Symbol::Constructor)
            .map(SelectedNavigationSymbol::bare)
    }

    fn recovery_value_binding_selection(
        &self,
        file: &IndexedFile,
        tokens: &[Token],
        token_index: usize,
        name: &str,
    ) -> Option<SelectedNavigationSymbol> {
        if is_field_name(tokens, token_index)
            || is_local_binding_name(tokens, token_index)
            || is_parameter_name(tokens, token_index)
        {
            return None;
        }
        self.unique_recovery_for_role(file, tokens, token_index, name, NameClass::ValueBinding)
            .map(Symbol::Recovery)
            .map(SelectedNavigationSymbol::bare)
    }

    fn classified_qualified_segment(
        &self,
        file: &IndexedFile,
        tokens: &[Token],
        token_index: usize,
        name: &str,
        selection: &SourceSpan,
    ) -> Option<ClassifiedNavigationSegment> {
        if previous_non_layout_token(tokens, token_index)
            .is_none_or(|token| token.kind != TokenKind::DoubleColon)
            && next_non_layout_token(tokens, token_index)
                .is_none_or(|token| token.kind != TokenKind::DoubleColon)
            && !file
                .variant_refinement_final_range_by_base_range
                .contains_key(&(tokens[token_index].range.start, tokens[token_index].range.end))
        {
            return None;
        }

        if let Some(segment) = file.classified_paths.by_range.get(&(
            selection.start.offset,
            selection.end.offset,
        ))
        {
            let symbol = self.symbol_for_classified_segment(file, tokens, token_index, name, segment);
            return Some(ClassifiedNavigationSegment {
                segment: segment.clone(),
                symbol,
            });
        }
        None
    }

    fn symbol_for_classified_segment(
        &self,
        file: &IndexedFile,
        tokens: &[Token],
        token_index: usize,
        name: &str,
        segment: &QualifiedPathSegment,
    ) -> Option<Symbol> {
        match segment.role {
            NameClass::Type
                if file
                    .variant_refinement_final_range_by_base_range
                    .contains_key(&(
                        tokens[token_index].range.start,
                        tokens[token_index].range.end,
                    )) =>
            {
                self.variant_refinement_base_for_selection(file, tokens, token_index, name)
            }
            NameClass::Type => self
                .type_namespace_symbol_for_reference(file, tokens, token_index, name),
            NameClass::Constructor => self
                .variant_refinement_constructor_for_selection(file, &tokens[token_index])
                .or_else(|| {
                    qualifier_for_token(tokens, token_index).and_then(|qualifier| {
                        self.constructor_for_qualified_call(file, &qualifier, name)
                    })
                })
                .map(Symbol::Constructor),
            NameClass::Function | NameClass::ValueBinding => self
                .qualified_call_symbol(file, tokens, token_index, name, SymbolIndex::function_symbol)
                .map(Symbol::Function),
            _ => None,
        }
    }

    fn qualified_call_symbol<T>(
        &self,
        file: &IndexedFile,
        tokens: &[Token],
        token_index: usize,
        name: &str,
        lookup: fn(&Self, &IndexedFile, &str, &str) -> Option<T>,
    ) -> Option<T> {
        let qualifier = qualifier_for_token(tokens, token_index)?;
        lookup(self, file, &qualifier, name)
    }

    fn function_symbol(
        &self,
        file: &IndexedFile,
        qualifier: &str,
        name: &str,
    ) -> Option<FunctionSymbol> {
        self.function_for_qualified_call(file, qualifier, name)
    }

    fn recovery_declared_at(
        &self,
        file: &IndexedFile,
        tokens: &[Token],
        token_index: usize,
        name: &str,
        selection: &SourceSpan,
    ) -> Option<RecoverySymbol> {
        if !file.recovery_symbols.iter().any(|symbol| {
            symbol.name == name && same_span(&symbol.declaration, selection)
        }) {
            return None;
        }
        let roles = recovery_roles_for_declaration_token(tokens, token_index)?;
        let selected = dedup_recovery_symbols(
            file.recovery_symbols
                .iter()
                .filter(|symbol| recovery_matches_declaration(symbol, file, name, &roles, selection))
                .cloned()
                .collect(),
        );
        let selected_symbol = selected.first()?;
        let visible = dedup_recovery_symbols(
            file.recovery_symbols
                .iter()
                .filter(|symbol| recovery_visible_to_selected(symbol, file, name, &roles, &selected))
                .cloned()
                .collect(),
        );
        (visible.len() == 1).then(|| selected_symbol.clone())
    }

    fn unique_recovery_for_role(
        &self,
        file: &IndexedFile,
        tokens: &[Token],
        token_index: usize,
        name: &str,
        role: NameClass,
    ) -> Option<RecoverySymbol> {
        self.unique_recovery_for_roles(file, tokens, token_index, name, &[role])
    }

    fn unique_recovery_for_roles(
        &self,
        file: &IndexedFile,
        tokens: &[Token],
        token_index: usize,
        name: &str,
        roles: &[NameClass],
    ) -> Option<RecoverySymbol> {
        let offset = tokens[token_index].range.start;
        let mut candidates = file.recovery_symbols.iter().filter(|symbol| {
            symbol.name == name
                && symbol.source_file == file.source.path().as_str()
                && offset >= symbol.scope_start
                && offset < symbol.scope_end
                && symbol.name_class().is_some_and(|class| {
                    roles
                        .iter()
                        .any(|role| recovery_roles_compatible(class, *role))
                })
        });
        let candidate = candidates.next()?;
        candidates.next().is_none().then(|| candidate.clone())
    }

    fn bare_call_recovery_blocked(
        &self,
        file: &IndexedFile,
        tokens: &[Token],
        token_index: usize,
        name: &str,
        prepared_scopes: Option<&[FunctionScope]>,
    ) -> bool {
        self.bare_call_shadowed_by_distinct_binding(
            file,
            tokens,
            token_index,
            name,
            prepared_scopes,
        )
            || self.has_visible_non_prelude_imported_function(file, name)
            || self.has_visible_non_prelude_imported_constructor(file, name)
    }

    fn bare_call_shadowed_by_distinct_binding(
        &self,
        file: &IndexedFile,
        tokens: &[Token],
        token_index: usize,
        name: &str,
        prepared_scopes: Option<&[FunctionScope]>,
    ) -> bool {
        let owned_scopes;
        let scopes = match prepared_scopes {
            Some(scopes) => scopes,
            None => {
                owned_scopes = function_scopes(tokens);
                &owned_scopes
            }
        };
        let Some(shadow) =
            local_binding_shadowing_call_target_in_scopes(scopes, tokens, token_index, name)
        else {
            return false;
        };
        !self.shadow_matches_visible_recovery_binding(file, tokens, token_index, name, &shadow)
    }

    fn shadow_matches_visible_recovery_binding(
        &self,
        file: &IndexedFile,
        tokens: &[Token],
        token_index: usize,
        name: &str,
        shadow: &ScopeShadow<'_>,
    ) -> bool {
        let offset = tokens[token_index].range.start;
        let (declaration_start, declaration_end) = shadow.declaration_range();
        file.recovery_symbols.iter().any(|symbol| {
            symbol.name == name
                && symbol.source_file == file.source.path().as_str()
                && symbol.kind == SymbolKind::ValueBinding
                && symbol.declaration.start.offset == declaration_start
                && symbol.declaration.end.offset == declaration_end
                && offset >= symbol.scope_start
                && offset < symbol.scope_end
        })
    }
}
