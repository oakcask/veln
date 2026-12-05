use super::cleanup::format_cleanup_region;
use super::match_formatting::format_match_expr;
use super::*;
mod continued_comments;
mod delimited;
mod handle_chains;
mod handlers;

use continued_comments::{expr_end_line, take_continued_begin_comments};
use delimited::{
    format_dict_expr, format_list_expr, format_parenthesized_expr_args, format_record_expr,
};
use handle_chains::{commented_chain_preserves_continuation_ownership, format_direct_handle_chain};
use handlers::{format_handle_expr, format_handler_entries, format_handler_entry};

pub(super) fn format_expr_at_indent(expr: &Expr, indent: usize) -> String {
    format_expr_at_indent_ctx(expr, indent, None)
}

pub(super) fn format_expr_at_indent_with_comments(
    expr: &Expr,
    indent: usize,
    comments: &LineComments,
) -> String {
    let mut continued_comments = Vec::new();
    take_continued_begin_comments(expr, false, comments, &mut continued_comments);
    let mut text = format_expr_at_indent_ctx(expr, indent, Some(comments));
    continued_comments.extend(comments.take_after_owner_ending_at(expr.span.end.offset));
    for comment in continued_comments {
        text.push_str("  ");
        text.push_str(&comment);
    }
    text
}

pub(super) fn format_expr_at_indent_ctx(
    expr: &Expr,
    indent: usize,
    comments: Option<&LineComments>,
) -> String {
    format_expr_prec(expr, 0, ExprSide::Root, indent, comments)
}

#[derive(Clone, Copy)]
enum ExprSide {
    Root,
    Left,
    Right,
}

fn format_expr_prec(
    expr: &Expr,
    parent_prec: u8,
    side: ExprSide,
    indent: usize,
    comments: Option<&LineComments>,
) -> String {
    format_expr_prec_ctx(expr, parent_prec, side, indent, comments, true)
}

fn format_expr_prec_ctx(
    expr: &Expr,
    parent_prec: u8,
    side: ExprSide,
    indent: usize,
    comments: Option<&LineComments>,
    allow_handle_chain_migration: bool,
) -> String {
    let prec = expr_prec(expr);
    let mut rendered =
        format_expr_inner(expr, prec, indent, comments, allow_handle_chain_migration);

    let needs_parens = match side {
        ExprSide::Root | ExprSide::Left => prec < parent_prec,
        ExprSide::Right => prec <= parent_prec && matches!(expr.kind, ExprKind::Binary { .. }),
    };
    if needs_parens {
        rendered.insert(0, '(');
        rendered.push(')');
    }
    rendered
}

fn format_expr_inner(
    expr: &Expr,
    prec: u8,
    indent: usize,
    comments: Option<&LineComments>,
    allow_handle_chain_migration: bool,
) -> String {
    match &expr.kind {
        kind @ (ExprKind::Missing
        | ExprKind::Hole { .. }
        | ExprKind::NamePath { .. }
        | ExprKind::StringLiteral(_)
        | ExprKind::IntLiteral(_)
        | ExprKind::FloatLiteral { .. }
        | ExprKind::BoolLiteral(_)
        | ExprKind::Unit) => format_atomic_expr(kind),
        kind @ (ExprKind::TypeApply { .. }
        | ExprKind::Call { .. }
        | ExprKind::FieldAccess { .. }
        | ExprKind::Try { .. }) => format_application_expr(kind, prec, indent, comments),
        kind @ (ExprKind::Perform { .. }
        | ExprKind::Handle { .. }
        | ExprKind::SchemaDecode { .. }
        | ExprKind::SchemaValidate { .. }
        | ExprKind::SchemaEncode { .. }) => {
            format_keyword_expr(expr, kind, indent, comments, allow_handle_chain_migration)
        }
        kind @ (ExprKind::Record(_) | ExprKind::Dict(_) | ExprKind::List(_)) => {
            format_collection_expr(kind, indent, comments)
        }
        kind @ (ExprKind::Match { .. } | ExprKind::If { .. } | ExprKind::Begin { .. }) => {
            format_control_expr(expr, kind, indent, comments)
        }
        kind @ (ExprKind::Prefix { .. } | ExprKind::Binary { .. }) => {
            format_operator_expr(kind, prec, indent, comments)
        }
    }
}

