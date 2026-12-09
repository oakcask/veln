use super::*;

impl FunctionChecker<'_> {
    pub(super) fn numeric_operand_type(
        &self,
        expected_result: Option<&ExpectedType>,
        operands: &[&Expr],
    ) -> Option<Type> {
        crate::operator_rules::numeric_operand_type(
            expected_result.map(|expected| &expected.ty),
            operands,
            |expr| {
                // Capture only referenced lexical names, retaining scheme and
                // monotype-alias identity. Numeric context uses the same query
                // as private inference and both effect collectors, not the
                // deliberately incomplete shallow argument probe.
                let mut indices = crate::types::referenced_binding_names([expr])
                    .into_iter()
                    .filter_map(|name| self.visible_binding_index(name))
                    .collect::<Vec<_>>();
                indices.sort_unstable();
                let bindings = crate::types::PrivateBindings::for_numeric_shape(
                    self.function,
                    indices
                        .into_iter()
                        .map(|index| {
                            let mut binding = self.bindings[index].clone();
                            binding.ty = self.binding_type(index);
                            binding
                        })
                        .collect(),
                );
                Some(self.environment.numeric_operand_shape(
                    expr,
                    self.function,
                    &self.type_parameter_context,
                    bindings,
                    !self.defer_blocks.is_empty(),
                ))
            },
        )
    }
}
