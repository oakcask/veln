use super::*;

#[test]
fn rename_validation_allows_unedited_clause_parameter_shadowing() {
    let snapshot = EffectiveProjectSnapshot::new(vec![source(
        "main.veln",
        concat!(
            "effect Choose\n",
            "  choose(value: Int) -> Int\n",
            "  current() -> Int\n",
            "end\n\n",
            "handler choose(ctx: Int) for Choose\n",
            "  choose(value) => value\n",
            "  current() => ctx\n",
            "end\n",
        ),
    )]);
    let result = query_snapshot(&snapshot, "main.veln", 6, 16).unwrap();

    assert_eq!(
        result.selected_symbol.kind,
        SymbolKind::HandlerContextParameter
    );
    assert_eq!(locations(&result.references), [("main.veln", 8, 16)]);
    assert!(validate_rename_in_snapshot(&snapshot, &result, "value").is_ok());
}

#[test]
fn rename_validation_rejects_unused_clause_parameter_declaration_conflict() {
    let snapshot = EffectiveProjectSnapshot::new(vec![source(
        "main.veln",
        concat!(
            "effect Choose\n",
            "  choose(left: Int, right: Int) -> Int\n",
            "  other(value: Int, extra: Int) -> Int\n",
            "end\n\n",
            "handler choose() for Choose\n",
            "  choose(left, right) => right\n",
            "  other(value, extra) => extra\n",
            "end\n",
        ),
    )]);
    let result = query_snapshot(&snapshot, "main.veln", 7, 10).unwrap();

    assert_eq!(
        result.selected_symbol.kind,
        SymbolKind::HandlerOperationClauseParameter
    );
    assert_eq!(locations(&result.references), []);
    let failure = validate_rename_in_snapshot(&snapshot, &result, "right").unwrap_err();

    assert_eq!(failure.code, "rename.conflict");
    assert_eq!(failure.symbol_class, RenameNameClass::ValueBinding);
    assert_eq!(failure.requested_name, "right");
    let RenameFailureKind::Conflict {
        conflicting_declaration,
        affected_scope,
    } = failure.kind
    else {
        panic!("rename failure was not a conflict");
    };
    assert_location(&conflicting_declaration, "main.veln", 7, 16);
    let RenameAffectedScope::Lexical {
        file,
        start_offset,
        end_offset,
    } = *affected_scope
    else {
        panic!("rename conflict did not report a lexical scope");
    };
    assert_eq!(file, "main.veln");
    assert!(start_offset > result.selected_symbol.declaration.span.end.offset);
    assert!(end_offset > start_offset);
}

#[test]
fn rename_validation_allows_clause_parameter_name_in_unedited_clause() {
    let snapshot = EffectiveProjectSnapshot::new(vec![source(
        "main.veln",
        concat!(
            "effect Choose\n",
            "  choose(left: Int, right: Int) -> Int\n",
            "  other(value: Int, extra: Int) -> Int\n",
            "end\n\n",
            "handler choose() for Choose\n",
            "  choose(left, right) => right\n",
            "  other(value, extra) => extra\n",
            "end\n",
        ),
    )]);
    let result = query_snapshot(&snapshot, "main.veln", 7, 10).unwrap();

    assert!(validate_rename_in_snapshot(&snapshot, &result, "value").is_ok());
}

#[test]
fn rename_validation_preserves_inner_clause_parameter_over_outer_context_name() {
    let snapshot = EffectiveProjectSnapshot::new(vec![source(
        "main.veln",
        concat!(
            "effect Choose\n",
            "  choose(value: Int) -> Int\n",
            "end\n\n",
            "handler choose(ctx: Int) for Choose\n",
            "  choose(value) => value\n",
            "end\n",
        ),
    )]);
    let result = query_snapshot(&snapshot, "main.veln", 6, 10).unwrap();

    assert_eq!(
        result.selected_symbol.kind,
        SymbolKind::HandlerOperationClauseParameter
    );
    assert_eq!(locations(&result.references), [("main.veln", 6, 20)]);
    assert!(validate_rename_in_snapshot(&snapshot, &result, "ctx").is_ok());
}

