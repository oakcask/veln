use super::*;

impl FunctionChecker<'_> {
    pub(in crate::analysis::body) fn retain_expression_type(
        &mut self,
        expr: &Expr,
        ty: &Type,
        diagnostics_before: usize,
        rejected_before: usize,
    ) {
        if self.diagnostics.len() != diagnostics_before
            || self.rejected_call_applications != rejected_before
        {
            return;
        }
        let Ok(ty) = crate::semantic_model::GroundType::try_from(ty.clone()) else {
            return;
        };
        let previous = self
            .checked_call_types
            .completed_expressions
            .insert(expr.node_id, ty);
        if !self.binding_inference_transactions.is_empty() {
            self.binding_inference_changes
                .push(BindingInferenceChange::CompletedExpression {
                    node_id: expr.node_id,
                    previous,
                });
        }
    }

    pub(in crate::analysis) fn fresh_transparent_alias_group(
        &mut self,
        feasible_type: Type,
    ) -> Option<usize> {
        if !crate::types::monotype_needs_context(&feasible_type)
            && self
                .environment
                .adts
                .descriptor_for_type_prefer_module(
                    &feasible_type,
                    self.function.module_name.as_deref(),
                )
                .is_none()
        {
            return None;
        }
        let group = self.next_transparent_alias_group;
        self.next_transparent_alias_group += 1;
        self.transparent_alias_groups.push(TransparentAliasGroup {
            feasible_type,
            active_refinements: Vec::new(),
            member_count: 0,
            pending_generic_call: None,
        });
        record_alias_group_created();
        Some(group)
    }

    pub(in crate::analysis) fn push_binding(&mut self, binding: Binding) {
        let mut binding = binding;
        if binding.stable_record_root.is_none() && matches!(binding.ty, Type::Record(_)) {
            binding.stable_record_root = Some(self.next_stable_record_root);
            self.next_stable_record_root += 1;
        }
        self.binding_positions
            .entry(binding.name.clone())
            .or_default()
            .push(self.bindings.len());
        if let Some(group) = binding.transparent_alias_group {
            self.transparent_alias_groups[group].member_count += 1;
            record_alias_member_retained();
        }
        self.bindings.push(binding);
    }

    pub(in crate::analysis) fn truncate_bindings(&mut self, len: usize) {
        for binding in &self.bindings[len..] {
            self.divisor_admission.operand_types.forget_binding(binding);
            if Self::binding_has_recovery(binding) {
                let count = self.recovered_binding_names.get_mut(&binding.name).unwrap();
                *count -= 1;
                if *count == 0 {
                    self.recovered_binding_names.remove(&binding.name);
                }
            }
            let positions = self
                .binding_positions
                .get_mut(&binding.name)
                .expect("binding position entry");
            positions.pop();
            if positions.is_empty() {
                self.binding_positions.remove(&binding.name);
            }
            if let Some(group) = binding.transparent_alias_group {
                self.transparent_alias_groups[group].member_count -= 1;
                record_alias_member_released();
            }
        }
        self.bindings.truncate(len);
        while self
            .transparent_alias_groups
            .last()
            .is_some_and(|group| group.member_count == 0 && group.active_refinements.is_empty())
        {
            self.transparent_alias_groups.pop();
            self.next_transparent_alias_group -= 1;
            record_alias_group_released();
        }
    }

    pub(in crate::analysis) fn visible_binding_index(&self, name: &str) -> Option<usize> {
        self.binding_positions
            .get(name)
            .and_then(|positions| positions.last().copied())
    }

    pub(super) fn alias_group_type(&self, group: usize) -> &Type {
        record_alias_group_lookup();
        self.transparent_alias_groups[group]
            .active_refinements
            .last()
            .unwrap_or(&self.transparent_alias_groups[group].feasible_type)
    }

    pub(in crate::analysis) fn binding_type(&self, index: usize) -> Type {
        record_alias_member_lookup();
        let binding = &self.bindings[index];
        if let Some(place) = binding.stable_place
            && let Some(refinement) = self
                .stable_place_refinements
                .get(&place)
                .and_then(|refinements| refinements.last())
        {
            return transparent_alias_presented_type(&binding.ty, refinement);
        }
        binding.transparent_alias_group.map_or_else(
            || binding.ty.clone(),
            |group| {
                record_alias_group_lookup();
                let alias_group = &self.transparent_alias_groups[group];
                let mut persistent = binding.ty.clone();
                if let Some(dictionary) = crate::types::empty_record_dictionary_context(
                    &persistent,
                    Some(&alias_group.feasible_type),
                ) {
                    persistent = dictionary.clone();
                } else if is_assignable_with_registry(
                    &persistent,
                    &alias_group.feasible_type,
                    &self.environment.adts,
                ) {
                    adt::merge_type_holes(&mut persistent, &alias_group.feasible_type);
                }
                alias_group.active_refinements.last().map_or_else(
                    || persistent.clone(),
                    |refinement| transparent_alias_presented_type(&persistent, refinement),
                )
            },
        )
    }

    pub(in crate::analysis) fn effective_visible_bindings(&self) -> Vec<(usize, Type)> {
        self.bindings
            .iter()
            .enumerate()
            .filter(|(index, binding)| self.visible_binding_index(&binding.name) == Some(*index))
            .map(|(index, _)| (index, self.binding_type(index)))
            .collect()
    }

    pub(in crate::analysis) fn set_binding_type(&mut self, index: usize, ty: Type) {
        if let Some(transaction) = self.binding_inference_transactions.last() {
            if index < transaction.binding_count {
                self.binding_inference_changes
                    .push(BindingInferenceChange::Binding {
                        index,
                        ty: self.bindings[index].ty.clone(),
                    });
            }
            if let Some(group) = self.bindings[index].transparent_alias_group
                && group < transaction.alias_group_count
            {
                self.binding_inference_changes
                    .push(BindingInferenceChange::AliasGroup {
                        index: group,
                        feasible_type: self.transparent_alias_groups[group].feasible_type.clone(),
                    });
            }
        }
        self.bindings[index].ty = ty.clone();
        if let Some(group) = self.bindings[index].transparent_alias_group {
            let feasible_type = &mut self.transparent_alias_groups[group].feasible_type;
            if crate::types::empty_record_dictionary_context(feasible_type, Some(&ty)).is_some() {
                *feasible_type = ty;
            } else if is_assignable_with_registry(&ty, feasible_type, &self.environment.adts) {
                adt::merge_type_holes(feasible_type, &ty);
            }
        }
    }

    pub(in crate::analysis) fn begin_binding_inference_transaction(&mut self) {
        self.binding_inference_transactions
            .push(BindingInferenceTransaction {
                start: self.binding_inference_changes.len(),
                binding_count: self.bindings.len(),
                alias_group_count: self.transparent_alias_groups.len(),
            });
    }

    pub(in crate::analysis) fn commit_binding_inference_transaction(&mut self) {
        let transaction = self
            .binding_inference_transactions
            .pop()
            .expect("binding inference transaction");
        if let Some(parent) = self.binding_inference_transactions.last() {
            let changes = self.binding_inference_changes.split_off(transaction.start);
            self.binding_inference_changes
                .extend(changes.into_iter().filter(|change| match change {
                    BindingInferenceChange::Binding { index, .. } => *index < parent.binding_count,
                    BindingInferenceChange::AliasGroup { index, .. } => {
                        *index < parent.alias_group_count
                    }
                    BindingInferenceChange::PendingGenericCall { group, .. } => {
                        *group < parent.alias_group_count
                    }
                    #[cfg(feature = "typing-oracle")]
                    BindingInferenceChange::SelectedPattern { .. } => true,
                    BindingInferenceChange::CompletedGenericCall { .. }
                    | BindingInferenceChange::CompletedExpression { .. }
                    | BindingInferenceChange::FloatOperator(_)
                    | BindingInferenceChange::EqualityOperand { .. }
                    | BindingInferenceChange::PatternBinding { .. } => true,
                }));
        } else {
            self.binding_inference_changes.clear();
        }
    }

    pub(in crate::analysis) fn rollback_binding_inference_transaction(&mut self) {
        let transaction = self
            .binding_inference_transactions
            .pop()
            .expect("binding inference transaction");
        let changes = self.binding_inference_changes.split_off(transaction.start);
        for change in changes.into_iter().rev() {
            match change {
                BindingInferenceChange::Binding { index, ty } => self.bindings[index].ty = ty,
                BindingInferenceChange::PendingGenericCall { group, pending } => {
                    self.transparent_alias_groups[group].pending_generic_call = Some(pending);
                }
                #[cfg(feature = "typing-oracle")]
                BindingInferenceChange::SelectedPattern { node_id, previous } => {
                    if let Some(previous) = previous {
                        self.checked_call_types
                            .selected_patterns
                            .insert(node_id, previous);
                    } else {
                        self.checked_call_types.selected_patterns.remove(&node_id);
                    }
                }
                BindingInferenceChange::PatternBinding { node_id, previous } => {
                    if let Some(previous) = previous {
                        self.checked_call_types
                            .pattern_bindings
                            .insert(node_id, previous);
                    } else {
                        self.checked_call_types.pattern_bindings.remove(&node_id);
                    }
                }
                BindingInferenceChange::CompletedExpression { node_id, previous } => {
                    if let Some(previous) = previous {
                        self.checked_call_types
                            .completed_expressions
                            .insert(node_id, previous);
                    } else {
                        self.checked_call_types
                            .completed_expressions
                            .remove(&node_id);
                    }
                }
                BindingInferenceChange::FloatOperator(node_id) => {
                    self.checked_call_types.float_operators.remove(&node_id);
                }
                BindingInferenceChange::EqualityOperand { node_id, previous } => {
                    if let Some(previous) = previous {
                        self.checked_call_types
                            .equality_operands
                            .insert(node_id, previous);
                    } else {
                        self.checked_call_types.equality_operands.remove(&node_id);
                    }
                }
                BindingInferenceChange::CompletedGenericCall { callee } => {
                    self.checked_call_types.generic.remove(&callee);
                }
                BindingInferenceChange::AliasGroup {
                    index,
                    feasible_type,
                } => {
                    self.transparent_alias_groups[index].feasible_type = feasible_type;
                }
            }
        }
    }

    pub(in crate::analysis) fn alias_group_match_type(&self, group: usize) -> Type {
        self.alias_group_type(group).clone()
    }

    pub(in crate::analysis) fn push_alias_group_refinement(
        &mut self,
        group: usize,
        refinement: Type,
    ) {
        self.transparent_alias_groups[group]
            .active_refinements
            .push(refinement);
        self.transparent_alias_refinement_frames.push(group);
        record_alias_refinement_retained();
    }

    pub(in crate::analysis) fn alias_refinement_frame_count(&self) -> usize {
        self.transparent_alias_refinement_frames.len()
    }

    pub(in crate::analysis) fn restore_alias_refinement_frames(&mut self, len: usize) {
        while self.transparent_alias_refinement_frames.len() > len {
            let group = self
                .transparent_alias_refinement_frames
                .pop()
                .expect("alias refinement frame");
            self.transparent_alias_groups[group]
                .active_refinements
                .pop()
                .expect("active alias refinement");
            record_alias_refinement_released();
        }
    }

    pub(super) fn push_stable_place_refinement(&mut self, place: usize, refinement: Type) {
        self.stable_place_refinements
            .entry(place)
            .or_default()
            .push(refinement);
        self.stable_place_refinement_frames.push(place);
        record_stable_place_refinement_retained();
    }

    pub(super) fn stable_place_refinement_frame_count(&self) -> usize {
        self.stable_place_refinement_frames.len()
    }

    pub(super) fn restore_stable_place_refinement_frames(&mut self, len: usize) {
        while self.stable_place_refinement_frames.len() > len {
            let place = self
                .stable_place_refinement_frames
                .pop()
                .expect("stable place refinement frame");
            let refinements = self
                .stable_place_refinements
                .get_mut(&place)
                .expect("stable place refinements");
            refinements.pop().expect("active stable place refinement");
            record_stable_place_refinement_released();
            if refinements.is_empty() {
                self.stable_place_refinements.remove(&place);
            }
        }
    }

    pub(super) fn intern_stable_place(&mut self, key: StablePlaceKey) -> usize {
        record_stable_place_key_lookup();
        if let Some(place) = self.stable_place_keys.get(&key) {
            return *place;
        }
        let is_root = matches!(
            key,
            StablePlaceKey::Root(_) | StablePlaceKey::ModuleValue(_)
        );
        let place = self.stable_place_keys.len();
        self.stable_place_origins.push(key.clone());
        self.stable_place_keys.insert(key, place);
        if is_root {
            record_stable_place_root_created();
        } else {
            record_stable_place_key_created();
        }
        place
    }
}

pub(super) fn transparent_alias_presented_type(presentation: &Type, fact: &Type) -> Type {
    let Type::VariantRefinement {
        identity: fact_identity,
        args: fact_args,
        variants: fact_variants,
        ..
    } = fact
    else {
        return presentation.clone();
    };
    match presentation {
        Type::Named {
            name,
            identity,
            args,
        } if identity == fact_identity && args == fact_args => {
            Type::resolved_variant_refinement_shared(
                name.clone(),
                identity.clone(),
                args.to_vec(),
                std::sync::Arc::clone(fact_variants),
            )
        }
        Type::VariantRefinement {
            name,
            identity,
            args,
            variants,
            ..
        } if identity == fact_identity && args == fact_args => {
            if variants.len() <= fact_variants.len() {
                return presentation.clone();
            }
            Type::resolved_variant_refinement_shared(
                name.clone(),
                identity.clone(),
                args.to_vec(),
                std::sync::Arc::clone(fact_variants),
            )
        }
        _ => presentation.clone(),
    }
}
