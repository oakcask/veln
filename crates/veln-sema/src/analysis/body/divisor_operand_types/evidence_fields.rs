use std::cmp::Ordering;
use std::collections::BTreeMap;
use std::sync::Arc;

pub(super) trait FieldEvidence: Clone {
    fn retains_unshared(&self) -> bool {
        true
    }
}

/// Persistent AVL map. Each node holds one field; a point update copies
/// only the search spine (and any nodes involved in rebalancing).
#[derive(Clone)]
pub(super) struct EvidenceFields<T>(Option<Arc<FieldNode<T>>>);

impl<T> Default for EvidenceFields<T> {
    fn default() -> Self {
        Self(None)
    }
}

#[derive(Clone)]
pub(super) struct FieldNode<T> {
    name: Arc<str>,
    evidence: T,
    children: [EvidenceFields<T>; 2],
    height: u8,
    len: usize,
    all_retain_unshared: bool,
}

impl<T: FieldEvidence> FieldNode<T> {
    fn new(name: Arc<str>, evidence: T, children: [EvidenceFields<T>; 2]) -> Arc<Self> {
        let [left, right] = &children;
        Arc::new(Self {
            height: 1 + left.height().max(right.height()),
            len: 1 + left.len() + right.len(),
            all_retain_unshared: evidence.retains_unshared()
                && left.all_retain_unshared()
                && right.all_retain_unshared(),
            name,
            evidence,
            children,
        })
    }

    fn refresh(&mut self) {
        let [left, right] = &self.children;
        self.height = 1 + left.height().max(right.height());
        self.len = 1 + left.len() + right.len();
        self.all_retain_unshared = self.evidence.retains_unshared()
            && left.all_retain_unshared()
            && right.all_retain_unshared();
    }
}

impl<T: FieldEvidence> EvidenceFields<T> {
    pub(super) fn new(fields: BTreeMap<String, T>) -> Self {
        fn build<T: FieldEvidence>(
            len: usize,
            fields: &mut impl Iterator<Item = (String, T)>,
        ) -> EvidenceFields<T> {
            if len == 0 {
                return EvidenceFields::default();
            }
            count_update();
            let left = build(len / 2, fields);
            let (name, evidence) = fields.next().expect("field count matches iterator");
            let right = build(len - len / 2 - 1, fields);
            EvidenceFields(Some(FieldNode::new(name.into(), evidence, [left, right])))
        }
        build(fields.len(), &mut fields.into_iter())
    }

    pub(super) fn root(&self) -> Option<*const FieldNode<T>> {
        self.0.as_ref().map(Arc::as_ptr)
    }

    pub(super) fn len(&self) -> usize {
        self.0.as_ref().map_or(0, |node| node.len)
    }

    pub(super) fn all_retain_unshared(&self) -> bool {
        self.0.as_ref().is_none_or(|node| node.all_retain_unshared)
    }

    fn height(&self) -> u8 {
        self.0.as_ref().map_or(0, |node| node.height)
    }

    pub(super) fn get(&self, name: &str) -> Option<&T> {
        let mut tree = self;
        while let Some(node) = &tree.0 {
            #[cfg(test)]
            SELECTION_WORK.with(|work| work.set(work.get() + 1));
            tree = match name.cmp(&node.name) {
                Ordering::Less => &node.children[0],
                Ordering::Greater => &node.children[1],
                Ordering::Equal => return Some(&node.evidence),
            };
        }
        None
    }

    pub(super) fn iter(&self) -> impl Iterator<Item = (&str, &T)> {
        let mut stack = Vec::new();
        let mut next = self;
        std::iter::from_fn(move || {
            while let Some(node) = &next.0 {
                stack.push(node);
                next = &node.children[0];
            }
            let node = stack.pop()?;
            next = &node.children[1];
            Some((node.name.as_ref(), &node.evidence))
        })
    }

    /// Restrict fields absent on the other side before a union. Subtrees
    /// whose fields all survive unshared need no traversal.
    pub(super) fn retain_for_union(
        &self,
        other: &Self,
        unshared: &mut impl FnMut(&T) -> Option<T>,
    ) -> Self {
        if self.all_retain_unshared() || self.root() == other.root() {
            return self.clone();
        }
        count_update();
        let node = self.0.as_ref().expect("a field needs restriction");
        let children = node
            .children
            .each_ref()
            .map(|child| child.retain_for_union(other, unshared));
        if !node.evidence.retains_unshared() && other.get(&node.name).is_none() {
            return match unshared(&node.evidence) {
                Some(evidence) => Self::join(&node.name, &evidence, children),
                None => Self::concat(children),
            };
        }
        if children[0].root() == node.children[0].root()
            && children[1].root() == node.children[1].root()
        {
            self.clone()
        } else {
            Self::join(&node.name, &node.evidence, children)
        }
    }

    fn concat([left, right]: [Self; 2]) -> Self {
        let Some(mut first) = right.0.as_ref() else {
            return left;
        };
        if left.0.is_none() {
            return right;
        }
        while let Some(next) = &first.children[0].0 {
            count_update();
            first = next;
        }
        let ([_, rest], _) = right.split(&first.name);
        Self::join(&first.name, &first.evidence, [left, rest])
    }