fn format_atomic_expr(kind: &ExprKind) -> String {
    match kind {
        ExprKind::Missing => "_".to_string(),
        ExprKind::Hole { name, satisfy } => format_hole_expr(name.as_deref(), satisfy.as_ref()),
        ExprKind::NamePath { segments, .. } => segments.join("::"),
        ExprKind::StringLiteral(value)
        | ExprKind::IntLiteral(value)
        | ExprKind::FloatLiteral {
            spelling: value, ..
        } => value.clone(),
        ExprKind::BoolLiteral(true) => "true".to_string(),
        ExprKind::BoolLiteral(false) => "false".to_string(),
        ExprKind::Unit => "()".to_string(),
        _ => unreachable!("atomic expression formatter received a non-atomic expression"),
    }
}

fn format_application_expr(
    kind: &ExprKind,
    prec: u8,
    indent: usize,
    comments: Option<&LineComments>,
) -> String {
    match kind {
        ExprKind::TypeApply {
            callee,
            type_args,
            surplus_closers,
            ..
        } => {
            let type_args = type_args
                .iter()
                .map(|arg| canonical_type_text(arg))
                .collect::<Vec<_>>()
                .join(", ");
            format!(
                "{}<{}>{}",
                format_expr_at_indent_ctx(callee, indent, comments),
                type_args,
                ">".repeat(*surplus_closers)
            )
        }
        ExprKind::Call { callee, args } => format_call_expr(callee, args, prec, indent, comments),
        ExprKind::FieldAccess { base, field, .. } => {
            format!(
                "{}.{field}",
                format_expr_prec(base, prec, ExprSide::Left, indent, comments)
            )
        }
        ExprKind::Try { expr: inner, .. } => {
            format!(
                "{}?",
                format_expr_prec(inner, prec, ExprSide::Left, indent, comments)
            )
        }
        _ => unreachable!("application formatter received a non-application expression"),
    }
}

fn format_keyword_expr(
    expr: &Expr,
    kind: &ExprKind,
    indent: usize,
    comments: Option<&LineComments>,
    allow_handle_chain_migration: bool,
) -> String {
    match kind {
        ExprKind::Perform {
            effect,
            operation,
            args,
            ..
        } => {
            let args = format_parenthesized_expr_args(args, indent, comments);
            format!("perform {}::{operation}{args}", effect.join("::"))
        }
        ExprKind::Handle {
            body,
            entries,
            terminated,
            ..
        } => format_handle_expr(
            expr,
            body,
            entries,
            *terminated,
            indent,
            comments,
            allow_handle_chain_migration,
        ),
        ExprKind::SchemaDecode {
            schema,
            input,
            base,
            ..
        } => format!(
            "decode {} from {} at {}",
            schema.join("::"),
            format_expr_at_indent_ctx(input, indent, comments),
            format_expr_at_indent_ctx(base, indent, comments)
        ),
        ExprKind::SchemaEncode { schema, value, .. } => format!(
            "encode {} from {}",
            schema.join("::"),
            format_expr_at_indent_ctx(value, indent, comments)
        ),
        ExprKind::SchemaValidate {
            schema,
            value,
            base,
            ..
        } => {
            let schema = schema.join("::");
            let from = if schema.is_empty() { "from" } else { " from" };
            format!(
                "validate {schema}{from} {} at {}",
                format_expr_at_indent_ctx(value, indent, comments),
                format_expr_at_indent_ctx(base, indent, comments)
            )
        }
        _ => unreachable!("keyword formatter received a non-keyword expression"),
    }
}