#[test]
fn rename_validation_allows_outer_context_to_clause_name_outside_clause() {
    let snapshot = EffectiveProjectSnapshot::new(vec![source(
        "main.veln",
        concat!(
            "effect Choose\n",
            "  choose(value: Int) -> Int\n",
            "  current() -> Int\n",
            "end\n\n",
            "handler choose(ctx: Int) for Choose\n",
            "  choose(value) => value\n",
            "  current() => ctx\n",
            "end\n",
        ),
    )]);
    let result = query_snapshot(&snapshot, "main.veln", 6, 16).unwrap();

    assert_eq!(
        result.selected_symbol.kind,
        SymbolKind::HandlerContextParameter
    );
    assert_eq!(locations(&result.references), [("main.veln", 8, 16)]);
    assert!(validate_rename_in_snapshot(&snapshot, &result, "value").is_ok());
}

#[test]
fn rename_validation_rejects_outer_context_to_clause_name_inside_clause() {
    let snapshot = EffectiveProjectSnapshot::new(vec![source(
        "main.veln",
        concat!(
            "effect Choose\n",
            "  choose(value: Int) -> Int\n",
            "end\n\n",
            "handler choose(ctx: Int) for Choose\n",
            "  choose(value) => ctx\n",
            "end\n",
        ),
    )]);
    let result = query_snapshot(&snapshot, "main.veln", 6, 21).unwrap();

    assert_eq!(
        result.selected_symbol.kind,
        SymbolKind::HandlerContextParameter
    );
    assert_eq!(locations(&result.references), [("main.veln", 6, 20)]);
    assert_rename_conflict(
        validate_rename_in_snapshot(&snapshot, &result, "value").unwrap_err(),
        RenameNameClass::ValueBinding,
        "value",
        "main.veln",
        6,
        10,
    );
}

#[test]
fn rename_validation_rejects_same_clause_parameter_name_without_references() {
    let snapshot = EffectiveProjectSnapshot::new(vec![source(
        "main.veln",
        concat!(
            "effect Choose\n",
            "  choose(left: Int, right: Int) -> Int\n",
            "end\n\n",
            "handler choose() for Choose\n",
            "  choose(left, right) => 0\n",
            "end\n",
        ),
    )]);
    let result = query_snapshot(&snapshot, "main.veln", 6, 10).unwrap();

    assert_eq!(
        result.selected_symbol.kind,
        SymbolKind::HandlerOperationClauseParameter
    );
    assert_eq!(locations(&result.references), []);
    assert_rename_conflict(
        validate_rename_in_snapshot(&snapshot, &result, "right").unwrap_err(),
        RenameNameClass::ValueBinding,
        "right",
        "main.veln",
        6,
        16,
    );
}

#[test]
fn rename_validation_reports_handler_clause_parameter_capture_for_function_call() {
    let snapshot = EffectiveProjectSnapshot::new(vec![source(
        "main.veln",
        concat!(
            "effect Choose\n",
            "  choose(target: Int) -> Int\n",
            "end\n\n",
            "fn source() -> Int\n",
            "  1\n",
            "end\n\n",
            "handler choose() for Choose\n",
            "  choose(target) => source()\n",
            "end\n",
        ),
    )]);
    let result = query_snapshot(&snapshot, "main.veln", 5, 4).unwrap();

    assert_eq!(result.selected_symbol.kind, SymbolKind::Function);
    assert_eq!(locations(&result.references), [("main.veln", 10, 21)]);
    let failure = validate_rename_in_snapshot(&snapshot, &result, "target").unwrap_err();

    assert_rename_conflict(
        failure.clone(),
        RenameNameClass::Function,
        "target",
        "main.veln",
        10,
        10,
    );
    let RenameFailureKind::Conflict { affected_scope, .. } = failure.kind else {
        panic!("rename failure was not a conflict");
    };
    let RenameAffectedScope::Lexical {
        file,
        start_offset,
        end_offset,
    } = *affected_scope
    else {
        panic!("rename conflict did not report a lexical scope");
    };
    assert_eq!(file, "main.veln");
    assert!(start_offset < result.references[0].start.offset);
    assert!(end_offset > result.references[0].end.offset);
}

#[test]
fn rename_validation_reports_handler_clause_parameter_capture_for_function_value() {
    let snapshot = EffectiveProjectSnapshot::new(vec![source(
        "main.veln",
        concat!(
            "effect Choose\n",
            "  choose(target: Int) -> Int\n",
            "end\n\n",
            "fn source() -> Int\n",
            "  1\n",
            "end\n\n",
            "handler choose() for Choose\n",
            "  choose(target) => source\n",
            "end\n",
        ),
    )]);
    let result = query_snapshot(&snapshot, "main.veln", 5, 4).unwrap();

    assert_eq!(result.selected_symbol.kind, SymbolKind::Function);
    assert_eq!(locations(&result.references), [("main.veln", 10, 21)]);
    assert_rename_conflict(
        validate_rename_in_snapshot(&snapshot, &result, "target").unwrap_err(),
        RenameNameClass::Function,
        "target",
        "main.veln",
        10,
        10,
    );
}

