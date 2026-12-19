use super::*;

// Dependencies are syntax-only; lexical lookup is always performed anew.
// Share small materialized sets across overlapping same-input prefixes, but
// retain compact name-ID sets for high-cardinality inputs. Copying every growing prefix's
// full set would retain quadratic numbers of owned names.
#[derive(Default)]
pub(crate) struct ReferenceDependencies {
    nodes: std::cell::RefCell<
        BTreeMap<(veln_source::SourcePath, veln_ast::NodeId, bool), std::rc::Rc<Dependencies>>,
    >,
    names: std::cell::RefCell<BTreeMap<std::rc::Rc<str>, usize>>,
    ordered_names: std::cell::RefCell<Vec<std::rc::Rc<str>>>,
}

const MAX_SHARED_NAMES: usize = 16;

struct Dependencies {
    shared: Option<std::rc::Rc<BTreeSet<String>>>,
    // A high interned ID need not imply many references in this subtree.
    bits: std::rc::Rc<BTreeMap<usize, u64>>,
    has_defer: bool,
}

impl Dependencies {
    fn name_ids(&self) -> impl Iterator<Item = usize> + '_ {
        self.bits.iter().flat_map(|(&index, &word)| {
            let mut remaining = word;
            std::iter::from_fn(move || {
                if remaining == 0 {
                    return None;
                }
                #[cfg(test)]
                crate::operator_rules::record_numeric_reference_work();
                let bit = remaining.trailing_zeros() as usize;
                remaining &= remaining - 1;
                Some(index * 64 + bit)
            })
        })
    }
}

impl ReferenceDependencies {
    pub(crate) fn names(&self, expr: &Expr) -> std::rc::Rc<BTreeSet<String>> {
        self.materialize(self.node(expr, false))
    }

