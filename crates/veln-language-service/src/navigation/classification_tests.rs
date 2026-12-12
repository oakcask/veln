use super::*;

#[test]
fn defer_block_openers_require_a_direct_cleanup_body_line() {
    let source = SourceFile::new(
        "main.veln",
        concat!(
            "defer\n",
            "fn main() -> ()\n",
            "  consume(defer)\n",
            "  consume(\n",
            "    defer\n",
            "  )\n",
            "  if true\n",
            "    defer\n",
            "  end\n",
            "  defer () # not a block opener\n",
            "  defer begin\n",
            "    ()\n",
            "  end\n",
            "  defer\n",
            "    ()\n",
            "  end\n",
            "  let call = consume(begin\n",
            "      defer\n",
            "        ()\n",
            "      end\n",
            "      ()\n",
            "    end)\n",
            "  let list = [begin\n",
            "      defer\n",
            "        ()\n",
            "      end\n",
            "      ()\n",
            "    end]\n",
            "  let record = { value: begin\n",
            "      defer\n",
            "        ()\n",
            "      end\n",
            "      ()\n",
            "    end }\n",
            "end\n",
        ),
    );
    let tokens = lex(&source).tokens;
    let openers = defer_block_openers(&tokens);
    let classified = tokens
        .iter()
        .enumerate()
        .filter(|(index, token)| token.kind == TokenKind::Defer && openers[*index])
        .map(|(_, token)| token.range.start)
        .collect::<Vec<_>>();
    let mut expected = vec![
        source.text().find("    defer\n  end").unwrap() + 4,
        source.text().find("  defer\n    ()").unwrap() + 2,
    ];
    expected.extend(
        source
            .text()
            .match_indices("      defer\n        ()")
            .map(|(offset, _)| offset + 6),
    );

    assert_eq!(classified, expected);
}

#[test]
fn scope_structure_classifies_each_token_once() {
    let source = SourceFile::new(
        "main.veln",
        concat!(
            "effect Adjust\n",
            "  amount(value: Int) -> Int\n",
            "end\n\n",
            "handler adjust() for Adjust\n",
            "  amount(value) => begin\n",
            "    defer\n",
            "      consume(value)\n",
            "    end\n",
            "    value\n",
            "  end\n",
            "end\n",
        ),
    );
    let tokens = lex(&source).tokens;
    let visits = Cell::new(0);

    let structure = scope_structure_with(&tokens, || visits.set(visits.get() + 1));

    assert_eq!(visits.get(), tokens.len());
    assert_eq!(
        structure
            .handler_operation_clause_headers
            .iter()
            .filter(|is_header| **is_header)
            .count(),
        1
    );
    assert_eq!(
        structure
            .defer_block_openers
            .iter()
            .filter(|is_opener| **is_opener)
            .count(),
        1
    );
}

#[test]
fn unqualified_workspace_navigation_does_not_build_a_classification_context() {
    let dependencies = IndexedDependencies::new_direct(vec![crate::tests::dependency_snapshot(
        "example/pkg",
        &[(
            "helper.veln",
            "use helper\npub fn answer() -> Int\n  42\nend\npub fn call() -> Int\n  helper::answer()\nend\n",
        )],
        ["helper.veln"],
    )]);
    assert!(!dependencies.files[0].classified_paths.segments.is_empty());
    let standard_library = IndexedDependencies::new_standard_library(None);
    for name in ["good", "Bad"] {
        let source = SourceFile::new(
            "main.veln",
            format!("fn {name}() -> Int\n  1\nend\nfn caller() -> Int\n  {name}()\nend\n"),
        );
        let (file, _, parsed) = index_workspace_source(source.clone());
        let mut module = empty_surface_module();
        append_parsed_surface_module(&mut module, &file, &parsed);
        let mut project = module.clone();
        append_surface_module(&mut project, dependencies.module.clone());
        assert!(
            veln_sema::classified_project_qualified_path_segments_with_context(&module, &project)
                .is_empty(),
        );
        PATH_CLASSIFICATION_CONTEXTS.set(0);
        let index = Arc::new(SymbolIndex::new(
            vec![source],
            &dependencies,
            &standard_library,
        ));
        assert!(
            index
                .symbol_at_position(
                    "main.veln",
                    &SourcePosition {
                        source: SourcePath::new("main.veln"),
                        line: 5,
                        column: 3,
                    },
                )
                .is_some(),
            "unqualified function selection must preserve recovery for {name}",
        );
        assert_eq!(PATH_CLASSIFICATION_CONTEXTS.get(), 0);
    }
}

