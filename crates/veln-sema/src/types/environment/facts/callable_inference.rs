mod coupled;
mod local_replay;

use super::*;
use crate::semantic_model::TypeArgs;

// Private type inference is monotone only within a fixed callable-effect
// snapshot. An omitted slot learned from a provisionally pure callback must
// not survive a later rejection of the call that supplied that slot.
#[derive(Clone)]
struct PrivateTypeSeed {
    index: usize,
    params: TypeArgs,
    variadic: Option<Type>,
    result: Type,
    refused_divisor_return: bool,
}

impl PrivateTypeSeed {
    fn from_signature(index: usize, signature: &FunctionSignature) -> Self {
        Self {
            index,
            params: signature.params.clone(),
            variadic: signature.variadic.clone(),
            result: signature.return_type.clone(),
            refused_divisor_return: signature.refused_divisor_return,
        }
    }

    fn matches(&self, functions: &[FunctionSignature]) -> bool {
        let signature = &functions[self.index];
        self.params == signature.params
            && self.variadic == signature.variadic
            && self.result == signature.return_type
            && self.refused_divisor_return == signature.refused_divisor_return
    }

    fn restore(&self, functions: &mut [FunctionSignature]) {
        let signature = &mut functions[self.index];
        signature.params = self.params.clone();
        signature.variadic = self.variadic.clone();
        signature.return_type = self.result.clone();
        signature.refused_divisor_return = self.refused_divisor_return;
    }
}

pub(super) fn infer(
    module: &SurfaceModule,
    functions: &mut Vec<FunctionSignature>,
    handlers: &mut [HandlerSignature],
    declarations: &DeclarationFacts,
    validation_environment: &TypeEnvironment,
    inference_adts: Option<Arc<AdtRegistry>>,
    explicit_calls: &mut Arc<crate::call_resolution::generic::ExplicitCallTypes>,
) {
    let seeds = private_type_seeds(module, functions);
    infer_private_types(
        module,
        functions,
        &declarations.adts,
        explicit_calls,
        validation_environment,
    );
    append_schema_helpers(module, functions, &declarations.adts);
    coupled::Inference {
        module,
        declarations,
        validation_environment,
        inference_adts,
        seeds,
    }
    .run(functions, handlers, explicit_calls);
}

fn reinfer_private_types(
    module: &SurfaceModule,
    functions: &mut Vec<FunctionSignature>,
    adts: &AdtRegistry,
    explicit_calls: &Arc<crate::call_resolution::generic::ExplicitCallTypes>,
    seeds: &[PrivateTypeSeed],
    validation_environment: &TypeEnvironment,
) -> bool {
    #[cfg(test)]
    crate::types::effect_inference_counters::record_coupled_private_reinference_functions(
        module.functions.len(),
    );
    let previous_types = seeds
        .iter()
        .map(|seed| PrivateTypeSeed::from_signature(seed.index, &functions[seed.index]))
        .collect::<Vec<_>>();
    // Invalidate inferred results AND call-site parameter constraints. A
    // caller can have propagated the same rejected result into another
    // private function, even when the original wrapper is never called
    // with an expected type. Written types and the new effect facts remain.
    for seed in seeds {
        seed.restore(functions);
    }
    infer_private_types(
        module,
        functions,
        adts,
        explicit_calls,
        validation_environment,
    );
    !previous_types.iter().all(|seed| seed.matches(functions))
}

fn infer_private_types(
    module: &SurfaceModule,
    functions: &mut Vec<FunctionSignature>,
    adts: &AdtRegistry,
    explicit_calls: &Arc<crate::call_resolution::generic::ExplicitCallTypes>,
    validation_environment: &TypeEnvironment,
) {
    let declaration_count = functions.len();
    append_publishable_aliases(module, functions, validation_environment);
    let mut body_returns = BodyReturnState::default();
    infer_private_function_body_return_types(
        module,
        functions,
        adts,
        explicit_calls,
        &mut body_returns,
    );
    loop {
        let (signatures_changed, had_hidden) =
            body_returns.with_settled_returns(functions, |functions| {
                infer_private_function_call_site_signature_types(
                    module,
                    functions,
                    adts,
                    explicit_calls,
                )
            });
        if signatures_changed {
            body_returns.prepare_after_call_site_inference();
            infer_private_function_body_return_types(
                module,
                functions,
                adts,
                explicit_calls,
                &mut body_returns,
            );
            // Newly settled returns can now supply ordinary constraints.
            if had_hidden || body_returns.awaits_rechecking() {
                continue;
            }
        }
        if !body_returns.recheck_with_tentative_parameters(module, functions, adts, explicit_calls)
            && !body_returns.recover_independent_returns(module, functions, adts, explicit_calls)
        {
            break;
        }
    }
    infer_private_prelude_callback_return_types(module, functions, adts);
    functions.truncate(declaration_count);
}

fn append_publishable_aliases(
    module: &SurfaceModule,
    functions: &mut Vec<FunctionSignature>,
    validation_environment: &TypeEnvironment,
) {
    if !module
        .aliases
        .iter()
        .any(|alias| alias.kind == PublicAliasKind::Function)
    {
        return;
    }
    let target_is_publishable =
        validation_environment.function_alias_publication_filter(module, functions);
    let aliases = function_alias_declarations(module, functions)
        .into_iter()
        .filter(|alias| target_is_publishable(alias));
    functions.extend(aliases);
}

fn private_type_seeds(
    module: &SurfaceModule,
    functions: &[FunctionSignature],
) -> Vec<PrivateTypeSeed> {
    let omitted = omitted_private_slots_that_can_change(module, functions);
    functions
        .iter()
        .enumerate()
        .filter_map(|(index, signature)| {
            let key = (
                signature.package_name.clone(),
                signature.module_name.clone(),
                signature.name.clone(),
            );
            omitted
                .contains_key(&key)
                .then(|| PrivateTypeSeed::from_signature(index, signature))
        })
        .collect()
}
