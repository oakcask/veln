use super::*;

impl<'a> FunctionChecker<'a> {
    pub(super) fn stable_match_alias_group(&self, scrutinee: &Expr) -> Option<usize> {
        let ExprKind::NamePath { segments, .. } = &scrutinee.kind else {
            return None;
        };
        let [binding_name] = segments.as_slice() else {
            return None;
        };
        self.visible_binding_index(binding_name)
            .and_then(|index| self.bindings[index].transparent_alias_group)
    }

    pub(super) fn stable_match_place(&mut self, scrutinee: &Expr) -> Option<StableMatchPlace> {
        if let ExprKind::NamePath { segments, .. } = &scrutinee.kind {
            if let [name] = segments.as_slice() {
                let index = self.visible_binding_index(name)?;
                if let Some(place) = self.bindings[index].stable_place {
                    return Some(StableMatchPlace::StablePlace(place));
                }
                return self.bindings[index]
                    .transparent_alias_group
                    .map(StableMatchPlace::AliasGroup);
            }
            return self
                .qualified_module_value_stable_place(segments)
                .map(StableMatchPlace::StablePlace);
        }
        self.stable_field_place(scrutinee)
            .map(StableMatchPlace::StablePlace)
    }

    pub(in crate::analysis::body) fn qualified_module_value_stable_place(
        &mut self,
        segments: &[String],
    ) -> Option<usize> {
        if segments.len() < 2 {
            return None;
        }
        let value = match self.environment.module_value_path_in_owner(
            segments,
            self.function.module_name.as_deref(),
            self.function.package_name.as_deref(),
        ) {
            crate::types::ModuleValueLookup::Available(value) => value,
            crate::types::ModuleValueLookup::Recovery(_)
            | crate::types::ModuleValueLookup::Unavailable
            | crate::types::ModuleValueLookup::Ambiguous
            | crate::types::ModuleValueLookup::Missing => return None,
        };
        let place = self.intern_stable_place(StablePlaceKey::ModuleValue(value.identity()));
        self.stable_place_feasible_types
            .entry(place)
            .or_insert_with(|| {
                StablePlaceFeasibleType::Root(clone_stable_place_feasible_type(value.ty()))
            });
        Some(place)
    }

    pub(in crate::analysis::body) fn qualified_module_value_stable_refinement(
        &self,
        segments: &[String],
    ) -> Option<&Type> {
        let identity = self.qualified_module_value_identity(segments)?;
        record_stable_place_key_lookup();
        let place = self
            .stable_place_keys
            .get(&StablePlaceKey::ModuleValue(identity))?;
        self.stable_place_refinement(*place)
    }

    pub(in crate::analysis::body) fn qualified_module_value_identity(
        &self,
        segments: &[String],
    ) -> Option<crate::types::ModuleValueIdentity> {
        if segments.len() < 2 {
            return None;
        }
        match self.environment.module_value_path_in_owner(
            segments,
            self.function.module_name.as_deref(),
            self.function.package_name.as_deref(),
        ) {
            crate::types::ModuleValueLookup::Available(value) => Some(value.identity()),
            crate::types::ModuleValueLookup::Recovery(_)
            | crate::types::ModuleValueLookup::Unavailable
            | crate::types::ModuleValueLookup::Ambiguous
            | crate::types::ModuleValueLookup::Missing => None,
        }
    }

    pub(in crate::analysis::body) fn stable_field_place(&mut self, expr: &Expr) -> Option<usize> {
        let mut fields = Vec::new();
        let mut current = expr;
        while let ExprKind::FieldAccess { base, field, .. } = &current.kind {
            fields.push(field.as_str());
            current = base;
        }
        let ExprKind::NamePath { segments, .. } = &current.kind else {
            return None;
        };
        if fields.is_empty() {
            return None;
        }
        let mut place = match segments.as_slice() {
            [root_name] => {
                let index = self.visible_binding_index(root_name)?;
                if let Some(place) = self.bindings[index].stable_place {
                    place
                } else {
                    let root = self.bindings[index].stable_record_root?;
                    self.intern_stable_place(StablePlaceKey::Root(root))
                }
            }
            _ => self.qualified_module_value_stable_place(segments)?,
        };
        for field in fields.into_iter().rev() {
            place = self.intern_stable_field_place(place, field);
        }
        Some(place)
    }

    pub(in crate::analysis::body) fn active_stable_place_refinements(&self) -> bool {
        !self.stable_place_refinements.is_empty()
    }

    pub(in crate::analysis::body) fn inferred_stable_field_place(
        &mut self,
        expr: &Expr,
        base: &Expr,
        field: &str,
    ) -> Option<usize> {
        let parent = self
            .last_inferred_stable_place
            .filter(|(node_id, _)| *node_id == base.node_id)
            .map(|(_, place)| place)
            .or_else(|| {
                let ExprKind::NamePath { segments, .. } = &base.kind else {
                    return None;
                };
                match segments.as_slice() {
                    [root_name] => {
                        let index = self.visible_binding_index(root_name)?;
                        if let Some(place) = self.bindings[index].stable_place {
                            Some(place)
                        } else {
                            let root = self.bindings[index].stable_record_root?;
                            Some(self.intern_stable_place(StablePlaceKey::Root(root)))
                        }
                    }
                    _ => self.qualified_module_value_stable_place(segments),
                }
            })?;
        let place = self.intern_stable_field_place(parent, field);
        self.last_inferred_stable_place = Some((expr.node_id, place));
        Some(place)
    }

    pub(super) fn intern_stable_field_place(&mut self, base: usize, field: &str) -> usize {
        record_stable_place_segment_discovered();
        let has_feasible_base = self.stable_place_feasible_types.contains_key(&base);
        let place = self.intern_stable_place(StablePlaceKey::Field {
            base,
            field: field.to_string(),
        });
        if has_feasible_base {
            self.stable_place_feasible_types
                .entry(place)
                .or_insert_with(|| StablePlaceFeasibleType::Field {
                    base,
                    field: field.to_string(),
                });
        }
        place
    }

    pub(in crate::analysis::body) fn stable_place_feasible_type(
        &self,
        place: usize,
    ) -> Option<&Type> {
        match self.stable_place_feasible_types.get(&place)? {
            StablePlaceFeasibleType::Root(ty) => Some(ty),
            StablePlaceFeasibleType::Field { base, field } => self
                .stable_place_feasible_type(*base)
                .and_then(|base_type| base_type.record_field(field)),
        }
    }

    pub(in crate::analysis::body) fn stable_place_refinement(&self, place: usize) -> Option<&Type> {
        self.stable_place_refinements
            .get(&place)
            .and_then(|refinements| refinements.last())
    }

    pub(super) fn stable_place_match_type(&self, place: usize, inferred: Type) -> Type {
        if self.stable_place_refinement(place).is_some() {
            return inferred;
        }
        self.stable_place_feasible_type(place)
            .cloned()
            .unwrap_or(inferred)
    }
}
