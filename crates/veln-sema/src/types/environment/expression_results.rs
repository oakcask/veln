use super::*;
use crate::types::effect_call_resolution::{EffectFunctionResolver, EffectModuleValues};
use crate::types::private_inference::{
    EffectArgumentDeclarations, EffectExpressionResultFacts, PrivateBindings,
    infer_effect_expression_result_facts,
};

impl TypeEnvironment {
    pub(crate) fn incomplete_http2_workers(
        &self,
        function: &Function,
        uses: &[UseDecl],
    ) -> BTreeSet<veln_ast::NodeId> {
        let types = self.numeric_shape_types();
        let values = EffectModuleValues::from_checked(self);
        types.arguments.incomplete_http2_workers(
            function,
            uses,
            &self.adts,
            self.expression_query_declarations(function, uses, &values, false),
        )
    }

    pub(crate) fn expression_result_facts(
        &self,
        expr: &Expr,
        expected: Option<&Type>,
        function: &Function,
        bindings: &PrivateBindings,
        in_defer: bool,
        retry_generic_arguments: bool,
    ) -> EffectExpressionResultFacts {
        // Share the immutable declaration index with numeric/effect queries.
        // Only a referenced lexical subset enters the disposable query; none
        // of its tentative completion or invocation facts enter the checker.
        let types = self.numeric_shape_types();
        let uses = self.resolution_uses_in_owner(
            function.module_name.as_deref(),
            function.package_name.as_deref(),
        );
        let values = EffectModuleValues::from_checked(self);
        infer_effect_expression_result_facts(
            expr,
            expected,
            function.module_name.as_deref(),
            function.package_name.as_deref(),
            &uses,
            bindings,
            &types.arguments,
            &self.adts,
            retry_generic_arguments,
            self.expression_query_declarations(function, &uses, &values, in_defer),
        )
    }

    fn expression_query_declarations<'a>(
        &'a self,
        function: &'a Function,
        uses: &'a [UseDecl],
        values: &'a EffectModuleValues<'a>,
        in_defer: bool,
    ) -> EffectArgumentDeclarations<'a> {
        EffectArgumentDeclarations {
            in_defer,
            in_http2_join_arguments: false,
            value_environment: values,
            functions: EffectFunctionResolver::for_shape_query(
                &self.functions,
                &self.numeric_shape_types().functions,
                uses,
                function.module_name.as_deref(),
                function.package_name.as_deref(),
                &self.companion_function_access_targets,
            ),
            effects: &self.effects,
            handlers: &self.handlers,
            companion_access_targets: &self.companion_effect_access_targets,
        }
    }
}
