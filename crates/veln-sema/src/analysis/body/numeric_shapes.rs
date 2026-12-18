use super::*;
use crate::types::{NumericShapePlace, NumericShapeRoot};

impl FunctionChecker<'_> {
    pub(super) fn infer_numeric_operator(
        &mut self,
        expr: &Expr,
        expected: Option<&ExpectedType>,
    ) -> Type {
        let previous = self.enter_lexical_numeric_region(expr);
        let ty = match &expr.kind {
            ExprKind::Prefix { op, expr: operand } => {
                self.infer_prefix(expr.node_id, *op, operand, expected)
            }
            ExprKind::Binary { op, left, right } => {
                self.infer_binary(expr.node_id, *op, left, right, expected)
            }
            _ => unreachable!(),
        };
        if let Some(previous) = previous {
            self.lexical_numeric_shapes = *previous;
        }
        ty
    }

    fn enter_lexical_numeric_region(
        &mut self,
        expr: &Expr,
    ) -> Option<Box<crate::operator_rules::LexicalNumericShapes>> {
        let mut shapes = std::mem::take(&mut self.lexical_numeric_shapes);
        let previous = shapes.enter(expr, |name| {
            self.visible_binding_index(name)
                .map(|index| self.binding_type(index))
        });
        self.lexical_numeric_shapes = shapes;
        previous
    }

    fn stable_numeric_leaf_shape(&self, leaf: &Expr) -> Option<Type> {
        if !self.defer_blocks.is_empty()
            && !crate::operator_rules::capture_independent_numeric_leaf(leaf, |name| {
                self.visible_binding_index(name).is_some()
            })
        {
            return None;
        }
        let local = |name: &str| {
            self.visible_binding_index(name)
                .map(|index| self.binding_type(index))
        };
        if let ExprKind::NamePath { segments, .. } = &leaf.kind
            && let [name] = segments.as_slice()
        {
            return local(name);
        }
        // This snapshot has its own capture cells. Shape discovery must not
        // advance the real checker's first reference, even for a fixed place.
        Some(self.environment.numeric_operand_shape(
            leaf,
            self.function,
            &self.type_parameter_context,
            self.numeric_shape_bindings(leaf, &mut Default::default()),
            !self.defer_blocks.is_empty(),
            None,
        ))
    }

    pub(super) fn numeric_operand_type(
        &self,
        expected_result: Option<&ExpectedType>,
        operands: &[&Expr],
    ) -> Option<Type> {
        let ordered = self
            .lexical_numeric_shapes
            .needs_ordered_discovery(operands);
        if !ordered
            && self.defer_blocks.is_empty()
            && let Some(ty) = crate::operator_rules::structured_float_peer(operands, |expr| {
                self.environment.numeric_syntax_shape(expr, self.function)
            })
        {
            return Some(ty);
        }
        let pair;
        let operands = if let [left, right] = operands {
            pair = crate::operator_rules::numeric_query_order(
                left,
                right,
                !ordered && self.defer_blocks.is_empty(),
            );
            pair.as_slice()
        } else {
            operands
        };
        // The whole arithmetic region shares first-reference cells. A fresh
        // subset must not forget captures made by an overlapping prefix.
        let mut captures = self.lexical_numeric_shapes.ordered_captures();
        let captures = &mut *captures;
        crate::operator_rules::numeric_operand_type(
            expected_result.map(|expected| &expected.ty),
            operands,
            |expr| {
                if ordered
                    && let Some(ty) =
                        self.lexical_numeric_shapes
                            .shape_in_source_order(expr, |leaf| {
                                Some(self.environment.numeric_operand_shape(
                                    leaf,
                                    self.function,
                                    &self.type_parameter_context,
                                    self.numeric_shape_bindings(leaf, captures),
                                    !self.defer_blocks.is_empty(),
                                    None,
                                ))
                            })
                {
                    return Some(ty);
                }
                if let Some(ty) = self
                    .lexical_numeric_shapes
                    .shape_with_stable_leaves(expr, |leaf| self.stable_numeric_leaf_shape(leaf))
                {
                    return Some(ty);
                }
                if let Some(ty) = self.environment.numeric_syntax_shape(expr, self.function) {
                    return Some(ty);
                }
                Some(self.environment.numeric_operand_shape(
                    expr,
                    self.function,
                    &self.type_parameter_context,
                    self.numeric_shape_bindings(expr, captures),
                    !self.defer_blocks.is_empty(),
                    Some(&mut self.lexical_numeric_shapes.fallback_cache()),
                ))
            },
        )
    }

    pub(super) fn numeric_shape_bindings(
        &self,
        expr: &Expr,
        captures: &mut crate::types::NumericShapeCaptures,
    ) -> crate::types::PrivateBindings {
        // Capture only referenced lexical names, retaining scheme and monotype
        // identity, first defer capture positions, and active boundaries.
        // Scoped place facts are imported separately from root types: narrowing
        // a record's declaration would outlive its match arm.
        let mut indices = self
            .lexical_numeric_shapes
            .dependencies()
            .capture_names(expr)
            .iter()
            .filter_map(|name| self.visible_binding_index(name))
            .collect::<Vec<_>>();
        indices.sort_unstable();
        let mut bindings = crate::types::PrivateBindings::for_numeric_shape(
            self.function,
            indices
                .iter()
                .map(|&index| {
                    #[cfg(test)]
                    crate::operator_rules::record_numeric_capture_work();
                    let mut binding = self.bindings[index].clone();
                    binding.ty = self.binding_type(index);
                    let captured = self
                        .local_names
                        .get(&binding.name)
                        .and_then(|(id, _)| self.captured_local_bindings.get(id).copied());
                    (index, binding, captured)
                })
                .collect(),
            self.defer_capture_boundaries
                .iter()
                .map(|&boundary| indices.partition_point(|&index| index < boundary))
                .collect(),
            captures,
        );
        bindings.is_module_value_initializer = self.is_module_value_initializer;
        self.capture_numeric_shape_places(expr, &indices, &mut bindings);
        bindings
    }

    fn capture_numeric_shape_places(
        &self,
        expr: &Expr,
        indices: &[usize],
        bindings: &mut crate::types::PrivateBindings,
    ) {
        let binding_places = self.numeric_shape_binding_places(indices);
        let places = binding_places.iter().copied().collect::<HashMap<_, _>>();
        let mut modules = BTreeSet::new();
        self.numeric_shape_module_roots(expr, &mut modules);
        let captured_places = binding_places
            .iter()
            .filter_map(|&(place, local)| {
                #[cfg(test)]
                crate::operator_rules::record_numeric_fact_work();
                // A module-backed lexical alias also captures its owner even
                // when no qualified path is written in this operand.
                let path = self.numeric_shape_place(place, &places, &modules, true)?;
                Some((
                    local,
                    path,
                    matches!(
                        self.stable_place_origins[place],
                        StablePlaceKey::Field { .. }
                    ),
                ))
            })
            .collect();
        let facts = self
            .stable_place_refinements
            .iter()
            .filter_map(|(&place, facts)| {
                #[cfg(test)]
                crate::operator_rules::record_numeric_fact_work();
                let path = self.numeric_shape_place(place, &places, &modules, false)?;
                Some((path, facts.last()?.clone()))
            })
            .collect();
        bindings.reference_dependencies = self.lexical_numeric_shapes.dependencies().clone();
        bindings.capture_numeric_shape_places(captured_places, facts);
    }

    fn numeric_shape_binding_places(&self, indices: &[usize]) -> Vec<(usize, usize)> {
        indices
            .iter()
            .enumerate()
            .filter_map(|(local, &index)| {
                #[cfg(test)]
                crate::operator_rules::record_numeric_fact_work();
                let binding = &self.bindings[index];
                let place = binding.stable_place.or_else(|| {
                    self.stable_place_keys
                        .get(&StablePlaceKey::Root(binding.stable_record_root?))
                        .copied()
                })?;
                Some((place, local))
            })
            .collect()
    }

    fn numeric_shape_module_roots(
        &self,
        expr: &Expr,
        modules: &mut BTreeSet<crate::types::ModuleValueIdentity>,
    ) {
        #[cfg(test)]
        crate::operator_rules::record_numeric_reference_work();
        if let ExprKind::NamePath { segments, .. } = &expr.kind
            && let Some(identity) = self.qualified_module_value_identity(segments)
        {
            modules.insert(identity);
        }
        expr.for_each_child(&mut |child| self.numeric_shape_module_roots(child, modules));
    }

    fn numeric_shape_place(
        &self,
        mut place: usize,
        captured: &HashMap<usize, usize>,
        modules: &BTreeSet<crate::types::ModuleValueIdentity>,
        binding_path: bool,
    ) -> Option<NumericShapePlace<'_>> {
        let mut fields = Vec::new();
        let mut ancestor = None;
        loop {
            #[cfg(test)]
            crate::operator_rules::record_numeric_fact_work();
            if let Some(&local) = captured.get(&place) {
                ancestor = Some((NumericShapeRoot::Binding(local), fields.len()));
            }
            match &self.stable_place_origins[place] {
                StablePlaceKey::Field { base, field } => {
                    fields.push(field);
                    place = *base;
                }
                StablePlaceKey::ModuleValue(identity) => {
                    if binding_path || ancestor.is_some() || modules.contains(identity) {
                        ancestor = Some((
                            NumericShapeRoot::ModuleValue(
                                identity.clone(),
                                self.stable_place_feasible_type(place)?,
                            ),
                            fields.len(),
                        ));
                    }
                    break;
                }
                StablePlaceKey::Root(_) => break,
            }
        }
        // The highest captured ancestor cannot itself need remapping later.
        // Unreferenced roots and their fields never enter the scratch graph.
        let (root, depth) = ancestor?;
        Some(NumericShapePlace {
            root,
            fields: fields[..depth]
                .iter()
                .rev()
                .map(|field| (*field).clone())
                .collect(),
        })
    }
}
