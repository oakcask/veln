use super::*;
use std::ops::Range;

// Buffered writers must see the same signature snapshot for the whole sweep.
// Index reads in lexical order, including across defer boundaries; only wake
// a statement when its snapshot or one of its visible inputs changes. Opaque
// statements still run in order on each visit, without invalidating the index
// for independently tracked statements.
#[derive(Default)]
pub(in crate::types::private_inference) struct BufferedBodies {
    bodies: BTreeMap<usize, Option<Body>>,
    readers: BTreeMap<usize, Vec<(usize, usize)>>,
}

struct Body {
    parents: Vec<(usize, usize)>,
    lines: Vec<Line>,
    outputs: Vec<Output>,
    ready: BTreeSet<usize>,
    opaque: BTreeSet<usize>,
}

struct Line {
    scope: usize,
    position: usize,
    inputs: Vec<Input>,
    outputs: Range<usize>,
}

#[derive(Default)]
struct Output {
    binding: Option<Binding>,
    consumers: Vec<usize>,
}

// Captures follow lexical order, with parameters before local declarations.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum Input {
    Parameter(usize),
    Local(usize),
}

impl Line {
    fn capture_inputs(
        &self,
        outer: &PrivateBindings,
        outputs: &[Output],
    ) -> (PrivateBindings, bool) {
        let mut bindings = capture_private_bindings([], outer);
        let mut opaque = false;
        for &input in &self.inputs {
            let binding = match input {
                Input::Parameter(index) => &outer[index],
                Input::Local(index) => outputs[index].binding.as_ref().unwrap(),
            };
            // A callable alias can read its target without a direct
            // reference in this statement's syntax.
            opaque |= binding.private_function_value.is_some() || binding.generic_scheme.is_some();
            bindings.push(binding.clone());
        }
        (bindings, opaque)
    }
}

impl BufferedBodies {
    pub(in crate::types::private_inference) fn wake(&mut self, signature: usize) {
        if let Some(readers) = self.readers.get(&signature) {
            for &(contributor, line) in readers {
                #[cfg(test)]
                private_inference_counters::record_trial_call_site_schedule_edge();
                if let Some(body) = self.bodies.get_mut(&contributor).unwrap() {
                    body.ready.insert(line);
                }
            }
        }
    }

    #[allow(clippy::too_many_arguments)]
    pub(super) fn collect(
        &mut self,
        contributor: usize,
        body: &[BodyLine],
        caller: &FunctionKey,
        type_parameters: &TypeParameterIdentityContext<'_>,
        tail_expected: Option<&Type>,
        outer: &PrivateBindings,
        context: &mut PrivateCallSiteConstraintContext<'_>,
    ) -> bool {
        let cached = self.bodies.entry(contributor).or_insert_with(|| {
            let (body, reads) = Body::index(body, caller, outer, context)?;
            for (line, signatures) in reads.into_iter().enumerate() {
                for signature in signatures {
                    #[cfg(test)]
                    private_inference_counters::record_trial_call_site_schedule_edge();
                    self.readers
                        .entry(signature)
                        .or_default()
                        .push((contributor, line));
                }
            }
            Some(body)
        });
        let Some(work) = cached else { return false };
        context.undo = Some(BTreeMap::new());
        let collected =
            work.collect_ready(body, caller, type_parameters, tail_expected, outer, context);
        let undo = context.undo.take().unwrap();
        if !collected {
            // A contextual completion of an input must be visible to later
            // lines in the same sweep. Replay this contributor with the shared
            // lexical environment; no tentative write has advanced the view.
            for (index, (signature, was_changed)) in undo {
                context.functions[index] = signature;
                if !was_changed {
                    context.changed.remove(&index);
                }
            }
            *cached = None;
        }
        collected
    }
}

impl Body {
    fn index(
        body: &[BodyLine],
        caller: &FunctionKey,
        outer: &PrivateBindings,
        context: &PrivateCallSiteConstraintContext<'_>,
    ) -> Option<(Self, Vec<BTreeSet<usize>>)> {
        let mut index = Index {
            locals: BTreeMap::new(),
            outer,
            caller,
            context,
            parents: Vec::new(),
            lines: Vec::new(),
            outputs: Vec::new(),
            reads: Vec::new(),
            opaque: BTreeSet::new(),
        };
        index.scope(0, body)?;
        Some((
            Self {
                parents: index.parents,
                ready: (0..index.lines.len()).collect(),
                lines: index.lines,
                outputs: index.outputs,
                opaque: index.opaque,
            },
            index.reads,
        ))
    }

