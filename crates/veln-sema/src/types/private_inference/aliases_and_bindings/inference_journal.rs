use super::*;

impl PrivateBindings {
    pub(crate) fn begin_inference_transaction(&mut self) {
        self.inference_transactions
            .push((self.inference_changes.len(), self.values.len()));
    }

    pub(crate) fn inference_transaction_has_changes(&self) -> bool {
        self.inference_transactions
            .last()
            .is_some_and(|(start, _)| self.inference_changes.len() > *start)
    }

    pub(in super::super) fn inference_change_count(&self) -> usize {
        self.inference_changes.len()
    }

    // Recover only the completed types read by each argument's ordered query.
    // The journal stores the old type at each write, so the first write at
    // or after the argument's start gives its type at that boundary. Retain
    // no full snapshots; the caller checks these arguments in source order.
    pub(in super::super) fn scoped_argument_completions(
        &mut self,
        arguments: &[&Expr],
        before: &[Option<usize>],
    ) -> ScopedArgumentCompletions {
        let (start, _) = *self
            .inference_transactions
            .last()
            .expect("argument transaction");
        let mut edits = BTreeMap::<usize, Vec<(usize, &Type)>>::new();
        for (offset, (index, old)) in self.inference_changes[start..].iter().enumerate() {
            edits.entry(*index).or_default().push((start + offset, old));
        }
        let result = if edits.is_empty() {
            Vec::new()
        } else {
            arguments
                .iter()
                .zip(before)
                .map(|(arg, before)| {
                    let Some(before) = before else {
                        return Vec::new();
                    };
                    referenced_binding_indices([*arg], self)
                        .filter_map(|index| {
                            let writes = edits.get(&index)?;
                            let next = writes.partition_point(|(position, _)| position < before);
                            (next > 0).then(|| {
                                let ty = writes.get(next).map_or(&self[index].ty, |(_, ty)| *ty);
                                (index, ty.clone())
                            })
                        })
                        .collect()
                })
                .collect()
        };
        self.rollback_inference_transaction();
        result
    }

    pub(crate) fn set_inferred_type(&mut self, index: usize, ty: Type) {
        if let Some(group) = self.values[index].transparent_alias_group {
            // Visit only this equivalence class, not all visible bindings.
            for member in 0..self.alias_members[&group].len() {
                let member = self.alias_members[&group][member];
                let mut completed = self.values[member].ty.clone();
                if empty_record_dictionary_context(&completed, Some(&ty)).is_some() {
                    completed = ty.clone();
                } else {
                    adt::merge_type_holes(&mut completed, &ty);
                }
                self.set_single_inferred_type(member, completed);
            }
        } else {
            self.set_single_inferred_type(index, ty);
        }
    }

    fn set_single_inferred_type(&mut self, index: usize, ty: Type) {
        if self.values[index].ty == ty {
            return;
        }
        if self
            .inference_transactions
            .last()
            .is_some_and(|(_, binding_count)| index < *binding_count)
        {
            self.inference_changes
                .push((index, self.values[index].ty.clone()));
        }
        self.numeric_revision += 1;
        self.type_write_revision += 1;
        self.values[index].ty = ty;
    }

    pub(crate) fn commit_inference_transaction(&mut self) {
        let (start, _) = self
            .inference_transactions
            .pop()
            .expect("private binding inference transaction");
        if let Some((_, parent_binding_count)) = self.inference_transactions.last() {
            let changes = self.inference_changes.split_off(start);
            self.inference_changes.extend(
                changes
                    .into_iter()
                    .filter(|(index, _)| index < parent_binding_count),
            );
        } else {
            self.inference_changes.clear();
        }
    }

    pub(crate) fn rollback_inference_transaction(&mut self) {
        let (start, _) = self
            .inference_transactions
            .pop()
            .expect("private binding inference transaction");
        let changes = self.inference_changes.split_off(start);
        if !changes.is_empty() {
            self.numeric_revision += 1;
        }
        for (index, ty) in changes.into_iter().rev() {
            self.type_write_revision += 1;
            self.values[index].ty = ty;
        }
    }
}
