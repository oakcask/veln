fn workspace_recovery_symbols(
    navigation_isolated: bool,
    source: &SourceFile,
    tokens: &[Token],
    syntax: &SyntaxTree,
    invalid_names: &[InvalidName],
) -> Vec<RecoverySymbol> {
    if navigation_isolated {
        Vec::new()
    } else {
        recovery_symbols_for_workspace_source(source, tokens, syntax, invalid_names)
    }
}

fn workspace_file_declarations(file: &IndexedFile, syntax: &SyntaxTree) -> FileDeclarations {
    if file.navigation_isolated {
        FileDeclarations::default()
    } else {
        file_declarations(file, syntax)
    }
}

fn path_module_invalid_for_navigation(path_module: Option<&str>) -> bool {
    path_module.is_some_and(module_identity_has_invalid_casing)
}

fn invalid_name_spans(invalid_names: &[InvalidName]) -> Vec<SourceSpan> {
    invalid_names
        .iter()
        .map(|invalid| invalid.span.clone())
        .collect()
}

fn module_identity_has_invalid_casing(module: &str) -> bool {
    module
        .split("::")
        .any(|segment| !segment.starts_with(|ch: char| ch.is_ascii_lowercase()))
}

fn index_dependency_sources(
    files: &mut Vec<IndexedFile>,
    declarations: &mut FileDeclarations,
    module: &mut veln_ast::SurfaceModule,
    module_value_navigation_module: &mut veln_ast::SurfaceModule,
    dependency: DirectDependencySnapshot,
) {
    let package = dependency.identity.as_str().to_string();
    let package_origin = if dependency.standard_library {
        PackageOrigin::StandardLibrary
    } else {
        PackageOrigin::DirectDependency
    };
    let mut dependency_module = empty_surface_module();
    for (source, entry) in dependency.indexed_sources() {
        let (file, parsed) = indexed_dependency_source(&dependency, source, entry.uri());
        if !file.navigation_isolated {
            declarations
                .package_schema_alias_declarations
                .extend(package_schema_alias_declarations(&file, &parsed.tree));
            let mut source_module = veln_ast::lower_surface_ast(&parsed.tree);
            assign_module_name(&mut source_module, &file.module);
            let mut source_navigation_module = source_module.clone();
            if dependency.standard_library {
                assign_standard_module_value_navigation_identity(
                    &mut source_navigation_module,
                    &package,
                    &file.module,
                );
            } else {
                assign_package_name(&mut source_module, &package);
                assign_package_name(&mut source_navigation_module, &package);
            }
            if parsed.diagnostics.is_empty() {
                declarations.extend(file_declarations(&file, &parsed.tree));
                append_surface_module(&mut dependency_module, source_module.clone());
                append_surface_module(module, source_module);
                append_surface_module(module_value_navigation_module, source_navigation_module);
            } else {
                declarations
                    .handlers
                    .extend(handler_declarations(&file, &parsed.tree));
                declarations
                    .schema_alias_blockers
                    .extend(schema_alias_declarations(&file, &parsed.tree));
                declarations
                    .recovered_package_schema_targets
                    .extend(package_schema_targets(&file, &parsed.tree));
                append_recovered_dependency_imports(
                    &mut dependency_module,
                    source_module,
                    &parsed,
                );
            }
        }
        files.push(file);
    }
    declarations.resolved_package_schema_aliases.extend(
        veln_sema::resolved_schema_alias_chains(&dependency_module)
            .into_iter()
            .map(|resolved| {
                let target_exported = dependency
                    .exported_sources
                    .contains(resolved.target_span.file.as_str());
                ResolvedPackageSchemaAlias {
                    package: package.clone(),
                    package_origin,
                    alias_module: resolved.alias_module,
                    alias_name: resolved.alias_name,
                    target_exported,
                    direct_target_module: resolved.direct_target_module,
                    direct_target_name: resolved.direct_target_name,
                    direct_target_is_alias: resolved.direct_target_is_alias,
                }
            }),
    );
}