fn format_collection_expr(
    kind: &ExprKind,
    indent: usize,
    comments: Option<&LineComments>,
) -> String {
    match kind {
        ExprKind::Record(fields) => format_record_expr(fields, indent, comments),
        ExprKind::Dict(entries) => format_dict_expr(entries, indent, comments),
        ExprKind::List(items) => format_list_expr(items, indent, comments),
        _ => unreachable!("collection formatter received a non-collection expression"),
    }
}

fn format_control_expr(
    expr: &Expr,
    kind: &ExprKind,
    indent: usize,
    comments: Option<&LineComments>,
) -> String {
    match kind {
        ExprKind::Match { scrutinee, arms } => format_match_expr(
            scrutinee,
            arms,
            indent,
            &|child, child_indent| format_expr_at_indent_ctx(child, child_indent, comments),
            &format_expr_at_indent,
        ),
        ExprKind::If {
            condition,
            then_branch,
            else_if_branches,
            else_branch,
        } => format_if_expr(
            condition,
            then_branch,
            else_if_branches,
            else_branch,
            indent,
            comments,
        ),
        ExprKind::Begin { body, .. } => format_cleanup_region(
            "begin",
            body,
            &expr.span,
            indent,
            comments,
            &|child, child_indent| match comments {
                Some(comments) => {
                    format_expr_at_indent_with_comments(child, child_indent, comments)
                }
                None => format_expr_at_indent(child, child_indent),
            },
        ),
        _ => unreachable!("control formatter received a non-control expression"),
    }
}

fn format_operator_expr(
    kind: &ExprKind,
    prec: u8,
    indent: usize,
    comments: Option<&LineComments>,
) -> String {
    match kind {
        ExprKind::Prefix { op, expr: inner } => {
            format_prefix_expr(*op, inner, prec, indent, comments)
        }
        ExprKind::Binary { op, left, right } => {
            format_binary_expr(*op, left, right, prec, indent, comments)
        }
        _ => unreachable!("operator formatter received a non-operator expression"),
    }
}

fn format_hole_expr(name: Option<&str>, satisfy: Option<&crate::SatisfyClause>) -> String {
    let mut text = String::from("_");
    if let Some(name) = name {
        text.push_str(name);
    }
    if let Some(satisfy) = satisfy {
        text.push_str(" satisfy");
        if let Some(candidate) = &satisfy.candidate {
            text.push(' ');
            text.push_str(candidate);
        }
        if !satisfy.predicate.is_empty() {
            text.push_str(" => ");
            text.push_str(&satisfy.predicate);
        }
    }
    text
}

fn format_call_expr(
    callee: &Expr,
    args: &[Expr],
    prec: u8,
    indent: usize,
    comments: Option<&LineComments>,
) -> String {
    let args = format_parenthesized_expr_args(args, indent, comments);
    format!(
        "{}{args}",
        format_expr_prec(callee, prec, ExprSide::Left, indent, comments)
    )
}

fn format_if_expr(
    condition: &Expr,
    then_branch: &Expr,
    else_if_branches: &[crate::IfBranch],
    else_branch: &Expr,
    indent: usize,
    comments: Option<&LineComments>,
) -> String {
    let mut text = String::from("if ");
    text.push_str(&format_child_with_trailing_comments(
        condition, indent, comments,
    ));
    text.push('\n');
    push_indent(&mut text, indent + 1);
    text.push_str(&format_expr_at_indent_ctx(
        then_branch,
        indent + 1,
        comments,
    ));
    text.push('\n');
    for branch in else_if_branches {
        push_indent(&mut text, indent);
        text.push_str("else if ");
        text.push_str(&format_child_with_trailing_comments(
            &branch.condition,
            indent,
            comments,
        ));
        text.push('\n');
        push_indent(&mut text, indent + 1);
        text.push_str(&format_expr_at_indent_ctx(
            &branch.expr,
            indent + 1,
            comments,
        ));
        text.push('\n');
    }
    push_indent(&mut text, indent);
    text.push_str("else\n");
    push_indent(&mut text, indent + 1);
    text.push_str(&format_expr_at_indent_ctx(
        else_branch,
        indent + 1,
        comments,
    ));
    text.push('\n');
    push_indent(&mut text, indent);
    text.push_str("end");
    text
}