#[test]
fn rename_validation_reports_handler_context_parameter_capture_for_function_call() {
    let snapshot = EffectiveProjectSnapshot::new(vec![source(
        "main.veln",
        concat!(
            "effect Choose\n",
            "  choose() -> Int\n",
            "end\n\n",
            "fn source() -> Int\n",
            "  1\n",
            "end\n\n",
            "handler choose(target: Int) for Choose\n",
            "  choose() => source()\n",
            "end\n",
        ),
    )]);
    let result = query_snapshot(&snapshot, "main.veln", 5, 4).unwrap();

    assert_eq!(result.selected_symbol.kind, SymbolKind::Function);
    assert_eq!(locations(&result.references), [("main.veln", 10, 15)]);
    assert_rename_conflict(
        validate_rename_in_snapshot(&snapshot, &result, "target").unwrap_err(),
        RenameNameClass::Function,
        "target",
        "main.veln",
        9,
        16,
    );
}

#[test]
fn rename_validation_allows_unedited_handler_parameter_shadowing_for_function_rename() {
    let snapshot = EffectiveProjectSnapshot::new(vec![source(
        "main.veln",
        concat!(
            "effect Choose\n",
            "  choose(target: Int) -> Int\n",
            "end\n\n",
            "fn source() -> Int\n",
            "  1\n",
            "end\n\n",
            "handler choose() for Choose\n",
            "  choose(target) => target()\n",
            "end\n\n",
            "fn caller() -> Int\n",
            "  source()\n",
            "end\n",
        ),
    )]);
    let result = query_snapshot(&snapshot, "main.veln", 5, 4).unwrap();

    assert_eq!(result.selected_symbol.kind, SymbolKind::Function);
    assert_eq!(locations(&result.references), [("main.veln", 14, 3)]);
    assert!(validate_rename_in_snapshot(&snapshot, &result, "target").is_ok());
}

#[test]
fn rename_validation_allows_unrelated_handler_local_binding_for_function_rename() {
    let snapshot = EffectiveProjectSnapshot::new(vec![
        source("left.veln", "pub fn source() -> Int\n  1\nend\n"),
        source("right.veln", "pub fn target() -> Int\n  2\nend\n"),
        source(
            "main.veln",
            concat!(
                "use left\n",
                "use right\n\n",
                "effect Choose\n",
                "  choose() -> Int\n",
                "end\n\n",
                "handler choose() for Choose\n",
                "  choose() =>\n",
                "    let target = 1\n",
                "    target\n",
                "end\n\n",
                "fn caller() -> Int\n",
                "  source()\n",
                "end\n",
            ),
        ),
    ]);
    let result = query_snapshot(&snapshot, "left.veln", 1, 8).unwrap();

    assert_eq!(result.selected_symbol.kind, SymbolKind::Function);
    assert!(validate_rename_in_snapshot(&snapshot, &result, "target").is_ok());
}

#[test]
fn rename_validation_ignores_handler_body_non_function_roles_for_function_rename() {
    let snapshot = EffectiveProjectSnapshot::new(vec![
        source("left.veln", "pub fn source() -> Int\n  1\nend\n"),
        source("right.veln", "pub fn target() -> Int\n  2\nend\n"),
        source(
            "main.veln",
            concat!(
                "use left\n",
                "use right\n\n",
                "effect Choose\n",
                "  choose() -> Int\n",
                "end\n\n",
                "handler choose() for Choose\n",
                "  choose() =>\n",
                "    let annotated: target = 1\n",
                "    let record = { target: 1 }\n",
                "    build(target: record)\n",
                "end\n\n",
                "fn caller() -> Int\n",
                "  source()\n",
                "end\n",
            ),
        ),
    ]);
    let result = query_snapshot(&snapshot, "left.veln", 1, 8).unwrap();

    assert_eq!(result.selected_symbol.kind, SymbolKind::Function);
    assert!(validate_rename_in_snapshot(&snapshot, &result, "target").is_ok());
}