fn append_recovered_dependency_imports(
    dependency_module: &mut veln_ast::SurfaceModule,
    mut source_module: veln_ast::SurfaceModule,
    parsed: &ParseOutput,
) {
    for use_decl in &source_module.uses {
        let recovered = parsed.diagnostics.iter().any(|diagnostic| {
            diagnostic.parser_context == "use_declaration"
                && diagnostic.span.as_ref().is_none_or(|span| {
                    span.file == use_decl.span.file
                        && span.start.offset <= use_decl.span.end.offset
                        && span.end.offset >= use_decl.span.start.offset
                })
        });
        if !recovered {
            continue;
        }
        let span = use_decl
            .name_spans
            .first()
            .cloned()
            .unwrap_or_else(|| use_decl.span.clone());
        source_module.invalid_names.push(veln_ast::InvalidName {
            name: use_decl.name.clone(),
            class: veln_ast::NameClass::Module,
            occurrence: veln_ast::NameOccurrence::PathSegment,
            span,
            enclosing_function_span: None,
            segment_index: None,
        });
    }
    source_module.aliases.clear();
    source_module.effects.clear();
    source_module.handlers.clear();
    source_module.schemas.clear();
    source_module.types.clear();
    source_module.functions.clear();
    append_surface_module(dependency_module, source_module);
}

struct ParsedDependencySource {
    source: SourceFile,
    tokens: Vec<Token>,
    identity: SourceIdentity,
    imports: UseModuleIndex,
    invalid_declaration_names: Vec<SourceSpan>,
    parsed: ParseOutput,
}

struct DependencyImportIndexes {
    uses: Arc<BTreeSet<String>>,
    external_uses: Arc<BTreeSet<(String, String)>>,
    import_aliases: Arc<BTreeMap<String, String>>,
    external_import_aliases: Arc<BTreeMap<String, (String, String)>>,
    explicit_alias_occurrences: BTreeMap<(usize, usize), SourceSpan>,
    qualified_import_resolutions: QualifiedImportResolutionIndex,
}

struct DependencyNavigationData {
    schema_operation_leaf_ranges: BTreeSet<(usize, usize)>,
    schema_composition_leaf_spans: Vec<SourceSpan>,
    handler_operation_clause_body_ranges: Vec<(usize, usize)>,
    handler_clause_bindings_by_name: BTreeMap<String, Vec<ClauseBinding>>,
    constructor_reference_declaration_ranges: BTreeSet<(usize, usize)>,
    variant_refinement_source_index: VariantRefinementSourceIndex,
    recovered_effect_declarations: Vec<SourceSpan>,
    recovered_handler_declarations: Vec<SourceSpan>,
}

fn dependency_import_indexes(imports: UseModuleIndex) -> DependencyImportIndexes {
    DependencyImportIndexes {
        uses: Arc::new(imports.local_modules),
        external_uses: Arc::new(imports.external_modules),
        import_aliases: Arc::new(imports.local_aliases),
        external_import_aliases: Arc::new(imports.external_aliases),
        explicit_alias_occurrences: BTreeMap::new(),
        qualified_import_resolutions: QualifiedImportResolutionIndex::default(),
    }
}

fn dependency_navigation_data(
    source: &SourceFile,
    tokens: &[Token],
    parsed: &ParseOutput,
) -> DependencyNavigationData {
    DependencyNavigationData {
        schema_operation_leaf_ranges: valid_schema_operation_leaf_spans(&parsed.tree)
            .into_iter()
            .map(|span| (span.start.offset, span.end.offset))
            .collect(),
        schema_composition_leaf_spans: valid_schema_composition_leaf_spans(
            source, tokens, parsed,
        ),
        handler_operation_clause_body_ranges: handler_operation_clause_body_ranges(source, tokens),
        handler_clause_bindings_by_name: handler_clause_bindings_by_name(&parsed.tree),
        constructor_reference_declaration_ranges: constructor_reference_declaration_ranges(
            &parsed.tree,
            tokens,
        ),
        variant_refinement_source_index: variant_refinement_source_index(&parsed.tree),
        recovered_effect_declarations: recovered_effect_declarations(&parsed.tree),
        recovered_handler_declarations: recovered_handler_declarations(
            parsed,
            &HandlerDiagnosticIndex::new(parsed),
        ),
    }
}

