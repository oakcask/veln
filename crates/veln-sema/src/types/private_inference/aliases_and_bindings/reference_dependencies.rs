use super::*;

// Store direct names and shared child links, not a copy of every descendant
// set at every ancestor. A probe materializes only its requested root's names.
// The table is query-local; lexical inputs are resolved anew by the caller.
#[derive(Default)]
pub(in crate::types::private_inference) struct ReferenceDependencies {
    nodes: std::cell::RefCell<BTreeMap<veln_ast::NodeId, std::rc::Rc<Dependencies>>>,
}

struct Dependencies {
    direct: Vec<String>,
    children: Vec<std::rc::Rc<Dependencies>>,
}

impl ReferenceDependencies {
    pub(in crate::types::private_inference) fn names(&self, expr: &Expr) -> BTreeSet<String> {
        fn collect(node: &Dependencies, names: &mut BTreeSet<String>) {
            #[cfg(test)]
            crate::operator_rules::record_numeric_reference_work();
            for name in &node.direct {
                #[cfg(test)]
                crate::operator_rules::record_numeric_reference_work();
                names.insert(name.clone());
            }
            for child in &node.children {
                collect(child, names);
            }
        }
        let mut names = BTreeSet::new();
        collect(&self.node(expr), &mut names);
        names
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
            .collect();
        let mut children = Vec::new();
        expr.for_each_child(&mut |child| children.push(self.node(child)));
        let node = std::rc::Rc::new(Dependencies { direct, children });
        self.nodes.borrow_mut().insert(expr.node_id, node.clone());
        node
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