    // Intersect syntax candidates before resolving them in the current scope.
    // Use the occupied word count as a lower bound on the number of names.
    // This bounds either scan by the smaller side, within a word width.
    pub(crate) fn references_any<'a>(
        &self,
        expr: &Expr,
        mut candidates: impl ExactSizeIterator<Item = &'a str>,
        mut visible_candidate: impl FnMut(&str) -> bool,
    ) -> bool {
        let node = self.node(expr, false);
        if let Some(names) = &node.shared {
            return names.iter().any(|name| visible_candidate(name));
        }
        if candidates.len() <= node.bits.len() {
            let interned = self.names.borrow();
            candidates.any(|name| {
                #[cfg(test)]
                crate::operator_rules::record_numeric_reference_work();
                interned.get(name).is_some_and(|&id| {
                    node.bits
                        .get(&(id / 64))
                        .is_some_and(|word| word & (1u64 << (id % 64)) != 0)
                }) && visible_candidate(name)
            })
        } else {
            let ordered = self.ordered_names.borrow();
            node.name_ids().any(|id| visible_candidate(&ordered[id]))
        }
    }

    // Capture preparation may ask just once for a large closed arithmetic
    // region. Index only the requested summary, not every growing descendant.
    // Retain bounded sets; high-cardinality numeric reuse has its bitmap index.
    pub(crate) fn capture_names(&self, expr: &Expr) -> std::rc::Rc<BTreeSet<String>> {
        self.capture_names_in_region(expr, false)
            .expect("unrestricted capture")
    }

    pub(in crate::types::private_inference) fn capture_names_without_defer(
        &self,
        expr: &Expr,
    ) -> Option<std::rc::Rc<BTreeSet<String>>> {
        self.capture_names_in_region(expr, true)
    }

    fn capture_names_in_region(
        &self,
        expr: &Expr,
        exclude_defer: bool,
    ) -> Option<std::rc::Rc<BTreeSet<String>>> {
        #[cfg(test)]
        crate::operator_rules::record_numeric_reference_work();
        // Independent argument queries may already own a postorder summary.
        // Consume it rather than rescanning the same subtree, but do not
        // eagerly build every growing prefix for a one-shot region capture.
        if let Some(node) = self
            .nodes
            .borrow()
            .get(&(expr.span.file.clone(), expr.node_id, false))
        {
            return (!exclude_defer || !node.has_defer).then(|| self.materialize(node.clone()));
        }
        let mut names = BTreeSet::new();
        let mut pending = vec![expr];
        while let Some(current) = pending.pop() {
            #[cfg(test)]
            crate::operator_rules::record_numeric_reference_work();
            if exclude_defer && directly_contains_defer(current) {
                return None;
            }
            for name in direct_referenced_binding_names(current) {
                #[cfg(test)]
                crate::operator_rules::record_numeric_reference_work();
                names.insert(name.to_owned());
            }
            current.for_each_child(&mut |child| pending.push(child));
        }
        if names.len() <= MAX_SHARED_NAMES {
            // A small dependency alphabet can be shared across every nested
            // prefix without retaining growing sets. Populate those summaries
            // once; later argument captures can reuse the same allocation.
            return Some(self.materialize(self.node(expr, false)));
        }
        Some(std::rc::Rc::new(names))
    }

    pub(crate) fn requires_scoped_discovery(
        &self,
        expr: &Expr,
        local: &mut impl FnMut(&str) -> bool,
    ) -> bool {
        let node = self.node(expr, true);
        node.has_defer || self.materialize(node).iter().any(|name| local(name))
    }

    fn materialize(&self, node: std::rc::Rc<Dependencies>) -> std::rc::Rc<BTreeSet<String>> {
        if let Some(names) = &node.shared {
            return names.clone();
        }
        // Compact name IDs avoid walking the entire dependency graph again
        // when a growing prefix no longer has a small materialized summary.
        // No prefix retains an unbounded set of owned name strings.
        let mut names = BTreeSet::new();
        let ordered = self.ordered_names.borrow();
        for id in node.name_ids() {
            names.insert(ordered[id].to_string());
        }
        std::rc::Rc::new(names)
    }

    fn node(&self, expr: &Expr, declarations_only: bool) -> std::rc::Rc<Dependencies> {
        let key = |expr: &Expr| (expr.span.file.clone(), expr.node_id, declarations_only);
        // These queries also run from deep checker frames. Build summaries in
        // postorder on the heap rather than adding another recursive AST walk.
        let mut pending = vec![(expr, false)];
        while let Some((current, visited)) = pending.pop() {
            #[cfg(test)]
            crate::operator_rules::record_numeric_reference_work();
            if self.nodes.borrow().contains_key(&key(current)) {
                continue;
            }
            if !visited {
                pending.push((current, true));
                current.for_each_child(&mut |child| pending.push((child, false)));
                continue;
            }
            let direct = self.intern_direct_names(current, declarations_only);
            let mut children = Vec::new();
            current.for_each_child(&mut |child| {
                children.push(self.nodes.borrow()[&key(child)].clone());
            });
            self.assemble_node(current, declarations_only, &direct, &children);
        }
        self.nodes.borrow()[&key(expr)].clone()
    }

    fn intern_direct_names(&self, expr: &Expr, declarations_only: bool) -> Vec<std::rc::Rc<str>> {
        let direct = if declarations_only {
            direct_declared_binding_names(expr)
        } else {
            direct_referenced_binding_names(expr)
        };
        direct
            .into_iter()
            .map(|name| {
                #[cfg(test)]
                crate::operator_rules::record_numeric_reference_work();
                let mut names = self.names.borrow_mut();
                if let Some((name, _)) = names.get_key_value(name) {
                    return name.clone();
                }
                let name: std::rc::Rc<str> = name.into();
                let id = names.len();
                names.insert(name.clone(), id);
                self.ordered_names.borrow_mut().push(name.clone());
                name
            })
            .collect()
    }

    fn merged_child_bits(
        &self,
        children: &[std::rc::Rc<Dependencies>],
    ) -> std::rc::Rc<BTreeMap<usize, u64>> {
        let mut bits = children
            .iter()
            .max_by_key(|child| child.bits.len())
            .map_or_else(
                || std::rc::Rc::new(BTreeMap::new()),
                |child| child.bits.clone(),
            );
        for child in children {
            if let Some(names) = &child.shared {
                for name in names.iter() {
                    let id = self.names.borrow()[name.as_str()];
                    Self::insert_bit(&mut bits, id);
                }
                continue;
            }
            if std::rc::Rc::ptr_eq(&bits, &child.bits) {
                continue;
            }
            for (&index, &word) in child.bits.iter() {
                Self::union_word(&mut bits, index, word);
            }
        }
        bits
    }

    fn insert_direct_names(
        &self,
        bits: &mut std::rc::Rc<BTreeMap<usize, u64>>,
        direct: &[std::rc::Rc<str>],
    ) {
        for name in direct {
            Self::insert_bit(bits, self.names.borrow()[name]);
        }
    }

    fn insert_bit(bits: &mut std::rc::Rc<BTreeMap<usize, u64>>, id: usize) {
        Self::union_word(bits, id / 64, 1u64 << (id % 64));
    }

    fn union_word(bits: &mut std::rc::Rc<BTreeMap<usize, u64>>, index: usize, word: u64) {
        #[cfg(test)]
        crate::operator_rules::record_numeric_reference_work();
        if bits.get(&index).is_none_or(|value| value | word != *value) {
            #[cfg(test)]
            if std::rc::Rc::strong_count(bits) > 1 {
                for _ in 0..bits.len() {
                    crate::operator_rules::record_numeric_reference_work();
                }
            }
            *std::rc::Rc::make_mut(bits).entry(index).or_default() |= word;
        }
    }

    fn assemble_node(
        &self,
        expr: &Expr,
        declarations_only: bool,
        direct: &[std::rc::Rc<str>],
        children: &[std::rc::Rc<Dependencies>],
    ) -> std::rc::Rc<Dependencies> {
        let shared = Self::shared_names(direct, children);
        // Small summaries are already sparse sets. Allocating a dense bitmap
        // for each singleton would grow with unrelated names interned earlier.
        let mut bits = std::rc::Rc::new(BTreeMap::new());
        if shared.is_none() {
            bits = self.merged_child_bits(children);
            self.insert_direct_names(&mut bits, direct);
        }
        let has_defer =
            children.iter().any(|child| child.has_defer) || directly_contains_defer(expr);
        let node = std::rc::Rc::new(Dependencies {
            shared,
            bits,
            has_defer,
        });
        self.nodes.borrow_mut().insert(
            (expr.span.file.clone(), expr.node_id, declarations_only),
            node.clone(),
        );
        node
    }

    fn shared_names(
        direct: &[std::rc::Rc<str>],
        children: &[std::rc::Rc<Dependencies>],
    ) -> Option<std::rc::Rc<BTreeSet<String>>> {
        // A large child already proves this union is large. Do not flatten it
        // merely to rediscover that fact at every enclosing prefix.
        let sets = children
            .iter()
            .map(|child| child.shared.as_ref())
            .collect::<Option<Vec<_>>>()?;
        let mut names = sets
            .iter()
            .max_by_key(|names| names.len())
            .map_or_else(Default::default, |names| (*names).clone());
        for child in sets {
            if !std::rc::Rc::ptr_eq(child, &names) {
                for name in child.iter() {
                    Self::insert_shared(&mut names, name)?;
                }
            }
        }
        for name in direct {
            Self::insert_shared(&mut names, name)?;
        }
        Some(names)
    }

    fn insert_shared(names: &mut std::rc::Rc<BTreeSet<String>>, name: &str) -> Option<()> {
        #[cfg(test)]
        crate::operator_rules::record_numeric_reference_work();
        if !names.contains(name) {
            if names.len() == MAX_SHARED_NAMES {
                return None;
            }
            #[cfg(test)]
            if std::rc::Rc::strong_count(names) > 1 {
                for _ in names.iter() {
                    crate::operator_rules::record_numeric_reference_work();
                }
            }
            std::rc::Rc::make_mut(names).insert(name.to_owned());
        }
        Some(())
    }
}

