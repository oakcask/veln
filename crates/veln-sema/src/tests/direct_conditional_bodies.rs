use super::*;
use crate::types::TypeEnvironment;

fn module(text: &str) -> SurfaceModule {
    let parsed = parse(&SourceFile::new("branches.veln", text));
    assert!(parsed.diagnostics.is_empty(), "{:#?}", parsed.diagnostics);
    lower_surface_ast(&parsed.tree)
}

#[test]
fn direct_conditional_expected_tails_refinements_effects_and_private_results() {
    let module = module(
        "effect Log\nwrite() -> ()\nend\ntype State\nReady\nClosed\nend\nfn private_value(flag: Bool)\nif flag\nlet value = 1\ndefer perform Log::write()\nSome(value)\nelse\nlet value = 2\ndefer\nperform Log::write()\nend\nSome(value)\nend\nend\nfn expected(flag: Bool) -> Option<Int> effects [Log]\nif flag\nlet value = 1\ndefer perform Log::write()\nSome(value)\nelse\nNone\nend\nend\nfn refined(flag: Bool) -> State::Ready\nif flag\nlet value = 1\nReady\nelse\nlet value = 2\nReady\nend\nend\nfn unit(flag: Bool) -> ()\nif flag\nlet value = 1\nelse if flag\ndefer ()\nelse\ndefer\n()\nend\nend\nend\n",
    );
    let diagnostics = analyze_surface_module(&module);
    assert!(diagnostics.is_empty(), "{diagnostics:#?}");
    let environment = TypeEnvironment::from_module(&module);
    let private = environment.function("private_value").unwrap();
    assert_eq!(private.return_type.render(), "Option<Int>::Some");
    assert!(format!("{:?}", private.effects).contains("Log"));
}

#[test]
fn direct_conditional_bindings_do_not_escape_or_appear_before_declaration() {
    for body in [
        "if flag\nlet local = 1\n()\nelse if local == 1\n()\nend\n",
        "if flag\nlet local = 1\n()\nelse\nlet copied = local\n()\nend\n",
        "if flag\nlet local = 1\n()\nend\nlet copied = local\n",
        "if flag\nlet copied = local\nlet local = 1\n()\nend\n",
    ] {
        let diagnostics = analyze_surface_module(&module(&format!(
            "fn choose(flag: Bool) -> ()\n{body}end\n"
        )));
        assert!(
            diagnostics
                .iter()
                .any(|d| d.id == "name.unresolved" && d.message.contains("local")),
            "{body}: {diagnostics:#?}"
        );
    }
}

#[test]
fn direct_conditional_results_reject_incompatible_tails_and_nested_defer() {
    for (result, body, expected) in [
        (
            "Int",
            "if flag\nlet value = 1\nelse\n2\nend",
            "type.mismatch",
        ),
        ("()", "if flag\nlet value = 1\nvalue\nend", "type.mismatch"),
        (
            "Int",
            "if flag\nlet value = 1\nvalue\nelse\n\"wrong\"\nend",
            "type.mismatch",
        ),
        ("()", "defer\nif flag\ndefer ()\nend\nend", "defer.nested"),
    ] {
        let diagnostics = analyze_surface_module(&module(&format!(
            "fn choose(flag: Bool) -> {result}\n{body}\nend\n"
        )));
        assert!(
            diagnostics.iter().any(|d| d.id == expected),
            "{body}: {diagnostics:#?}"
        );
    }
}

#[test]
fn direct_conditional_lowering_retains_separate_cleanup_regions_and_captures() {
    let lowered = lower_checked_surface_module(&module(
        "fn choose(flag: Bool) -> Int\nif flag\nlet value = 1\ndefer\nlet copy = value\n()\nend\nbegin\ndefer ()\nvalue\nend\nelse\nlet value = 2\nvalue\nend\nend\n",
    ));
    assert!(lowered.diagnostics.is_empty(), "{:#?}", lowered.diagnostics);
    let core = lowered.core.expect("checked core");
    assert!(matches!(core.readiness, CoreReadiness::Complete));
    let CoreStmtKind::Return { expr } = &core
        .functions
        .iter()
        .find(|f| f.name == "choose")
        .unwrap()
        .body[0]
        .kind
    else {
        panic!("conditional")
    };
    let CoreExprKind::Match { arms, .. } = &expr.kind else {
        panic!("lowered conditional")
    };
    let CoreExprKind::CleanupRegion { region } = &arms[0].expr.kind else {
        panic!("implicit branch scope")
    };
    let CoreStmtKind::Defer(deferred) = &region.statements[1].kind else {
        panic!("branch defer")
    };
    assert!(matches!(deferred.captures.as_slice(), [capture] if capture.name == "value"));
    let CoreStmtKind::Return { expr } = &region.statements[2].kind else {
        panic!("explicit inner scope")
    };
    assert!(matches!(expr.kind, CoreExprKind::CleanupRegion { .. }));
    assert!(lowered.ir.is_some());
}

