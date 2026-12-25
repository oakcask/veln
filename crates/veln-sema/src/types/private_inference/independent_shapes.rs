use super::*;

mod numeric_inputs;
use numeric_inputs::{NumericCapture, NumericInputs, PreparedInputs};

// One ordinary call owns these facts across its argument probes and retries.
// Sibling completion may revisit dependent expressions under a new bound, but
// read-only subtrees retain their evidence, including acceptance (not just result
// shape). Full contextual queries never consume these facts.
pub(super) type IndependentArgumentShapes = BTreeMap<veln_ast::NodeId, Shape>;

pub(super) struct Shape {
    inputs: ShapeInputs,
    outcome: PrivateExprInference,
}

// Ordinary admission stays local to its transaction. Disposable numeric
// queries may cross remapped subsets, but never donate acceptance to callers.
#[derive(PartialEq)]
pub(super) enum ShapeInputs {
    Ordinary(Inputs),
    Numeric {
        lexical: std::rc::Rc<NumericInputs>,
        expected: Option<Type>,
    },
}

impl ShapeInputs {
    fn read(
        expr: &Expr,
        expected: Option<&Type>,
        context: &PrivateSignatureInferContext<'_, '_>,
    ) -> Self {
        if context.numeric_shape_only {
            Self::Numeric {
                lexical: NumericInputs::read(expr, context),
                expected: expected.cloned(),
            }
        } else {
            Self::Ordinary(Inputs::read(expr, expected, context))
        }
    }

    fn is_current(&self, expr: &Expr, context: &PrivateSignatureInferContext<'_, '_>) -> bool {
        match self {
            Self::Ordinary(inputs) => inputs.is_current(context),
            Self::Numeric { lexical, .. } => *lexical == NumericInputs::read(expr, context),
        }
    }
}

#[derive(PartialEq, Eq)]
pub(super) struct Inputs {
    captures: Vec<Capture>,
    alias_groups: AliasGroups,
    expected: Option<Type>,
    admitted: bool,
    retry_generic_arguments: bool,
    numeric_shape_only: bool,
    in_defer: bool,
    defer_capture_boundary: Option<usize>,
    refinement_scope: Option<usize>,
}

// Each group is built and compared once per input preparation, not once
// per referring alias. Keep comparison work visible as well as construction.
#[derive(Default)]
struct AliasGroups(BTreeMap<usize, Vec<(usize, Type)>>);

impl Eq for AliasGroups {}

impl PartialEq for AliasGroups {
    fn eq(&self, other: &Self) -> bool {
        self.0.len() == other.0.len()
            && self.0.iter().zip(&other.0).all(
                |((group, members), (other_group, other_members))| {
                    group == other_group
                        && members.len() == other_members.len()
                        && members.iter().zip(other_members).all(|(a, b)| {
                            #[cfg(test)]
                            crate::operator_rules::record_numeric_capture_work();
                            a == b
                        })
                },
            )
    }
}

// Incomplete monotypes are valid inputs, not unconditional evidence. Compare
// their exact state on reuse, including the alias equivalence class that a
// contextual read could complete. Scheme identity must not collapse to its
// callable type or to a same-spelled declaration in another owner.
#[derive(PartialEq, Eq)]
struct Capture {
    index: usize,
    // A later capture cannot authorize an earlier declaration on retry. Keep
    // the position, not just whether this identity was ever captured.
    defer_capture_position: Option<usize>,
    refinement_place: PlaceKey,
    name: String,
    ty: Type,
    alias_group: Option<usize>,
    scheme: Option<(veln_ast::NodeId, String)>,
    call_bound_effect_row: Option<String>,
    private_function_value: Option<FunctionKey>,
}

