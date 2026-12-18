use super::*;

// Argument effects use parameter context and local completions even if an
// invocation is refused. The completion is then scoped to this argument list;
// only admission lets it escape to later expressions or handler entries.
pub(in crate::types) struct EffectCallContext {
    // Supplied argument contexts, with variadic tails expanded. Invalid arity
    // may leave only a known prefix; extra arguments have no parameter.
    params: crate::semantic_model::TypeArgs,
    bindings: Option<PrivateBindings>,
    status: ArgumentContextStatus,
    completions: ScopedArgumentCompletions,
}

enum ArgumentContextStatus {
    ParametersOnly,
    RefusedDivisor,
    Admitted,
}

impl EffectCallContext {
    pub(in crate::types) fn parameters(params: crate::semantic_model::TypeArgs) -> Self {
        Self {
            params,
            bindings: None,
            status: ArgumentContextStatus::ParametersOnly,
            completions: Vec::new(),
        }
    }

    pub(super) fn refused(
        params: crate::semantic_model::TypeArgs,
        bindings: Option<PrivateBindings>,
        completions: ScopedArgumentCompletions,
    ) -> Self {
        Self {
            params,
            bindings,
            status: ArgumentContextStatus::RefusedDivisor,
            completions,
        }
    }

    pub(in crate::types) fn admitted(
        params: crate::semantic_model::TypeArgs,
        bindings: Option<PrivateBindings>,
        _admission: &crate::types::admission::Admission,
    ) -> Self {
        Self {
            params,
            bindings,
            status: ArgumentContextStatus::Admitted,
            completions: Vec::new(),
        }
    }

    pub(in crate::types) fn params(&self) -> &crate::semantic_model::TypeArgs {
        &self.params
    }

    pub(in crate::types) fn bindings(&self) -> Option<&PrivateBindings> {
        self.bindings.as_ref()
    }

    pub(in crate::types) fn complete_bindings(&self, target: &mut PrivateBindings) {
        if self.is_admitted() {
            self.apply_argument_bindings(target);
        }
    }

    pub(in crate::types) fn refuses_divisor(&self) -> bool {
        matches!(self.status, ArgumentContextStatus::RefusedDivisor)
    }

    pub(in crate::types) fn is_admitted(&self) -> bool {
        matches!(self.status, ArgumentContextStatus::Admitted)
    }

    pub(in crate::types) fn with_argument_bindings<T>(
        &mut self,
        index: usize,
        visit: impl FnOnce(Option<&PrivateBindings>, Option<&Type>) -> T,
    ) -> T {
        if let Some(bindings) = &mut self.bindings
            && let Some(completions) = self.completions.get(index).filter(|row| !row.is_empty())
        {
            bindings.begin_inference_transaction();
            for (local, ty) in completions {
                bindings.set_inferred_type(*local, ty.clone());
            }
            let result = visit(Some(bindings), self.params.get(index));
            bindings.rollback_inference_transaction();
            result
        } else {
            visit(self.bindings.as_ref(), self.params.get(index))
        }
    }

    // A region has its own lexical state. Even writes that its visitor
    // discovers cannot escape an argument of a divisor-refused invocation.
    pub(in crate::types) fn visit_argument_region<T>(
        &self,
        index: usize,
        bindings: &mut PrivateBindings,
        visit: impl FnOnce(&mut PrivateBindings, Option<&Type>) -> T,
    ) -> T {
        if !self.refuses_divisor() {
            return visit(bindings, self.params.get(index));
        }
        bindings.begin_inference_transaction();
        if let Some(captured) = &self.bindings
            && let Some(completions) = self.completions.get(index)
        {
            for (local, ty) in completions {
                if let Some(index) = bindings.visible_index(&captured[*local].name) {
                    bindings.set_inferred_type(index, ty.clone());
                }
            }
        }
        let result = visit(bindings, self.params.get(index));
        bindings.rollback_inference_transaction();
        result
    }

    pub(in crate::types) fn apply_argument_bindings(&self, target: &mut PrivateBindings) {
        if let Some(bindings) = &self.bindings {
            for binding in bindings.iter() {
                if binding.generic_scheme.is_none()
                    && let Some(index) = target.visible_index(&binding.name)
                    && monotype_needs_context(&target[index].ty)
                {
                    // Keep transparent aliases equivalent even when only one
                    // of their names was captured by this invocation.
                    target.set_inferred_type(index, binding.ty.clone());
                }
            }
        }
    }
}