fn parse_dependency_source(
    source: &veln_project::CapturedPackageSource,
) -> ParsedDependencySource {
    let text =
        std::str::from_utf8(source.bytes()).expect("captured package source text is valid UTF-8");
    let source_file = SourceFile::new(source.path(), text);
    let parsed = parse(&source_file);
    let invalid_declaration_names = invalid_name_spans(&invalid_declaration_names(&parsed));
    let tokens = parsed.tree.lossless_tokens().cloned().collect();

    ParsedDependencySource {
        source: source_file,
        tokens,
        identity: SourceIdentity::new(source.path(), text),
        imports: UseModuleIndex::new(text),
        invalid_declaration_names,
        parsed,
    }
}

fn indexed_dependency_source(
    dependency: &DirectDependencySnapshot,
    source: &veln_project::CapturedPackageSource,
    uri: &str,
) -> (IndexedFile, ParseOutput) {
    #[cfg(test)]
    record_dependency_source_index();
    #[cfg(test)]
    record_dependency_source_parse();

    let exported = dependency.exported_sources.contains(source.path());
    let ParsedDependencySource {
        source,
        tokens,
        identity,
        imports,
        invalid_declaration_names,
        parsed,
    } = parse_dependency_source(source);
    let import_indexes = dependency_import_indexes(imports);
    let navigation = dependency_navigation_data(&source, &tokens, &parsed);
    let variant_refinement_source_index = navigation.variant_refinement_source_index;
    let file = IndexedFile {
        source,
        tokens: tokens.into(),
        module: identity.module,
        companion_target_module: None,
        uses: import_indexes.uses,
        external_uses: import_indexes.external_uses,
        bare_workspace_uses: Arc::new(BTreeSet::new()),
        bare_external_uses: Arc::new(BTreeSet::new()),
        import_aliases: import_indexes.import_aliases,
        external_import_aliases: import_indexes.external_import_aliases,
        explicit_import_alias_occurrences: import_indexes.explicit_alias_occurrences,
        qualified_import_resolutions: import_indexes.qualified_import_resolutions,
        schema_alias_external_imports: Vec::new(),
        workspace_imports: Vec::new(),
        invalid_declaration_names,
        recovery_symbols: Vec::new(),
        recovered_effect_declarations: navigation.recovered_effect_declarations,
        recovered_handler_declarations: navigation.recovered_handler_declarations,
        handler_reference_ranges: BTreeSet::new(),
        handler_operation_clause_references: Vec::new(),
        handler_operation_clause_body_ranges: navigation.handler_operation_clause_body_ranges,
        handler_clause_bindings_by_name: navigation.handler_clause_bindings_by_name,
        recovered_clause_bindings: OnceLock::new(),
        schema_operation_leaf_ranges: navigation.schema_operation_leaf_ranges,
        schema_composition_leaf_spans: navigation.schema_composition_leaf_spans,
        effect_reference_ranges: BTreeSet::new(),
        effect_operation_ranges: BTreeSet::new(),
        generic_effect_binders: Vec::new(),
        variant_refinement_final_ranges: variant_refinement_source_index.final_ranges,
        variant_refinement_final_range_by_base_range: variant_refinement_source_index
            .final_range_by_base_range,
        variant_refinement_type_argument_count_by_final_range: variant_refinement_source_index
            .type_argument_count_by_final_range,
        variant_refinement_union_group_index_by_final_range: variant_refinement_source_index
            .union_group_index_by_final_range,
        variant_refinement_union_final_range_groups: variant_refinement_source_index
            .union_final_range_groups,
        variant_refinement_type_argument_ranges_by_final_range:
            variant_refinement_source_index.type_argument_ranges_by_final_range,
        variant_refinement_type_parameter_contexts:
            variant_refinement_source_index.type_parameter_contexts,
        variant_refinement_type_parameter_context_index_by_final_range:
            variant_refinement_source_index.type_parameter_context_index_by_final_range,
        canonical_variant_refinement_type_arguments_by_final_range: BTreeMap::new(),
        constructor_reference_declaration_ranges: navigation
            .constructor_reference_declaration_ranges,
        classified_paths: ClassifiedPathIndex::default(),
        type_reference_locations: OnceLock::new(),
        navigation_isolated: identity.navigation_isolated,
        origin: IndexedOrigin::Package {
            identity: dependency.identity.as_str().to_string(),
            uri: uri.to_string(),
            exported,
            standard_library: dependency.standard_library,
        },
    };
    (file, parsed)
}