impl Capture {
    fn read(index: usize, bindings: &PrivateBindings, groups: &mut AliasGroups) -> Self {
        #[cfg(test)]
        crate::operator_rules::record_numeric_capture_work();
        let binding = &bindings[index];
        if let Some(group) = binding.transparent_alias_group {
            groups.0.entry(group).or_insert_with(|| {
                bindings
                    .alias_group_members(group)
                    .iter()
                    .map(|&index| {
                        #[cfg(test)]
                        crate::operator_rules::record_numeric_capture_work();
                        (index, bindings[index].ty.clone())
                    })
                    .collect()
            });
        }
        Self {
            index,
            defer_capture_position: bindings.defer_capture_position(index),
            // Cache lexical place identity, not fresh intern allocation IDs:
            // retries may recreate the same scoped locals and aliases.
            refinement_place: bindings.match_refinements.binding_key(index),
            name: binding.name.clone(),
            ty: binding.ty.clone(),
            alias_group: binding.transparent_alias_group,
            scheme: binding
                .generic_scheme
                .as_ref()
                .map(|scheme| (scheme.node_id, scheme.target_name.clone())),
            call_bound_effect_row: binding.call_bound_effect_row.clone(),
            private_function_value: binding.private_function_value.clone(),
        }
    }
}

// Keep the retained evidence off the recursive expression checker's stack.
pub(super) enum ShapeQuery {
    Cached(PrivateExprInference),
    Pending {
        node: veln_ast::NodeId,
        inputs: ShapeInputs,
        type_write_revision: usize,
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
        expr: &Expr,
        context: &mut PrivateSignatureInferContext<'_, '_>,
        outcome: &PrivateExprInference,
    ) {
        if let Self::Pending {
            node,
            inputs,
            type_write_revision,
        } = self
        {
            // Reuse cannot stand in for completion or lexical capture writes.
            // Only retain queries leaving all captures and aliases unchanged.
            // Completing queries run normally on every visit; their caller
            // still decides whether to commit or roll back tentative types.
            if matches!(inputs, ShapeInputs::Numeric { .. })
                && type_write_revision != context.bindings.type_write_revision()
            {
                return;
            }
            if !inputs.is_current(expr, context) {
                return;
            }
            context
                .independent_shapes
                .as_mut()
                .expect("completion query scope")
                .insert(
                    node,
                    Shape {
                        inputs,
                        outcome: outcome.clone(),
                    },
                );
        }
    }
}

pub(super) fn prepare(
    expr: &Expr,
    expected: Option<&Type>,
    context: &PrivateSignatureInferContext<'_, '_>,
) -> Option<Box<ShapeQuery>> {
    // Shape entries only replay the outcome, not the nested argument-call facts.
    if context.checked_http2_argument_calls.is_some()
        || context.retry_generic_arguments
        || !matches!(
            expr.kind,
            ExprKind::Call { .. }
                | ExprKind::Begin { .. }
                | ExprKind::BranchBody { .. }
                | ExprKind::Prefix { .. }
                | ExprKind::Binary { .. }
                | ExprKind::If { .. }
                | ExprKind::Match { .. }
        )
    {
        return None;
    }
    // Fixed-input arithmetic has no external completion to memoize. Check its
    // operands normally instead of rebuilding descendant capture sets at every
    // prefix. Ordered discovery retains only mode shapes: this bypass must not
    // skip real admission or defer reference writes.
    if context.numeric_shapes.lexical.shape(expr).is_some()
        || context
            .numeric_shapes
            .lexical
            .needs_ordered_discovery(&[expr])
    {
        return None;
    }
    let shapes = context.independent_shapes.as_ref()?;
    let inputs = ShapeInputs::read(expr, expected, context);
    if let Some(shape) = shapes.get(&expr.node_id)
        && shape.inputs == inputs
    {
        return Some(Box::new(ShapeQuery::Cached(shape.outcome.clone())));
    }
    Some(Box::new(ShapeQuery::Pending {
        node: expr.node_id,
        inputs,
        type_write_revision: context.bindings.type_write_revision(),
    }))
}

#[cfg(test)]
mod tests;