#[test]
fn direct_conditional_nested_analysis_has_bounded_adjacent_growth() {
    for depth in [16, 32] {
        let text = format!(
            "fn nested() -> Int\n{}1\n{}end\n",
            (0..depth)
                .map(|i| format!("if true\nlet local{i} = 1\ndefer ()\n"))
                .collect::<String>(),
            "else\n0\nend\n".repeat(depth)
        );
        let start = std::time::Instant::now();
        let module = module(&text);
        let lowered = lower_checked_surface_module(&module);
        eprintln!("conditional analysis depth={depth}: {:?}", start.elapsed());
        assert!(lowered.diagnostics.is_empty(), "{:#?}", lowered.diagnostics);
        assert!(lowered.ir.is_some());
    }
}

#[test]
fn direct_conditional_admitted_context_projects_after_branch_locals_enter_scope() {
    let module = module(
        "type State\nReady\nClosed\nend\nfn private_choose(flag: Bool)\nif flag\nlet value = Ready\nSome(value)\nelse\nlet value = Closed\nSome(value)\nend\nend\nfn ordinary_choose(flag: Bool) -> ()\nlet result = if flag\nlet value = Ready\nSome(value)\nelse\nlet value = Closed\nSome(value)\nend\nlet checked: Option<State> = result\n()\nend\nfn incomplete(flag: Bool)\nif flag\nlet value = [1]\nSome(value)\nelse\nlet value = []\nSome(value)\nend\nend\n",
    );
    let diagnostics = analyze_surface_module(&module);
    assert!(diagnostics.is_empty(), "{diagnostics:#?}");
    let environment = TypeEnvironment::from_module(&module);
    assert_eq!(
        environment
            .function("private_choose")
            .unwrap()
            .return_type
            .render(),
        "Option<State>::Some"
    );
    assert_eq!(
        environment
            .function("incomplete")
            .unwrap()
            .return_type
            .render(),
        "Option<Vec<Int>>::Some"
    );
}

#[test]
fn direct_conditional_nested_aggregate_private_results_match_explicit_scopes() {
    for (annotation, begin, end, expected) in [
        ("", "", "", "Vec<Option<State>::Some>"),
        ("", "begin\n", "end\n", "Vec<Option<State>::Some>"),
        (" -> Vec<Option<State>>", "", "", "Vec<Option<State>>"),
    ] {
        let module = module(&format!(
            "type State\nReady\nClosed\nend\nfn choose(flag: Bool){annotation}\nif flag\n{begin}let value = Ready\n[Some(value)]\n{end}else\n{begin}let value = Closed\n[Some(value)]\n{end}end\nend\n"
        ));
        let diagnostics = analyze_surface_module(&module);
        assert!(
            diagnostics.is_empty(),
            "{annotation:?}/{begin:?}: {diagnostics:#?}"
        );
        let environment = TypeEnvironment::from_module(&module);
        assert_eq!(
            environment.function("choose").unwrap().return_type.render(),
            expected
        );
    }
}

#[test]
fn direct_conditional_collection_completion_keeps_admitted_context() {
    let module = module(
        "type State\nReady\nClosed\nend\nfn dictionary(flag: Bool)\nif flag\nlet value = Ready\n{\"state\": Some(value)}\nelse\nlet value = Closed\n{\"state\": Some(value)}\nend\nend\nfn incomplete_collection(flag: Bool)\nif flag\nlet value = [1]\n[Some(value)]\nelse\nlet value = []\n[Some(value)]\nend\nend\n",
    );
    let diagnostics = analyze_surface_module(&module);
    assert!(diagnostics.is_empty(), "{diagnostics:#?}");
    let environment = TypeEnvironment::from_module(&module);
    assert_eq!(
        environment
            .function("dictionary")
            .unwrap()
            .return_type
            .render(),
        "Dict<String, Option<State>::Some>"
    );
    assert_eq!(
        environment
            .function("incomplete_collection")
            .unwrap()
            .return_type
            .render(),
        "Vec<Option<Vec<Int>>::Some>"
    );
}

#[test]
fn direct_conditional_nested_aggregate_keeps_duplicate_outer_binding_diagnostics() {
    let module = module(
        "type State\nReady\nClosed\nend\nfn choose(flag: Bool)\nlet value = Ready\nif flag\nlet value = Ready\n[Some(value)]\nelse\nlet value = Closed\n[Some(value)]\nend\nend\n",
    );
    let diagnostics = analyze_surface_module(&module);
    assert_eq!(diagnostics.len(), 2, "{diagnostics:#?}");
    assert!(
        diagnostics.iter().all(|d| d.id == "name.duplicate"),
        "{diagnostics:#?}"
    );
    let environment = TypeEnvironment::from_module(&module);
    assert_eq!(
        environment.function("choose").unwrap().return_type.render(),
        "Vec<Option<State>::Some>"
    );
}
