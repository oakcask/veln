use super::*;

type ScopeKey = (Option<usize>, (usize, Vec<String>), Type);

// Refinement is a scoped read fact, not monotype completion. Intern paths and
// share one fact per place; never rewrite every binding in an alias class.
#[derive(Default)]
pub(in crate::types::private_inference) struct MatchRefinements {
    names: BTreeMap<String, Vec<usize>>,
    places: Vec<usize>,
    fields: BTreeMap<(usize, String), usize>,
    next_place: usize,
    origins: Vec<PlaceOrigin>,
    last_field_place: Option<(veln_ast::NodeId, usize)>,
    active: BTreeMap<usize, Vec<Type>>,
    frames: Vec<(usize, usize)>,
    scopes: std::collections::HashMap<ScopeKey, usize>,
}

enum PlaceOrigin {
    Binding(usize),
    Field(usize, String),
}

impl MatchRefinements {
    pub(in crate::types::private_inference) fn from_bindings(bindings: &[Binding]) -> Self {
        let mut result = Self::default();
        let mut aliases = BTreeMap::new();
        let mut stable_places = BTreeMap::new();
        let mut record_roots = BTreeMap::new();
        for binding in bindings {
            result.push(binding);
            let index = result.places.len() - 1;
            if let Some(group) = binding.transparent_alias_group {
                result.places[index] = *aliases.entry(group).or_insert(result.places[index]);
            }
            if let Some(root) = binding.stable_record_root {
                result.places[index] = *record_roots.entry(root).or_insert(result.places[index]);
            }
            if let Some(place) = binding.stable_place {
                result.places[index] = *stable_places.entry(place).or_insert(result.places[index]);
            }
            // A captured alias may have a wider written presentation than
            // another captured member. Keep the feasible root when available.
            let place = result.places[index];
            if let PlaceOrigin::Binding(root) = result.origins[place]
                && crate::type_relations::is_assignable(&bindings[root].ty, &binding.ty)
            {
                result.origins[place] = PlaceOrigin::Binding(index);
            }
        }
        result
    }

    pub(in crate::types::private_inference) fn push(&mut self, binding: &Binding) {
        let index = self.places.len();
        self.names
            .entry(binding.name.clone())
            .or_default()
            .push(index);
        self.places.push(self.next_place);
        self.origins.push(PlaceOrigin::Binding(index));
        self.next_place += 1;
    }

    pub(in crate::types::private_inference) fn truncate(
        &mut self,
        bindings: &[Binding],
        len: usize,
    ) {
        for binding in bindings[len..].iter().rev() {
            let positions = self
                .names
                .get_mut(&binding.name)
                .expect("private binding name");
            positions.pop();
            if positions.is_empty() {
                self.names.remove(&binding.name);
            }
        }
        self.places.truncate(len);
    }

    pub(in crate::types::private_inference) fn visible_index(&self, name: &str) -> Option<usize> {
        self.names.get(name)?.last().copied()
    }

    pub(in crate::types::private_inference) fn binding_place(&self, index: usize) -> usize {
        self.places[index]
    }

    // Physical intern IDs change when a retry recreates scoped locals. Cache
    // identity follows the lexical root and path instead of allocation order.
    pub(in crate::types::private_inference) fn binding_key(
        &self,
        index: usize,
    ) -> (usize, Vec<String>) {
        self.place_key(self.binding_place(index))
    }

    fn place_key(&self, mut place: usize) -> (usize, Vec<String>) {
        let mut fields = Vec::new();
        loop {
            match &self.origins[place] {
                PlaceOrigin::Binding(index) => {
                    fields.reverse();
                    return (*index, fields);
                }
                PlaceOrigin::Field(parent, field) => {
                    fields.push(field.clone());
                    place = *parent;
                }
            }
        }
    }

    pub(in crate::types::private_inference) fn link(&mut self, index: usize, place: usize) {
        self.places[index] = place;
    }

    pub(in crate::types::private_inference) fn stable_place(
        &mut self,
        expr: &Expr,
    ) -> Option<usize> {
        let mut current = expr;
        let mut fields = Vec::new();
        while let ExprKind::FieldAccess { base, field, .. } = &current.kind {
            fields.push(field);
            current = base;
        }
        let ExprKind::NamePath { segments, .. } = &current.kind else {
            return None;
        };
        let [name] = segments.as_slice() else {
            return None;
        };
        let mut place = self.binding_place(self.visible_index(name)?);
        for field in fields.into_iter().rev() {
            place = self.field_place(place, field);
        }
        Some(place)
    }

    fn field_place(&mut self, base: usize, field: &str) -> usize {
        *self
            .fields
            .entry((base, field.to_string()))
            .or_insert_with(|| {
                let id = self.next_place;
                self.next_place += 1;
                self.origins
                    .push(PlaceOrigin::Field(base, field.to_string()));
                id
            })
    }

    // The base has just been inferred. Reuse its discovered place rather than
    // walking every prefix of a deep field path back to the lexical root.
    pub(in crate::types::private_inference) fn inferred_field_refinement(
        &mut self,
        expr: &Expr,
        base: &Expr,
        field: &str,
    ) -> Option<&Type> {
        if self.frames.is_empty() {
            return None;
        }
        let parent = self
            .last_field_place
            .filter(|(node, _)| *node == base.node_id)
            .map(|(_, place)| place)
            .or_else(|| {
                let ExprKind::NamePath { segments, .. } = &base.kind else {
                    return None;
                };
                let [name] = segments.as_slice() else {
                    return None;
                };
                Some(self.binding_place(self.visible_index(name)?))
            })?;
        let place = self.field_place(parent, field);
        self.last_field_place = Some((expr.node_id, place));
        self.for_place(place)
    }

    pub(in crate::types::private_inference) fn feasible_type<'a>(
        &self,
        place: usize,
        bindings: &'a [Binding],
    ) -> Option<&'a Type> {
        match &self.origins[place] {
            PlaceOrigin::Binding(index) => Some(&bindings[*index].ty),
            PlaceOrigin::Field(parent, field) => {
                self.feasible_type(*parent, bindings)?.record_field(field)
            }
        }
    }

    pub(in crate::types::private_inference) fn for_binding(&self, index: usize) -> Option<&Type> {
        self.for_place(self.binding_place(index))
    }

    fn for_place(&self, place: usize) -> Option<&Type> {
        self.active.get(&place)?.last()
    }

    pub(in crate::types::private_inference) fn for_expr(&mut self, expr: &Expr) -> Option<&Type> {
        if self.frames.is_empty() {
            return None;
        }
        let place = self.stable_place(expr)?;
        self.for_place(place)
    }

    pub(in crate::types::private_inference) fn push_refinement(&mut self, place: usize, ty: Type) {
        let key = (self.scope(), self.place_key(place), ty.clone());
        let next = self.scopes.len();
        let scope = *self.scopes.entry(key).or_insert(next);
        self.active.entry(place).or_default().push(ty);
        self.frames.push((place, scope));
    }

    pub(in crate::types::private_inference) fn frame_count(&self) -> usize {
        self.frames.len()
    }

    pub(in crate::types::private_inference) fn scope(&self) -> Option<usize> {
        self.frames.last().map(|(_, id)| *id)
    }

    pub(in crate::types::private_inference) fn restore(&mut self, count: usize) {
        while self.frames.len() > count {
            let (place, _) = self.frames.pop().expect("private match refinement frame");
            let facts = self
                .active
                .get_mut(&place)
                .expect("private match refinement");
            facts.pop();
            if facts.is_empty() {
                self.active.remove(&place);
            }
        }
    }
}
