impl SymbolIndex {
    fn recovery_declared_at(
        &self,
        file: &IndexedFile,
        tokens: &[Token],
        token_index: usize,
        name: &str,
        selection: &SourceSpan,
    ) -> Option<RecoverySymbol> {
        if !file
            .recovery_symbols
            .iter()
            .any(|symbol| symbol.name == name && same_span(&symbol.declaration, selection))
        {
            return None;
        }
        let roles = recovery_roles_for_declaration_token(tokens, token_index)?;
        let selected = dedup_recovery_symbols(
            file.recovery_symbols
                .iter()
                .filter(|symbol| {
                    recovery_matches_declaration(symbol, file, name, &roles, selection)
                })
                .cloned()
                .collect(),
        );
        let selected_symbol = selected.first()?;
        let visible = dedup_recovery_symbols(
            file.recovery_symbols
                .iter()
                .filter(|symbol| {
                    recovery_visible_to_selected(symbol, file, name, &roles, &selected)
                })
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
        ) || self.has_visible_non_prelude_imported_function(file, name)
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
