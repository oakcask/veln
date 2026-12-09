use super::*;

// Dependencies are syntax-only; lexical lookup is always performed anew.
// Share small materialized sets across overlapping same-input prefixes, but
// retain a graph for high-cardinality inputs. Copying every growing prefix's
// full set would retain quadratic numbers of owned names.
#[derive(Default)]
pub(in crate::types::private_inference) struct ReferenceDependencies {
    nodes: std::cell::RefCell<BTreeMap<veln_ast::NodeId, std::rc::Rc<Dependencies>>>,
}

const MAX_SHARED_NAMES: usize = 16;

struct Dependencies {
    direct: Vec<String>,
    children: Vec<std::rc::Rc<Dependencies>>,
    shared: Option<std::rc::Rc<BTreeSet<String>>>,
}

impl ReferenceDependencies {
    pub(in crate::types::private_inference) fn names(
        &self,
        expr: &Expr,
    ) -> std::rc::Rc<BTreeSet<String>> {
        let node = self.node(expr);
        if let Some(names) = &node.shared {
            return names.clone();
        }
        let mut names = BTreeSet::new();
        Self::collect(&node, &mut names);
        std::rc::Rc::new(names)
    }

    fn collect(node: &Dependencies, names: &mut BTreeSet<String>) {
        #[cfg(test)]
        crate::operator_rules::record_numeric_reference_work();
        if let Some(shared) = &node.shared {
            for name in shared.iter() {
                #[cfg(test)]
                crate::operator_rules::record_numeric_reference_work();
                names.insert(name.clone());
            }
        } else {
            for name in &node.direct {
                #[cfg(test)]
                crate::operator_rules::record_numeric_reference_work();
                names.insert(name.clone());
            }
            for child in &node.children {
                Self::collect(child, names);
            }
        }
    }

    fn node(&self, expr: &Expr) -> std::rc::Rc<Dependencies> {
        #[cfg(test)]
        crate::operator_rules::record_numeric_reference_work();
        if let Some(node) = self.nodes.borrow().get(&expr.node_id) {
            return node.clone();
        }
        let direct = direct_referenced_binding_names(expr)
            .into_iter()
            .map(|name| {
                #[cfg(test)]
                crate::operator_rules::record_numeric_reference_work();
                name.to_owned()
            })
            .collect::<Vec<_>>();
        let mut children = Vec::new();
        expr.for_each_child(&mut |child| children.push(self.node(child)));
        let shared = Self::shared_names(&direct, &children);
        let node = std::rc::Rc::new(Dependencies {
            direct,
            children,
            shared,
        });
        self.nodes.borrow_mut().insert(expr.node_id, node.clone());
        node
    }

    fn shared_names(
        direct: &[String],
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

pub(crate) fn referenced_binding_names<'e>(
    exprs: impl IntoIterator<Item = &'e Expr>,
) -> BTreeSet<&'e str> {
    fn names<'a>(expr: &'a Expr, result: &mut BTreeSet<&'a str>) {
        #[cfg(test)]
        crate::operator_rules::record_numeric_reference_work();
        for name in direct_referenced_binding_names(expr) {
            #[cfg(test)]
            crate::operator_rules::record_numeric_reference_work();
            result.insert(name);
        }
        expr.for_each_child(&mut |child| names(child, result));
    }
    let mut result = BTreeSet::new();
    for expr in exprs {
        names(expr, &mut result);
    }
    result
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
            let retained = retained_name_count(&dependencies);
            // N leaf names plus N singleton summaries and only the first
            // bounded-size prefix summaries; no N*(N+1)/2 retained strings.
            assert!(retained <= 2 * terms + MAX_SHARED_NAMES * (MAX_SHARED_NAMES + 1) / 2);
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
    // Count shared summaries once per allocation, not once per prefix owner.
    fn retained_name_count(dependencies: &ReferenceDependencies) -> usize {
        let nodes = dependencies.nodes.borrow();
        let mut allocations = std::collections::HashSet::new();
        let mut retained = 0;
        for node in nodes.values() {
            retained += node.direct.len();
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
