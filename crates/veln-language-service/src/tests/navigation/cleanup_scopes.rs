use super::*;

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
    let sources = vec![source(
        "main.veln",
        concat!(
            "fn consume(value: Int) -> ()\n ()\nend\n",
            "fn main() -> Int\n",
            "  let label = 1\n",
            "  defer consume(label)\n",
            "  let label = 2\n",
            "  label\nend\n",
        ),
    )];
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
fn direct_conditional_locals_keep_branch_and_registration_scope_for_navigation_and_rename() {
    let sources = vec![source("main.veln", "fn choose(flag: Bool) -> Int\n  let outside = 0\n  if flag\n    let value = 1\n    defer\n      let _ = value\n    end\n    value\n  else if outside == 0\n    let value = 2\n    value\n  else\n    outside\n  end\n  outside\nend\n")];
    let captured = query(sources.clone(), "main.veln", 6, 16).unwrap();
    assert_location(&captured.definition, "main.veln", 4, 9);
    assert_eq!(locations(&captured.references), [("main.veln", 6, 15), ("main.veln", 8, 5)]);
    assert!(validate_rename(&captured, "saved").is_ok());
    let sibling = query(sources.clone(), "main.veln", 11, 6).unwrap();
    assert_location(&sibling.definition, "main.veln", 10, 9);
    assert_eq!(locations(&sibling.references), [("main.veln", 11, 5)]);
    let outer = query(sources, "main.veln", 15, 4).unwrap();
    assert_location(&outer.definition, "main.veln", 2, 7);
    assert_eq!(locations(&outer.references), [("main.veln", 9, 11), ("main.veln", 13, 5), ("main.veln", 15, 3)]);
}

#[test]
fn direct_conditional_tail_let_delimiters_keep_navigation_and_rename_local() {
    for (body, call_line) in [
        ("if flag\nlet work = 1 end\nwork()", 7),
        ("if flag\nlet work = 1 else\nwork()\nend", 7),
        ("if flag\nlet work = 1\nend\nwork()", 8),
        ("if flag\nlet work = 1\nelse\nwork()\nend", 8),
    ] {
        let snapshot = EffectiveProjectSnapshot::new(vec![source(
            "main.veln",
            &format!("fn work() -> ()\n()\nend\nfn choose(flag: Bool) -> ()\n{body}\nend\n"),
        )]);
        let position = |line, column| SourcePosition {
            source: SourcePath::new("main.veln"),
            line,
            column,
        };
        let call = navigate(&snapshot, position(call_line, 1)).unwrap();
        assert_eq!(call.selected_symbol.kind, SymbolKind::Function, "{body}");
        assert_location(&call.definition, "main.veln", 1, 4);
        let call_rename = navigate_for_rename(&snapshot, position(call_line, 1)).unwrap();
        assert_eq!(call_rename.definition, call.definition);
        assert_eq!(
            locations(&call_rename.references),
            [("main.veln", call_line, 1)]
        );
        assert!(validate_rename(&call_rename, "renamed_work").is_ok());
        let local = navigate_for_rename(&snapshot, position(6, 5)).unwrap();
        assert_eq!(local.selected_symbol.kind, SymbolKind::ValueBinding);
        assert_location(&local.definition, "main.veln", 6, 5);
        assert!(
            local.references.is_empty(),
            "{body}: {:#?}",
            local.references
        );
        assert!(validate_rename(&local, "saved").is_ok());
    }
}

#[test]
fn pending_let_does_not_activate_at_nested_initializer_scope_boundaries() {
    let sources = vec![source(
        "main.veln",
        concat!(
            "fn work() -> Int\n1\nend\n",
            "fn choose(flag: Bool) -> Int\n",
            "let work = begin\n",
            "if flag\nlet work = 1 end\n",
            "work()\n",
            "end\n",
            "work\nend\n",
        ),
    )];
    let initializer = query(sources.clone(), "main.veln", 8, 1).unwrap();
    assert_eq!(initializer.selected_symbol.kind, SymbolKind::Function);
    assert_location(&initializer.definition, "main.veln", 1, 4);
    let local = query(sources, "main.veln", 10, 1).unwrap();
    assert_location(&local.definition, "main.veln", 5, 5);
    assert_eq!(locations(&local.references), [("main.veln", 10, 1)]);
}

#[test]
fn tail_let_declaration_rename_stops_at_the_enclosing_function_boundary() {
    let snapshot = EffectiveProjectSnapshot::new(vec![source(
        "main.veln",
        "fn work() -> ()\n()\nend\nfn shadow() -> ()\nlet work = 1 end\nfn after() -> ()\nwork()\nend\n",
    )]);
    let local = navigate_for_rename(
        &snapshot,
        SourcePosition {
            source: SourcePath::new("main.veln"),
            line: 5,
            column: 5,
        },
    )
    .unwrap();
    assert_location(&local.definition, "main.veln", 5, 5);
    assert!(local.references.is_empty(), "{:#?}", local.references);
    assert!(validate_rename(&local, "saved").is_ok());
    let call = query_snapshot(&snapshot, "main.veln", 7, 1).unwrap();
    assert_eq!(call.selected_symbol.kind, SymbolKind::Function);
    assert_location(&call.definition, "main.veln", 1, 4);
}
