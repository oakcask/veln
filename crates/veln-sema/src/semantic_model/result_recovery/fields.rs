use super::{RecoveryJoins, ResultRecovery};
use std::cmp::Ordering;
use std::collections::BTreeMap;
use std::sync::Arc;

/// Private persistent AVL map. Joins preserve the arcs of unchanged subtrees
/// so earlier bindings can keep their versions without retaining full copies.
#[derive(Clone, Debug, Default)]
pub(super) struct RecoveryFields(Option<Arc<FieldNode>>);

#[derive(Clone, Debug)]
struct FieldNode {
    name: Arc<str>,
    fact: ResultRecovery,
    // Left and right children, in lexical field order.
    children: [RecoveryFields; 2],
    height: u8,
    len: usize,
    only_divisors: bool,
}

impl FieldNode {
    fn new(name: Arc<str>, fact: ResultRecovery, children: [RecoveryFields; 2]) -> Arc<Self> {
        let mut node = Self {
            name,
            fact,
            children,
            height: 0,
            len: 0,
            only_divisors: false,
        };
        node.refresh();
        Arc::new(node)
    }

    fn refresh(&mut self) {
        let [left, right] = &self.children;
        self.height = 1 + left.height().max(right.height());
        self.len = 1 + left.len() + right.len();
        self.only_divisors =
            self.fact.is_divisor_only() && left.only_divisors() && right.only_divisors();
    }
}

impl RecoveryFields {
    pub(super) fn new(fields: Vec<(String, ResultRecovery)>) -> Self {
        if fields.len() == 1 {
            return Self::from_sorted(1, fields.into_iter());
        }
        // Keep the last source occurrence of a duplicate field.
        let fields = fields.into_iter().collect::<BTreeMap<_, _>>();
        Self::from_sorted(fields.len(), fields.into_iter())
    }

    fn from_sorted(len: usize, mut fields: impl Iterator<Item = (String, ResultRecovery)>) -> Self {
        fn build(
            len: usize,
            fields: &mut impl Iterator<Item = (String, ResultRecovery)>,
        ) -> RecoveryFields {
            if len == 0 {
                return RecoveryFields::default();
            }
            count_field_work();
            let left = build(len / 2, fields);
            let (name, fact) = fields.next().expect("field count matches iterator");
            let right = build(len - len / 2 - 1, fields);
            RecoveryFields(Some(FieldNode::new(name.into(), fact, [left, right])))
        }
        build(len, &mut fields)
    }

    fn height(&self) -> u8 {
        self.0.as_ref().map_or(0, |node| node.height)
    }

    fn len(&self) -> usize {
        self.0.as_ref().map_or(0, |node| node.len)
    }

    pub(super) fn only_divisors(&self) -> bool {
        self.0.as_ref().is_none_or(|node| node.only_divisors)
    }

    pub(super) fn get(&self, name: &str) -> ResultRecovery {
        let mut tree = self;
        while let Some(node) = &tree.0 {
            count_field_work();
            tree = match name.cmp(&node.name) {
                Ordering::Less => &node.children[0],
                Ordering::Greater => &node.children[1],
                Ordering::Equal => return node.fact.clone(),
            };
        }
        ResultRecovery::default()
    }

