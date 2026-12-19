//! Paths on which an operand type can carry independent integer evidence.

use super::Type;

// Nominal argument paths describe evidence about a type, not a particular
// value or tag. Only the resolved payload template maps positions to these
// arguments: e.g. Err's first payload maps to Result's *second* argument.
pub(super) fn nominal_owner(identity: &str) -> String {
    format!("<type owner {identity}>")
}

pub(super) fn is_nominal_owner_path(path: &str) -> bool {
    path.starts_with("<type owner ")
}

pub(super) fn nominal_argument(identity: &str, index: usize) -> String {
    format!("<type argument {identity}:{index}>")
}

pub(super) fn nominal_arguments(ty: &Type) -> Option<(&str, &[Type])> {
    match ty {
        Type::Named { identity, args, .. } | Type::VariantRefinement { identity, args, .. } => {
            Some((identity, args))
        }
        _ => None,
    }
}

pub(super) fn has_int_evidence_paths(ty: &Type) -> bool {
    *ty == Type::int()
        || matches!(ty, Type::Unknown | Type::Record(_) | Type::Function { .. })
        || nominal_arguments(ty).is_some()
}

pub(super) fn function_child(arity: usize, variadic: bool, index: usize) -> String {
    let variadic_marker = if variadic { "+" } else { "" };
    format!("<function {arity}{variadic_marker}:{index}>")
}

pub(super) fn visit_selectable_children<'a>(ty: &'a Type, mut visit: impl FnMut(&str, &'a Type)) {
    if let Type::Record(fields) = ty {
        for (name, child) in fields {
            visit(name, child);
        }
    } else if let Some((identity, args)) = nominal_arguments(ty) {
        for (index, child) in args.iter().enumerate() {
            visit(&nominal_argument(identity, index), child);
        }
    } else if let Type::Function {
        params,
        variadic,
        return_type,
        ..
    } = ty
    {
        let arity = params.len();
        for (index, child) in params
            .iter()
            .chain(variadic.iter().map(Box::as_ref))
            .chain(std::iter::once(return_type.as_ref()))
            .enumerate()
        {
            visit(&function_child(arity, variadic.is_some(), index), child);
        }
    }
}
