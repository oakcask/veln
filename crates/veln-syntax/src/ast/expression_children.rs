use super::{
    BodyLine, DictEntry, Expr, ExprKind, HandleBody, HandlerEntry, IfBranch, MatchArm, RecordField,
};

pub(crate) enum ExprChildren<'a> {
    None,
    One {
        child: &'a Expr,
        followed_by_parent_syntax: bool,
    },
    Pair {
        first: &'a Expr,
        first_followed_by_parent_syntax: bool,
        second: &'a Expr,
        second_followed_by_parent_syntax: bool,
    },
    Slice(&'a [Expr]),
    HeadAndSlice(&'a Expr, &'a [Expr]),
    Handle(&'a HandleBody, &'a [HandlerEntry]),
    Record(&'a [RecordField]),
    Dict(&'a [DictEntry]),
    Match(&'a Expr, &'a [MatchArm]),
    If {
        condition: &'a Expr,
        then_branch: &'a Expr,
        else_if_branches: &'a [IfBranch],
        else_branch: Option<&'a Expr>,
    },
    BeginBody(&'a [BodyLine]),
}

impl Expr {
    pub(crate) fn children(&self) -> ExprChildren<'_> {
        match &self.kind {
            ExprKind::TypeApply { callee: child, .. }
            | ExprKind::FieldAccess { base: child, .. }
            | ExprKind::Try { expr: child, .. } => ExprChildren::One {
                child,
                followed_by_parent_syntax: true,
            },
            ExprKind::SchemaEncode { value: child, .. } | ExprKind::Prefix { expr: child, .. } => {
                ExprChildren::One {
                    child,
                    followed_by_parent_syntax: false,
                }
            }
            ExprKind::SchemaDecode {
                input: first,
                base: second,
                ..
            }
            | ExprKind::SchemaValidate {
                value: first,
                base: second,
                ..
            }
            | ExprKind::Binary {
                left: first,
                right: second,
                ..
            } => ExprChildren::Pair {
                first,
                first_followed_by_parent_syntax: true,
                second,
                second_followed_by_parent_syntax: false,
            },
            ExprKind::Perform { args, .. } | ExprKind::List(args) => ExprChildren::Slice(args),
            ExprKind::Call { callee: head, args } => ExprChildren::HeadAndSlice(head, args),
            ExprKind::Handle { body, entries, .. } => ExprChildren::Handle(body, entries),
            ExprKind::Record(fields) => ExprChildren::Record(fields),
            ExprKind::Dict(entries) => ExprChildren::Dict(entries),
            ExprKind::Match { scrutinee, arms } => ExprChildren::Match(scrutinee, arms),
            ExprKind::If {
                condition,
                then_branch,
                else_if_branches,
                else_branch,
            } => ExprChildren::If {
                condition,
                then_branch,
                else_if_branches,
                else_branch: else_branch.as_deref(),
            },
            ExprKind::Begin { body, .. } | ExprKind::BranchBody { body, .. } => {
                ExprChildren::BeginBody(body)
            }
            ExprKind::Missing
            | ExprKind::Hole { .. }
            | ExprKind::NamePath { .. }
            | ExprKind::StringLiteral(_)
            | ExprKind::IntLiteral(_)
            | ExprKind::FloatLiteral { .. }
            | ExprKind::BoolLiteral(_)
            | ExprKind::Unit => ExprChildren::None,
        }
    }
}