    /// Merge by key, reusing any identical subtrees without visiting their
    /// fields. Split around a pivot so this also works when an update rotated
    /// one of the trees and the shared subtree is no longer at the same depth.
    pub(super) fn union(&self, other: &Self, merge: &mut impl FnMut(&T, &T) -> Option<T>) -> Self {
        count_update();
        let Some(node) = &other.0 else {
            return self.clone();
        };
        if self.0.is_none() || self.same_root(other) {
            return other.clone();
        }
        if self.len() < other.len() {
            return other.union(self, merge);
        }
        if node.len == 1 {
            // An ordinary branch chain only adds one field. Copy its search
            // spine directly rather than splitting and then rejoining it.
            return self
                .updated(&node.name, |existing| match existing {
                    Some(existing) => merge(existing, &node.evidence),
                    None => Some(node.evidence.clone()),
                })
                .unwrap_or_else(|| self.clone());
        }
        let (parts, existing) = self.split(&node.name);
        let evidence = existing.and_then(|existing| merge(&node.evidence, existing));
        let children = std::array::from_fn(|side| parts[side].union(&node.children[side], merge));
        if evidence.is_none()
            && children[0].same_root(&node.children[0])
            && children[1].same_root(&node.children[1])
        {
            other.clone()
        } else {
            Self::join(
                &node.name,
                evidence.as_ref().unwrap_or(&node.evidence),
                children,
            )
        }
    }

    fn same_root(&self, other: &Self) -> bool {
        count_update();
        self.root() == other.root()
    }

    // Partition into the strictly lower and higher keys. Only the spine along
    // the split and the paths needed to restore balance are copied.
    fn split(&self, name: &str) -> ([Self; 2], Option<&T>) {
        count_update();
        let Some(node) = &self.0 else {
            return (Default::default(), None);
        };
        let side = match name.cmp(&node.name) {
            Ordering::Less => 0,
            Ordering::Greater => 1,
            Ordering::Equal => return (node.children.clone(), Some(&node.evidence)),
        };
        let (mut parts, found) = node.children[side].split(name);
        if parts[1 - side].same_root(&node.children[side]) {
            parts[1 - side] = self.clone();
        } else {
            let mut children = node.children.clone();
            children[side] = std::mem::take(&mut parts[1 - side]);
            parts[1 - side] = Self::join(&node.name, &node.evidence, children);
        }
        (parts, found)
    }

    // Put a pivot between two ordered trees, descending the taller side until
    // their heights permit inserting it. Each unwind grows by at most one
    // level, so ordinary AVL rotations suffice.
    fn join(name: &Arc<str>, evidence: &T, children: [Self; 2]) -> Self {
        count_update();
        let [left, right] = children.each_ref().map(Self::height);
        if left.abs_diff(right) <= 1 {
            return Self(Some(FieldNode::new(
                name.clone(),
                evidence.clone(),
                children,
            )));
        }
        let side = usize::from(right > left);
        let node = children[side].0.as_ref().expect("tall child");
        let mut parts = children.clone();
        parts[side] = node.children[1 - side].clone();
        let mut next_children = node.children.clone();
        next_children[1 - side] = Self::join(name, evidence, parts);
        let mut tree = Self(Some(FieldNode::new(
            node.name.clone(),
            node.evidence.clone(),
            next_children,
        )));
        tree.rebalance();
        tree
    }

    // Returning None means the field already has the requested evidence;
    // in that case there is no spine to copy.
    fn updated(
        &self,
        name: &Arc<str>,
        merge: impl FnOnce(Option<&T>) -> Option<T>,
    ) -> Option<Self> {
        count_update();
        let Some(node) = &self.0 else {
            return Some(Self(Some(FieldNode::new(
                name.clone(),
                merge(None)?,
                Default::default(),
            ))));
        };
        let side = match name.cmp(&node.name) {
            Ordering::Less => 0,
            Ordering::Greater => 1,
            Ordering::Equal => {
                return Some(Self(Some(FieldNode::new(
                    node.name.clone(),
                    merge(Some(&node.evidence))?,
                    node.children.clone(),
                ))));
            }
        };
        let child = node.children[side].updated(name, merge)?;
        let mut children = node.children.clone();
        children[side] = child;
        let mut tree = Self(Some(FieldNode::new(
            node.name.clone(),
            node.evidence.clone(),
            children,
        )));
        tree.rebalance();
        Some(tree)
    }

    fn rebalance(&mut self) {
        let node = Arc::get_mut(self.0.as_mut().unwrap()).expect("newly copied search spine");
        let [left, right] = node.children.each_ref().map(Self::height);
        if left.abs_diff(right) > 1 {
            let side = usize::from(right > left);
            let child = node.children[side].0.as_ref().expect("tall child");
            if child.children[1 - side].height() > child.children[side].height() {
                node.children[side].rotate(1 - side);
            }
            self.rotate(side);
        }
    }

    fn rotate(&mut self, side: usize) {
        count_update();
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
    static UPDATE_WORK: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
    static SELECTION_WORK: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

#[inline]
pub(super) fn count_update() {
    #[cfg(test)]
    UPDATE_WORK.with(|work| work.set(work.get() + 1));
}

#[cfg(test)]
impl<T: Clone> EvidenceFields<T> {
    pub(super) fn take_update_work() -> usize {
        UPDATE_WORK.with(|work| work.replace(0))
    }

    pub(super) fn take_selection_work() -> usize {
        SELECTION_WORK.with(|work| work.replace(0))
    }

    pub(super) fn collect_field_nodes(
        &self,
        seen: &mut std::collections::HashSet<*const FieldNode<T>>,
        visit: &mut impl FnMut(&T, &mut std::collections::HashSet<*const FieldNode<T>>),
    ) {
        if let Some(node) = &self.0
            && seen.insert(Arc::as_ptr(node))
        {
            visit(&node.evidence, seen);
            for child in &node.children {
                child.collect_field_nodes(seen, visit);
            }
        }
    }
}