#[test]
fn dependency_path_classification_stays_with_its_source() {
    let standard_library = crate::tests::standard_library_snapshot(
        &[
            (
                "first.veln",
                "use first\npub fn target() -> Int\n  1\nend\npub fn call() -> Int\n  first::target()\nend\n",
            ),
            (
                "second.veln",
                "use second\npub fn target() -> Int\n  2\nend\npub fn call() -> Int\n  second::target()\nend\n",
            ),
        ],
        ["first.veln", "second.veln"],
    );
    let dependencies = IndexedDependencies::new_standard_library(Some(standard_library));

    for (path, qualifier) in [("first.veln", "first"), ("second.veln", "second")] {
        let file = dependencies
            .files
            .iter()
            .find(|file| file.source.path().as_str() == path)
            .expect("dependency source should be indexed");
        assert!(!file.classified_paths.segments.is_empty());
        assert!(
            file.classified_paths
                .segments
                .iter()
                .all(|segment| segment.span.file.as_str() == path)
        );
        assert!(file.classified_paths.segments.iter().any(|segment| {
            &file.source.text()[segment.span.start.offset..segment.span.end.offset] == qualifier
        }));
    }
}

#[test]
fn dependency_schema_operation_skips_workspace_path_classification() {
    let snapshot = schema_dependency_snapshot(concat!(
        "use wire from \"example/dep\"\n\n",
        "fn read(view: ByteView) -> ()\n",
        "  decode wire::Packet from view at byte_offset(0)?\n",
        "end\n",
    ));

    PATH_CLASSIFICATION_CONTEXTS.set(0);
    let result = navigate_at(&snapshot, 4, 16).expect("dependency schema operation should resolve");

    assert_eq!(result.selected_symbol.name, "Packet");
    assert_eq!(PATH_CLASSIFICATION_CONTEXTS.get(), 1);
    assert!(!snapshot.navigation_index_is_prepared());
}

#[test]
fn dependency_schema_composition_uses_schema_navigation_index() {
    let snapshot = schema_dependency_snapshot(concat!(
        "use wire from \"example/dep\"\n\n",
        "schema Frame\n",
        "  packet: wire::Packet\n",
        "end\n",
    ));

    let result = navigate_at(&snapshot, 4, 17).expect("schema composition should resolve");

    assert_eq!(result.selected_symbol.name, "Packet");
    assert!(navigate_at(&snapshot, 4, 11).is_none());
    assert!(!snapshot.navigation_index_is_prepared());
}

#[test]
fn dependency_type_annotation_uses_general_navigation_index() {
    let snapshot = EffectiveProjectSnapshot::with_direct_dependencies(
        vec![SourceFile::new(
            "main.veln",
            concat!(
                "use model from \"example/dep\"\n\n",
                "fn read(input: model::Shared) -> model::Shared\n",
                "  input\n",
                "end\n",
            ),
        )],
        vec![crate::tests::dependency_snapshot(
            "example/dep",
            &[("model.veln", "pub type Shared\nend\n")],
            ["model.veln"],
        )],
    );

    let result = navigate_at(&snapshot, 3, 23).expect("dependency type should resolve");

    assert_eq!(result.selected_symbol.kind, SymbolKind::Type);
    assert!(snapshot.navigation_index_is_prepared());
}

#[test]
fn invalid_schema_composition_does_not_prepare_general_navigation() {
    let snapshot =
        schema_dependency_snapshot("schema Broken\n  packet: wire::Packet unexpected\nend\n");

    assert!(navigate_at(&snapshot, 2, 17).is_none());
    assert!(navigate_at(&snapshot, 2, 16).is_none());
    assert!(!snapshot.navigation_index_is_prepared());
}

#[test]
fn schema_operation_recovery_retains_local_binding_selection() {
    let snapshot = EffectiveProjectSnapshot::new(vec![SourceFile::new(
        "main.veln",
        concat!(
            "fn read(Packet: Int, view: ByteView) -> ()\n",
            "  decode Packet from view at byte_offset(0)?\n",
            "end\n",
        ),
    )]);

    let result = navigate_at(&snapshot, 2, 10).expect("local binding should resolve");

    assert_eq!(result.selected_symbol.kind, SymbolKind::ValueBinding);
    assert!(!snapshot.navigation_index_is_prepared());
}

#[test]
fn unsupported_import_selection_does_not_prepare_navigation() {
    let snapshot = EffectiveProjectSnapshot::new(vec![SourceFile::new(
        "main.veln",
        "use lib::wire from \"example/dep\"\n",
    )]);

    assert!(navigate_at(&snapshot, 1, 10).is_none());
    assert!(!snapshot.navigation_index_is_prepared());
}

fn schema_dependency_snapshot(source_text: &str) -> EffectiveProjectSnapshot {
    EffectiveProjectSnapshot::with_direct_dependencies(
        vec![SourceFile::new("main.veln", source_text)],
        vec![crate::tests::dependency_snapshot(
            "example/dep",
            &[("wire.veln", "pub schema Packet\n  value: Int\nend\n")],
            ["wire.veln"],
        )],
    )
}