fn workspace_needs_path_classification(
    files: &[IndexedFile],
    module: &veln_ast::SurfaceModule,
) -> bool {
    // Qualified syntax needs `::`, but invalid imports can contribute
    // single-segment paths to the recovery classifier as well.
    files
        .iter()
        .any(|file| file.tokens.iter().any(|token| token.kind == TokenKind::DoubleColon))
        || module
            .invalid_names
            .iter()
            .any(|name| name.occurrence == veln_ast::NameOccurrence::PathSegment)
}

fn attach_classified_path_segments(
    files: &mut [IndexedFile],
    module: &veln_ast::SurfaceModule,
    project: &veln_ast::SurfaceModule,
) {
    #[cfg(test)]
    PATH_CLASSIFICATION_CONTEXTS.set(PATH_CLASSIFICATION_CONTEXTS.get() + 1);
    #[cfg(test)]
    record_dependency_path_classifications(
        files
            .iter()
            .filter(|file| matches!(file.origin, IndexedOrigin::Package { .. }))
            .count(),
    );
    #[cfg(test)]
    let segments = {
        let (segments, work) =
            veln_sema::classified_project_qualified_path_segments_with_context_and_work(
                module, project,
            );
        record_variant_refinement_classification_work(work);
        segments
    };
    #[cfg(not(test))]
    let segments =
        veln_sema::classified_project_qualified_path_segments_with_context(module, project);
    let mut segments_by_file = BTreeMap::<String, Vec<QualifiedPathSegment>>::new();
    for segment in segments {
        segments_by_file
            .entry(segment.span.file.as_str().to_string())
            .or_default()
            .push(segment);
    }
    for file in files.iter_mut() {
        file.classified_paths.segments = segments_by_file
            .remove(file.source.path().as_str())
            .unwrap_or_default();
        file.classified_paths.by_range = file
            .classified_paths
            .segments
            .iter()
            .map(|segment| {
                (
                    (segment.span.start.offset, segment.span.end.offset),
                    segment.clone(),
                )
            })
            .collect();
    }
    attach_canonical_variant_refinement_type_arguments(files, project);
}

fn attach_canonical_variant_refinement_type_arguments(
    files: &mut [IndexedFile],
    project: &veln_ast::SurfaceModule,
) {
    let mut annotations = Vec::<CanonicalVariantAnnotation<'_>>::new();
    let mut groups = Vec::<CanonicalVariantAnnotationGroup>::new();
    for (file_index, file) in files.iter().enumerate() {
        collect_file_canonical_variant_annotations(
            file_index,
            file,
            &mut annotations,
            &mut groups,
        );
    }
    #[cfg(test)]
    record_variant_refinement_canonical_annotation_bytes(
        annotations.iter().map(|(annotation, _, _)| annotation.len()).sum(),
    );
    let resolved =
        veln_sema::canonical_type_annotation_identities_with_context(project, &annotations);
    for (file_index, range, start, end) in groups {
        if let Some(identities) = resolved[start..end].iter().cloned().collect() {
            files[file_index]
                .canonical_variant_refinement_type_arguments_by_final_range
                .insert(range, identities);
        }
    }
}

