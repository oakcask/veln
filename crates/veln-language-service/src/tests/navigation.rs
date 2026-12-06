
    #[test]
    fn repeated_navigation_reuses_the_prepared_symbol_index() {
        let snapshot = EffectiveProjectSnapshot::new(vec![source(
            "main.veln",
            "fn identity(value: Int) -> Int\n  identity(value)\nend\n",
        )]);

        let first_index = snapshot.navigation_index();
        let first = navigate(
            &snapshot,
            SourcePosition {
                source: SourcePath::new("main.veln"),
                line: 2,
                column: 4,
            },
        )
        .unwrap();
        let second_index = snapshot.navigation_index();
        let second = navigate(
            &snapshot,
            SourcePosition {
                source: SourcePath::new("main.veln"),
                line: 2,
                column: 4,
            },
        )
        .unwrap();

        assert!(Arc::ptr_eq(&first_index, &second_index));
        assert_eq!(first, second);
    }

    #[test]
    fn reference_tokens_follow_overlay_snapshots_without_changing_saved_references() {
        let saved = EffectiveProjectSnapshot::new(vec![source(
            "main.veln",
            "fn identity(value: Int) -> Int\n  identity(value)\nend\n",
        )]);
        let original = query_snapshot(&saved, "main.veln", 1, 4).unwrap();
        let overlay = saved.with_workspace_overlays([source(
            "main.veln",
            concat!(
                "# identity(value) is only a comment\n",
                "fn identity(value: Int) -> Int\n",
                "  let copy = value\n",
                "  identity(copy)\n",
                "end\n",
            ),
        )]);

        let function = query_snapshot(&overlay, "main.veln", 2, 4).unwrap();
        assert_eq!(locations(&function.references), [("main.veln", 4, 3)]);
        assert_eq!(query_snapshot(&saved, "main.veln", 1, 4).unwrap(), original);
        assert_eq!(locations(&original.references), [("main.veln", 2, 3)]);
    }

    #[test]
    fn function_definition_and_references_are_deterministic() {
        let result = query(
            vec![
                source(
                    "math.test.veln",
                    "use math\n\ntest companion() -> Int\n  math::increment(1)\nend\n",
                ),
                source(
                    "math.veln",
                    "fn increment(value: Int) -> Int\n  increment(value - 1)\nend\n",
                ),
            ],
            "math.test.veln",
            4,
            11,
        )
        .unwrap();

        assert_eq!(result.selected_symbol.kind, SymbolKind::Function);
        assert_location(&result.definition, "math.veln", 1, 4);
        assert_eq!(
            locations(&result.references),
            [("math.test.veln", 4, 9), ("math.veln", 2, 3)]
        );
    }

    #[test]
    fn invalid_function_recovery_navigation_links_declaration_and_in_scope_uses() {
        let result = query(
            vec![source(
                "main.veln",
                concat!(
                    "fn Bad() -> Int\n",
                    "  Bad()\n",
                    "end\n\n",
                    "fn caller() -> Int\n",
                    "  Bad()\n",
                    "end\n",
                ),
            )],
            "main.veln",
            6,
            4,
        )
        .unwrap();

        assert!(result.is_recovery);
        assert_eq!(result.selected_symbol.kind, SymbolKind::Function);
        assert_location(&result.definition, "main.veln", 1, 4);
        assert_eq!(
            locations(&result.references),
            [("main.veln", 2, 3), ("main.veln", 6, 3)]
        );

        let declaration = query(
            vec![source(
                "main.veln",
                concat!(
                    "fn Bad() -> Int\n",
                    "  Bad()\n",
                    "end\n\n",
                    "fn caller() -> Int\n",
                    "  Bad()\n",
                    "end\n",
                ),
            )],
            "main.veln",
            1,
            4,
        )
        .unwrap();
        assert!(declaration.is_recovery);
        assert_eq!(declaration.selection, declaration.definition.span);
        assert_eq!(declaration.references, result.references);
    }

    #[test]
    fn invalid_declaration_recovery_navigation_covers_source_declaration_forms() {
        struct Case {
            name: &'static str,
            text: &'static str,
            kind: SymbolKind,
            declaration: (usize, usize),
            use_position: (usize, usize),
            references: &'static [(usize, usize)],
        }

        let cases = [
            Case {
                name: "constructor",
                text: concat!(
                    "type Item\n",
                    "  value(input: Int)\n",
                    "end\n\n",
                    "fn read() -> Item\n",
                    "  value(1)\n",
                    "end\n",
                ),
                kind: SymbolKind::Constructor,
                declaration: (2, 3),
                use_position: (6, 4),
                references: &[(6, 3)],
            },
            Case {
                name: "test",
                text: concat!(
                    "test Bad() -> Int\n",
                    "  Bad()\n",
                    "end\n\n",
                    "fn read() -> Int\n",
                    "  Bad()\n",
                    "end\n",
                ),
                kind: SymbolKind::Function,
                declaration: (1, 6),
                use_position: (6, 4),
                references: &[(2, 3), (6, 3)],
            },
            Case {
                name: "public type alias",
                text: concat!(
                    "type Item\n",
                    "  Value\n",
                    "end\n\n",
                    "pub type item_alias = Item\n\n",
                    "fn read(value: item_alias) -> item_alias\n",
                    "  value\n",
                    "end\n",
                ),
                kind: SymbolKind::Type,
                declaration: (5, 10),
                use_position: (7, 20),
                references: &[(7, 16), (7, 31)],
            },
            Case {
                name: "public function alias",
                text: concat!(
                    "fn target() -> Int\n",
                    "  1\n",
                    "end\n\n",
                    "pub fn BadAlias = target\n\n",
                    "fn read() -> Int\n",
                    "  BadAlias()\n",
                    "end\n",
                ),
                kind: SymbolKind::Function,
                declaration: (5, 8),
                use_position: (8, 4),
                references: &[(8, 3)],
            },
        ];

        for case in cases {
            let sources = vec![source("main.veln", case.text)];
            let from_use = query(
                sources.clone(),
                "main.veln",
                case.use_position.0,
                case.use_position.1,
            )
            .unwrap_or_else(|| panic!("{} use should select recovery", case.name));
            assert!(from_use.is_recovery, "{} use selected a valid symbol", case.name);
            assert_eq!(from_use.selected_symbol.kind, case.kind, "{}", case.name);
            assert_location(
                &from_use.definition,
                "main.veln",
                case.declaration.0,
                case.declaration.1,
            );
            assert_eq!(
                locations(&from_use.references),
                case
                    .references
                    .iter()
                    .map(|(line, column)| ("main.veln", *line, *column))
                    .collect::<Vec<_>>(),
                "{}",
                case.name
            );

            let from_declaration = query(
                sources,
                "main.veln",
                case.declaration.0,
                case.declaration.1,
            )
            .unwrap_or_else(|| panic!("{} declaration should select recovery", case.name));
            assert!(from_declaration.is_recovery);
            assert_eq!(from_declaration.selected_symbol.kind, case.kind, "{}", case.name);
            assert_eq!(from_declaration.selection, from_declaration.definition.span);
            assert_eq!(
                from_declaration.references, from_use.references,
                "{}",
                case.name
            );
        }
    }

    #[test]
    fn invalid_function_recovery_reference_lookup_prepares_scopes_once() {
        let work = [200, 400, 800].map(|linked_calls| {
            let mut source_text = String::from("fn Bad() -> Int\n");
            for _ in 0..linked_calls {
                source_text.push_str("  Bad()\n");
            }
            source_text.push_str("end\n");
            let snapshot =
                EffectiveProjectSnapshot::new(vec![source("main.veln", &source_text)]);
            reset_function_scope_collections();
            reset_handler_clause_binding_token_visits();
            reset_handler_clause_scope_token_visits();
            let started = std::time::Instant::now();

            let result = query_snapshot(&snapshot, "main.veln", 1, 4).unwrap();

            assert!(result.is_recovery);
            assert_eq!(result.references.len(), linked_calls);
            assert_eq!(function_scope_collections(), 1);
            let work = handler_clause_binding_token_visits() + handler_clause_scope_token_visits();
            eprintln!("recovery references: calls={linked_calls} elapsed={:?} scope_and_binding_visits={work}", started.elapsed());
            work
        });
        assert!(work[0] > 0);
        assert!(
            work[1] <= work[0] * 2 + 64 && work[2] <= work[1] * 2 + 64,
            "reference lookup must reuse prepared scopes and handler bindings: {work:?}"
        );
    }

    #[test]
    fn definition_lookup_skips_reference_collection() {
        let mut source_text = String::from("fn Bad() -> Int\n");
        for _ in 0..800 {
            source_text.push_str("  Bad()\n");
        }
        source_text.push_str("end\n");
        let snapshot =
            EffectiveProjectSnapshot::new(vec![source("main.veln", &source_text)]);
        reset_function_scope_collections();

        let definition = definition_at(
            &snapshot,
            SourcePosition {
                source: SourcePath::new("main.veln"),
                line: 1,
                column: 4,
            },
        )
        .unwrap();

        assert_location(&definition, "main.veln", 1, 4);
        assert_eq!(function_scope_collections(), 0);
    }

    #[test]
    fn invalid_recovery_navigation_keeps_valid_symbol_precedence() {
        let result = query(
            vec![source(
                "main.veln",
                concat!(
                    "type Item\n",
                    "  byte(value: Int)\n",
                    "end\n\n",
                    "fn byte() -> Int\n",
                    "  2\n",
                    "end\n\n",
                    "fn caller(Bad: fn() -> Int) -> Int\n",
                    "  byte()\n",
                    "end\n",
                ),
            )],
            "main.veln",
            10,
            4,
        )
        .unwrap();

        assert!(!result.is_recovery);
        assert_eq!(result.selected_symbol.kind, SymbolKind::Function);
        assert_location(&result.definition, "main.veln", 5, 4);
    }

    #[test]
    fn valid_bare_nullary_constructor_expression_precedes_invalid_binding_recovery() {
        let result = query(
            vec![source(
                "main.veln",
                concat!(
                    "type Item\n",
                    "  Value\n",
                    "end\n\n",
                    "fn main(Value: Int) -> Item\n",
                    "  Value\n",
                    "end\n",
                ),
            )],
            "main.veln",
            6,
            4,
        )
        .unwrap();

        assert!(!result.is_recovery);
        assert_eq!(result.selected_symbol.kind, SymbolKind::Constructor);
        assert_location(&result.definition, "main.veln", 2, 3);
    }

    #[test]
    fn valid_bare_nullary_constructor_pattern_precedes_invalid_function_recovery() {
        let result = query(
            vec![source(
                "main.veln",
                concat!(
                    "type Item\n",
                    "  Value\n",
                    "end\n\n",
                    "fn Value() -> Int\n",
                    "  1\n",
                    "end\n\n",
                    "fn read(item: Item) -> Int\n",
                    "  match item\n",
                    "    Value => 1\n",
                    "  end\n",
                    "end\n",
                ),
            )],
            "main.veln",
            11,
            6,
        )
        .unwrap();

        assert!(!result.is_recovery);
        assert_eq!(result.selected_symbol.kind, SymbolKind::Constructor);
        assert_location(&result.definition, "main.veln", 2, 3);
    }

    #[test]
    fn valid_bare_nullary_constructor_pattern_precedes_invalid_binding_recovery() {
        let result = query(
            vec![source(
                "main.veln",
                concat!(
                    "type Item\n",
                    "  Value\n",
                    "end\n\n",
                    "fn read(Value: Int, item: Item) -> Int\n",
                    "  match item\n",
                    "    Value => Value\n",
                    "  end\n",
                    "end\n",
                ),
            )],
            "main.veln",
            7,
            6,
        )
        .unwrap();

        assert!(!result.is_recovery);
        assert_eq!(result.selected_symbol.kind, SymbolKind::Constructor);
        assert_location(&result.definition, "main.veln", 2, 3);
    }

    #[test]
    fn multiple_invalid_recovery_records_are_not_selected() {
        let result = query(
            vec![source(
                "main.veln",
                concat!(
                    "fn Bad() -> Int\n",
                    "  1\n",
                    "end\n\n",
                    "fn Bad() -> Int\n",
                    "  2\n",
                    "end\n\n",
                    "fn caller() -> Int\n",
                    "  Bad()\n",
                    "end\n",
                ),
            )],
            "main.veln",
            10,
            4,
        );

        assert!(result.is_none());
    }

    #[test]
    fn ambiguous_invalid_declarations_are_not_selected_at_declaration_positions() {
        let sources = vec![source(
            "main.veln",
            concat!(
                "fn Bad() -> Int\n",
                "  1\n",
                "end\n\n",
                "fn Bad() -> Int\n",
                "  2\n",
                "end\n",
            ),
        )];

        assert!(query(sources.clone(), "main.veln", 1, 4).is_none());
        assert!(query(sources, "main.veln", 5, 4).is_none());
    }

    #[test]
    fn valid_callable_parameter_selects_local_symbol_at_call_site() {
        let result = query(
            vec![source(
                "main.veln",
                concat!(
                    "type Item\n",
                    "  byte(value: Int)\n",
                    "end\n\n",
                    "fn caller(byte: fn() -> Int) -> Int\n",
                    "  byte()\n",
                    "end\n",
                ),
            )],
            "main.veln",
            6,
            4,
        )
        .unwrap();

        assert!(!result.is_recovery);
        assert_eq!(result.selected_symbol.kind, SymbolKind::ValueBinding);
        assert_location(&result.definition, "main.veln", 5, 11);
        assert_eq!(locations(&result.references), [("main.veln", 6, 3)]);
    }

    #[test]
    fn valid_local_let_binding_selects_local_symbol_after_initializer() {
        let result = query(
            vec![source(
                "main.veln",
                concat!(
                    "fn target() -> Int\n",
                    "  1\n",
                    "end\n\n",
                    "fn read() -> Int\n",
                    "  let worker: fn() -> Int = target\n",
                    "  worker()\n",
                    "end\n",
                ),
            )],
            "main.veln",
            7,
            4,
        )
        .unwrap();

        assert_eq!(result.selected_symbol.kind, SymbolKind::ValueBinding);
        assert_location(&result.definition, "main.veln", 6, 7);
        assert_eq!(locations(&result.references), [("main.veln", 7, 3)]);
    }

    #[test]
    fn invalid_local_binding_recovery_stays_in_lexical_scope() {
        let result = query(
            vec![source(
                "main.veln",
                concat!(
                    "fn main(input: Int) -> Int\n",
                    "  let Bad = input\n",
                    "  Bad\n",
                    "end\n\n",
                    "fn other() -> Int\n",
                    "  Bad\n",
                    "end\n",
                ),
            )],
            "main.veln",
            3,
            4,
        )
        .unwrap();

        assert!(result.is_recovery);
        assert_eq!(result.selected_symbol.kind, SymbolKind::ValueBinding);
        assert_location(&result.definition, "main.veln", 2, 7);
        assert_eq!(locations(&result.references), [("main.veln", 3, 3)]);
        assert!(query(
            vec![source(
                "main.veln",
                concat!(
                    "fn main(input: Int) -> Int\n",
                    "  let Bad = input\n",
                    "  Bad\n",
                    "end\n\n",
                    "fn other() -> Int\n",
                    "  Bad\n",
                    "end\n",
                ),
            )],
            "main.veln",
            7,
            4,
        )
        .is_none());
    }

    #[test]
    fn invalid_local_binding_recovery_starts_after_declaration_initializer() {
        let sources = vec![source(
            "main.veln",
            concat!(
                "fn main(input: Int) -> Int\n",
                "  let Bad = Bad\n",
                "  Bad\n",
                "end\n",
            ),
        )];

        assert!(query(sources.clone(), "main.veln", 2, 14).is_none());

        let result = query(sources, "main.veln", 3, 4).unwrap();
        assert!(result.is_recovery);
        assert_eq!(result.selected_symbol.kind, SymbolKind::ValueBinding);
        assert_location(&result.definition, "main.veln", 2, 7);
        assert_eq!(locations(&result.references), [("main.veln", 3, 3)]);
    }

    #[test]
    fn local_binding_scope_starts_after_a_multiline_initializer() {
        let sources = vec![source(
            "main.veln",
            concat!(
                "fn value() -> Int\n",
                "  1\n",
                "end\n\n",
                "fn main() -> Int\n",
                "  let value: Int = begin\n",
                "    value()\n",
                "  end\n",
                "  value\n",
                "end\n",
            ),
        )];

        let initializer = query(sources.clone(), "main.veln", 7, 6).unwrap();
        assert_eq!(initializer.selected_symbol.kind, SymbolKind::Function);
        assert_location(&initializer.definition, "main.veln", 1, 4);
        assert_eq!(locations(&initializer.references), [("main.veln", 7, 5)]);

        let local = query(sources, "main.veln", 9, 4).unwrap();
        assert_eq!(local.selected_symbol.kind, SymbolKind::ValueBinding);
        assert_location(&local.definition, "main.veln", 6, 7);
        assert_eq!(locations(&local.references), [("main.veln", 9, 3)]);
    }

    #[test]
    fn expression_position_defer_preserves_later_navigation_and_rename() {
        struct Case {
            invalid_call: &'static str,
            local_line: usize,
            use_line: usize,
        }

        for case in [
            Case {
                invalid_call: "  consume(defer)\n",
                local_line: 3,
                use_line: 4,
            },
            Case {
                invalid_call: "  consume(\n    defer\n  )\n",
                local_line: 5,
                use_line: 6,
            },
        ] {
            let sources = vec![source(
                "main.veln",
                &format!(
                    "fn main(input: Int) -> Int\n{}  let local = input\n  local + input\nend\n",
                    case.invalid_call
                ),
            )];

            let parameter = query(sources.clone(), "main.veln", case.use_line, 11).unwrap();
            assert_eq!(parameter.selected_symbol.kind, SymbolKind::ValueBinding);
            assert_location(&parameter.definition, "main.veln", 1, 9);
            assert_eq!(
                locations(&parameter.references),
                [
                    ("main.veln", case.local_line, 15),
                    ("main.veln", case.use_line, 11),
                ]
            );
            assert!(validate_rename(&parameter, "renamed_input").is_ok());

            let local = query(sources, "main.veln", case.use_line, 4).unwrap();
            assert_eq!(local.selected_symbol.kind, SymbolKind::ValueBinding);
            assert_location(&local.definition, "main.veln", case.local_line, 7);
            assert_eq!(
                locations(&local.references),
                [("main.veln", case.use_line, 3)]
            );
            assert!(validate_rename(&local, "renamed_local").is_ok());
        }
    }

    #[test]
    fn short_defer_navigation_keeps_registration_binding_identity_after_shadowing() {
        let sources = vec![source("main.veln", concat!(
            "fn consume(value: Int) -> ()\n ()\nend\n",
            "fn main() -> Int\n",
            "  let label = 1\n",
            "  defer consume(label)\n",
            "  let label = 2\n",
            "  label\nend\n",
        ))];
        let captured = query(sources.clone(), "main.veln", 6, 18).unwrap();
        assert_location(&captured.definition, "main.veln", 5, 7);
        assert_eq!(locations(&captured.references), [("main.veln", 6, 17)]);
        assert!(validate_rename(&captured, "saved").is_ok());
        let later = query(sources, "main.veln", 8, 4).unwrap();
        assert_location(&later.definition, "main.veln", 7, 7);
        assert_eq!(locations(&later.references), [("main.veln", 8, 3)]);
    }

    #[test]
    fn handler_clause_begin_local_links_deferred_and_tail_uses() {
        let result = query(
            vec![source(
                "main.veln",
                concat!(
                    "effect Ask\n",
                    "  value() -> Int\n",
                    "end\n\n",
                    "handler ask() for Ask\n",
                    "  value() => begin\n",
                    "    let captured = 1\n",
                    "    defer\n",
                    "      captured\n",
                    "    end\n",
                    "    captured\n",
                    "  end\n",
                    "end\n",
                ),
            )],
            "main.veln",
            9,
            8,
        )
        .unwrap();

        assert_eq!(result.selected_symbol.kind, SymbolKind::ValueBinding);
        assert_location(&result.definition, "main.veln", 7, 9);
        assert_eq!(
            locations(&result.references),
            [("main.veln", 9, 7), ("main.veln", 11, 5)]
        );
        assert!(validate_rename(&result, "saved").is_ok());
    }

    #[test]
    fn embedded_begin_cleanup_preserves_local_scopes_across_delimiters() {
        for (opener, closer) in [
            ("consume(begin", "end)"),
            ("[begin", "end]"),
            ("{ value: begin", "end }"),
        ] {
            let sources = vec![source(
                "main.veln",
                &format!(
                    concat!(
                        "fn cleanup(value: Int) -> ()\n",
                        "  ()\n",
                        "end\n\n",
                        "fn consume(value: Int) -> Int\n",
                        "  value\n",
                        "end\n\n",
                        "fn choose(input: Int) -> Int\n",
                        "  let outer = input\n",
                        "  let result = {opener}\n",
                        "    let captured = outer\n",
                        "    defer\n",
                        "      cleanup(captured)\n",
                        "    end\n",
                        "    captured\n",
                        "  {closer}\n",
                        "  outer\n",
                        "end\n",
                    ),
                    opener = opener,
                    closer = closer,
                ),
            )];

            let captured = query(sources.clone(), "main.veln", 14, 16).unwrap();
            assert_eq!(captured.selected_symbol.kind, SymbolKind::ValueBinding);
            assert_location(&captured.definition, "main.veln", 12, 9);
            assert_eq!(
                locations(&captured.references),
                [("main.veln", 14, 15), ("main.veln", 16, 5)]
            );
            assert!(validate_rename(&captured, "saved").is_ok());

            let outer = query(sources, "main.veln", 18, 4).unwrap();
            assert_eq!(outer.selected_symbol.kind, SymbolKind::ValueBinding);
            assert_location(&outer.definition, "main.veln", 10, 7);
            assert_eq!(
                locations(&outer.references),
                [("main.veln", 12, 20), ("main.veln", 18, 3)]
            );
        }
    }

    #[test]
    fn cleanup_region_local_binding_scope_index_grows_linearly() {
        fn token_visits(binding_count: usize) -> usize {
            let mut source_text = String::from(
                "fn main(input: Int) -> Int\n  let region: Int = begin\n    input\n  end\n",
            );
            for index in 0..binding_count {
                source_text.push_str(&format!("  let value{index}: Int = input\n"));
            }
            source_text.push_str(&format!("  value{}\nend\n", binding_count - 1));
            let snapshot =
                EffectiveProjectSnapshot::new(vec![source("main.veln", &source_text)]);
            reset_local_binding_scope_token_visits();

            let result = query_snapshot(
                &snapshot,
                "main.veln",
                binding_count + 5,
                4,
            )
            .expect("last local binding should resolve");
            assert_eq!(result.selected_symbol.kind, SymbolKind::ValueBinding);
            local_binding_scope_token_visits()
        }

        let smaller = token_visits(128);
        let larger = token_visits(256);

        assert!(smaller > 0);
        assert!(larger > smaller);
        assert!(larger <= smaller * 2 + 32, "{smaller} -> {larger}");
    }

    #[test]
    fn malformed_same_line_let_scope_index_grows_linearly() {
        fn token_visits(let_count: usize) -> usize {
            let mut source_text = String::from("fn main(input: Int) -> Int\n  input\n  ");
            for _ in 0..let_count {
                source_text.push_str("let ");
            }
            source_text.push_str("\nend\n");
            let snapshot =
                EffectiveProjectSnapshot::new(vec![source("main.veln", &source_text)]);
            reset_local_binding_scope_token_visits();

            let result = query_snapshot(&snapshot, "main.veln", 2, 4)
                .expect("function parameter should resolve before malformed input");
            assert_eq!(result.selected_symbol.kind, SymbolKind::ValueBinding);
            local_binding_scope_token_visits()
        }

        let smaller = token_visits(128);
        let larger = token_visits(256);

        eprintln!("same-line let indexing: 128={smaller} visits, 256={larger} visits");
        assert!(smaller > 0);
        assert!(larger > smaller);
        assert!(larger <= smaller * 2 + 32, "{smaller} -> {larger}");
    }

    #[test]
    fn local_reference_scope_lookup_is_linear_with_preceding_functions_and_references() {
        fn candidate_visits(size: usize) -> usize {
            let mut source_text = String::new();
            for index in 0..size {
                source_text.push_str(&format!(
                    "fn prior{index}() -> ()\n  ()\nend\n\n"
                ));
            }
            let main_line = source_text.lines().count() + 1;
            source_text.push_str("fn main(input: Int) -> Int\n  let selected = input\n");
            for _ in 0..size {
                source_text.push_str("  selected\n");
            }
            source_text.push_str("end\n");
            let snapshot = EffectiveProjectSnapshot::new(vec![source("main.veln", &source_text)]);
            reset_local_reference_scope_candidate_visits();

            let result = query_snapshot(&snapshot, "main.veln", main_line + size + 1, 4)
                .expect("last local reference should resolve");
            assert_eq!(result.references.len(), size);
            let visits = local_reference_scope_candidate_visits();
            eprintln!("local reference scope lookup: size={size} candidate_visits={visits}");
            visits
        }

        let smaller = candidate_visits(32);
        let larger = candidate_visits(64);

        assert!(smaller > 0);
        assert!(larger >= smaller);
        assert!(larger <= smaller * 2 + 4, "{smaller} -> {larger}");
    }

    #[test]
    fn cleanup_local_reference_binding_candidate_work_is_adjacent_linear() {
        fn candidate_comparisons(size: usize) -> usize {
            let mut source_text = String::from(
                "fn main(input: Int) -> Int\n  let shared = input\n",
            );
            for index in 0..size {
                source_text.push_str(&format!(
                    "  let region{index}: Int = begin\n    let shared = input\n    shared\n  end\n  shared\n"
                ));
            }
            source_text.push_str("end\n");
            let snapshot = EffectiveProjectSnapshot::new(vec![source("main.veln", &source_text)]);
            reset_local_reference_binding_candidate_comparisons();

            let result = query_snapshot(&snapshot, "main.veln", size * 5 + 2, 4)
                .expect("outer local reference should resolve");
            assert_eq!(result.references.len(), size);
            local_reference_binding_candidate_comparisons()
        }

        let smaller = candidate_comparisons(32);
        let larger = candidate_comparisons(64);

        eprintln!(
            "cleanup local reference candidate comparisons: 32={smaller}, 64={larger}"
        );
        assert!(smaller > 0);
        assert!(larger > smaller);
        assert!(larger <= smaller * 2 + 16, "{smaller} -> {larger}");
    }

    #[test]
    fn cleanup_match_satisfy_arrow_keeps_candidate_and_callable_identities_separate() {
        struct Case {
            source: &'static str,
            predicate_line: usize,
            unbound_line: usize,
            call_line: usize,
        }

        let cases = [
            Case {
                source: concat!(
                    "fn helper() -> ()\n",
                    "  ()\n",
                    "end\n\n",
                    "fn main(input: Int) -> ()\n",
                    "  match input\n",
                    "    value => begin\n",
                    "      _value satisfy candidate => candidate > 0\n",
                    "      candidate\n",
                    "      helper()\n",
                    "    end\n",
                    "  end\n",
                    "end\n",
                ),
                predicate_line: 8,
                unbound_line: 9,
                call_line: 10,
            },
            Case {
                source: concat!(
                    "fn helper() -> ()\n",
                    "  ()\n",
                    "end\n\n",
                    "fn main(input: Int) -> ()\n",
                    "  match input\n",
                    "    value => begin\n",
                    "      defer\n",
                    "        _value satisfy candidate => candidate > 0\n",
                    "        candidate\n",
                    "        helper()\n",
                    "      end\n",
                    "      ()\n",
                    "    end\n",
                    "  end\n",
                    "end\n",
                ),
                predicate_line: 9,
                unbound_line: 10,
                call_line: 11,
            },
        ];

        for case in cases {
            let sources = vec![source("main.veln", case.source)];
            let predicate = query(
                sources.clone(),
                "main.veln",
                case.predicate_line,
                if case.predicate_line == 8 { 35 } else { 37 },
            )
            .expect("satisfy candidate use should resolve");
            assert_eq!(predicate.selected_symbol.kind, SymbolKind::ValueBinding);
            assert_location(
                &predicate.definition,
                "main.veln",
                case.predicate_line,
                if case.predicate_line == 8 { 22 } else { 24 },
            );

            assert!(
                query(
                    sources.clone(),
                    "main.veln",
                    case.unbound_line,
                    if case.unbound_line == 9 { 8 } else { 10 },
                )
                .is_none(),
                "satisfy candidate must end at the predicate line"
            );

            let callable = query(
                sources,
                "main.veln",
                case.call_line,
                if case.call_line == 10 { 8 } else { 10 },
            )
                .expect("following call should resolve");
            assert_eq!(callable.selected_symbol.kind, SymbolKind::Function);
            assert_location(&callable.definition, "main.veln", 1, 4);
        }
    }

    #[test]
    fn cleanup_match_arm_binding_index_grows_linearly() {
        fn token_visits(arm_count: usize) -> usize {
            let mut source_text = String::from("fn main(input: Int) -> Int\n  match input\n");
            let mut selected_column = 0;
            for index in 0..arm_count {
                let arm = format!("    Some(value{index}) => value{index}\n");
                selected_column = arm.find("=>").expect("arm arrow") + 4;
                source_text.push_str(&arm);
            }
            source_text.push_str("  end\nend\n");
            let snapshot = EffectiveProjectSnapshot::new(vec![source("main.veln", &source_text)]);
            reset_local_binding_scope_token_visits();

            let result = query_snapshot(
                &snapshot,
                "main.veln",
                arm_count + 2,
                selected_column,
            )
            .expect("last match-arm binding should resolve");
            assert_eq!(result.selected_symbol.kind, SymbolKind::ValueBinding);
            local_binding_scope_token_visits()
        }

        let smaller = token_visits(128);
        let larger = token_visits(256);

        assert!(smaller > 0);
        assert!(larger > smaller);
        assert!(larger <= smaller * 2 + 32, "{smaller} -> {larger}");
    }

    #[test]
    fn handler_clause_scope_discovery_is_linear_for_many_arrows_on_one_line() {
        fn token_visits(arrow_count: usize) -> (usize, usize) {
            let mut source_text = String::from("handler invalid() for Invalid\n  clause() ");
            for _ in 0..arrow_count {
                source_text.push_str("=> value ");
            }
            source_text.push_str("\nend\n\nfn main(value: Int) -> Int\n  value\nend\n");
            let snapshot = EffectiveProjectSnapshot::new(vec![source("main.veln", &source_text)]);
            reset_handler_clause_scope_token_visits();
            reset_handler_clause_binding_token_visits();

            let result = query_snapshot(&snapshot, "main.veln", 6, 4)
                .expect("function parameter should resolve");
            assert_eq!(result.selected_symbol.kind, SymbolKind::ValueBinding);
            (
                handler_clause_scope_token_visits(),
                handler_clause_binding_token_visits(),
            )
        }

        let smaller = token_visits(128);
        let larger = token_visits(256);

        eprintln!("handler clause indexing: 128={smaller:?} visits, 256={larger:?} visits");
        assert!(smaller.0 > 0);
        assert!(larger.0 > smaller.0);
        assert!(larger.0 <= smaller.0 * 2 + 64, "{smaller:?} -> {larger:?}");
        assert!(smaller.1 > 0);
        assert!(larger.1 > smaller.1);
        assert!(larger.1 <= smaller.1 * 2 + 64, "{smaller:?} -> {larger:?}");
    }

    #[test]
    fn handler_clause_scope_boundaries_grow_linearly_with_clause_count() {
        fn token_visits(clause_count: usize) -> usize {
            let mut source_text = String::from(
                "effect Adjust\n  amount(value: Int) -> Int\nend\n\nhandler adjust() for Adjust\n",
            );
            for _ in 0..clause_count {
                source_text.push_str("  amount(value) => value\n");
            }
            let main_line = clause_count + 9;
            source_text.push_str("end\n\nfn main(value: Int) -> Int\n  value\nend\n");
            let snapshot = EffectiveProjectSnapshot::new(vec![source("main.veln", &source_text)]);
            reset_handler_clause_scope_token_visits();

            let result = query_snapshot(&snapshot, "main.veln", main_line, 4)
                .expect("function parameter should resolve");
            assert_eq!(result.selected_symbol.kind, SymbolKind::ValueBinding);
            handler_clause_scope_token_visits()
        }

        let smaller = token_visits(128);
        let larger = token_visits(256);

        eprintln!("handler clause scope boundaries: 128={smaller} visits, 256={larger} visits");
        assert!(smaller > 0);
        assert!(larger > smaller);
        assert!(larger <= smaller * 2 + 64, "{smaller} -> {larger}");
    }

    #[test]
    fn handler_clause_local_binding_collection_grows_linearly() {
        fn token_visits(clause_count: usize) -> usize {
            let mut source_text = String::from(
                "effect Adjust\n  amount(value: Int) -> Int\nend\n\nhandler adjust() for Adjust\n",
            );
            for _ in 0..clause_count {
                source_text.push_str("  amount(value) => value\n");
            }
            source_text.push_str("end\n");
            let snapshot = EffectiveProjectSnapshot::new(vec![source("main.veln", &source_text)]);
            reset_handler_clause_binding_token_visits();

            let result = query_snapshot(&snapshot, "main.veln", 6, 20)
                .expect("handler clause parameter should resolve");
            assert_eq!(
                result.selected_symbol.kind,
                SymbolKind::HandlerOperationClauseParameter
            );
            let visits = handler_clause_binding_token_visits();
            let repeated = query_snapshot(&snapshot, "main.veln", 6, 20).unwrap();
            assert_eq!(repeated.definition, result.definition);
            assert_eq!(repeated.references, result.references);
            assert_eq!(handler_clause_binding_token_visits(), visits);
            visits
        }

        let smaller = token_visits(128);
        let larger = token_visits(256);

        eprintln!("handler clause binding reconstruction: 128={smaller} visits, 256={larger} visits");
        assert!(smaller > 0);
        assert!(larger > smaller);
        assert!(larger <= smaller * 2 + 64, "{smaller} -> {larger}");
    }

    #[test]
    fn late_handler_context_parameter_navigation_uses_indexed_clause_ranges() {
        fn range_work(
            clause_count: usize,
        ) -> ((usize, usize), std::time::Duration) {
            let mut source_text = String::from(
                "effect Adjust\n  amount(value: Int) -> Int\nend\n\nhandler adjust(context: Int) for Adjust\n",
            );
            for _ in 0..clause_count {
                source_text.push_str("  amount(value) => context\n");
            }
            source_text.push_str("end\n");
            reset_handler_clause_body_range_work();
            let snapshot = EffectiveProjectSnapshot::new(vec![source("main.veln", &source_text)]);
            let started = std::time::Instant::now();

            let result = query_snapshot(
                &snapshot,
                "main.veln",
                clause_count + 5,
                22,
            )
            .expect("context parameter in the final clause should resolve");
            assert_eq!(
                result.selected_symbol.kind,
                SymbolKind::HandlerContextParameter
            );
            assert_location(&result.definition, "main.veln", 5, 16);
            assert_eq!(result.references.len(), clause_count);

            let rename_result = navigate_for_rename(
                &snapshot,
                SourcePosition {
                    source: SourcePath::new("main.veln"),
                    line: clause_count + 5,
                    column: 22,
                },
            )
            .expect("context parameter in the final clause should be renameable");
            assert_eq!(rename_result.definition, result.definition);
            assert_eq!(rename_result.references, result.references);
            assert!(validate_rename_in_snapshot(&snapshot, &rename_result, "state").is_ok());
            (handler_clause_body_range_work(), started.elapsed())
        }

        let smaller = range_work(128);
        let larger = range_work(256);

        eprintln!("late handler context navigation: 128={smaller:?}, 256={larger:?}");
        assert_eq!(smaller.0.0, 128);
        assert_eq!(larger.0.0, 256);
        assert_eq!(smaller.0.1, 258);
        assert_eq!(larger.0.1, 514);
        assert!(larger.0.1 <= smaller.0.1 * 2 + 1, "{smaller:?} -> {larger:?}");
    }

    #[test]
    fn handler_clause_function_reference_lookup_scales_with_generated_clauses() {
        fn reference_work(clause_count: usize) -> ((usize, usize), usize, std::time::Duration) {
            let mut source_text = String::from(
                "fn target(value: Int) -> Int\n  value\nend\n\neffect Adjust\n  amount(value: Int) -> Int\nend\n\nhandler adjust() for Adjust\n",
            );
            for _ in 0..clause_count {
                source_text.push_str("  amount(value) => target(value)\n");
            }
            source_text.push_str("end\n");
            let snapshot = EffectiveProjectSnapshot::new(vec![source("main.veln", &source_text)]);
            reset_handler_clause_body_range_work();
            reset_function_scope_lookup_comparisons();
            let started = std::time::Instant::now();
            let result = query_snapshot(&snapshot, "main.veln", 1, 4)
                .expect("generated function should resolve");
            assert_eq!(result.references.len(), clause_count);
            (
                handler_clause_body_range_work(),
                function_scope_lookup_comparisons(),
                started.elapsed(),
            )
        }

        let smaller = reference_work(128);
        let larger = reference_work(256);

        eprintln!("handler clause references: 128={smaller:?}, 256={larger:?}");
        assert_eq!(smaller.0.0, 128);
        assert_eq!(larger.0.0, 256);
        assert!(smaller.0.1 > 0);
        assert!(larger.0.1 > smaller.0.1);
        assert!(larger.0.1 <= smaller.0.1 * 2 + 32, "{smaller:?} -> {larger:?}");
        assert!(smaller.1 > 0);
        assert!(larger.1 > smaller.1);
        assert!(larger.1 <= smaller.1 * 5 / 2 + 64, "{smaller:?} -> {larger:?}");
    }

    #[test]
    fn invalid_parameter_recovery_navigation_links_in_scope_uses() {
        let result = query(
            vec![source(
                "main.veln",
                "fn main(Bad: Int) -> Int\n  Bad\nend\n",
            )],
            "main.veln",
            2,
            4,
        )
        .unwrap();

        assert!(result.is_recovery);
        assert_eq!(result.selected_symbol.kind, SymbolKind::ValueBinding);
        assert_location(&result.definition, "main.veln", 1, 9);
        assert_eq!(locations(&result.references), [("main.veln", 2, 3)]);
    }

    #[test]
    fn invalid_callable_parameter_recovery_links_value_and_call_uses() {
        let sources = vec![source(
            "main.veln",
            "fn main(Bad: fn() -> Int) -> Int\n  Bad\n  Bad()\nend\n",
        )];

        let value = query(sources.clone(), "main.veln", 2, 4)
            .expect("the invalid callable parameter should recover at its value use");
        assert!(value.is_recovery);
        assert_eq!(value.selected_symbol.kind, SymbolKind::ValueBinding);
        assert_location(&value.definition, "main.veln", 1, 9);
        assert_eq!(
            locations(&value.references),
            [("main.veln", 2, 3), ("main.veln", 3, 3)]
        );

        let call = query(sources, "main.veln", 3, 4)
            .expect("the invalid callable parameter should recover at its call use");
        assert!(call.is_recovery);
        assert_eq!(call.selected_symbol.kind, SymbolKind::ValueBinding);
        assert_location(&call.definition, "main.veln", 1, 9);
        assert_eq!(call.references, value.references);
        assert_eq!((call.selection.start.line, call.selection.start.column), (3, 3));
    }

    #[test]
    fn invalid_callable_local_binding_recovery_links_value_and_call_uses() {
        let sources = vec![source(
            "main.veln",
            concat!(
                "fn target() -> Int\n",
                "  1\n",
                "end\n\n",
                "fn main() -> Int\n",
                "  let Worker = target\n",
                "  Worker\n",
                "  Worker()\n",
                "end\n",
            ),
        )];

        let value = query(sources.clone(), "main.veln", 7, 4)
            .expect("the invalid callable local binding should recover at its value use");
        assert!(value.is_recovery);
        assert_eq!(value.selected_symbol.kind, SymbolKind::ValueBinding);
        assert_location(&value.definition, "main.veln", 6, 7);
        assert_eq!(
            locations(&value.references),
            [("main.veln", 7, 3), ("main.veln", 8, 3)]
        );

        let call = query(sources, "main.veln", 8, 4)
            .expect("the invalid callable local binding should recover at its call use");
        assert!(call.is_recovery);
        assert_eq!(call.selected_symbol.kind, SymbolKind::ValueBinding);
        assert_location(&call.definition, "main.veln", 6, 7);
        assert_eq!(call.references, value.references);
        assert_eq!((call.selection.start.line, call.selection.start.column), (8, 3));
    }

    #[test]
    fn invalid_result_binding_recovery_navigation_links_ensure_uses() {
        let result = query(
            vec![source(
                "main.veln",
                "fn main(value: Int) -> Output: Int\n  ensure Output >= value\n  value\nend\n",
            )],
            "main.veln",
            2,
            10,
        )
        .unwrap();

        assert!(result.is_recovery);
        assert_eq!(result.selected_symbol.kind, SymbolKind::ValueBinding);
        assert_location(&result.definition, "main.veln", 1, 24);
        assert_eq!(locations(&result.references), [("main.veln", 2, 10)]);
    }

    #[test]
    fn invalid_handler_binding_recovery_navigation_links_clause_body_uses() {
        let sources = vec![source(
            "main.veln",
            concat!(
                "effect Adjust\n",
                "  amount(value: Int) -> Int\n",
                "  echo(value: Int) -> Int\n",
                "end\n\n",
                "handler adjust(Callback: fn(Int) -> Int) for Adjust\n",
                "  amount(value) => Callback(value)\n",
                "  echo(Result) => Callback(Result)\n",
                "end\n",
            ),
        )];

        let context = query(sources.clone(), "main.veln", 7, 22).unwrap();
        assert!(context.is_recovery);
        assert_eq!(context.selected_symbol.kind, SymbolKind::HandlerContextParameter);
        assert_location(&context.definition, "main.veln", 6, 16);
        assert_eq!(
            locations(&context.references),
            [("main.veln", 7, 20), ("main.veln", 8, 19)]
        );

        let clause = query(sources, "main.veln", 8, 28).unwrap();
        assert!(clause.is_recovery);
        assert_eq!(
            clause.selected_symbol.kind,
            SymbolKind::HandlerOperationClauseParameter
        );
        assert_location(&clause.definition, "main.veln", 8, 8);
        assert_eq!(locations(&clause.references), [("main.veln", 8, 28)]);
    }

    #[test]
    fn invalid_pattern_binding_recovery_navigation_links_arm_body_uses() {
        let result = query(
            vec![source(
                "main.veln",
                concat!(
                    "type Item\n",
                    "  Some(Int)\n",
                    "end\n\n",
                    "fn read(item: Item) -> Int\n",
                    "  match item\n",
                    "    Some(Bad) => Bad\n",
                    "  end\n",
                    "end\n",
                ),
            )],
            "main.veln",
            7,
            19,
        )
        .unwrap();

        assert!(result.is_recovery);
        assert_eq!(result.selected_symbol.kind, SymbolKind::ValueBinding);
        assert_location(&result.definition, "main.veln", 7, 10);
        assert_eq!(locations(&result.references), [("main.veln", 7, 18)]);
    }

    #[test]
    fn invalid_satisfy_candidate_recovery_navigation_links_predicate_uses() {
        let result = query(
            vec![source(
                "main.veln",
                "fn main(limit: Int) -> Int\n  _value satisfy Candidate => Candidate <= limit\n  limit\nend\n",
            )],
            "main.veln",
            2,
            32,
        )
        .unwrap();

        assert!(result.is_recovery);
        assert_eq!(result.selected_symbol.kind, SymbolKind::ValueBinding);
        assert_location(&result.definition, "main.veln", 2, 18);
        assert_eq!(locations(&result.references), [("main.veln", 2, 31)]);
    }

    #[test]
    fn equal_spelled_navigation_uses_the_selected_namespace() {
        let snapshot = EffectiveProjectSnapshot::new(vec![source(
            "main.veln",
            concat!(
                "schema Common\n",
                "  value: Int\n",
                "end\n\n",
                "effect Common\n",
                "  Common() -> Int\n",
                "end\n\n",
                "handler Common() for Common\n",
                "  Common() => 1\n",
                "end\n\n",
                "type Common\n",
                "  Common(Int)\n",
                "end\n\n",
                "fn common(input: Common) -> Common effects [Common]\n",
                "  let common = perform Common::Common()\n",
                "  Common(common)\n",
                "end\n\n",
                "schema lower_packet\n",
                "  value: Int\n",
                "end\n\n",
                "effect lower_collision\n",
                "  lower_collision() -> Int\n",
                "end\n\n",
                "handler lower_collision() for lower_collision\n",
                "  lower_collision() => 1\n",
                "end\n\n",
                "fn lower_collision() -> Int\n",
                "  2\n",
                "end\n\n",
                "fn lower_exercise(packet: {value: Int}) -> Int effects [lower_collision]\n",
                "  let lower_collision = 3\n",
                "  let encoded = encode lower_packet from packet\n",
                "  let observed = lower_collision\n",
                "  let handled = handle perform lower_collision::lower_collision() with lower_collision()\n",
                "  handled + observed\n",
                "end\n",
            ),
        )]);

        for (line, column, expected_kind, definition_line, definition_column) in [
            (17, 18, SymbolKind::Type, 13, 6),
            (19, 4, SymbolKind::Constructor, 14, 3),
            (17, 4, SymbolKind::Function, 17, 4),
            (19, 10, SymbolKind::ValueBinding, 18, 7),
            (40, 24, SymbolKind::Schema, 22, 8),
            (38, 57, SymbolKind::Effect, 26, 8),
            (42, 32, SymbolKind::Effect, 26, 8),
            (42, 49, SymbolKind::EffectOperation, 27, 3),
            (42, 72, SymbolKind::Handler, 30, 9),
            (41, 18, SymbolKind::ValueBinding, 39, 7),
        ] {
            let result = query_snapshot(&snapshot, "main.veln", line, column).unwrap();
            assert_eq!(result.selected_symbol.kind, expected_kind);
            assert_location(
                &result.definition,
                "main.veln",
                definition_line,
                definition_column,
            );
        }
    }