fn navigate_at(
    snapshot: &EffectiveProjectSnapshot,
    line: usize,
    column: usize,
) -> Option<NavigationResult> {
    navigate(
        snapshot,
        SourcePosition {
            source: SourcePath::new("main.veln"),
            line,
            column,
        },
    )
}

#[test]
fn workspace_classification_matches_sema_for_qualified_and_invalid_paths() {
    let dependencies = IndexedDependencies::new_direct(Vec::new());
    let standard_library = IndexedDependencies::new_standard_library(None);
    for text in [
        "use main\npub fn target() -> Int\n  1\nend\nfn caller() -> Int\n  main::target()\nend\n",
        "use main\npub fn target() -> Int\n  1\nend\nfn caller() -> Int\n  Main::target()\nend\n",
        "use Bad\nfn caller() -> Int\n  1\nend\n",
        "use Bad.foo\nfn caller() -> Int\n  1\nend\n",
        "pub type Item\n  pub Ready\nend\nfn caller(value: main::Item) -> main::Item\n  main::Item::Ready\nend\n",
    ] {
        let source = SourceFile::new("main.veln", text);
        let (file, _, parsed) = index_workspace_source(source.clone());
        assert!(parsed.diagnostics.is_empty(), "{:?}", parsed.diagnostics);
        let mut module = empty_surface_module();
        append_parsed_surface_module(&mut module, &file, &parsed);
        let expected = veln_sema::classified_project_qualified_path_segments(&module);
        assert!(!expected.is_empty(), "fixture must classify a path: {text}");
        let index = SymbolIndex::new(vec![source], &dependencies, &standard_library);
        assert_eq!(index.files[0].classified_paths.segments, expected, "{text}");
    }
}

#[test]
fn classified_navigation_symbols_match_written_roles_for_valid_and_recovered_paths() {
    let dependencies = IndexedDependencies::new_direct(Vec::new());
    let standard_library = IndexedDependencies::new_standard_library(None);
    let sources = vec![
        SourceFile::new(
            "api.veln",
            concat!(
                "pub type Item\n pub Ready\nend\n",
                "pub type Alias = Item\n",
                "pub let item: Item = Ready\n",
                "pub fn target() -> Int\n 1\nend\n",
                "pub fn selected = target\n",
            ),
        ),
        SourceFile::new(
            "main.veln",
            concat!(
                "use api as picked\n",
                "fn caller(value: api::Item) -> api::Alias\n",
                " let a = api::target()\n let b = api::selected\n",
                " let c = api::item\n let d = api::Item::Ready\n",
                " let e = picked::target()\n let f = Api::target()\n",
                " let g = api::missing\n api::Item::Ready\nend\n",
            ),
        ),
    ];
    let index = SymbolIndex::new(sources, &dependencies, &standard_library);
    let mut roles = BTreeSet::new();
    let mut resolved = 0;
    let mut unresolved = 0;
    for file in &index.files {
        for (token_index, token) in file.tokens.iter().enumerate() {
            let selection = file.source.span(token.range);
            let name = &file.source.text()[token.range.start..token.range.end];
            let Some(classified) = index.classified_qualified_segment(
                file,
                &file.tokens,
                token_index,
                name,
                &selection,
            ) else {
                continue;
            };
            if let Some(symbol) = &classified.symbol {
                assert!(
                    segment_role_matches_symbol(&classified.segment, symbol),
                    "{name}: {classified:?}"
                );
                roles.insert(format!("{:?}", classified.segment.role));
                resolved += 1;
            } else {
                unresolved += 1;
            }
        }
    }
    assert!(resolved >= 6, "resolved={resolved}, roles={roles:?}");
    assert!(unresolved > 0);
    for expected in ["Type", "Function", "Constructor", "ValueBinding"] {
        assert!(roles.contains(expected), "missing {expected}: {roles:?}");
    }
}

fn self_role_for_symbol(symbol: Option<&Symbol>) -> Option<NameClass> {
    match symbol? {
        Symbol::ImportAlias(_) => None,
        Symbol::Schema(_)
        | Symbol::SchemaAlias(_)
        | Symbol::Effect(_)
        | Symbol::Handler(_)
        | Symbol::EffectOperation(_) => None,
        Symbol::Type(_) | Symbol::TypeAlias(_) => Some(NameClass::Type),
        Symbol::Function(_) => Some(NameClass::Function),
        Symbol::ModuleValue(_) => Some(NameClass::ValueBinding),
        Symbol::Constructor(_) => Some(NameClass::Constructor),
        Symbol::Recovery(symbol) => symbol.name_class(),
        Symbol::Local(_) => None,
    }
}

fn segment_role_matches_symbol(segment: &QualifiedPathSegment, symbol: &Symbol) -> bool {
    if self_role_for_symbol(Some(symbol)).is_some_and(|role| role == segment.role) {
        return true;
    }
    matches!(
        (segment.role, symbol),
        (NameClass::ValueBinding, Symbol::Function(_))
    )
}
