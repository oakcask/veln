use super::*;

#[test]
fn cleanup_regions_are_executable_after_runtime_integration() {
    for body in [
        concat!("  defer\n", "    ()\n", "  end\n", "  ()\n"),
        concat!("  begin\n", "    ()\n", "  end\n"),
    ] {
        let source = SourceFile::new("main.veln", format!("pub fn main() -> ()\n{body}end\n"));
        let parsed = parse(&source);
        assert!(parsed.diagnostics.is_empty(), "{:#?}", parsed.diagnostics);

        let lowered = lower_checked_surface_module(&lower_surface_ast(&parsed.tree));
        assert!(lowered.diagnostics.is_empty(), "{:#?}", lowered.diagnostics);
        assert!(matches!(
            lowered
                .core
                .expect("checked core should be available")
                .readiness,
            CoreReadiness::Complete
        ));
        assert!(lowered.ir.is_some());
    }
}

#[test]
fn cleanup_foundation_is_preserved_in_executable_checked_core() {
    let source = SourceFile::new(
        "main.veln",
        concat!(
            "fn main() -> Int\n",
            "  let value = 1\n",
            "  defer\n",
            "    let copy = value\n",
            "    ()\n",
            "  end\n",
            "  let value = 2\n",
            "  let result = begin\n",
            "    value\n",
            "  end\n",
            "  result\n",
            "end\n",
            "test cleanup() -> ()\n",
            "  defer\n",
            "    ()\n",
            "  end\n",
            "  ()\n",
            "end\n",
        ),
    );
    let parsed = parse(&source);
    assert!(parsed.diagnostics.is_empty(), "{:#?}", parsed.diagnostics);
    let lowered = lower_checked_surface_module(&lower_surface_ast(&parsed.tree));
    assert!(lowered.diagnostics.is_empty(), "{:#?}", lowered.diagnostics);
    assert!(lowered.ir.is_some());
    let core = lowered.core.expect("checked core should be available");
    assert!(matches!(core.readiness, CoreReadiness::Complete));

    let main = core
        .functions
        .iter()
        .find(|function| function.name == "main")
        .expect("main core function");
    let CoreStmtKind::Defer(block) = &main.body[1].kind else {
        panic!("function body should retain deferred registration");
    };
    assert!(matches!(
        block.captures.as_slice(),
        [capture] if capture.name == "value" && capture.ty == CoreType::int()
    ));
    let CoreStmtKind::Let { expr, .. } = &main.body[3].kind else {
        panic!("begin value binding should lower as a let");
    };
    assert!(matches!(expr.kind, CoreExprKind::CleanupRegion { .. }));

    let cleanup_test = core
        .functions
        .iter()
        .find(|function| function.name == "cleanup")
        .expect("test core function");
    assert!(matches!(cleanup_test.body[0].kind, CoreStmtKind::Defer(_)));
}

#[test]
fn short_defer_lowers_to_existing_checked_capture_and_ir_representation() {
    let source = SourceFile::new(
        "main.veln",
        "fn consume(value: Int) -> ()\n ()\nend\nfn main() -> String\n let value = 1\n defer consume(value)\n let value = \"second\"\n value\nend\n",
    );
    let parsed = parse(&source);
    assert!(parsed.diagnostics.is_empty(), "{:#?}", parsed.diagnostics);
    let lowered = lower_checked_surface_module(&lower_surface_ast(&parsed.tree));
    assert!(lowered.diagnostics.is_empty(), "{:#?}", lowered.diagnostics);
    assert!(lowered.ir.is_some());
    let core = lowered.core.unwrap();
    assert!(matches!(core.readiness, CoreReadiness::Complete));
    let main = core.functions.iter().find(|f| f.name == "main").unwrap();
    let CoreStmtKind::Defer(block) = &main.body[1].kind else {
        panic!("deferred computation")
    };
    assert!(
        matches!(block.captures.as_slice(), [capture] if capture.name == "value" && capture.ty == CoreType::int())
    );
}
