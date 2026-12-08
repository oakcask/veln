use super::*;

// One no-retry completion query owns these facts. Sibling local completion may
// revisit dependent expressions under a new bound, but independent subtrees
// retain their original evidence, including acceptance (not just result shape).
// Full contextual queries never consume these facts.
pub(super) type IndependentArgumentShapes = BTreeMap<veln_ast::NodeId, Shape>;

pub(super) struct Shape {
    captures: Vec<(String, Type)>,
    admitted: bool,
    outcome: PrivateExprInference,
}

// Keep the retained evidence off the recursive expression checker's stack.
pub(super) enum ShapeQuery {
    Cached(PrivateExprInference),
    Pending {
        node: veln_ast::NodeId,
        captures: Vec<(String, Type)>,
        admitted: bool,
    },
}

impl ShapeQuery {
    pub(super) fn cached(&self) -> Option<PrivateExprInference> {
        match self {
            Self::Cached(outcome) => Some(outcome.clone()),
            Self::Pending { .. } => None,
        }
    }

    pub(super) fn retain(
        self,
        context: &mut PrivateSignatureInferContext<'_, '_>,
        outcome: &PrivateExprInference,
    ) {
        if let Self::Pending {
            node,
            captures,
            admitted,
        } = self
        {
            context
                .independent_shapes
                .as_mut()
                .expect("completion query scope")
                .insert(
                    node,
                    Shape {
                        captures,
                        admitted,
                        outcome: outcome.clone(),
                    },
                );
        }
    }
}

pub(super) fn prepare(
    expr: &Expr,
    context: &PrivateSignatureInferContext<'_, '_>,
) -> Option<Box<ShapeQuery>> {
    if context.retry_generic_arguments
        || !matches!(
            expr.kind,
            ExprKind::Call { .. } | ExprKind::Begin { .. } | ExprKind::BranchBody { .. }
        )
    {
        return None;
    }
    let shapes = context.independent_shapes.as_ref()?;
    let captures = independent_captures(expr, context.bindings)?;
    // An independent expression cannot change captured monotypes. Comparing
    // captures on reuse prevents rollback from reviving facts inferred against
    // a different completed monotype. Incomplete captures are never retained.
    if let Some(shape) = shapes.get(&expr.node_id)
        && shape.captures == captures
        && shape.admitted == context.expected_is_admitted
    {
        return Some(Box::new(ShapeQuery::Cached(shape.outcome.clone())));
    }
    Some(Box::new(ShapeQuery::Pending {
        node: expr.node_id,
        captures,
        admitted: context.expected_is_admitted,
    }))
}

fn independent_captures(expr: &Expr, bindings: &[Binding]) -> Option<Vec<(String, Type)>> {
    aliases_and_bindings::referenced_bindings([expr], bindings)
        .into_iter()
        .map(|binding| {
            (binding.generic_scheme.is_some() || !monotype_needs_context(&binding.ty))
                .then(|| (binding.name.clone(), binding.ty.clone()))
        })
        .collect()
}