    fn collect_ready(
        &mut self,
        body: &[BodyLine],
        caller: &FunctionKey,
        type_parameters: &TypeParameterIdentityContext<'_>,
        tail_expected: Option<&Type>,
        outer: &PrivateBindings,
        context: &mut PrivateCallSiteConstraintContext<'_>,
    ) -> bool {
        self.ready.extend(&self.opaque);
        let unit = Type::unit();
        let mut scopes = BTreeMap::from([(0, body)]);
        while let Some(index) = self.ready.pop_first() {
            let line = &self.lines[index];
            let body = source_scope(line.scope, &self.parents, &mut scopes);
            let (mut bindings, opaque) = line.capture_inputs(outer, &self.outputs);
            if opaque {
                self.opaque.insert(index);
            }
            let expected = if line.position + 1 != body.len() {
                None
            } else if line.scope == 0 {
                tail_expected
            } else {
                Some(&unit)
            };
            let count = bindings.len();
            bindings.begin_inference_transaction();
            collect_private_call_site_body_constraints(
                &body[line.position..=line.position],
                expected,
                caller.1.as_deref(),
                caller.0.as_deref(),
                Some(caller),
                type_parameters,
                &mut bindings,
                context,
            );
            if bindings.inference_transaction_has_changes()
                || bindings.len() - count != line.outputs.len()
            {
                return false;
            }
            for (output, binding) in line.outputs.clone().zip(&bindings[count..]) {
                self.publish_output(output, binding);
            }
        }
        true
    }

    fn publish_output(&mut self, index: usize, binding: &Binding) {
        let output = &mut self.outputs[index];
        if output
            .binding
            .as_ref()
            .is_some_and(|old| same_output(old, binding))
        {
            return;
        }
        output.binding = Some(binding.clone());
        for &consumer in &output.consumers {
            #[cfg(test)]
            private_inference_counters::record_trial_call_site_schedule_edge();
            self.ready.insert(consumer);
        }
    }
}

fn source_scope<'a>(
    scope: usize,
    parents: &[(usize, usize)],
    scopes: &mut BTreeMap<usize, &'a [BodyLine]>,
) -> &'a [BodyLine] {
    let mut missing = Vec::new();
    let mut current = scope;
    while !scopes.contains_key(&current) {
        missing.push(current);
        current = parents[current - 1].0;
    }
    let mut body = scopes[&current];
    for child in missing.into_iter().rev() {
        let BodyLineKind::Defer { body: inner, .. } = &body[parents[child - 1].1].kind else {
            unreachable!("buffered source scope must be a defer");
        };
        body = inner;
        scopes.insert(child, body);
    }
    body
}

struct Index<'body, 'scope, 'source> {
    locals: BTreeMap<&'body str, usize>,
    outer: &'scope PrivateBindings,
    caller: &'scope FunctionKey,
    context: &'scope PrivateCallSiteConstraintContext<'source>,
    parents: Vec<(usize, usize)>,
    lines: Vec<Line>,
    outputs: Vec<Output>,
    reads: Vec<BTreeSet<usize>>,
    opaque: BTreeSet<usize>,
}

impl<'body> Index<'body, '_, '_> {
    fn scope(&mut self, scope: usize, body: &'body [BodyLine]) -> Option<()> {
        let mut declared = Vec::new();
        for (position, line) in body.iter().enumerate() {
            #[cfg(test)]
            private_inference_counters::record_trial_call_site_index_scan();
            let (expr, pattern) = match &line.kind {
                BodyLineKind::Defer { body, .. } => {
                    self.parents.push((scope, position));
                    self.scope(self.parents.len(), body)?;
                    continue;
                }
                BodyLineKind::Let { pattern, expr, .. } => (expr, Some(pattern)),
                BodyLineKind::Expr { expr } => (expr, None),
            };
            let names = match pattern {
                Some(pattern) => self.indexable_bindings(pattern)?,
                None => Vec::new(),
            };
            let start = self.outputs.len();
            // Read the initializer in the scope before any of the bindings
            // become visible. Publish the outputs in pattern traversal order.
            self.statement(
                scope,
                position,
                body.len(),
                expr,
                start..start + names.len(),
            )?;
            for name in names {
                self.locals.insert(name, self.outputs.len());
                self.outputs.push(Output::default());
                declared.push(name);
            }
        }
        for name in declared {
            self.locals.remove(name);
        }
        Some(())
    }