fn directly_contains_defer(expr: &Expr) -> bool {
    matches!(&expr.kind, ExprKind::Begin { body, .. } | ExprKind::BranchBody { body, .. }
        if body.iter().any(|line| matches!(line.kind, BodyLineKind::Defer { .. })))
}

fn direct_declared_binding_names(expr: &Expr) -> BTreeSet<&str> {
    fn pattern_names<'a>(pattern: &'a Pattern, result: &mut BTreeSet<&'a str>) {
        match &pattern.kind {
            PatternKind::Binding(name) => {
                result.insert(name);
            }
            PatternKind::Record(fields) => {
                for field in fields {
                    pattern_names(&field.pattern, result);
                }
            }
            PatternKind::Constructor { args, .. } => {
                for pattern in args {
                    pattern_names(pattern, result);
                }
            }
            _ => {}
        }
    }
    fn body_pattern_names<'a>(body: &'a [BodyLine], result: &mut BTreeSet<&'a str>) {
        for line in body {
            match &line.kind {
                BodyLineKind::Let { pattern, .. } => pattern_names(pattern, result),
                BodyLineKind::Defer { body, .. } => body_pattern_names(body, result),
                BodyLineKind::Expr { .. } => {}
            }
        }
    }
    fn names<'a>(expr: &'a Expr, result: &mut BTreeSet<&'a str>) {
        // A pattern can reject by colliding with an otherwise unread lexical
        // name. Capture those names too so admission has the same scope.
        if let ExprKind::Begin { body, .. } | ExprKind::BranchBody { body, .. } = &expr.kind {
            body_pattern_names(body, result);
        }
        if let ExprKind::Match { arms, .. } = &expr.kind {
            for arm in arms {
                pattern_names(&arm.pattern, result);
            }
        }
    }
    let mut referenced = BTreeSet::new();
    names(expr, &mut referenced);
    referenced
}

