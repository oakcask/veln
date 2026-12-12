use super::*;

fn lowered(source: &str) -> LoweredSurfaceModule {
    let source = SourceFile::new("main.veln", source);
    let parsed = parse(&source);
    assert!(parsed.diagnostics.is_empty(), "{:?}", parsed.diagnostics);
    let result = lower_checked_surface_module(&lower_surface_ast(&parsed.tree));
    assert!(result.diagnostics.is_empty(), "{:?}", result.diagnostics);
    assert!(result.ir.is_some());
    result
}

#[test]
fn later_uses_complete_local_declarations_and_initializers_not_only_references() {
    for (annotation, initializer, expected) in [
        ("Vec<Int>", "[]", CoreType::vec(CoreType::int())),
        (
            "List<Int>",
            "Nil",
            CoreType::named("List", vec![CoreType::int()]),
        ),
        ("Option<Int>", "None", CoreType::option(CoreType::int())),
        (
            "Dict<String, Int>",
            "{}",
            CoreType::dict(CoreType::string(), CoreType::int()),
        ),
        (
            "{items: Vec<Int>}",
            "{items: []}",
            CoreType::Record(vec![("items".into(), CoreType::vec(CoreType::int()))]),
        ),
        (
            "Option<Vec<Int>>",
            "Some([])",
            CoreType::option(CoreType::vec(CoreType::int())),
        ),
    ] {
        let result = lowered(&format!(
            "fn consume(value: {annotation}) -> ()\n ()\nend\nfn main() -> ()\n let value = {initializer}\n let alias = value\n consume(alias)\nend\n"
        ));
        let core = result.core.unwrap();
        let main = core
            .functions
            .iter()
            .find(|function| function.name == "main")
            .unwrap();
        let ir = result.ir.unwrap();
        let ir_main = ir
            .functions
            .iter()
            .find(|function| function.name == "main")
            .unwrap();
        for index in 0..2 {
            let CoreStmtKind::Let { ty, expr, .. } = &main.body[index].kind else {
                panic!("local declaration")
            };
            assert_eq!(ty, &expected, "{annotation}");
            assert_eq!(expr.ty, expected, "{annotation}");
            let IrStmtKind::Let { ty, value, .. } = &ir_main.body[index].kind else {
                panic!("IR local declaration")
            };
            assert_eq!(ty, &expected);
            assert_eq!(value.ty, expected);
        }
    }
}

#[test]
fn completed_local_facts_are_keyed_by_declaration_in_sibling_scopes() {
    let result = lowered(
        "fn ints(value: Vec<Int>) -> ()\n ()\nend\nfn strings(value: Vec<String>) -> ()\n ()\nend\nfn main() -> ()\n begin\n let value = []\n ints(value)\n end\n begin\n let value = []\n strings(value)\n end\nend\n",
    );
    let core = result.core.unwrap();
    let main = core
        .functions
        .iter()
        .find(|function| function.name == "main")
        .unwrap();
    for (stmt, expected) in main.body.iter().zip([
        CoreType::vec(CoreType::int()),
        CoreType::vec(CoreType::string()),
    ]) {
        let (CoreStmtKind::Expr { expr } | CoreStmtKind::Return { expr }) = &stmt.kind else {
            panic!()
        };
        let CoreExprKind::CleanupRegion { region } = &expr.kind else {
            panic!()
        };
        let CoreStmtKind::Let { ty, expr, .. } = &region[0].kind else {
            panic!()
        };
        assert_eq!(ty, &expected);
        assert_eq!(expr.ty, expected);
    }
}
