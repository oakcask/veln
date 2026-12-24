use super::*;
use crate::effect_rows::EffectRowSubstitutions;
use crate::types::admission::{self, Admission};

impl FunctionChecker<'_> {
    pub(super) fn io_provider_state_operation(&self, callee: &Expr) -> Option<String> {
        crate::call_resolution::io_provider_state_operation(
            callee,
            crate::call_resolution::CallResolutionContext {
                environment: self.environment,
                current_module: self.function.module_name.as_deref(),
                current_package: self.function.package_name.as_deref(),
            },
        )
        .map(str::to_string)
    }

    pub(super) fn infer_io_provider_state_actuals(
        &mut self,
        operation: &str,
        args: &[Expr],
        expected: Option<&ExpectedType>,
    ) -> Vec<(Type, bool)> {
        let mut actuals = Vec::with_capacity(args.len());
        for (index, arg) in args.iter().enumerate() {
            if operation == "update"
                && index == 0
                && matches!(arg.kind, ExprKind::NamePath { .. })
                && let Some(actual) = self.shallow_expr_type(arg)
            {
                actuals.push((actual, true));
                continue;
            }
            let initial_expected = (operation == "state" && index == 0)
                .then(|| expected.and_then(io_provider_state_initial_expected))
                .flatten();
            let diagnostics_before = self.diagnostics.len();
            let actual = self.infer_expr(arg, initial_expected.as_ref());
            actuals.push((actual, self.diagnostics.len() == diagnostics_before));
        }
        actuals
    }

    pub(super) fn reinfer_io_provider_state_cell(
        &mut self,
        operation: &str,
        args: &[Expr],
        params: &[Type],
        origin: &CallOrigin,
        actuals: &mut [(Type, bool)],
    ) {
        if operation != "update" {
            return;
        }
        let (Some(arg), Some(param_type), Some(actual)) =
            (args.first(), params.first(), actuals.first_mut())
        else {
            return;
        };
        if !matches!(arg.kind, ExprKind::NamePath { .. }) {
            return;
        }
        let expected = call_argument_expected(param_type, origin, None);
        let diagnostics_before = self.diagnostics.len();
        actual.0 = self.infer_expr(arg, Some(&expected));
        actual.1 = self.diagnostics.len() == diagnostics_before;
    }

    pub(super) fn check_io_provider_state_arguments(
        &mut self,
        inferred: &[InferredCallArgument<'_>],
        origin: &CallOrigin,
        valid_arity: bool,
        rows: &EffectRowSubstitutions,
    ) -> Option<Admission> {
        let valid_arguments = self.check_inferred_call_arguments(inferred, origin, rows, None);
        let admission = admission::admit(
            valid_arity,
            inferred.iter().all(|(_, _, _, valid)| *valid),
            inferred
                .iter()
                .map(|(_, expected, actual, _)| (&expected.ty, actual)),
            rows,
            &self.environment.adts,
        );
        #[cfg(test)]
        admission::assert_agreement("host body", valid_arity && valid_arguments, &admission);
        let _ = valid_arguments;
        #[cfg(feature = "typing-oracle")]
        if let Some(body) = self.observations.as_mut() {
            body.decision(
                origin,
                valid_arity,
                admission.as_ref(),
                inferred
                    .iter()
                    .map(|(arg, _, actual, valid)| (*arg, actual, *valid)),
            );
        }
        admission
    }

    pub(super) fn record_io_provider_state_type(
        &mut self,
        expr: &Expr,
        callee: &Expr,
        return_type: &Type,
    ) -> bool {
        let Ok(ground) = crate::semantic_model::GroundType::try_from(return_type.clone()) else {
            self.reject_incomplete_call_fact(callee);
            return false;
        };
        self.checked_call_types.state.insert(expr.node_id, ground);
        true
    }
}

fn io_provider_state_initial_expected(expected: &ExpectedType) -> Option<ExpectedType> {
    let Type::Named {
        name,
        identity,
        args,
    } = &expected.ty
    else {
        return None;
    };
    let [item] = args.as_slice() else {
        return None;
    };
    if name != "State" || identity != "std::io_provider::State" || item.contains_unknown() {
        return None;
    }
    Some(ExpectedType {
        ty: item.clone(),
        ..expected.clone()
    })
}

pub(super) fn call_arity_is_valid(
    argument_count: usize,
    parameter_count: usize,
    variadic: Option<&Type>,
) -> bool {
    variadic.is_some_and(|_| argument_count >= parameter_count)
        || (variadic.is_none() && argument_count == parameter_count)
}

pub(super) fn io_provider_argument_evidence(
    actuals: &[(Type, bool)],
) -> crate::call_resolution::CallArgumentEvidence<'_, Type> {
    crate::call_resolution::CallArgumentEvidence {
        first: actuals.first().map(|(ty, _)| ty),
        second: actuals.get(1).map(|(ty, _)| ty),
        third: actuals.get(2).map(|(ty, _)| ty),
    }
}

pub(super) fn inferred_io_provider_arguments<'a>(
    args: &'a [Expr],
    actuals: &[(Type, bool)],
    params: &[Type],
    variadic: Option<&Type>,
    origin: &CallOrigin,
) -> Vec<InferredCallArgument<'a>> {
    args.iter()
        .zip(actuals)
        .enumerate()
        .filter_map(|(index, (arg, (actual, valid)))| {
            let param_type = params.get(index).or(variadic)?;
            Some((
                arg,
                call_argument_expected(param_type, origin, None),
                actual.clone(),
                *valid,
            ))
        })
        .collect()
}
