use std::cmp::Ordering;
use std::collections::BTreeMap;
use std::sync::Arc;

use super::IntBranchEvidence;

/// Persistent AVL map. Each node holds one field; a point update copies
/// only the search spine (and any nodes involved in rebalancing).
#[derive(Clone, Default)]
pub(super) struct WitnessFields(Option<Arc<FieldNode>>);

#[derive(Clone)]
pub(super) struct FieldNode {
    name: Arc<str>,
    evidence: IntBranchEvidence,
    children: [WitnessFields; 2],
    height: u8,
    len: usize,
}

impl FieldNode {
    fn new(name: Arc<str>, evidence: IntBranchEvidence, children: [WitnessFields; 2]) -> Arc<Self> {
        let [left, right] = &children;
        Arc::new(Self {
            height: 1 + left.height().max(right.height()),
            len: 1 + left.len() + right.len(),
            name,
            evidence,
            children,
        })
    }

    fn refresh(&mut self) {
        let [left, right] = &self.children;
        self.height = 1 + left.height().max(right.height());
        self.len = 1 + left.len() + right.len();
    }
}

impl WitnessFields {
    pub(super) fn new(fields: BTreeMap<String, IntBranchEvidence>) -> Self {
        fn build(
            len: usize,
            fields: &mut impl Iterator<Item = (String, IntBranchEvidence)>,
        ) -> WitnessFields {
            if len == 0 {
                return WitnessFields::default();
            }
            count_update();
            let left = build(len / 2, fields);
            let (name, evidence) = fields.next().expect("field count matches iterator");
            let right = build(len - len / 2 - 1, fields);
            WitnessFields(Some(FieldNode::new(name.into(), evidence, [left, right])))
        }
        build(fields.len(), &mut fields.into_iter())
    }

    pub(super) fn root(&self) -> Option<*const FieldNode> {
        self.0.as_ref().map(Arc::as_ptr)
    }

    pub(super) fn len(&self) -> usize {
        self.0.as_ref().map_or(0, |node| node.len)
    }

    fn height(&self) -> u8 {
        self.0.as_ref().map_or(0, |node| node.height)
    }

    pub(super) fn get(&self, name: &str) -> Option<&IntBranchEvidence> {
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

    pub(super) fn visit(&self, visit: &mut impl FnMut(&Arc<str>, &IntBranchEvidence)) {
        if let Some(node) = &self.0 {
            count_update();
            node.children[0].visit(visit);
            visit(&node.name, &node.evidence);
            node.children[1].visit(visit);
        }
    }

    pub(super) fn update(
        &mut self,
        name: &Arc<str>,
        merge: impl FnOnce(Option<&IntBranchEvidence>) -> Option<IntBranchEvidence>,
    ) {
        if let Some(updated) = self.updated(name, merge) {
            *self = updated;
        }
    }

    // Returning None means the field already has the requested evidence;
    // in that case there is no spine to copy.
    fn updated(
        &self,
        name: &Arc<str>,
        merge: impl FnOnce(Option<&IntBranchEvidence>) -> Option<IntBranchEvidence>,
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
fn count_update() {
    #[cfg(test)]
    UPDATE_WORK.with(|work| work.set(work.get() + 1));
}

#[cfg(test)]
impl WitnessFields {
    pub(super) fn take_update_work() -> usize {
        UPDATE_WORK.with(|work| work.replace(0))
    }

    pub(super) fn take_selection_work() -> usize {
        SELECTION_WORK.with(|work| work.replace(0))
    }

    pub(super) fn collect_field_nodes(
        &self,
        seen: &mut std::collections::HashSet<*const FieldNode>,
    ) {
        if let Some(node) = &self.0
            && seen.insert(Arc::as_ptr(node))
        {
            node.evidence.fields.collect_field_nodes(seen);
            for child in &node.children {
                child.collect_field_nodes(seen);
            }
        }
    }
}
