use std::collections::{BTreeMap, BTreeSet};
use std::sync::{Arc, Mutex};

use super::{
    Function, FunctionKey, FunctionKind, FunctionSignature, SurfaceModule, Type, Visibility,
    parameter_annotation_is_omitted, private_function_key, signature_key,
};

// Only the body-return pass records reads. Use the resolved terminal, so a
// shadowing binding is not a dependency and an admitted alias does not hide one.
#[derive(Clone)]
pub(in crate::types::private_inference) struct BodyReturnReads {
    omitted: Arc<BTreeMap<FunctionKey, usize>>,
    omitted_parameters: Arc<BTreeMap<FunctionKey, (usize, OmittedParameters)>>,
    current: Arc<Mutex<ReturnReads>>,
}

#[derive(Default)]
struct OmittedParameters {
    fixed: Vec<usize>,
    variadic: bool,
}

impl OmittedParameters {
    fn of(function: &Function) -> Option<(FunctionKey, Self)> {
        if function.kind != FunctionKind::Function
            || function.visibility != Visibility::Private
            || !function.type_binders.is_empty()
        {
            return None;
        }
        let mut omitted = Self::default();
        for (index, param) in function.params.iter().enumerate() {
            if parameter_annotation_is_omitted(param) {
                if param.is_variadic {
                    omitted.variadic = true;
                } else {
                    omitted.fixed.push(index);
                }
            }
        }
        if omitted.fixed.is_empty() && !omitted.variadic {
            return None;
        }
        Some((private_function_key(function)?, omitted))
    }

    fn needs_inference(&self, signature: &FunctionSignature) -> bool {
        self.fixed.iter().any(|&index| {
            signature
                .params
                .get(index)
                .is_some_and(Type::contains_unknown)
        }) || (self.variadic
            && signature
                .variadic
                .as_ref()
                .is_some_and(Type::contains_unknown))
    }
}

#[derive(Default)]
struct ReturnReads {
    callees: BTreeSet<usize>,
    parameter_owners: BTreeSet<usize>,
    waits: BodyReturnWaits,
}

#[derive(Default)]
pub(super) struct BodyReturnWaits {
    pub(super) dividend: bool,
    pub(super) parameters: bool,
}

impl BodyReturnReads {
    pub(super) fn new(
        module: &SurfaceModule,
        omitted: BTreeMap<FunctionKey, usize>,
        indices: &BTreeMap<FunctionKey, usize>,
    ) -> Self {
        Self {
            omitted: Arc::new(omitted),
            omitted_parameters: Arc::new(
                module
                    .functions
                    .iter()
                    .filter_map(|function| {
                        let (key, slots) = OmittedParameters::of(function)?;
                        let index = *indices.get(&key)?;
                        Some((key, (index, slots)))
                    })
                    .collect(),
            ),
            current: Arc::default(),
        }
    }

    pub(super) fn omitted(&self) -> &BTreeMap<FunctionKey, usize> {
        &self.omitted
    }

    pub(in crate::types::private_inference) fn record(&self, signature: &FunctionSignature) {
        if signature.visibility != Visibility::Private {
            return;
        }
        let key = signature_key(signature);
        let result = self.omitted.get(&key);
        let parameters = self.omitted_parameters.get(&key);
        if result.is_some() || parameters.is_some() {
            let mut current = self.current.lock().unwrap();
            current.callees.extend(result);
            current
                .parameter_owners
                .extend(parameters.map(|(index, _)| *index));
        }
    }

    pub(in crate::types::private_inference) fn is_pending(
        &self,
        signature: &FunctionSignature,
    ) -> bool {
        signature.return_type == Type::Unknown
            && self.omitted.contains_key(&signature_key(signature))
    }

    pub(in crate::types::private_inference) fn has_pending_parameters(
        &self,
        signature: &FunctionSignature,
    ) -> bool {
        // Unknown from an explicit invalid annotation is not an inference slot.
        !self.omitted_parameters.is_empty()
            && self
                .omitted_parameters
                .get(&signature_key(signature))
                .is_some_and(|(_, omitted)| omitted.needs_inference(signature))
    }

    pub(in crate::types::private_inference) fn wait_for_dividend(&self) {
        self.current.lock().unwrap().waits.dividend = true;
    }

    pub(in crate::types::private_inference) fn wait_for_parameters(&self) {
        self.current.lock().unwrap().waits.parameters = true;
    }

    #[cfg(test)]
    pub(super) fn assert_no_pending_reads(&self) {
        let current = self.current.lock().unwrap();
        assert!(current.callees.is_empty() && current.parameter_owners.is_empty());
        assert!(!current.waits.dividend && !current.waits.parameters);
    }

    pub(super) fn has_inferred_slots(&self, key: &FunctionKey) -> bool {
        self.omitted.contains_key(key) || self.omitted_parameters.contains_key(key)
    }

    pub(super) fn covers(
        &self,
        key: &FunctionKey,
        reader: usize,
        dependents: &BTreeMap<usize, BTreeSet<usize>>,
        parameter_dependents: &BTreeMap<usize, BTreeSet<usize>>,
    ) -> bool {
        let has_reader = |edges: &BTreeMap<usize, BTreeSet<usize>>, owner| {
            edges
                .get(owner)
                .is_some_and(|readers| readers.contains(&reader))
        };
        self.omitted
            .get(key)
            .is_none_or(|owner| has_reader(dependents, owner))
            && self
                .omitted_parameters
                .get(key)
                .is_none_or(|(owner, _)| has_reader(parameter_dependents, owner))
    }

    pub(super) fn finish(
        &self,
        caller: usize,
        dependents: &mut BTreeMap<usize, BTreeSet<usize>>,
        parameter_dependents: &mut BTreeMap<usize, BTreeSet<usize>>,
    ) -> BodyReturnWaits {
        let current = std::mem::take(&mut *self.current.lock().unwrap());
        // Retain reads that may still justify an earlier partial result.
        // Replay can temporarily hide a formerly visible read. Keep observed
        // edges so that withholding one result cannot sever its invalidation path.
        for callee in current.callees {
            dependents.entry(callee).or_default().insert(caller);
        }
        for owner in current.parameter_owners {
            parameter_dependents
                .entry(owner)
                .or_default()
                .insert(caller);
        }
        current.waits
    }
}
