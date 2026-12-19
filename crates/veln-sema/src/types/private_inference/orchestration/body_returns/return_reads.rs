use std::collections::{BTreeMap, BTreeSet};
use std::sync::{Arc, Mutex};

use super::{FunctionKey, FunctionSignature, Type, Visibility, signature_key};

// Only the body-return pass records reads. Use the resolved terminal, so a
// shadowing binding is not a dependency and an admitted alias does not hide one.
#[derive(Clone)]
pub(in crate::types::private_inference) struct BodyReturnReads {
    omitted: Arc<BTreeMap<FunctionKey, usize>>,
    current: Arc<Mutex<ReturnReads>>,
}

#[derive(Default)]
struct ReturnReads {
    callees: BTreeSet<usize>,
    awaiting_dividend: bool,
}

impl BodyReturnReads {
    pub(super) fn new(omitted: BTreeMap<FunctionKey, usize>) -> Self {
        Self {
            omitted: Arc::new(omitted),
            current: Arc::default(),
        }
    }

    pub(super) fn omitted(&self) -> &BTreeMap<FunctionKey, usize> {
        &self.omitted
    }

    pub(in crate::types::private_inference) fn record(&self, signature: &FunctionSignature) {
        if signature.visibility == Visibility::Private
            && let Some(index) = self.omitted.get(&signature_key(signature))
        {
            self.current.lock().unwrap().callees.insert(*index);
        }
    }

    pub(in crate::types::private_inference) fn is_pending(
        &self,
        signature: &FunctionSignature,
    ) -> bool {
        signature.return_type == Type::Unknown
            && self.omitted.contains_key(&signature_key(signature))
    }

    pub(in crate::types::private_inference) fn wait_for_dividend(&self) {
        self.current.lock().unwrap().awaiting_dividend = true;
    }

    pub(super) fn finish(
        &self,
        caller: usize,
        dependents: &mut BTreeMap<usize, BTreeSet<usize>>,
    ) -> bool {
        let current = std::mem::take(&mut *self.current.lock().unwrap());
        // Retain reads that may still justify an earlier partial result.
        // Replay can temporarily hide a formerly visible read. Keep observed
        // edges so that withholding one result cannot sever its invalidation path.
        for callee in current.callees {
            dependents.entry(callee).or_default().insert(caller);
        }
        current.awaiting_dividend
    }
}