fn direct_referenced_binding_names(expr: &Expr) -> BTreeSet<&str> {
    let mut names = direct_declared_binding_names(expr);
    if let ExprKind::NamePath { segments, .. } = &expr.kind
        && let [name] = segments.as_slice()
    {
        names.insert(name);
    }
    names
}

// A deferred reference elsewhere in a region may authorize a later shadow.
// Even a completed outer type is insufficient to freeze that leaf's lexical
// interpretation. Leave collision-sensitive blocks on the scoped fallback.
pub(crate) fn numeric_shape_requires_scoped_discovery(
    expr: &Expr,
    local: &mut impl FnMut(&str) -> bool,
) -> bool {
    #[cfg(test)]
    crate::operator_rules::record_numeric_reference_work();
    if let ExprKind::Begin { body, .. } | ExprKind::BranchBody { body, .. } = &expr.kind
        && body
            .iter()
            .any(|line| matches!(line.kind, BodyLineKind::Defer { .. }))
    {
        return true;
    }
    let mut collision = direct_declared_binding_names(expr)
        .into_iter()
        .any(&mut *local);
    expr.for_each_child(&mut |child| {
        collision |= numeric_shape_requires_scoped_discovery(child, local);
    });
    collision
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn small_capture_alphabet_populates_overlapping_prefixes_once() {
        let work = [32, 64, 128].map(|terms| {
            let source = veln_source::SourceFile::new(
                "main.veln",
                format!(
                    "fn value() -> Int\n {}\nend\n",
                    vec!["identity(x)"; terms].join(" + ")
                ),
            );
            let parsed = veln_syntax::parse(&source);
            assert!(parsed.diagnostics.is_empty());
            let module = veln_ast::lower_surface_ast(&parsed.tree);
            let BodyLineKind::Expr { expr } = &module.functions[0].body[0].kind else {
                panic!()
            };
            let dependencies = ReferenceDependencies::default();
            crate::operator_rules::take_numeric_shape_work();
            let mut pending = vec![expr];
            while let Some(current) = pending.pop() {
                dependencies.capture_names(current);
                current.for_each_child(&mut |child| pending.push(child));
            }
            assert!(
                dependencies
                    .nodes
                    .borrow()
                    .values()
                    .all(|node| node.shared.is_some() && node.bits.is_empty())
            );
            crate::operator_rules::take_numeric_shape_work()
        });
        for pair in work.windows(2) {
            assert!(pair[1] <= pair[0] * 2 + 64, "{work:?}");
        }
    }

    #[test]
    fn distinct_prefixes_retain_linear_dependency_storage() {
        let measurements = [32, 64, 128, 256].map(|terms| {
            let sum = (0..terms)
                .map(|i| format!("x{i}"))
                .collect::<Vec<_>>()
                .join(" + ");
            let source = veln_source::SourceFile::new(
                "main.veln",
                format!("fn value() -> Int\n {sum}\nend\n"),
            );
            let parsed = veln_syntax::parse(&source);
            assert!(parsed.diagnostics.is_empty());
            let module = veln_ast::lower_surface_ast(&parsed.tree);
            let BodyLineKind::Expr { expr } = &module.functions[0].body[0].kind else {
                panic!()
            };
            let dependencies = ReferenceDependencies::default();
            let names = dependencies.names(expr);
            assert_eq!(names.len(), terms);
            for i in 0..terms {
                assert!(names.contains(&format!("x{i}")));
            }
            let mut pending = vec![expr];
            while let Some(current) = pending.pop() {
                assert_eq!(
                    dependencies.capture_names(current),
                    dependencies.names(current)
                );
                current.for_each_child(&mut |child| pending.push(child));
            }
            let retained = retained_name_count(&dependencies);
            // Interned names, singleton summaries, and only the bounded
            // prefixes; large growing name sets remain bitmap summaries.
            assert!(retained <= 3 * terms + MAX_SHARED_NAMES * (MAX_SHARED_NAMES + 1));
            eprintln!(
                "distinct dependencies terms={terms}: nodes={}, retained_names={retained}",
                dependencies.nodes.borrow().len()
            );
            retained
        });
        for pair in measurements.windows(2) {
            assert!(pair[1] <= 2 * pair[0]);
        }
    }
    #[test]
    fn narrow_reference_queries_do_not_scan_unrelated_bindings_or_sparse_ids() {
        // Intern a growing alphabet before the same 17 references. Neither
        // the candidate count nor the first relevant ID bounds useful work.
        let measurements = [1024, 2048, 4096].map(|unrelated| {
            let unrelated: Vec<_> = (0..unrelated).map(|i| format!("unrelated_{i}")).collect();
            let source = sparse_reference_source(&unrelated);
            let parsed = veln_syntax::parse(&source);
            assert!(parsed.diagnostics.is_empty(), "{:#?}", parsed.diagnostics);
            let module = veln_ast::lower_surface_ast(&parsed.tree);
            let dependencies = ReferenceDependencies::default();
            let mut expressions = module.functions[0].body.iter().map(|line| {
                let BodyLineKind::Expr { expr } = &line.kind else {
                    panic!("expected expression line");
                };
                expr
            });
            let argument = expressions.next_back().unwrap();
            for expr in expressions {
                dependencies.names(expr);
            }
            crate::operator_rules::take_numeric_shape_work_details();
            assert!(!dependencies.references_any(
                argument,
                unrelated.iter().map(String::as_str),
                |name| name.starts_with("unrelated_"),
            ));
            let work = crate::operator_rules::take_numeric_shape_work_details();
            assert_eq!(dependencies.names(argument).len(), 17);
            assert!(
                dependencies.references_any(argument, std::iter::once("read_16"), |name| name
                    == "read_16")
            );
            assert!(!dependencies.references_any(argument, std::iter::once("read_16"), |_| false));
            work.references
        });
        assert_eq!(measurements, [measurements[0]; 3]);
    }

    fn sparse_reference_source(unrelated: &[String]) -> veln_source::SourceFile {
        let mut text = String::from("fn value() -> Int\n");
        let mut names = unrelated.iter();
        for i in 0..17 {
            for name in names.by_ref().take(unrelated.len() / 17) {
                text.push_str(name);
                text.push('\n');
            }
            text.push_str(&format!("read_{i}\n"));
        }
        text.push_str("begin\n");
        for i in 0..17 {
            text.push_str(&format!("read_{i}\n"));
        }
        text.push_str("end\nend\n");
        veln_source::SourceFile::new("main.veln", text)
    }

    #[test]
    fn dependency_summaries_keep_source_identity_and_lexical_scope_separate() {
        let expression = |path: &str, name: &str| {
            let source = veln_source::SourceFile::new(
                path,
                format!("fn value() -> Int\n begin\n let alias = {name}\n alias\n end\nend\n"),
            );
            let module = veln_ast::lower_surface_ast(&veln_syntax::parse(&source).tree);
            let BodyLineKind::Expr { expr } = &module.functions[0].body[0].kind else {
                panic!()
            };
            expr.clone()
        };
        let first = expression("first.veln", "outer");
        let second = expression("second.veln", "other");
        assert_eq!(first.node_id, second.node_id);
        let dependencies = ReferenceDependencies::default();
        assert!(dependencies.names(&first).contains("outer"));
        assert!(!dependencies.names(&second).contains("outer"));
        assert!(dependencies.names(&second).contains("other"));
        assert!(dependencies.requires_scoped_discovery(&first, &mut |name| name == "alias"));
        assert!(!dependencies.requires_scoped_discovery(&first, &mut |name| name == "outer"));
        assert!(std::rc::Rc::ptr_eq(
            &dependencies.names(&first),
            &dependencies.names(&first)
        ));
    }

    #[test]
    fn cached_scope_summaries_preserve_defer_and_pattern_collisions() {
        for body in ["begin\n defer 1\n 2\nend", "match true\n name => 1\nend"] {
            let source = veln_source::SourceFile::new(
                "main.veln",
                format!("fn value() -> Int\n {body}\nend\n"),
            );
            let parsed = veln_syntax::parse(&source);
            assert!(parsed.diagnostics.is_empty(), "{:#?}", parsed.diagnostics);
            let module = veln_ast::lower_surface_ast(&parsed.tree);
            let BodyLineKind::Expr { expr } = &module.functions[0].body[0].kind else {
                panic!()
            };
            let dependencies = ReferenceDependencies::default();
            for visible in ["name", "unrelated"] {
                assert_eq!(
                    dependencies.requires_scoped_discovery(expr, &mut |name| name == visible),
                    numeric_shape_requires_scoped_discovery(expr, &mut |name| name == visible)
                );
            }
        }
    }

    // Count shared summaries once per allocation, not once per prefix owner.
    fn retained_name_count(dependencies: &ReferenceDependencies) -> usize {
        let nodes = dependencies.nodes.borrow();
        let mut allocations = std::collections::HashSet::new();
        let mut retained = dependencies.ordered_names.borrow().len();
        for node in nodes.values() {
            if let Some(names) = &node.shared {
                assert!(names.len() <= MAX_SHARED_NAMES);
                if allocations.insert(std::rc::Rc::as_ptr(names)) {
                    retained += names.len();
                }
            }
        }
        retained
    }
}