    fn indexable_bindings(&self, pattern: &'body Pattern) -> Option<Vec<&'body str>> {
        let mut seen = BTreeSet::new();
        let mut names = Vec::new();
        let mut pending = vec![pattern];
        while let Some(pattern) = pending.pop() {
            match &pattern.kind {
                PatternKind::Wildcard => {}
                PatternKind::Record(fields) => {
                    pending.extend(fields.iter().rev().map(|field| &field.pattern));
                }
                PatternKind::Binding(name)
                    if valid_value_binding_name(name)
                        && self.unshadowed(name)
                        && !is_rejected_callsite_binding(name, self.outer)
                        && seen.insert(name.as_str()) =>
                {
                    names.push(name.as_str());
                }
                // Preserve the ordinary walk for collision-sensitive layout
                // or patterns not described by the callback let collector.
                _ => return None,
            }
        }
        Some(names)
    }

    fn statement(
        &mut self,
        scope: usize,
        position: usize,
        scope_len: usize,
        expr: &Expr,
        outputs: Range<usize>,
    ) -> Option<()> {
        let index = self.lines.len();
        let (inputs, mut signatures) = if let Some(indexed) = self.dependencies(expr) {
            indexed
        } else {
            // Preserve the ordinary syntax walk for untracked signature
            // reads, but capture only the lexical names it can see.
            // Nested defer capture can authorize later shadowing; do not
            // cache the enclosing contributor if layout may change.
            let names = self
                .outer
                .reference_dependencies
                .capture_names_without_defer(expr)?;
            self.opaque.insert(index);
            (
                names.iter().filter_map(|name| self.input(name)).collect(),
                BTreeSet::new(),
            )
        };
        if inputs
            .iter()
            .any(|input| matches!(input, Input::Parameter(_)))
            || (scope == 0 && position + 1 == scope_len)
        {
            signatures.extend(self.context.indices.get(self.caller).copied());
        }
        for &input in &inputs {
            if let Input::Local(source) = input {
                #[cfg(test)]
                private_inference_counters::record_trial_call_site_schedule_edge();
                self.outputs[source].consumers.push(index);
            }
        }
        self.lines.push(Line {
            scope,
            position,
            inputs: inputs.into_iter().collect(),
            outputs,
        });
        self.reads.push(signatures);
        Some(())
    }

    fn dependencies(&self, expr: &Expr) -> Option<(BTreeSet<Input>, BTreeSet<usize>)> {
        let mut inputs = BTreeSet::new();
        let mut signatures = BTreeSet::new();
        let mut pending = vec![expr];
        while let Some(expr) = pending.pop() {
            match &expr.kind {
                ExprKind::NamePath { segments, .. } => {
                    let [name] = segments.as_slice() else {
                        return None;
                    };
                    inputs.insert(self.input(name)?);
                }
                ExprKind::Call { callee, args } => {
                    signatures.insert(self.signature_read(callee, args.len())?);
                    pending.extend(args.iter());
                }
                ExprKind::Record(fields) => pending.extend(fields.iter().map(|field| &field.expr)),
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
        Some((inputs, signatures))
    }

    fn input(&self, name: &str) -> Option<Input> {
        self.locals
            .get(name)
            .copied()
            .map(Input::Local)
            .or_else(|| self.outer.visible_index(name).map(Input::Parameter))
    }

    fn unshadowed(&self, name: &str) -> bool {
        self.input(name).is_none()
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
        if !self.unshadowed(name) || is_rejected_callsite_binding(name, self.outer) {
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

// Compare the data published by the let collector. Generic alias schemes may
// change their selected declaration even if their monomorphic shape is equal.
fn same_output(a: &Binding, b: &Binding) -> bool {
    a.ty == b.ty
        && a.private_function_value == b.private_function_value
        && a.generic_scheme.is_none()
        && b.generic_scheme.is_none()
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
