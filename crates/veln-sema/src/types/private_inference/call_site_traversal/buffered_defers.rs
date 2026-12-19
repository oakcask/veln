use super::*;

// A buffered sweep keeps its frozen signature view even when a defer has many
// independent statements. Remember the lines that can read a changed signature,
// then follow local edges in source order within that same sweep. This never
// exposes a write early, including when two lines write the same parameter.
#[derive(Default)]
pub(in crate::types::private_inference) struct BufferedDefers {
    // Contributor indices remain distinct even for duplicate declarations or
    // separately lowered sources with overlapping node IDs.
    keys: BTreeMap<(usize, usize), Option<usize>>,
    blocks: Vec<Option<Block>>,
    readers: BTreeMap<usize, Vec<(usize, usize)>>,
}

struct Block {
    lines: Vec<Line>,
    ready: BTreeSet<usize>,
}

#[derive(Default)]
struct Line {
    inputs: Vec<usize>,
    consumers: Vec<usize>,
    output: Option<Binding>,
}

impl BufferedDefers {
    pub(in crate::types::private_inference) fn wake(&mut self, signature: usize) {
        if let Some(readers) = self.readers.get(&signature) {
            for &(block, line) in readers {
                #[cfg(test)]
                private_inference_counters::record_trial_call_site_schedule_edge();
                if let Some(block) = &mut self.blocks[block] {
                    block.ready.insert(line);
                }
            }
        }
    }

    pub(super) fn collect(
        &mut self,
        key: (usize, usize),
        body: &[BodyLine],
        caller: &FunctionKey,
        type_parameters: &TypeParameterIdentityContext<'_>,
        outer: &PrivateBindings,
        context: &mut PrivateCallSiteConstraintContext<'_>,
    ) -> bool {
        let block = *self.keys.entry(key).or_insert_with(|| {
            let (block, reads) = Block::index(body, caller, outer, context)?;
            let index = self.blocks.len();
            for (line, signatures) in reads.into_iter().enumerate() {
                for signature in signatures {
                    #[cfg(test)]
                    private_inference_counters::record_trial_call_site_schedule_edge();
                    self.readers
                        .entry(signature)
                        .or_default()
                        .push((index, line));
                }
            }
            self.blocks.push(Some(block));
            Some(index)
        });
        let Some(index) = block else { return false };
        let Some(block) = &mut self.blocks[index] else {
            return false;
        };
        if block.collect(body, caller, type_parameters, outer, context) {
            return true;
        }
        self.blocks[index] = None;
        false
    }
}

impl Block {
    fn index(
        body: &[BodyLine],
        caller: &FunctionKey,
        outer: &PrivateBindings,
        context: &PrivateCallSiteConstraintContext<'_>,
    ) -> Option<(Self, Vec<BTreeSet<usize>>)> {
        // Only isolated straight-line scopes: no outer captures, annotations,
        // rebinding, nested scopes, or callable aliases. Calls must resolve by
        // a bare name to a monomorphic declaration in the current module.
        let mut locals = BTreeMap::new();
        let mut lines: Vec<Line> = Vec::new();
        let mut reads = Vec::new();
        for (index, line) in body.iter().enumerate() {
            #[cfg(test)]
            private_inference_counters::record_trial_call_site_index_scan();
            let (expr, binding) = match &line.kind {
                BodyLineKind::Let {
                    pattern,
                    annotation: None,
                    expr,
                    ..
                } => {
                    let PatternKind::Binding(name) = &pattern.kind else {
                        return None;
                    };
                    if !valid_value_binding_name(name)
                        || is_rejected_callsite_binding(name, outer)
                        || outer.visible_index(name).is_some()
                        || locals.contains_key(name.as_str())
                    {
                        return None;
                    }
                    (expr, Some(name.as_str()))
                }
                BodyLineKind::Expr { expr } => (expr, None),
                _ => return None,
            };
            let mut inputs = BTreeSet::new();
            let mut signatures = BTreeSet::new();
            let mut pending = vec![expr];
            while let Some(expr) = pending.pop() {
                match &expr.kind {
                    ExprKind::NamePath { segments, .. } => {
                        let [name] = segments.as_slice() else {
                            return None;
                        };
                        inputs.insert(*locals.get(name.as_str())?);
                    }
                    ExprKind::Call { callee, args } => {
                        let ExprKind::NamePath { segments, .. } = &callee.kind else {
                            return None;
                        };
                        let [name] = segments.as_slice() else {
                            return None;
                        };
                        if locals.contains_key(name.as_str())
                            || outer.visible_index(name).is_some()
                            || is_rejected_callsite_binding(name, outer)
                        {
                            return None;
                        }
                        let key = (caller.0.clone(), caller.1.clone(), name.clone());
                        let target = context.function_by_path.get(&key)?;
                        let signature = context.snapshot.signatures.get(&key)?;
                        if signature.alias_declaration.is_some() {
                            return None;
                        }
                        if target.kind != FunctionKind::Function
                            || target.visibility != Visibility::Private
                            || !target.type_binders.is_empty()
                            || target.effect_binder.is_some()
                            || target.params.len() != args.len()
                            || target.params.iter().any(|param| param.is_variadic)
                        {
                            return None;
                        }
                        signatures.insert(*context.indices.get(&key)?);
                        pending.extend(args.iter());
                    }
                    ExprKind::Prefix { expr, .. } => pending.push(expr),
                    ExprKind::Binary { op, left, right }
                        if *op != veln_ast::BinaryOp::PipeGreater =>
                    {
                        pending.extend([left.as_ref(), right.as_ref()]);
                    }
                    ExprKind::StringLiteral(_)
                    | ExprKind::IntLiteral(_)
                    | ExprKind::FloatLiteral { .. }
                    | ExprKind::BoolLiteral(_)
                    | ExprKind::Unit => {}
                    _ => return None,
                }
            }
            // A single-name initializer can create a callable/monotype alias
            // rather than an isolated local. Leave it to the ordinary walk.
            if let Some(name) = binding {
                if matches!(expr.kind, ExprKind::NamePath { .. }) {
                    return None;
                }
                locals.insert(name, index);
            }
            for &input in &inputs {
                #[cfg(test)]
                private_inference_counters::record_trial_call_site_schedule_edge();
                lines[input].consumers.push(index);
            }
            lines.push(Line {
                inputs: inputs.into_iter().collect(),
                ..Line::default()
            });
            reads.push(signatures);
        }
        Some((
            Self {
                lines,
                ready: (0..body.len()).collect(),
            },
            reads,
        ))
    }