impl Inputs {
    fn read(
        expr: &Expr,
        expected: Option<&Type>,
        context: &PrivateSignatureInferContext<'_, '_>,
    ) -> Self {
        let mut groups = AliasGroups::default();
        Self {
            captures: context
                .bindings
                .reference_dependencies
                .names(expr)
                .iter()
                .filter_map(|name| {
                    #[cfg(test)]
                    crate::operator_rules::record_numeric_reference_work();
                    context.bindings.visible_index(name)
                })
                .map(|index| Capture::read(index, context.bindings, &mut groups))
                .collect(),
            alias_groups: groups,
            expected: expected.cloned(),
            admitted: context.expected_is_admitted,
            retry_generic_arguments: context.retry_generic_arguments,
            numeric_shape_only: context.numeric_shape_only,
            in_defer: context.in_defer,
            defer_capture_boundary: context.bindings.defer_capture_boundary(),
            refinement_scope: context.bindings.match_refinements.scope(),
        }
    }

    fn is_current(&self, context: &PrivateSignatureInferContext<'_, '_>) -> bool {
        let mut groups = AliasGroups::default();
        self.refinement_scope == context.bindings.match_refinements.scope()
            && self.captures.iter().all(|capture| {
                context
                    .bindings
                    .get(capture.index)
                    .is_some_and(|binding| binding.name == capture.name)
                    && *capture == Capture::read(capture.index, context.bindings, &mut groups)
            })
            && self.alias_groups == groups
    }
}

fn input_flags(context: &PrivateSignatureInferContext<'_, '_>) -> u8 {
    u8::from(context.expected_is_admitted)
        | u8::from(context.retry_generic_arguments) << 1
        | u8::from(context.numeric_shape_only) << 2
        | u8::from(context.in_defer) << 3
}

// Numeric discovery always discards tentative completion and admission. It may
// therefore retain a result shape after rolling back type writes, unlike the
// ordinary argument cache above. Keep distinct lexical inputs for a node: a
// later completion may legitimately change its shape. No acceptance evidence
// from these entries is ever consumed by real argument checking.
#[derive(Default)]
pub(super) struct NumericShapes {
    outcomes: BTreeMap<veln_ast::NodeId, Vec<(std::rc::Rc<NumericInputs>, Type)>>,
    prepared_inputs: std::cell::RefCell<PreparedInputs>,
    captures: std::cell::RefCell<
        BTreeMap<crate::semantic_model::BindingIdentity, std::rc::Rc<NumericCapture>>,
    >,
    pub(super) constant_integers: crate::operator_rules::ConstantIntegers,
    pub(super) syntax: crate::operator_rules::NumericSyntaxShapes,
    pub(super) lexical: crate::operator_rules::LexicalNumericShapes,
}

pub(super) enum NumericShapeQuery {
    Cached(Type),
    Pending {
        node: veln_ast::NodeId,
        inputs: std::rc::Rc<NumericInputs>,
    },
}

impl NumericShapeQuery {
    pub(super) fn cached(&self) -> Option<Type> {
        match self {
            Self::Cached(ty) => Some(ty.clone()),
            Self::Pending { .. } => None,
        }
    }

    pub(super) fn retain(
        self,
        expr: &Expr,
        context: &mut PrivateSignatureInferContext<'_, '_>,
        ty: &Type,
    ) {
        if let Self::Pending { node, inputs } = self {
            // Defer references, unlike tentative monotype completion, can
            // survive a type rollback. Never skip such an observable write.
            if inputs == NumericInputs::read(expr, context) {
                context
                    .numeric_shapes
                    .outcomes
                    .entry(node)
                    .or_default()
                    .push((inputs, ty.clone()));
            }
        }
    }
}

pub(super) fn prepare_numeric(
    expr: &Expr,
    context: &PrivateSignatureInferContext<'_, '_>,
) -> Box<NumericShapeQuery> {
    let inputs = NumericInputs::read(expr, context);
    if let Some(entries) = context.numeric_shapes.outcomes.get(&expr.node_id)
        && let Some((_, ty)) = entries.iter().find(|(previous, _)| previous == &inputs)
    {
        return Box::new(NumericShapeQuery::Cached(ty.clone()));
    }
    Box::new(NumericShapeQuery::Pending {
        node: expr.node_id,
        inputs,
    })
}
