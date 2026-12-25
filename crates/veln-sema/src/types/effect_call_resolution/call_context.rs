use super::*;

// Parameter context is independent of invocation admission. Only an accepted
// invocation also supplies the lexical monotypes completed while checking its
// arguments. Rejected calls keep known parameters, but no tentative bindings
// or row solutions. Parameters alone cannot describe a non-tail initializer
// or a match scrutinee inside an argument.
pub(in crate::types) struct EffectCallContext {
    // Supplied argument contexts, with variadic tails expanded. Invalid arity
    // may leave only a known prefix; extra arguments have no parameter.
    params: crate::semantic_model::TypeArgs,
    bindings: Option<PrivateBindings>,
    admission: Option<crate::types::admission::Admission>,
    http2_spawns: Option<CheckedHttp2Spawns>,
}

impl EffectCallContext {
    pub(in crate::types) fn parameters(params: crate::semantic_model::TypeArgs) -> Self {
        Self {
            params,
            bindings: None,
            admission: None,
            http2_spawns: None,
        }
    }

    pub(in crate::types) fn admitted(
        params: crate::semantic_model::TypeArgs,
        bindings: Option<PrivateBindings>,
        admission: &crate::types::admission::Admission,
    ) -> Self {
        Self {
            params,
            bindings,
            admission: Some(admission.clone()),
            http2_spawns: None,
        }
    }

    pub(in crate::types) fn with_http2_spawns(mut self, spawns: CheckedHttp2Spawns) -> Self {
        self.http2_spawns = Some(spawns);
        self
    }

    pub(in crate::types) fn http2_spawns(&self) -> Option<&CheckedHttp2Spawns> {
        self.http2_spawns.as_ref()
    }

    pub(in crate::types) fn params(&self) -> &crate::semantic_model::TypeArgs {
        &self.params
    }

    pub(in crate::types) fn bindings(&self) -> Option<&PrivateBindings> {
        self.bindings.as_ref()
    }

    pub(in crate::types) fn complete_bindings(&self, target: &mut PrivateBindings) {
        if self.admission.is_some()
            && let Some(bindings) = &self.bindings
        {
            for binding in bindings.iter() {
                if binding.generic_scheme.is_none()
                    && let Some(index) = target.iter().rposition(|local| local.name == binding.name)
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
