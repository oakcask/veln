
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

#[path = "navigation/cleanup_scopes.rs"]
mod navigation_cleanup_scopes;
#[path = "navigation/index_work.rs"]
mod navigation_index_work;
#[path = "navigation/recovery.rs"]
mod navigation_recovery;
