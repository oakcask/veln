use super::{LineComments, bool_match_rewrite};
use crate::{BodyLine, Expr, ExprKind, HandleBody, SyntaxItem, SyntaxTree};

pub(super) fn tree_has_commented_match_rewrite(tree: &SyntaxTree, comments: &LineComments) -> bool {
    tree.items.iter().any(|item| match item {
        SyntaxItem::Function(function) => {
            body_lines_have_commented_match_rewrite(&function.body, comments)
        }
        SyntaxItem::ModuleValue(value) => {
            expr_has_commented_match_rewrite(&value.initializer, comments)
        }
        SyntaxItem::Handler(handler) => handler
            .operation_clauses
            .iter()
            .any(|clause| expr_has_commented_match_rewrite(&clause.body, comments)),
        SyntaxItem::Schema(_) | SyntaxItem::Effect(_) => false,
        SyntaxItem::Type(_) | SyntaxItem::PublicAlias(_) => false,
    })
}

#[derive(Clone, Copy, Default)]
enum MatchBoundary {
    #[default]
    Ordinary,
    DirectChain {
        levels: usize,
        saw_short: bool,
    },
    SoleBlockBody,
}

fn expr_has_commented_match_rewrite(expr: &Expr, comments: &LineComments) -> bool {
    expr_has_commented_match_rewrite_at_boundary(expr, comments, MatchBoundary::Ordinary)
}

fn expr_has_commented_match_rewrite_at_boundary(
    expr: &Expr,
    comments: &LineComments,
    boundary: MatchBoundary,
) -> bool {
    if let ExprKind::Handle {
        body,
        entries,
        terminated,
    } = &expr.kind
    {
        if let HandleBody::Block { body, .. } = body
            && matches!(body.as_slice(), [BodyLine::Expr { expr, .. }]
                if matches!(expr.kind, ExprKind::Match { .. }))
            && !comments.delimited_block_comments_have_retained_owners(expr)
        {
            return true;
        }
        // Track direct nesting once per level instead of rediscovering a
        // complete chain at each node. Arguments are independent boundaries.
        let body_has_rewrite = match body {
            HandleBody::Expression(body) => {
                let (levels, saw_short) = match boundary {
                    MatchBoundary::DirectChain { levels, saw_short } => (levels, saw_short),
                    _ => (0, false),
                };
                expr_has_commented_match_rewrite_at_boundary(
                    body,
                    comments,
                    MatchBoundary::DirectChain {
                        levels: levels + 1,
                        saw_short: saw_short || !terminated,
                    },
                )
            }
            HandleBody::Block { body, .. } => {
                if let [BodyLine::Expr { expr, .. }] = body.as_slice()
                    && matches!(expr.kind, ExprKind::Match { .. })
                {
                    expr_has_commented_match_rewrite_at_boundary(
                        expr,
                        comments,
                        MatchBoundary::SoleBlockBody,
                    )
                } else {
                    body_lines_have_commented_match_rewrite(body, comments)
                }
            }
        };
        return body_has_rewrite
            || entries.iter().any(|entry| {
                entry
                    .args
                    .iter()
                    .any(|arg| expr_has_commented_match_rewrite(arg, comments))
            });
    }
    // Only a terminal match retains delimiters here. Its scrutinee and arms
    // still use their own independent formatting and rewrite boundaries.
    let preserved = match boundary {
        // The enclosing handler's own body/entry/context gate has passed.
        // If outer handlers merge into it, the continuation and chain renderer
        // additionally check all moved entries before accepting the result.
        MatchBoundary::SoleBlockBody => true,
        MatchBoundary::DirectChain {
            levels: 2..,
            saw_short: true,
        } => true,
        _ => false,
    };
    (!preserved && expr_is_commented_match_rewrite(expr, comments))
        || expr.any_child(&mut |child| expr_has_commented_match_rewrite(child, comments))
}

fn expr_is_commented_match_rewrite(expr: &Expr, comments: &LineComments) -> bool {
    let ExprKind::Match { arms, .. } = &expr.kind else {
        return false;
    };
    // Literal-match rewrites also require exactly one true and one false arm.
    // Their condition analysis cannot add a preservation case, so do not
    // render scrutinees merely to decide that the source must stay lossless.
    bool_match_rewrite(arms).is_some() && comments.has_comment_in_span(&expr.span)
}

fn body_lines_have_commented_match_rewrite(body: &[BodyLine], comments: &LineComments) -> bool {
    body.iter().any(|line| match line {
        BodyLine::Let { expr, .. } | BodyLine::Expr { expr, .. } => {
            expr_has_commented_match_rewrite(expr, comments)
        }
        BodyLine::Defer { body, .. } => body_lines_have_commented_match_rewrite(body, comments),
    })
}
