use super::expressions::format_expr_at_indent;
use super::{LineComments, bool_match_rewrite, literal_match_rewrite};
use crate::{BodyLine, Expr, ExprKind, SyntaxItem, SyntaxTree};

pub(super) fn tree_has_commented_match_rewrite(tree: &SyntaxTree, comments: &LineComments) -> bool {
    tree.items.iter().any(|item| match item {
        SyntaxItem::Function(function) => {
            body_lines_have_commented_match_rewrite(&function.body, comments)
        }
        SyntaxItem::ModuleValue(value) => {
            expr_has_commented_match_rewrite(&value.initializer, comments)
        }
        SyntaxItem::Schema(_) | SyntaxItem::Effect(_) | SyntaxItem::Handler(_) => false,
        SyntaxItem::Type(_) | SyntaxItem::PublicAlias(_) => false,
    })
}

fn expr_has_commented_match_rewrite(expr: &Expr, comments: &LineComments) -> bool {
    expr_is_commented_match_rewrite(expr, comments)
        || expr.any_child(&mut |child| expr_has_commented_match_rewrite(child, comments))
}

fn expr_is_commented_match_rewrite(expr: &Expr, comments: &LineComments) -> bool {
    let ExprKind::Match { scrutinee, arms } = &expr.kind else {
        return false;
    };
    (literal_match_rewrite(scrutinee, arms, &|left, right| {
        format_expr_at_indent(left, 0) == format_expr_at_indent(right, 0)
    })
    .is_some()
        || bool_match_rewrite(arms).is_some())
        && comments.has_comment_in_span(&expr.span)
}

fn body_lines_have_commented_match_rewrite(body: &[BodyLine], comments: &LineComments) -> bool {
    body.iter().any(|line| match line {
        BodyLine::Let { expr, .. } | BodyLine::Expr { expr, .. } => {
            expr_has_commented_match_rewrite(expr, comments)
        }
        BodyLine::Defer { body, .. } => body_lines_have_commented_match_rewrite(body, comments),
    })
}