type CanonicalVariantAnnotation<'a> = (&'a str, Option<&'a str>, &'a [String]);
type CanonicalVariantAnnotationGroup = (usize, (usize, usize), usize, usize);

fn collect_file_canonical_variant_annotations<'a>(
    file_index: usize,
    file: &'a IndexedFile,
    annotations: &mut Vec<CanonicalVariantAnnotation<'a>>,
    groups: &mut Vec<CanonicalVariantAnnotationGroup>,
) {
    let union_groups_are_constructor_only = classify_variant_refinement_union_groups(file);
    for (range, argument_ranges) in &file.variant_refinement_type_argument_ranges_by_final_range {
        let union_is_constructor_only = variant_refinement_range_is_constructor_only(
            file,
            range,
            &union_groups_are_constructor_only,
        );
        if !argument_ranges.is_empty() && union_is_constructor_only {
            continue;
        }
        let start = annotations.len();
        let type_parameters = file
            .variant_refinement_type_parameter_context_index_by_final_range
            .get(range)
            .and_then(|context_index| {
                file.variant_refinement_type_parameter_contexts
                    .get(*context_index)
            })
            .map_or(&[][..], Vec::as_slice);
        annotations.extend(argument_ranges.iter().map(|(start, end)| {
            (
                &file.source.text()[*start..*end],
                Some(file.module.as_str()),
                type_parameters,
            )
        }));
        groups.push((file_index, *range, start, annotations.len()));
    }
}

fn classify_variant_refinement_union_groups(file: &IndexedFile) -> Vec<bool> {
    file.variant_refinement_union_final_range_groups
        .iter()
        .map(|union_ranges| {
            record_variant_refinement_canonical_group_classification(union_ranges.len());
            union_ranges
                .iter()
                .all(|range| classified_range_is_constructor(file, range))
        })
        .collect()
}

fn variant_refinement_range_is_constructor_only(
    file: &IndexedFile,
    range: &(usize, usize),
    union_groups_are_constructor_only: &[bool],
) -> bool {
    file.variant_refinement_union_group_index_by_final_range
        .get(range)
        .and_then(|group_index| union_groups_are_constructor_only.get(*group_index))
        .copied()
        .unwrap_or_else(|| {
            record_variant_refinement_canonical_group_classification(1);
            classified_range_is_constructor(file, range)
        })
}

fn classified_range_is_constructor(file: &IndexedFile, range: &(usize, usize)) -> bool {
    file.classified_paths
        .by_range
        .get(range)
        .is_some_and(|segment| segment.role == veln_ast::NameClass::Constructor)
}

fn append_parsed_surface_module(
    merged: &mut veln_ast::SurfaceModule,
    file: &IndexedFile,
    parsed: &ParseOutput,
) {
    if file.navigation_isolated {
        return;
    }
    let mut module = veln_ast::lower_surface_ast(&parsed.tree);
    assign_module_name(&mut module, &file.module);
    if !parsed.diagnostics.is_empty() {
        module.uses.retain(|use_decl| !use_decl.recovered);
        let retained_use_name_ranges = module
            .uses
            .iter()
            .flat_map(|use_decl| {
                use_decl
                    .name_spans
                    .iter()
                    .chain(use_decl.alias_span.iter())
                    .map(|span| (span.start.offset, span.end.offset))
            })
            .collect::<BTreeSet<_>>();
        module.invalid_names.retain(|invalid| {
            retained_use_name_ranges
                .contains(&(invalid.span.start.offset, invalid.span.end.offset))
        });
        merged.uses.extend(module.uses);
        merged.invalid_names.extend(module.invalid_names);
        return;
    }
    append_surface_module(merged, module);
}

