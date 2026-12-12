use super::*;

fn lower_body(body: &str) -> LoweredSurfaceModule {
    let source = SourceFile::new("main.veln", format!("fn main() -> ()\n {body}\n ()\nend\n"));
    let parsed = parse(&source);
    assert!(parsed.diagnostics.is_empty(), "{:?}", parsed.diagnostics);
    lower_checked_surface_module(&lower_surface_ast(&parsed.tree))
}

#[test]
fn discarded_empty_vectors_have_accepted_erasure_in_core_and_ir() {
    for body in ["let _ = []", "[]"] {
        let lowered = lower_body(body);
        assert!(lowered.diagnostics.is_empty(), "{:?}", lowered.diagnostics);
        let core = lowered.core.unwrap();
        let ir = lowered.ir.unwrap();
        let CoreStmtKind::Expr { expr } = &core.functions[0].body[0].kind else {
            panic!()
        };
        let IrStmtKind::Expr { value } = &ir.functions[0].body[0].kind else {
            panic!()
        };
        assert_eq!(expr.ty, CoreType::vec(CoreType::Erased));
        assert_eq!(value.ty, expr.ty);
        assert!(matches!(&expr.kind, CoreExprKind::List(items) if items.is_empty()));
        assert!(!expr.ty.contains_unknown());
    }
}

#[test]
fn erasure_composes_through_nested_values_and_scopes() {
    for (body, expected) in [
        (
            "let _ = [[]]",
            CoreType::vec(CoreType::vec(CoreType::Erased)),
        ),
        (
            "let _ = {items: []}",
            CoreType::Record(vec![("items".into(), CoreType::vec(CoreType::Erased))]),
        ),
        ("let _ = begin\n []\nend", CoreType::vec(CoreType::Erased)),
    ] {
        let lowered = lower_body(body);
        assert!(
            lowered.diagnostics.is_empty(),
            "{body}\n{:?}",
            lowered.diagnostics
        );
        let core = lowered.core.unwrap();
        let ir = lowered.ir.unwrap();
        let CoreStmtKind::Expr { expr } = &core.functions[0].body[0].kind else {
            panic!()
        };
        let IrStmtKind::Expr { value } = &ir.functions[0].body[0].kind else {
            panic!()
        };
        assert_eq!(expr.ty, expected, "{body}");
        assert_eq!(value.ty, expected, "{body}");
        assert!(!expr.ty.contains_unknown());
    }
}

#[test]
fn concrete_contexts_and_incomplete_local_diagnostics_do_not_become_erasure() {
    let lowered = lower_body("let xs: Vec<Int> = []");
    assert!(lowered.diagnostics.is_empty(), "{:?}", lowered.diagnostics);
    let core = lowered.core.unwrap();
    let CoreStmtKind::Let { ty, expr, .. } = &core.functions[0].body[0].kind else {
        panic!()
    };
    assert_eq!(ty, &CoreType::vec(CoreType::int()));
    assert_eq!(expr.ty, *ty);

    let rejected = lower_body("let xs = []");
    assert_eq!(rejected.diagnostics.len(), 1, "{:?}", rejected.diagnostics);
    assert_eq!(
        rejected.diagnostics[0].id,
        "type.local_inference_incomplete"
    );
    assert!(rejected.core.is_none());
    assert!(rejected.ir.is_none());
    assert_eq!(
        crate::type_lowering::core_type(&crate::semantic_model::Type::Unknown),
        CoreType::Unknown
    );
    assert_eq!(
        crate::type_lowering::core_type(&crate::semantic_model::Type::RecoverySlot(0)),
        CoreType::Unknown
    );
}

#[test]
fn erasure_does_not_relax_ambiguous_branch_contexts() {
    for body in [
        "let _ = if true\n []\nelse\n []\nend",
        "let _ = match true\n true => []\n false => []\nend",
    ] {
        let rejected = lower_body(body);
        assert!(!rejected.diagnostics.is_empty(), "{body}");
        assert!(
            rejected
                .diagnostics
                .iter()
                .all(|diagnostic| diagnostic.id == "type.inference_ambiguous"),
            "{:?}",
            rejected.diagnostics
        );
        assert!(rejected.core.is_none());
        assert!(rejected.ir.is_none());
    }
}
