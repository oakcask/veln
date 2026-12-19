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
        let mut scope = IndexScope {
            locals: BTreeMap::new(),
            outer,
            caller,
            context,
        };
        let mut lines: Vec<Line> = Vec::new();
        let mut reads = Vec::new();
        for (index, line) in body.iter().enumerate() {
            #[cfg(test)]
            private_inference_counters::record_trial_call_site_index_scan();
            let (expr, binding) = scope.isolated_line(line)?;
            let dependencies = scope.dependencies(expr)?;
            if let Some(name) = binding {
                scope.locals.insert(name, index);
            }
            for &input in &dependencies.inputs {
                #[cfg(test)]
                private_inference_counters::record_trial_call_site_schedule_edge();
                lines[input].consumers.push(index);
            }
            lines.push(Line {
                inputs: dependencies.inputs.into_iter().collect(),
                ..Line::default()
            });
            reads.push(dependencies.signatures);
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

// Index only isolated straight-line scopes. Captures, aliases, rebinding,
// annotations and nested scopes need the ordinary lexical walk.
struct IndexScope<'body, 'scope, 'source> {
    locals: BTreeMap<&'body str, usize>,
    outer: &'scope PrivateBindings,
    caller: &'scope FunctionKey,
    context: &'scope PrivateCallSiteConstraintContext<'source>,
}

#[derive(Default)]
struct LineDependencies {
    inputs: BTreeSet<usize>,
    signatures: BTreeSet<usize>,
}

impl<'body> IndexScope<'body, '_, '_> {
    fn isolated_line(&self, line: &'body BodyLine) -> Option<(&'body Expr, Option<&'body str>)> {
        match &line.kind {
            BodyLineKind::Expr { expr } => Some((expr, None)),
            BodyLineKind::Let {
                pattern,
                annotation: None,
                expr,
                ..
            } => {
                let PatternKind::Binding(name) = &pattern.kind else {
                    return None;
                };
                // A single-name initializer can create a callable/monotype alias.
                (valid_value_binding_name(name)
                    && self.unshadowed_name(name)
                    && !matches!(expr.kind, ExprKind::NamePath { .. }))
                .then_some((expr, Some(name)))
            }
            _ => None,
        }
    }

    fn dependencies(&self, expr: &Expr) -> Option<LineDependencies> {
        let mut dependencies = LineDependencies::default();
        let mut pending = vec![expr];
        while let Some(expr) = pending.pop() {
            match &expr.kind {
                ExprKind::NamePath { segments, .. } => {
                    let [name] = segments.as_slice() else {
                        return None;
                    };
                    dependencies.inputs.insert(*self.locals.get(name.as_str())?);
                }
                ExprKind::Call { callee, args } => {
                    dependencies
                        .signatures
                        .insert(self.signature_read(callee, args.len())?);
                    pending.extend(args.iter());
                }
                ExprKind::Prefix { expr, .. } => pending.push(expr),
                ExprKind::Binary { op, left, right } if *op != veln_ast::BinaryOp::PipeGreater => {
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
        Some(dependencies)
    }

    fn unshadowed_name(&self, name: &str) -> bool {
        !self.locals.contains_key(name)
            && self.outer.visible_index(name).is_none()
            && !is_rejected_callsite_binding(name, self.outer)
    }

    // Only a bare call to a monomorphic declaration in the current module
    // has a signature dependency the buffered walk can index here.
    fn signature_read(&self, callee: &Expr, arity: usize) -> Option<usize> {
        let ExprKind::NamePath { segments, .. } = &callee.kind else {
            return None;
        };
        let [name] = segments.as_slice() else {
            return None;
        };
        if !self.unshadowed_name(name) {
            return None;
        }
        let key = (self.caller.0.clone(), self.caller.1.clone(), name.clone());
        let target = self.context.function_by_path.get(&key)?;
        let signature = self.context.snapshot.signatures.get(&key)?;
        if signature.alias_declaration.is_some()
            || target.kind != FunctionKind::Function
            || target.visibility != Visibility::Private
            || !target.type_binders.is_empty()
            || target.effect_binder.is_some()
            || target.params.len() != arity
            || target.params.iter().any(|param| param.is_variadic)
        {
            return None;
        }
        self.context.indices.get(&key).copied()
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
