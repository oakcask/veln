use super::*;
use crate::types::effect_call_resolution::{
    EffectFunctionIndex, EffectFunctionResolver, EffectModuleValues,
};
use crate::types::private_inference::{
    CheckedEffectArgumentTypes, EffectArgumentDeclarations, PrivateBindings,
};

pub(super) struct NumericShapeTypes {
    pub(super) arguments: CheckedEffectArgumentTypes,
    pub(super) functions: EffectFunctionIndex,
}

impl TypeEnvironment {
    pub(crate) fn numeric_syntax_shape(&self, expr: &Expr, function: &Function) -> Option<Type> {
        self.numeric_shape_types().arguments.numeric_syntax.shape(
            expr,
            function.module_name.as_deref(),
            function.package_name.as_deref(),
        )
    }

    pub(super) fn numeric_shape_types(&self) -> &NumericShapeTypes {
        self.numeric_shape_types.get_or_init(|| NumericShapeTypes {
            arguments: CheckedEffectArgumentTypes::new(
                self.functions.publications(),
                &self.explicit_calls,
            ),
            functions: EffectFunctionIndex::new(&self.functions),
        })
    }

    pub(crate) fn numeric_operand_shape(
        &self,
        expr: &Expr,
        function: &Function,
        type_parameters: &TypeParameterIdentityContext<'_>,
        bindings: PrivateBindings,
        in_defer: bool,
        cache: Option<&mut Option<Box<crate::types::NumericShapeCache>>>,
    ) -> Type {
        // Declaration maps are immutable after environment publication. Build
        // them at most once, not per operand or per function body.
        let types = self.numeric_shape_types();
        let uses = self.resolution_uses_in_owner(
            function.module_name.as_deref(),
            function.package_name.as_deref(),
        );
        let values = EffectModuleValues::from_checked(self);
        crate::types::infer_numeric_operand_shape(
            expr,
            Some(type_parameters),
            function.module_name.as_deref(),
            function.package_name.as_deref(),
            &uses,
            bindings,
            &types.arguments,
            &self.adts,
            Some(EffectArgumentDeclarations {
                in_defer,
                in_http2_join_arguments: false,
                value_environment: &values,
                functions: EffectFunctionResolver::for_shape_query(
                    &self.functions,
                    &types.functions,
                    &uses,
                    function.module_name.as_deref(),
                    function.package_name.as_deref(),
                    &self.companion_function_access_targets,
                ),
                effects: &self.effects,
                handlers: &self.handlers,
                companion_access_targets: &self.companion_effect_access_targets,
            }),
            cache,
        )
    }
}
