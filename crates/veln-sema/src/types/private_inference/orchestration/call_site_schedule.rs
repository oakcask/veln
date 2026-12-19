use super::*;

pub(super) struct TrialCallSiteSchedule {
    readers: BTreeMap<usize, BTreeSet<usize>>,
    targets: BTreeMap<usize, TrialTarget>,
    initial_writes: TrialWriteFrontier,
}

struct TrialWriter {
    contributor: usize,
    blocks_lexical: bool,
}

#[derive(Default)]
struct TrialTarget {
    writers: Vec<TrialWriter>,
    guarded_module: Option<usize>,
}

#[derive(Clone, Default)]
struct TrialContributorWrites {
    open: usize,
    blockers: usize,
    module: usize,
    initially_lexical: bool,
}

#[derive(Clone)]
pub(super) struct TrialWriteFrontier {
    contributors: Vec<TrialContributorWrites>,
    guarded_targets: Vec<usize>,
}

impl TrialWriteFrontier {
    pub(super) fn is_lexical(&self, contributor: usize) -> bool {
        let writes = &self.contributors[contributor];
        // Preserve the original lexical path. A *new* promotion could also
        // accelerate this body's inferred return, then feed competing writes
        // in another body. Inferred private signatures are module-local, so
        // conservatively keep the round order until its module is clear.
        writes.open != 0
            && writes.blockers == 0
            && (writes.initially_lexical || self.guarded_targets[writes.module] == 0)
    }
}

impl TrialCallSiteSchedule {
    fn record_writer(
        &mut self,
        owner: usize,
        contributor: usize,
        is_exclusive: bool,
        is_self_write: bool,
        initial: &mut TrialContributorWrites,
    ) {
        #[cfg(test)]
        private_inference_counters::record_trial_call_site_schedule_edge();
        let target = self.targets.entry(owner).or_default();
        if !is_exclusive && target.guarded_module.is_none() {
            target.guarded_module = Some(initial.module);
            self.initial_writes.guarded_targets[initial.module] += 1;
        }
        let blocks_lexical = is_self_write || target.guarded_module.is_some();
        initial.open += 1;
        initial.blockers += usize::from(blocks_lexical);
        target.writers.push(TrialWriter {
            contributor,
            blocks_lexical,
        });
    }

    pub(super) fn begin_trial(&self) -> TrialWriteFrontier {
        self.initial_writes.clone()
    }

    // Retire writes only at a sweep boundary. Readers stay indexed: a
    // settled parameter can be followed by a result becoming available.
    pub(super) fn retire(&self, settled: Vec<usize>, writes: &mut TrialWriteFrontier) {
        for owner in settled {
            let target = &self.targets[&owner];
            if let Some(module) = target.guarded_module {
                writes.guarded_targets[module] -= 1;
            }
            for writer in &target.writers {
                #[cfg(test)]
                private_inference_counters::record_trial_call_site_schedule_edge();
                let current = &mut writes.contributors[writer.contributor];
                current.open -= 1;
                current.blockers -= usize::from(writer.blocks_lexical);
            }
        }
    }

    pub(super) fn wake(
        &self,
        changed: BTreeSet<usize>,
        writes: &TrialWriteFrontier,
    ) -> BTreeSet<usize> {
        changed
            .into_iter()
            .flat_map(|index| self.readers.get(&index).into_iter().flatten().copied())
            .filter(|&reader| {
                #[cfg(test)]
                private_inference_counters::record_trial_call_site_schedule_edge();
                writes.contributors[reader].open != 0
            })
            .collect()
    }
}

impl CallSitePass<'_> {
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
        let exclusive = self.exclusive_trial_targets(slots, functions, &index);
        let mut schedule = TrialCallSiteSchedule {
            readers: index.readers,
            targets: BTreeMap::new(),
            initial_writes: TrialWriteFrontier {
                contributors: Vec::with_capacity(self.contributors.len()),
                guarded_targets: Vec::new(),
            },
        };
        let mut modules = BTreeMap::new();
        for (contributor, keys) in index.writes.into_iter().enumerate() {
            let function = self.contributors[contributor];
            let own_key = function_key(function);
            let module = *modules
                .entry((
                    function.package_name.as_deref(),
                    function.module_name.as_deref(),
                ))
                .or_insert_with(|| {
                    let index = schedule.initial_writes.guarded_targets.len();
                    schedule.initial_writes.guarded_targets.push(0);
                    index
                });
            let mut initial = TrialContributorWrites {
                module,
                ..Default::default()
            };
            for key in keys {
                schedule.record_writer(
                    self.indices[&key],
                    contributor,
                    exclusive.contains(&key),
                    own_key.as_ref() == Some(&key),
                    &mut initial,
                );
            }
            initial.initially_lexical = initial.open != 0 && initial.blockers == 0;
            schedule.initial_writes.contributors.push(initial);
        }
        schedule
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

    // Count references across all contributors, not just writers in the
    // candidate's body. An early signature update must not feed a competing
    // write in another body. The target's own context-free body, checked
    // without a return expectation, cannot supply a second parameter source.
    fn exclusive_trial_targets<'a>(
        &self,
        slots: &'a PrivateSlotMap,
        functions: &[FunctionSignature],
        index: &TrialContributorIndex,
    ) -> BTreeSet<&'a FunctionKey> {
        slots
            .keys()
            .filter(|key| {
                index.write_counts.get(*key) == Some(&1)
                    && functions[self.indices[*key]].return_type == Type::Unknown
                    && self.function_by_path.get(*key).is_some_and(|function| {
                        function.return_type.is_none() && context_free_body(&function.body)
                    })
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