    pub(super) fn visit<'a>(&'a self, visit: &mut impl FnMut(&'a Arc<str>, &'a ResultRecovery)) {
        if let Some(node) = &self.0 {
            count_field_work();
            node.children[0].visit(visit);
            visit(&node.name, &node.fact);
            node.children[1].visit(visit);
        }
    }

    pub(super) fn union_assign(&mut self, other: &Self, joins: &mut RecoveryJoins) {
        if other.0.is_none() || self.shares_root(other) {
            return;
        }
        if self.0.is_none() {
            *self = other.clone();
        } else if other.len() == 1 {
            let field = other.0.as_ref().expect("singleton field tree");
            self.insert(&field.name, &field.fact, joins);
        } else if self.len() == 1 {
            let mut joined = other.clone();
            joined.union_assign(self, joins);
            *self = joined;
        } else {
            *self = self.union_ranges(other, joins);
        }
    }

    fn shares_root(&self, other: &Self) -> bool {
        match (&self.0, &other.0) {
            (Some(a), Some(b)) => Arc::ptr_eq(a, b),
            (None, None) => true,
            _ => false,
        }
    }

    // Align key ranges, not just root positions: either version may have
    // rotated since the fork. A matching arc proves the entire range needs
    // no work, including when it appears below different roots.
    fn union_ranges(&self, other: &Self, joins: &mut RecoveryJoins) -> Self {
        count_field_work();
        if self.0.is_none() || self.shares_root(other) {
            return other.clone();
        }
        if other.0.is_none() {
            return self.clone();
        }
        let (smaller, larger) = if self.len() <= other.len() {
            (self, other)
        } else {
            (other, self)
        };
        let pivot = smaller.0.as_ref().expect("nonempty field tree");
        let (less, equal, greater) = larger.split(&pivot.name);
        let left = pivot.children[0].union_ranges(&less, joins);
        let right = pivot.children[1].union_ranges(&greater, joins);
        let fact = equal.map_or_else(
            || pivot.fact.clone(),
            |node| joins.union(&pivot.fact, &node.fact),
        );
        Self::join(left, pivot, fact, right)
    }

    /// Partition by key while retaining any subtree lying entirely on one
    /// side. The matching entry, if present, is borrowed from the input.
    fn split(&self, name: &str) -> (Self, Option<&Arc<FieldNode>>, Self) {
        count_field_work();
        let Some(node) = &self.0 else {
            return (Self::default(), None, Self::default());
        };
        let [left, right] = &node.children;
        match name.cmp(&node.name) {
            Ordering::Less => {
                let (less, equal, inner) = left.split(name);
                let greater = Self::join(inner, node, node.fact.clone(), right.clone());
                (less, equal, greater)
            }
            Ordering::Greater => {
                let (inner, equal, greater) = right.split(name);
                let less = Self::join(left.clone(), node, node.fact.clone(), inner);
                (less, equal, greater)
            }
            Ordering::Equal => (left.clone(), Some(node), right.clone()),
        }
    }

    // `left < pivot < right`. Descend the taller spine until the heights
    // permit a new root, then rebalance only the visited ancestors.
    fn join(mut left: Self, pivot: &Arc<FieldNode>, fact: ResultRecovery, mut right: Self) -> Self {
        count_field_work();
        if left.height() > right.height() + 1 {
            let node = Arc::make_mut(left.0.as_mut().expect("tall left subtree"));
            let inner = std::mem::take(&mut node.children[1]);
            node.children[1] = Self::join(inner, pivot, fact, right);
            left.rebalance();
            left
        } else if right.height() > left.height() + 1 {
            let node = Arc::make_mut(right.0.as_mut().expect("tall right subtree"));
            let inner = std::mem::take(&mut node.children[0]);
            node.children[0] = Self::join(left, pivot, fact, inner);
            right.rebalance();
            right
        } else if left.shares_root(&pivot.children[0])
            && right.shares_root(&pivot.children[1])
            && fact.shares_root(&pivot.fact)
        {
            Self(Some(pivot.clone()))
        } else {
            Self(Some(FieldNode::new(
                pivot.name.clone(),
                fact,
                [left, right],
            )))
        }
    }

    fn insert(&mut self, name: &Arc<str>, fact: &ResultRecovery, joins: &mut RecoveryJoins) {
        count_field_work();
        let Some(root) = &mut self.0 else {
            self.0 = Some(FieldNode::new(
                name.clone(),
                fact.clone(),
                Default::default(),
            ));
            return;
        };
        let node = Arc::make_mut(root);
        let side = match name.cmp(&node.name) {
            Ordering::Less => 0,
            Ordering::Greater => 1,
            Ordering::Equal => {
                joins.union_assign(&mut node.fact, fact);
                node.refresh();
                return;
            }
        };
        node.children[side].insert(name, fact, joins);
        self.rebalance();
    }

    fn rebalance(&mut self) {
        let node = Arc::make_mut(self.0.as_mut().expect("balance has a root"));
        node.refresh();
        let [left, right] = &node.children;
        if left.height().abs_diff(right.height()) > 1 {
            let side = usize::from(right.height() > left.height());
            // The updated child is too tall. If it leans inward, turn it
            // outward first so pulling it up splits the height evenly.
            let child = node.children[side].0.as_ref().expect("tall child");
            if child.children[1 - side].height() > child.children[side].height() {
                node.children[side].rotate(1 - side);
            }
            self.rotate(side);
        }
    }

    fn rotate(&mut self, side: usize) {
        let mut root = self.0.take().expect("rotation has a root");
        let node = Arc::make_mut(&mut root);
        let mut pivot = node.children[side].0.take().expect("rotation has a pivot");
        let pivot_node = Arc::make_mut(&mut pivot);
        node.children[side] = std::mem::take(&mut pivot_node.children[1 - side]);
        node.refresh();
        pivot_node.children[1 - side].0 = Some(root);
        pivot_node.refresh();
        self.0 = Some(pivot);
    }
}

#[cfg(test)]
thread_local! {
    static FIELD_WORK: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

#[cfg(test)]
pub(crate) fn take_field_work() -> usize {
    FIELD_WORK.with(|work| work.replace(0))
}

#[inline]
fn count_field_work() {
    #[cfg(test)]
    FIELD_WORK.with(|work| work.set(work.get() + 1));
}

#[cfg(test)]
impl RecoveryFields {
    pub(super) fn collect_nodes(&self, seen: &mut std::collections::HashSet<*const ()>) {
        if let Some(node) = &self.0
            && seen.insert(Arc::as_ptr(node).cast())
        {
            node.fact.collect_nodes(seen);
            for child in &node.children {
                child.collect_nodes(seen);
            }
        }
    }
}

#[cfg(test)]
mod tests;