fn format_child_with_trailing_comments(
    child: &Expr,
    indent: usize,
    comments: Option<&LineComments>,
) -> String {
    let mut text = format_expr_at_indent_ctx(child, indent, comments);
    if let Some(comments) = comments {
        for comment in comments.take_after_owner_ending_at(child.span.end.offset) {
            text.push_str("  ");
            text.push_str(&comment);
        }
    }
    text
}

fn format_prefix_expr(
    op: PrefixOp,
    inner: &Expr,
    prec: u8,
    indent: usize,
    comments: Option<&LineComments>,
) -> String {
    match op {
        PrefixOp::Not => format!(
            "not {}",
            format_expr_prec(inner, prec, ExprSide::Right, indent, comments)
        ),
        PrefixOp::Negate => format!(
            "-{}",
            format_expr_prec(inner, prec, ExprSide::Right, indent, comments)
        ),
        PrefixOp::BitwiseNot => format!(
            "~{}",
            format_expr_prec(inner, prec, ExprSide::Right, indent, comments)
        ),
    }
}

fn format_binary_expr(
    op: BinaryOp,
    left: &Expr,
    right: &Expr,
    prec: u8,
    indent: usize,
    comments: Option<&LineComments>,
) -> String {
    let op_text = binary_op_text(op);
    format!(
        "{} {op_text} {}",
        format_expr_prec(left, prec, ExprSide::Left, indent, comments),
        format_expr_prec(right, prec, ExprSide::Right, indent, comments)
    )
}

fn expr_prec(expr: &Expr) -> u8 {
    match &expr.kind {
        ExprKind::Binary { op, .. } => match op {
            BinaryOp::PipeGreater => 1,
            BinaryOp::Or => 3,
            BinaryOp::And => 5,
            BinaryOp::BitwiseOr => 7,
            BinaryOp::BitwiseXor => 9,
            BinaryOp::BitwiseAnd => 11,
            BinaryOp::Equal | BinaryOp::NotEqual => 13,
            BinaryOp::Less | BinaryOp::LessEqual | BinaryOp::Greater | BinaryOp::GreaterEqual => 15,
            BinaryOp::ShiftLeft | BinaryOp::ShiftRight | BinaryOp::ShiftRightLogical => 17,
            BinaryOp::Add | BinaryOp::Subtract => 19,
            BinaryOp::Multiply | BinaryOp::Divide | BinaryOp::Remainder => 21,
        },
        ExprKind::Prefix { .. } => 25,
        ExprKind::Call { .. }
        | ExprKind::Handle { .. }
        | ExprKind::SchemaDecode { .. }
        | ExprKind::SchemaValidate { .. }
        | ExprKind::SchemaEncode { .. }
        | ExprKind::FieldAccess { .. }
        | ExprKind::Try { .. } => 27,
        ExprKind::Match { .. } | ExprKind::If { .. } | ExprKind::Begin { .. } => 29,
        _ => 29,
    }
}

fn binary_op_text(op: BinaryOp) -> &'static str {
    match op {
        BinaryOp::PipeGreater => "|>",
        BinaryOp::Or => "or",
        BinaryOp::And => "and",
        BinaryOp::BitwiseOr => "|",
        BinaryOp::BitwiseXor => "^",
        BinaryOp::BitwiseAnd => "&",
        BinaryOp::Equal => "==",
        BinaryOp::NotEqual => "!=",
        BinaryOp::Less => "<",
        BinaryOp::LessEqual => "<=",
        BinaryOp::Greater => ">",
        BinaryOp::GreaterEqual => ">=",
        BinaryOp::ShiftLeft => "<<",
        BinaryOp::ShiftRight => ">>",
        BinaryOp::ShiftRightLogical => ">>>",
        BinaryOp::Add => "+",
        BinaryOp::Subtract => "-",
        BinaryOp::Multiply => "*",
        BinaryOp::Divide => "/",
        BinaryOp::Remainder => "%",
    }
}