fn module_value_navigation_module(
    module: &veln_ast::SurfaceModule,
) -> veln_ast::SurfaceModule {
    let mut navigation = module.clone();
    for use_decl in &mut navigation.uses {
        if use_decl.package.as_deref() == Some("std") {
            prefix_standard_module(&mut use_decl.name);
        }
    }
    navigation
}

fn assign_standard_module_value_navigation_identity(
    module: &mut veln_ast::SurfaceModule,
    package: &str,
    module_name: &str,
) {
    let standard_module = format!("std::{module_name}");
    for value in &mut module.module_values {
        value.package_name = Some(package.to_string());
        value.module_name = Some(standard_module.clone());
    }
    for use_decl in &mut module.uses {
        use_decl.importing_package = Some(package.to_string());
        use_decl.module_name = Some(standard_module.clone());
        if use_decl.package.is_none() {
            prefix_standard_module(&mut use_decl.name);
        }
    }
}

fn prefix_standard_module(module: &mut String) {
    if !module.starts_with("std::") {
        *module = format!("std::{module}");
    }
}

pub(crate) fn empty_surface_module() -> veln_ast::SurfaceModule {
    veln_ast::SurfaceModule {
        module: None,
        uses: Vec::new(),
        aliases: Vec::new(),
        effects: Vec::new(),
        handlers: Vec::new(),
        schemas: Vec::new(),
        types: Vec::new(),
        module_values: Vec::new(),
        functions: Vec::new(),
        invalid_names: Vec::new(),
    }
}

fn append_surface_module(merged: &mut veln_ast::SurfaceModule, module: veln_ast::SurfaceModule) {
    merged.uses.extend(module.uses);
    merged.aliases.extend(module.aliases);
    merged.effects.extend(module.effects);
    merged.handlers.extend(module.handlers);
    merged.schemas.extend(module.schemas);
    merged.types.extend(module.types);
    merged.module_values.extend(module.module_values);
    merged.functions.extend(module.functions);
    merged.invalid_names.extend(module.invalid_names);
}

fn assign_module_name(module: &mut veln_ast::SurfaceModule, name: &str) {
    for use_decl in &mut module.uses {
        use_decl.module_name = Some(name.to_string());
    }
    for alias in &mut module.aliases {
        alias.module_name = Some(name.to_string());
    }
    for effect in &mut module.effects {
        effect.module_name = Some(name.to_string());
    }
    for handler in &mut module.handlers {
        handler.module_name = Some(name.to_string());
    }
    for type_decl in &mut module.types {
        type_decl.module_name = Some(name.to_string());
    }
    for schema in &mut module.schemas {
        schema.module_name = Some(name.to_string());
    }
    for value in &mut module.module_values {
        value.module_name = Some(name.to_string());
    }
    for function in &mut module.functions {
        function.module_name = Some(name.to_string());
    }
}

fn assign_package_name(module: &mut veln_ast::SurfaceModule, name: &str) {
    for use_decl in &mut module.uses {
        use_decl.importing_package = Some(name.to_string());
    }
    for alias in &mut module.aliases {
        alias.package_name = Some(name.to_string());
    }
    for effect in &mut module.effects {
        effect.package_name = Some(name.to_string());
    }
    for handler in &mut module.handlers {
        handler.package_name = Some(name.to_string());
    }
    for type_decl in &mut module.types {
        type_decl.package_name = Some(name.to_string());
    }
    for schema in &mut module.schemas {
        schema.package_name = Some(name.to_string());
    }
    for value in &mut module.module_values {
        value.package_name = Some(name.to_string());
    }
    for function in &mut module.functions {
        function.package_name = Some(name.to_string());
    }
}
