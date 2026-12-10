use super::*;
use veln_ast::{Expr, Function};

impl TypeEnvironment {
    pub(crate) fn has_cyclic_effect_argument(
        &self,
        expr: &Expr,
        expected: Option<&Type>,
        caller: &Function,
    ) -> bool {
        if self.explicit_calls.cyclic_effect_arguments.is_empty() {
            return false;
        }
        let Some(expected) = expected else {
            return false;
        };
        self.explicit_calls
            .cyclic_effect_arguments
            .get(&crate::types::call_query_facts::ExplicitCallSite::new(
                expr,
                caller.module_name.as_deref(),
                caller.package_name.as_deref(),
            ))
            .is_some_and(|arguments| {
                arguments
                    .iter()
                    .any(|argument| argument.expected == *expected)
            })
    }

    pub(crate) fn cyclic_effect_argument(
        &self,
        expr: &Expr,
        expected: Option<&Type>,
        actual: &Type,
        caller: &Function,
    ) -> Option<&Type> {
        self.explicit_calls.cyclic_effect_argument(
            expr,
            expected,
            actual,
            caller.module_name.as_deref(),
            caller.package_name.as_deref(),
            |actual| {
                expected.is_some_and(|expected| {
                    !crate::type_relations::is_assignable_with_registry(
                        expected, actual, &self.adts,
                    )
                })
            },
        )
    }
}

impl TypeEnvironment {
    pub(crate) fn has_cyclic_row_comparison(
        &self,
        expr: &Expr,
        row: Option<&str>,
        caller: &Function,
    ) -> bool {
        row.is_some()
            && !self.explicit_calls.cyclic_effect_arguments.is_empty()
            && self.explicit_calls.cyclic_effect_arguments.contains_key(
                &crate::types::call_query_facts::ExplicitCallSite::row_comparison(
                    expr,
                    caller.module_name.as_deref(),
                    caller.package_name.as_deref(),
                ),
            )
    }

    pub(crate) fn replay_row_comparisons(
        &self,
        expr: &Expr,
        row: Option<&str>,
        comparisons: &mut [(&Type, Type)],
        caller: &Function,
    ) -> bool {
        crate::types::call_query_facts::replay_row_comparisons(
            expr,
            row,
            comparisons,
            caller.module_name.as_deref(),
            caller.package_name.as_deref(),
            &self.explicit_calls.cyclic_effect_arguments,
            None,
            &self.adts,
        )
    }
}
