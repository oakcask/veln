use veln_ast::Expr;

use super::super::{ArcEffectArgumentObservations, FunctionReturnMap, FunctionSignatureMap};
use crate::semantic_model::{FunctionKey, Type};

pub(crate) struct CheckedEffectArgumentTypes {
    pub(super) signatures: FunctionSignatureMap,
    pub(super) returns: FunctionReturnMap,
    pub(in crate::types) numeric_syntax: crate::operator_rules::NumericSyntaxShapes,
}

impl CheckedEffectArgumentTypes {
    pub(crate) fn new<'a>(
        publications: impl IntoIterator<Item = crate::types::FunctionPublication<'a>>,
        explicit_calls: &std::sync::Arc<crate::call_resolution::generic::ExplicitCallTypes>,
    ) -> Self {
        let mut signatures = FunctionSignatureMap {
            effect_observations: None,
            body_return_reads: None,
            withheld_body_returns: Default::default(),
            cyclic_effect_arguments: explicit_calls.cyclic_effect_arguments.clone(),
            explicit_calls: explicit_calls.clone(),
            signatures: Default::default(),
        };
        let mut returns = FunctionReturnMap::new();
        for publication in publications {
            let function = match publication {
                crate::types::FunctionPublication::Accepted(signature) => signature.as_signature(),
                // Provisional private inference also needs incomplete declared
                // context. This is a recovery shape, not an accepted instance;
                // the shared explicit-call index retains only ground instances.
                crate::types::FunctionPublication::Recovery(declaration) => declaration,
            };
            #[cfg(test)]
            crate::types::effect_inference_counters::record_argument_signature_copies(1);
            let key = (
                function.package_name.clone(),
                function.module_name.clone(),
                function.name.clone(),
            );
            returns.insert(key.clone(), function.return_type.clone());
            signatures.insert(key, function.clone());
        }
        Self {
            signatures,
            returns,
            numeric_syntax: Default::default(),
        }
    }

    pub(in crate::types) fn observe_effect_arguments(
        &mut self,
        observations: ArcEffectArgumentObservations,
    ) {
        self.signatures.effect_observations = Some(observations);
    }

    pub(in crate::types) fn observe_effect_argument(
        &self,
        expr: &Expr,
        expected: Option<&Type>,
        actual: &Type,
        module: Option<&str>,
        package: Option<&str>,
    ) {
        if let Some(observations) = &self.signatures.effect_observations {
            observations
                .lock()
                .unwrap()
                .record(expr, expected, actual, module, package);
        }
    }

    pub(in crate::types) fn effect_observations(
        &self,
    ) -> Option<&std::sync::Mutex<crate::types::call_query_facts::EffectArgumentObservations>> {
        self.signatures.effect_observations.as_deref()
    }

    pub(in crate::types) fn stop_observing_effect_arguments(&mut self) {
        self.signatures.effect_observations = None;
    }

    pub(in crate::types) fn update_call_facts(
        &mut self,
        calls: &std::sync::Arc<crate::call_resolution::generic::ExplicitCallTypes>,
    ) {
        self.signatures.cyclic_effect_arguments = calls.cyclic_effect_arguments.clone();
    }

    pub(crate) fn update_effects(&mut self, key: &FunctionKey, effects: &[String]) {
        if let Some(signature) = self.signatures.get_mut(key) {
            signature.effects = effects.to_vec();
        }
    }
}
