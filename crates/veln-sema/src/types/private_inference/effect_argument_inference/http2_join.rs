use super::*;
use crate::types::TypeParameterIdentityContext;

// The private signature query and the effect walker must admit the same adapter
// arguments, including the independent worker item and sibling completions.
pub(in crate::types) fn checked_http2_join_effect_context(
    args: &[&Expr],
    has_type_arguments: bool,
    bindings: &mut PrivateBindings,
    context: &crate::types::expression_effects::ExprEffectContext<'_>,
) -> (
    Option<(Vec<Type>, crate::types::admission::Admission)>,
    CheckedHttp2ArgumentCalls,
) {
    let argument_types = context.argument_types.get_or_init(|| {
        CheckedEffectArgumentTypes::new(
            context
                .functions
                .iter()
                .map(crate::types::FunctionPublication::from),
            context.explicit_calls,
        )
    });
    let declarations = context.argument_declarations();
    let mut failures = 0;
    let type_parameters = bindings.caller_type_parameters();
    let mut query = PrivateSignatureInferContext {
        current_module: context.current_module,
        current_package: context.current_package,
        uses: context.uses,
        type_parameters: type_parameters.as_deref(),
        bindings,
        signatures_by_path: Some(&argument_types.signatures),
        returns_by_path: &argument_types.returns,
        adts: context.adts,
        failures: &mut failures,
        expected_is_admitted: false,
        retry_generic_arguments: context.retry_generic_arguments,
        independent_shapes: None,
        numeric_shapes: Default::default(),
        divisor_refusals: Default::default(),
        numeric_shape_only: false,
        in_http2_join_arguments: false,
        checked_http2_argument_calls: Some(Default::default()),
        effect_declarations: Some(&declarations),
        accepted: true,
        in_defer: context.in_defer,
    };
    let (_, admission) =
        call_inference::infer_private_http2_join_call(args, has_type_arguments, &mut query);
    (
        admission,
        query
            .checked_http2_argument_calls
            .take()
            .expect("adapter effect query"),
    )
}

impl CheckedEffectArgumentTypes {
    // Run only for the private adapter. The surface checker can complete an
    // ordinary spawn in an earlier binding even when the private body cannot.
    // Report that missing input fact before a partial private signature can
    // reach Core. This query does not publish any completed bindings.
    pub(crate) fn incomplete_http2_workers(
        &self,
        function: &Function,
        uses: &[UseDecl],
        adts: &AdtRegistry,
        declarations: EffectArgumentDeclarations<'_>,
    ) -> BTreeSet<veln_ast::NodeId> {
        let mut bindings = private_function_body_bindings(function, &self.signatures);
        bindings.incomplete_http2_workers = Some(BTreeSet::new());
        let type_parameters = TypeParameterIdentityContext::for_function(function);
        scoped_body_inference::infer_private_body_type(
            &function.body,
            None,
            function.module_name.as_deref(),
            function.package_name.as_deref(),
            uses,
            (!function.type_binders.is_empty()).then_some(&type_parameters),
            &mut bindings,
            Some(&self.signatures),
            &self.returns,
            adts,
            &mut 0,
            Some(&declarations),
        );
        bindings.incomplete_http2_workers.take().unwrap_or_default()
    }
}
