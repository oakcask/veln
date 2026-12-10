use super::*;
use crate::semantic_model::TypeArgs;

// Private type inference is monotone only within a fixed callable-effect
// snapshot. An omitted slot learned from a provisionally pure callback must
// not survive a later rejection of the call that supplied that slot.
struct PrivateTypeSeed {
    index: usize,
    params: TypeArgs,
    variadic: Option<Type>,
    result: Type,
}

impl PrivateTypeSeed {
    fn from_signature(index: usize, signature: &FunctionSignature) -> Self {
        Self {
            index,
            params: signature.params.clone(),
            variadic: signature.variadic.clone(),
            result: signature.return_type.clone(),
        }
    }

    fn matches(&self, functions: &[FunctionSignature]) -> bool {
        let signature = &functions[self.index];
        self.params == signature.params
            && self.variadic == signature.variadic
            && self.result == signature.return_type
    }

    fn restore(&self, functions: &mut [FunctionSignature]) {
        let signature = &mut functions[self.index];
        signature.params = self.params.clone();
        signature.variadic = self.variadic.clone();
        signature.return_type = self.result.clone();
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
    let declaration_count = functions.len();
    loop {
        // No type invalidation is needed without omitted private slots. Keep
        // ordinary fully annotated and generated-input paths on their one pass.
        let previous_effects = (!seeds.is_empty()).then(|| {
            functions
                .iter()
                .map(|f| f.effects.clone())
                .collect::<Vec<_>>()
        });
        let previous_call_facts = explicit_calls.clone();
        append_publishable_aliases(module, functions, validation_environment);
        *explicit_calls = infer_function_and_private_handler_effects(
            module,
            functions,
            &declarations.effects,
            handlers,
            inference_adts.clone(),
            validation_environment,
            explicit_calls,
        );
        // Rebuild public aliases only after declaration facts are stable.
        functions.truncate(declaration_count);
        let Some(previous_effects) = previous_effects else {
            break;
        };
        if Arc::ptr_eq(&previous_call_facts, explicit_calls)
            && functions
                .iter()
                .zip(previous_effects)
                .all(|(f, effects)| f.effects == effects)
        {
            break;
        }

        if !reinfer_private_types(
            module,
            functions,
            &declarations.adts,
            explicit_calls,
            &seeds,
            validation_environment,
        ) {
            break;
        }
    }
}

fn reinfer_private_types(
    module: &SurfaceModule,
    functions: &mut Vec<FunctionSignature>,
    adts: &AdtRegistry,
    explicit_calls: &Arc<crate::call_resolution::generic::ExplicitCallTypes>,
    seeds: &[PrivateTypeSeed],
    validation_environment: &TypeEnvironment,
) -> bool {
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
    infer_private_function_body_return_types(module, functions, adts, explicit_calls);
    infer_private_function_call_site_signature_types(module, functions, adts, explicit_calls);
    infer_private_function_body_return_types(module, functions, adts, explicit_calls);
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
    let aliases = function_alias_signatures(module, functions)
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
