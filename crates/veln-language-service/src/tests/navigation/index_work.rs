use super::*;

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
    let snapshot = EffectiveProjectSnapshot::new(vec![source("main.veln", &source_text)]);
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
fn cleanup_region_local_binding_scope_index_grows_linearly() {
    fn token_visits(binding_count: usize) -> usize {
        let mut source_text = String::from(
            "fn main(input: Int) -> Int\n  let region: Int = begin\n    input\n  end\n",
        );
        for index in 0..binding_count {
            source_text.push_str(&format!("  let value{index}: Int = input\n"));
        }
        source_text.push_str(&format!("  value{}\nend\n", binding_count - 1));
        let snapshot = EffectiveProjectSnapshot::new(vec![source("main.veln", &source_text)]);
        reset_local_binding_scope_token_visits();

        let result = query_snapshot(&snapshot, "main.veln", binding_count + 5, 4)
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
        let snapshot = EffectiveProjectSnapshot::new(vec![source("main.veln", &source_text)]);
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
            source_text.push_str(&format!("fn prior{index}() -> ()\n  ()\nend\n\n"));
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
        let mut source_text = String::from("fn main(input: Int) -> Int\n  let shared = input\n");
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

    eprintln!("cleanup local reference candidate comparisons: 32={smaller}, 64={larger}");
    assert!(smaller > 0);
    assert!(larger > smaller);
    assert!(larger <= smaller * 2 + 16, "{smaller} -> {larger}");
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

        let result = query_snapshot(&snapshot, "main.veln", arm_count + 2, selected_column)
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
    fn range_work(clause_count: usize) -> ((usize, usize), std::time::Duration) {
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

        let result = query_snapshot(&snapshot, "main.veln", clause_count + 5, 22)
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
    assert!(
        larger.0.1 <= smaller.0.1 * 2 + 1,
        "{smaller:?} -> {larger:?}"
    );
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
    assert!(
        larger.0.1 <= smaller.0.1 * 2 + 32,
        "{smaller:?} -> {larger:?}"
    );
    assert!(smaller.1 > 0);
    assert!(larger.1 > smaller.1);
    assert!(
        larger.1 <= smaller.1 * 5 / 2 + 64,
        "{smaller:?} -> {larger:?}"
    );
}
