use super::ResultRecovery;
use std::cmp::Ordering;
use std::collections::BTreeMap;
use std::sync::Arc;

/// Private persistent AVL map. A shared binding can retain its version while
/// a later join copies just the nodes on paths to newly refused fields.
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
            let mut node = FieldNode {
                name: name.into(),
                fact,
                children: [left, right],
                height: 0,
                len: 0,
                only_divisors: false,
            };
            node.refresh();
            RecoveryFields(Some(Arc::new(node)))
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

    pub(super) fn visit(&self, visit: &mut impl FnMut(&Arc<str>, &ResultRecovery)) {
        if let Some(node) = &self.0 {
            count_field_work();
            node.children[0].visit(visit);
            visit(&node.name, &node.fact);
            node.children[1].visit(visit);
        }
    }

    pub(super) fn union_assign(&mut self, other: &Self) {
        if self.len() < other.len() {
            // Union is symmetric, so use the smaller input as the updates.
            let previous = std::mem::replace(self, other.clone());
            self.union_assign(&previous);
        } else if !matches!((&self.0, &other.0), (Some(a), Some(b)) if Arc::ptr_eq(a, b)) {
            other.visit(&mut |name, fact| self.insert(name, fact));
        }
    }

    fn insert(&mut self, name: &Arc<str>, fact: &ResultRecovery) {
        count_field_work();
        let Some(root) = &mut self.0 else {
            self.0 = Some(Arc::new(FieldNode {
                name: name.clone(),
                fact: fact.clone(),
                children: Default::default(),
                height: 1,
                len: 1,
                only_divisors: fact.is_divisor_only(),
            }));
            return;
        };
        let node = Arc::make_mut(root);
        let side = match name.cmp(&node.name) {
            Ordering::Less => 0,
            Ordering::Greater => 1,
            Ordering::Equal => {
                node.fact.union_assign(fact);
                node.refresh();
                return;
            }
        };
        node.children[side].insert(name, fact);
        node.refresh();
        if node.children[side].height() > node.children[1 - side].height() + 1 {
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
pub(in crate::semantic_model) fn take_field_work() -> usize {
    FIELD_WORK.with(|work| work.replace(0))
}

#[inline]
fn count_field_work() {
    #[cfg(test)]
    FIELD_WORK.with(|work| work.set(work.get() + 1));
}

#[cfg(test)]
mod tests;
