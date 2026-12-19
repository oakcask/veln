use super::*;
use std::sync::Arc;

pub(in crate::types::private_inference) struct SignatureSnapshot {
    pub(in crate::types::private_inference) signatures: FunctionSignatureMap,
    pub(in crate::types::private_inference) returns: FunctionReturnMap,
    aliases: BTreeMap<FunctionKey, Vec<FunctionKey>>,
    dirty: BTreeSet<usize>,
    pub(in crate::types::private_inference) buffered_defers: Option<BufferedDefers>,
}

impl SignatureSnapshot {
    pub(super) fn new(
        module: &SurfaceModule,
        functions: &[FunctionSignature],
        explicit_calls: &Arc<crate::call_resolution::generic::ExplicitCallTypes>,
    ) -> Self {
        let signatures = signatures_by_path_with_aliases(module, functions, explicit_calls);
        let mut aliases = BTreeMap::<_, Vec<_>>::new();
        for (key, signature) in signatures.iter() {
            if let Some(terminal) = &signature.alias_declaration {
                aliases
                    .entry(signature_key(terminal))
                    .or_default()
                    .push(key.clone());
            }
        }
        Self {
            signatures,
            returns: returns_by_path(functions),
            aliases,
            dirty: BTreeSet::new(),
            buffered_defers: None,
        }
    }

    pub(super) fn apply_replayed_return(&mut self, index: usize, signature: &FunctionSignature) {
        if signature.return_type != Type::Unknown {
            self.signatures
                .withheld_body_returns
                .remove(&signature_key(signature));
        }
        self.refresh(index, signature);
    }

    pub(super) fn refresh(&mut self, index: usize, signature: &FunctionSignature) {
        let key = signature_key(signature);
        self.returns
            .insert(key.clone(), signature.return_type.clone());
        if let Some(keys) = self.aliases.get(&key) {
            let terminal = Arc::new(signature.clone());
            for key in keys {
                let alias = self.signatures.get_mut(key).unwrap();
                alias.alias_declaration = Some(terminal.clone());
                alias.params = signature.params.clone();
                alias.variadic = signature.variadic.clone();
                alias.return_type = signature.return_type.clone();
                alias.refused_divisor_return = signature.refused_divisor_return;
            }
        }
        self.signatures.insert(key, signature.clone());
        self.dirty.insert(index);
        if let Some(work) = &mut self.buffered_defers {
            work.wake(index);
        }
    }

    pub(super) fn take_changes(&mut self) -> BTreeSet<usize> {
        std::mem::take(&mut self.dirty)
    }
}
