use super::*;

pub(super) struct TrialCallSiteSchedule {
    pub(super) lexical: BTreeSet<usize>,
    readers: BTreeMap<usize, BTreeSet<usize>>,
    writes: Vec<BTreeSet<FunctionKey>>,
}

impl TrialCallSiteSchedule {
    pub(super) fn wake(&self, changed: BTreeSet<usize>, slots: &PrivateSlotMap) -> BTreeSet<usize> {
        if slots.is_empty() {
            return BTreeSet::new();
        }
        let mut ready = changed
            .into_iter()
            .flat_map(|index| self.readers.get(&index).into_iter().flatten().copied())
            .collect::<BTreeSet<_>>();
        ready.retain(|&reader| {
            self.writes[reader]
                .iter()
                .any(|key| slots.contains_key(key))
        });
        ready
    }
}

impl CallSitePass<'_> {
    // Advancing a return inside a sweep can make a later argument concrete
    // sooner. Keep the round order wherever that could change which of two
    // independent constraints wins. A lexical region can advance when all
    // of its writable slots have only one source, outside their own body.
    pub(super) fn trial_schedule(
        &self,
        slots: &PrivateSlotMap,
        functions: &[FunctionSignature],
    ) -> TrialCallSiteSchedule {
        let mut index = TrialContributorIndex::new(self.contributors.len());
        for (reader, function) in self.contributors.iter().enumerate() {
            #[cfg(test)]
            private_inference_counters::record_trial_call_site_index_scan();
            self.index_trial_contributor(reader, function, slots, &mut index);
        }
        let lexical = self.lexical_trial_contributors(slots, functions, &index);
        TrialCallSiteSchedule {
            lexical,
            readers: index.readers,
            writes: index.writes,
        }
    }

    fn index_trial_contributor(
        &self,
        reader: usize,
        function: &Function,
        slots: &PrivateSlotMap,
        index: &mut TrialContributorIndex,
    ) {
        let mut counts =
            self.trial_reference_write_counts(function, slots, reader, &mut index.readers);
        for (key, count) in &counts {
            *index.write_counts.entry(key.clone()).or_default() += count;
        }
        if let Some(key) = function_key(function) {
            self.index_trial_read(&mut index.readers, reader, &key);
            if slots.contains_key(&key) {
                // A body can constrain its own parameters without an external reference.
                counts.entry(key).or_default();
            }
        }
        index.writes.push(counts.into_keys().collect());
    }

    fn index_trial_read(
        &self,
        readers: &mut BTreeMap<usize, BTreeSet<usize>>,
        reader: usize,
        key: &FunctionKey,
    ) -> bool {
        let Some(&owner) = self.indices.get(key) else {
            return false;
        };
        readers.entry(owner).or_default().insert(reader);
        true
    }

    fn trial_reference_write_counts(
        &self,
        function: &Function,
        slots: &PrivateSlotMap,
        reader: usize,
        readers: &mut BTreeMap<usize, BTreeSet<usize>>,
    ) -> BTreeMap<FunctionKey, usize> {
        let mut bare = BTreeMap::<_, usize>::new();
        let mut resolved = BTreeMap::<_, usize>::new();
        let mut count_reference = |counts: &mut BTreeMap<FunctionKey, usize>, key| {
            if self.index_trial_read(readers, reader, &key) && slots.contains_key(&key) {
                *counts.entry(key).or_default() += 1;
            }
        };
        visit_bare_names_in_body(&function.body, &mut |name| {
            let key = (
                function.package_name.clone(),
                function.module_name.clone(),
                name.to_owned(),
            );
            count_reference(&mut bare, key);
        });
        let _ = visit_private_function_references(function, &self.function_by_path, &mut |key| {
            count_reference(&mut resolved, key);
            std::ops::ControlFlow::Continue(())
        });
        // The walks can report the same reference. Use the larger count,
        // while still allowing resolved aliases to rule out exclusivity.
        for (key, count) in resolved {
            let raw = bare.entry(key).or_default();
            *raw = (*raw).max(count);
        }
        bare
    }

    fn lexical_trial_contributors(
        &self,
        slots: &PrivateSlotMap,
        functions: &[FunctionSignature],
        index: &TrialContributorIndex,
    ) -> BTreeSet<usize> {
        let exclusive = slots
            .keys()
            .filter(|key| {
                index.write_counts.get(*key) == Some(&1)
                    && functions[self.indices[*key]].return_type == Type::Unknown
                    && self.function_by_path.get(*key).is_some_and(|function| {
                        function.return_type.is_none() && context_free_body(&function.body)
                    })
            })
            .collect::<BTreeSet<_>>();
        self.contributors
            .iter()
            .zip(&index.writes)
            .enumerate()
            .filter_map(|(index, (function, writes))| {
                let can_write_own_slots =
                    function_key(function).is_some_and(|key| slots.contains_key(&key));
                (!can_write_own_slots
                    && !writes.is_empty()
                    && writes.iter().all(|key| exclusive.contains(key)))
                .then_some(index)
            })
            .collect()
    }
}

struct TrialContributorIndex {
    readers: BTreeMap<usize, BTreeSet<usize>>,
    writes: Vec<BTreeSet<FunctionKey>>,
    write_counts: BTreeMap<FunctionKey, usize>,
}

impl TrialContributorIndex {
    fn new(contributors: usize) -> Self {
        Self {
            readers: BTreeMap::new(),
            writes: Vec::with_capacity(contributors),
            write_counts: BTreeMap::new(),
        }
    }
}

// The body starts without a return expectation. These forms do not create
// one for a parameter use (unlike calls, annotations, guards and patterns).
// This is only a scheduling criterion: the body checker derives the type.
fn context_free_body(body: &[BodyLine]) -> bool {
    body.iter().all(|line| match &line.kind {
        BodyLineKind::Let {
            annotation: None,
            expr,
            ..
        }
        | BodyLineKind::Expr { expr } => context_free_expr(expr),
        _ => false,
    })
}

fn context_free_expr(expr: &Expr) -> bool {
    match &expr.kind {
        ExprKind::Begin { body, .. } | ExprKind::BranchBody { body, .. } => context_free_body(body),
        ExprKind::NamePath { .. }
        | ExprKind::StringLiteral(_)
        | ExprKind::IntLiteral(_)
        | ExprKind::FloatLiteral { .. }
        | ExprKind::BoolLiteral(_)
        | ExprKind::Unit => true,
        ExprKind::Binary { .. }
        | ExprKind::Prefix { .. }
        | ExprKind::FieldAccess { .. }
        | ExprKind::List(_)
        | ExprKind::Dict(_)
        | ExprKind::Record(_) => expr
            .try_for_each_child(&mut |child| {
                if context_free_expr(child) {
                    std::ops::ControlFlow::Continue(())
                } else {
                    std::ops::ControlFlow::Break(())
                }
            })
            .is_continue(),
        _ => false,
    }
}

fn visit_bare_names_in_body(body: &[BodyLine], visit: &mut impl FnMut(&str)) {
    let mut pending = Vec::new();
    for line in body {
        match &line.kind {
            BodyLineKind::Let { expr, .. } | BodyLineKind::Expr { expr } => pending.push(expr),
            BodyLineKind::Defer { body, .. } => visit_bare_names_in_body(body, visit),
        }
    }
    while let Some(expr) = pending.pop() {
        if let ExprKind::NamePath { segments, .. } = &expr.kind
            && let [name] = segments.as_slice()
        {
            visit(name);
        }
        expr.for_each_child(&mut |child| pending.push(child));
    }
}