    fn collect(
        &mut self,
        body: &[BodyLine],
        caller: &FunctionKey,
        type_parameters: &TypeParameterIdentityContext<'_>,
        outer: &PrivateBindings,
        context: &mut PrivateCallSiteConstraintContext<'_>,
    ) -> bool {
        context.undo = Some(BTreeMap::new());
        let collected = self.collect_ready(body, caller, type_parameters, outer, context);
        let undo = context.undo.take().unwrap();
        if !collected {
            // A contextual completion can affect later lines even without a
            // lexical output. Undo only this block's writes and replay it in
            // the current sweep with the full shared lexical environment.
            for (index, (signature, was_changed)) in undo {
                context.functions[index] = signature;
                if !was_changed {
                    context.changed.remove(&index);
                }
            }
        }
        collected
    }

    fn collect_ready(
        &mut self,
        body: &[BodyLine],
        caller: &FunctionKey,
        type_parameters: &TypeParameterIdentityContext<'_>,
        outer: &PrivateBindings,
        context: &mut PrivateCallSiteConstraintContext<'_>,
    ) -> bool {
        while let Some(index) = self.ready.pop_first() {
            let line = &self.lines[index];
            let mut bindings = capture_private_bindings([], outer);
            for &input in &line.inputs {
                bindings.push(self.lines[input].output.as_ref().unwrap().clone());
            }
            let count = bindings.len();
            bindings.begin_inference_transaction();
            collect_private_call_site_body_constraints(
                &body[index..=index],
                (index + 1 == body.len()).then_some(&Type::unit()),
                caller.1.as_deref(),
                caller.0.as_deref(),
                Some(caller),
                type_parameters,
                &mut bindings,
                context,
                false,
            );
            if bindings.inference_transaction_has_changes() {
                return false;
            }
            let line = &mut self.lines[index];
            if let Some(binding) = bindings.get(count)
                && line
                    .output
                    .as_ref()
                    .is_none_or(|old| !same_output(old, binding))
            {
                line.output = Some(binding.clone());
                for &consumer in &line.consumers {
                    #[cfg(test)]
                    private_inference_counters::record_trial_call_site_schedule_edge();
                    self.ready.insert(consumer);
                }
            }
        }
        true
    }
}

// The let collector fills only the type and these provenance paths for a
// non-alias single binding. Shared roots also compare canonical whole refusals.
fn same_output(a: &Binding, b: &Binding) -> bool {
    a.ty == b.ty
        && a.private_recovery_only
            .shares_root(&b.private_recovery_only)
        && a.selection_prefix_refusal
            .shares_root(&b.selection_prefix_refusal)
        && match (
            &a.private_selected_constraints,
            &b.private_selected_constraints,
        ) {
            (None, None) => true,
            (Some(a), Some(b)) => a.shares_root(b),
            _ => false,
        }
}
