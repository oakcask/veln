use super::*;

impl PrivateSignatureInferContext<'_, '_> {
    pub(in super::super) fn probe_operand_shape(&self, expr: &Expr, detached: bool) -> Type {
        // A shape probe cannot commit completion or argument admission.
        // Detached probes must not record even a first-defer-capture position.
        let mut bindings = referenced_private_bindings(expr, self.bindings);
        if detached {
            bindings.detach_numeric_shape_captures();
        }
        let mut failures = 0;
        let mut query = PrivateSignatureInferContext {
            current_module: self.current_module,
            current_package: self.current_package,
            uses: self.uses,
            type_parameters: self.type_parameters,
            bindings: &mut bindings,
            signatures_by_path: self.signatures_by_path,
            returns_by_path: self.returns_by_path,
            adts: self.adts,
            failures: &mut failures,
            expected_is_admitted: false,
            retry_generic_arguments: self.retry_generic_arguments,
            independent_shapes: Some(Default::default()),
            numeric_shapes: Default::default(),
            divisor_refusals: Default::default(),
            effect_declarations: self.effect_declarations,
            accepted: true,
            in_defer: self.in_defer,
            numeric_shape_only: true,
            in_http2_join_arguments: self.in_http2_join_arguments,
            checked_http2_argument_calls: None,
        };
        query.infer_outcome(expr, None).ty
    }
}
