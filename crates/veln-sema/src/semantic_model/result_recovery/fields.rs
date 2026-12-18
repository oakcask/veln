use super::{RecoveryNode, ResultRecovery, joins::JoinWork};
use std::cmp::Ordering;
use std::collections::BTreeMap;
use std::sync::Arc;

/// Private persistent AVL map. Joins preserve the arcs of unchanged subtrees
/// so earlier bindings can keep their versions without retaining full copies.
#[derive(Clone, Debug, Default)]
pub(super) struct RecoveryFields(Option<Arc<FieldNode>>);

#[derive(Clone, Debug)]
pub(super) struct FieldNode {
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

    fn shares_root(&self, other: &Self) -> bool {
        match (&self.0, &other.0) {
            (Some(a), Some(b)) => Arc::ptr_eq(a, b),
            (None, None) => true,
            _ => false,
        }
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

// A field union suspends at a common key until the payload's recovery pair
// finishes. The range splits still align keys across different AVL shapes
// and skip shared subtrees, just as for a single shallow join.
pub(super) enum FieldStep {
    Merge(RecoveryFields, RecoveryFields),
    Assemble {
        pivot: Arc<FieldNode>,
        joined_payload: bool,
    },
}

impl FieldStep {
    pub(super) fn run(self, work: &mut JoinWork) {
        match self {
            Self::Merge(left, right) => Self::merge(left, right, work),
            Self::Assemble {
                pivot,
                joined_payload,
            } => {
                let right = work.maps.pop().expect("joined right range");
                let left = work.maps.pop().expect("joined left range");
                let fact = if joined_payload {
                    work.facts.pop().expect("joined field payload")
                } else {
                    pivot.fact.clone()
                };
                work.maps
                    .push(RecoveryFields::join(left, &pivot, fact, right));
            }
        }
    }

    fn merge(left: RecoveryFields, right: RecoveryFields, work: &mut JoinWork) {
        count_field_work();
        if left.0.is_none() || left.shares_root(&right) {
            work.maps.push(right);
            return;
        }
        if right.0.is_none() {
            work.maps.push(left);
            return;
        }
        let (smaller, larger) = if left.len() <= right.len() {
            (left, right)
        } else {
            (right, left)
        };
        let pivot = smaller.0.expect("nonempty field tree");
        let (less, equal, greater) = larger.split(&pivot.name);
        work.fields(Self::Assemble {
            pivot: pivot.clone(),
            joined_payload: equal.is_some(),
        });
        if let Some(node) = equal {
            work.payload(pivot.fact.clone(), node.fact.clone());
        }
        work.fields(Self::Merge(pivot.children[1].clone(), greater));
        work.fields(Self::Merge(pivot.children[0].clone(), less));
    }
}

impl RecoveryFields {
    // Only AVL edges use the stack here. Enqueue payload edges so dropping
    // a field cannot recursively descend into another map.
    pub(super) fn release(self, work: &mut Vec<Arc<RecoveryNode>>) {
        if let Some(node) = self.0.and_then(Arc::into_inner) {
            let [left, right] = node.children;
            left.release(work);
            right.release(work);
            let mut fact = node.fact;
            work.extend(fact.0.take());
        }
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
