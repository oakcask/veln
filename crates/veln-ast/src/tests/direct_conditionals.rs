use super::*;

#[test]
fn preserves_if_expression_as_surface_ast_node() {
    let module = lower_source(concat!(
        "fn choose(first: Bool, second: Bool) -> Int\n",
        "  if first\n",
        "    1\n",
        "  else if second\n",
        "    2\n",
        "  else\n",
        "    3\n",
        "  end\n",
        "end\n",
    ));
    let ExprKind::If {
        condition,
        then_branch,
        else_if_branches,
        else_branch,
    } = &expr_line(&module.functions[0], 0).kind
    else {
        panic!("expected if expression");
    };

    assert!(
        matches!(&condition.kind, ExprKind::NamePath { segments, .. } if segments == &vec!["first".to_string()])
    );
    assert!(
        matches!(&conditional_tail(then_branch).kind, ExprKind::IntLiteral(value) if value == "1")
    );
    assert_eq!(else_if_branches.len(), 1);
    assert!(
        matches!(&else_if_branches[0].condition.kind, ExprKind::NamePath { segments, .. } if segments == &vec!["second".to_string()])
    );
    assert!(
        matches!(&conditional_tail(&else_if_branches[0].expr).kind, ExprKind::IntLiteral(value) if value == "2")
    );
    assert!(
        matches!(&conditional_tail(else_branch.as_ref().unwrap()).kind, ExprKind::IntLiteral(value) if value == "3")
    );
}

fn conditional_tail(expr: &Expr) -> &Expr {
    let ExprKind::BranchBody { body, .. } = &expr.kind else {
        panic!("expected branch body")
    };
    let BodyLineKind::Expr { expr } = &body.last().expect("nonempty branch").kind else {
        panic!("expected result")
    };
    expr
}
