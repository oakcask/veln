use super::*;

// Share expected-type routing, not call resolution or lexical scope handling.
// Discovery can stop at its first relevant child; collectors return false from
// the visitor so every child contributes constraints in the same source order.
pub(crate) fn any_private_constraint_child<'a>(
    expr: &'a Expr,
    expected: Option<&Type>,
    visitor: &mut impl FnMut(&'a Expr, Option<&Type>) -> bool,
) -> bool {
    match &expr.kind {
        ExprKind::List(items) => {
            let item_expected = expected.and_then(Type::vec_part);
            items.iter().any(|item| visitor(item, item_expected))
        }
        ExprKind::Dict(entries) => any_private_dict_child(entries, expected, visitor),
        ExprKind::Record(fields) => any_private_record_child(fields, expected, visitor),
        ExprKind::Perform { args, .. } => args.iter().any(|arg| visitor(arg, None)),
        ExprKind::Handle { body, entries } => {
            visitor(body, expected)
                || entries
                    .iter()
                    .flat_map(|entry| &entry.args)
                    .any(|arg| visitor(arg, None))
        }
        ExprKind::SchemaDecode { input, base, .. } => {
            any_private_schema_decode_child(input, base, visitor)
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
        } => any_private_conditional_child(
            condition,
            then_branch,
            else_if_branches,
            else_branch.as_deref(),
            expected,
            visitor,
        ),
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

fn any_private_dict_child<'a>(
    entries: &'a [DictEntry],
    expected: Option<&Type>,
    visitor: &mut impl FnMut(&'a Expr, Option<&Type>) -> bool,
) -> bool {
    let (key_expected, value_expected) = expected
        .and_then(Type::dict_parts)
        .map_or((None, None), |(key, value)| (Some(key), Some(value)));
    entries
        .iter()
        .any(|entry| visitor(&entry.key, key_expected) || visitor(&entry.value, value_expected))
}

fn any_private_record_child<'a>(
    fields: &'a [RecordField],
    expected: Option<&Type>,
    visitor: &mut impl FnMut(&'a Expr, Option<&Type>) -> bool,
) -> bool {
    fields.iter().any(|field| {
        visitor(
            &field.expr,
            expected.and_then(|expected| expected.record_field(&field.name)),
        )
    })
}

fn any_private_conditional_child<'a>(
    condition: &'a Expr,
    then_branch: &'a Expr,
    else_if_branches: &'a [IfBranch],
    else_branch: Option<&'a Expr>,
    expected: Option<&Type>,
    visitor: &mut impl FnMut(&'a Expr, Option<&Type>) -> bool,
) -> bool {
    let unit = Type::unit();
    let expected = if else_branch.is_none() {
        Some(&unit)
    } else {
        expected
    };
    visitor(condition, Some(&Type::bool()))
        || visitor(then_branch, expected)
        || else_if_branches.iter().any(|branch| {
            visitor(&branch.condition, Some(&Type::bool())) || visitor(&branch.expr, expected)
        })
        || else_branch.is_some_and(|branch| visitor(branch, expected))
}

fn any_private_schema_decode_child<'a>(
    input: &'a Expr,
    base: &'a Expr,
    visitor: &mut impl FnMut(&'a Expr, Option<&Type>) -> bool,
) -> bool {
    visitor(input, Some(&Type::named("ByteView", Vec::new())))
        || visitor(base, Some(&Type::named("ByteOffset", Vec::new())))
}
