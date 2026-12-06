use super::*;

// Share expected-type routing, not call resolution or lexical scope handling.
// Discovery can stop at its first relevant child; collectors return false from
// the visitor so every child contributes constraints in the same source order.
pub(super) fn any_private_constraint_child<'a>(
    expr: &'a Expr,
    expected: Option<&Type>,
    visitor: &mut impl FnMut(&'a Expr, Option<&Type>) -> bool,
) -> bool {
    match &expr.kind {
        ExprKind::List(items) => {
            let item_expected = expected.and_then(Type::vec_part);
            items.iter().any(|item| visitor(item, item_expected))
        }
        ExprKind::Dict(entries) => {
            let (key_expected, value_expected) = expected
                .and_then(Type::dict_parts)
                .map_or((None, None), |(key, value)| (Some(key), Some(value)));
            entries.iter().any(|entry| {
                visitor(&entry.key, key_expected) || visitor(&entry.value, value_expected)
            })
        }
        ExprKind::Record(fields) => fields.iter().any(|field| {
            visitor(
                &field.expr,
                expected.and_then(|expected| expected.record_field(&field.name)),
            )
        }),
        ExprKind::Perform { args, .. } => args.iter().any(|arg| visitor(arg, None)),
        ExprKind::Handle { body, entries } => {
            visitor(body, expected)
                || entries
                    .iter()
                    .flat_map(|entry| &entry.args)
                    .any(|arg| visitor(arg, None))
        }
        ExprKind::SchemaDecode { input, base, .. } => {
            visitor(input, Some(&Type::named("ByteView", Vec::new())))
                || visitor(base, Some(&Type::named("ByteOffset", Vec::new())))
        }
        ExprKind::SchemaValidate { value, base, .. } => {
            visitor(value, None) || visitor(base, Some(&Type::named("ByteOffset", Vec::new())))
        }
        ExprKind::SchemaEncode { value, .. }
        | ExprKind::FieldAccess { base: value, .. }
        | ExprKind::Try { expr: value, .. }
        | ExprKind::Prefix { expr: value, .. } => visitor(value, None),
        ExprKind::If {
            condition,
            then_branch,
            else_if_branches,
            else_branch,
        } => {
            let unit = Type::unit();
            let expected = if else_branch.is_none() {
                Some(&unit)
            } else {
                expected
            };
            visitor(condition, Some(&Type::bool()))
                || visitor(then_branch, expected)
                || else_if_branches.iter().any(|branch| {
                    visitor(&branch.condition, Some(&Type::bool()))
                        || visitor(&branch.expr, expected)
                })
                || else_branch
                    .as_ref()
                    .is_some_and(|branch| visitor(branch, expected))
        }
        ExprKind::Binary { left, right, .. } => visitor(left, expected) || visitor(right, expected),
        // Calls and names are pass-specific. Match scrutinees can acquire
        // pattern-derived context in call-site collection but not in callback
        // discovery. Begin bodies also need scoped binding and annotation work.
        ExprKind::Call { .. }
        | ExprKind::NamePath { .. }
        | ExprKind::Match { .. }
        | ExprKind::Begin { .. }
        | ExprKind::BranchBody { .. }
        | ExprKind::Missing
        | ExprKind::Hole { .. }
        | ExprKind::StringLiteral(_)
        | ExprKind::IntLiteral(_)
        | ExprKind::FloatLiteral { .. }
        | ExprKind::BoolLiteral(_)
        | ExprKind::Unit
        | ExprKind::TypeApply { .. } => false,
    }
}
