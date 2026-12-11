use super::*;
use crate::semantic_model::BindingIdentity;
use aliases_and_bindings::PlaceRootKey;
use std::{collections::HashMap, rc::Rc};

// Numeric evidence is not admission evidence. Only names reachable from this
// node can affect its result: unreferenced members of a completion group receive
// writes but never supply bounds to another member. Project equivalence onto
// the referenced names, rather than snapshotting the entire group per alias.
// Ordinary queries above still retain the full group and reject writeback hits.
#[derive(Eq)]
pub(in crate::types::private_inference) struct NumericInputs {
    captures: Vec<Option<NumericCaptureInput>>,
    facts: Vec<(NumericPlace, Type)>,
    admitted: bool,
    retry_generic_arguments: bool,
    numeric_shape_only: bool,
    in_defer: bool,
    has_defer_boundary: bool,
    caller: Option<FunctionKey>,
    return_context: Option<std::sync::Arc<aliases_and_bindings::PrivateReturnContext>>,
    builtin_callsite: bool,
}

impl PartialEq for NumericInputs {
    fn eq(&self, other: &Self) -> bool {
        self.admitted == other.admitted
            && self.retry_generic_arguments == other.retry_generic_arguments
            && self.numeric_shape_only == other.numeric_shape_only
            && self.in_defer == other.in_defer
            && self.has_defer_boundary == other.has_defer_boundary
            && self.caller == other.caller
            && self.return_context == other.return_context
            && self.builtin_callsite == other.builtin_callsite
            && self.captures.len() == other.captures.len()
            && self.captures.iter().zip(&other.captures).all(|(a, b)| {
                #[cfg(test)]
                crate::operator_rules::record_numeric_capture_work();
                a == b
            })
            && self.facts.len() == other.facts.len()
            && self.facts.iter().zip(&other.facts).all(|(a, b)| {
                #[cfg(test)]
                crate::operator_rules::record_numeric_fact_work();
                a == b
            })
    }
}

#[derive(PartialEq, Eq)]
struct NumericCaptureInput {
    state: Rc<NumericCapture>,
    alias: Option<usize>,
    place: NumericPlace,
}

// Intern actual capture states across overlapping prefixes. Entries retain
// small reference/equivalence projections, not repeated copies of every type
// and alias member. A completion or capture write produces a different state;
// neither pending types nor a subset-local scope token authorize reuse.
#[derive(PartialEq, Eq)]
pub(super) struct NumericCapture {
    identity: BindingIdentity,
    ty: Type,
    feasible: Option<Type>,
    field_backed: bool,
    defer_capture_position: Option<usize>,
    outside_defer: bool,
    scheme: Option<(veln_ast::NodeId, String)>,
    call_bound_effect_row: Option<String>,
    private_function_value: Option<FunctionKey>,
}

#[derive(PartialEq, Eq, PartialOrd, Ord)]
enum NumericRoot {
    Capture(usize),
    Module(crate::types::ModuleValueIdentity),
}
type NumericPlace = (NumericRoot, Vec<String>);

type InputStamp = (BindingIdentity, usize, usize, usize);
pub(super) type PreparedInputs = BTreeMap<(veln_ast::NodeId, u8), (InputStamp, Rc<NumericInputs>)>;

impl NumericInputs {
    pub(super) fn read(expr: &Expr, context: &PrivateSignatureInferContext<'_, '_>) -> Rc<Self> {
        // This stamp is only an intra-graph preparation shortcut. Across fresh
        // subsets, sessions differ and the actual projected inputs are rebuilt.
        #[cfg(test)]
        crate::operator_rules::record_numeric_reference_work();
        let flags = input_flags(context);
        let key = (expr.node_id, flags);
        let stamp = context.bindings.numeric_input_stamp();
        if let Some((previous, inputs)) = context.numeric_shapes.prepared_inputs.borrow().get(&key)
            && previous == &stamp
        {
            return inputs.clone();
        }
        let inputs = Rc::new(Self::read_current(expr, context));
        context
            .numeric_shapes
            .prepared_inputs
            .borrow_mut()
            .insert(key, (stamp, inputs.clone()));
        inputs
    }

    fn read_current(expr: &Expr, context: &PrivateSignatureInferContext<'_, '_>) -> Self {
        let indices = referenced_indices(expr, context);
        let bindings = &*context.bindings;
        let (places, roots) = reference_places(&indices, bindings);
        let captures = capture_inputs(indices, places, &roots, context);
        let facts = refinement_facts(bindings, &roots);
        Self {
            captures,
            facts,
            admitted: context.expected_is_admitted,
            retry_generic_arguments: context.retry_generic_arguments,
            numeric_shape_only: context.numeric_shape_only,
            in_defer: context.in_defer,
            has_defer_boundary: bindings.defer_capture_boundary().is_some(),
            caller: bindings.caller().cloned(),
            return_context: bindings.return_context.clone(),
            builtin_callsite: bindings.has_builtin_callsite(),
        }
    }
}

type ReferencedRoots = HashMap<PlaceRootKey, usize>;

fn referenced_indices(
    expr: &Expr,
    context: &PrivateSignatureInferContext<'_, '_>,
) -> Vec<Option<usize>> {
    context
        .bindings
        .reference_dependencies
        .names(expr)
        .iter()
        .map(|name| {
            #[cfg(test)]
            crate::operator_rules::record_numeric_reference_work();
            context.bindings.visible_index(name)
        })
        .collect()
}

fn reference_places(
    indices: &[Option<usize>],
    bindings: &PrivateBindings,
) -> (Vec<Option<PlaceKey>>, ReferencedRoots) {
    let mut roots = HashMap::new();
    let places = indices
        .iter()
        .enumerate()
        .map(|(ordinal, index)| {
            let key = index.map(|index| bindings.match_refinements.binding_key(index));
            if let Some((root, _)) = &key {
                #[cfg(test)]
                crate::operator_rules::record_numeric_fact_work();
                roots.entry(root.clone()).or_insert(ordinal);
            }
            key
        })
        .collect();
    (places, roots)
}

fn normalize_place(roots: &ReferencedRoots, (root, fields): PlaceKey) -> Option<NumericPlace> {
    #[cfg(test)]
    for _ in 0..=fields.len() {
        crate::operator_rules::record_numeric_fact_work();
    }
    let root = match root {
        PlaceRootKey::Binding(_) => NumericRoot::Capture(*roots.get(&root)?),
        PlaceRootKey::ModuleValue(identity) => NumericRoot::Module(identity),
    };
    Some((root, fields))
}

fn capture_inputs(
    indices: Vec<Option<usize>>,
    places: Vec<Option<PlaceKey>>,
    roots: &ReferencedRoots,
    context: &PrivateSignatureInferContext<'_, '_>,
) -> Vec<Option<NumericCaptureInput>> {
    let mut groups = BTreeMap::new();
    let mut states = context.numeric_shapes.captures.borrow_mut();
    indices
        .into_iter()
        .zip(places)
        .enumerate()
        .map(|(ordinal, (index, place))| {
            let index = index?;
            #[cfg(test)]
            crate::operator_rules::record_numeric_capture_work();
            let binding = &context.bindings[index];
            let state = NumericCapture::read(index, context.bindings).intern(&mut states);
            Some(NumericCaptureInput {
                state: state.clone(),
                alias: binding
                    .transparent_alias_group
                    .map(|group| *groups.entry(group).or_insert(ordinal)),
                place: normalize_place(roots, place.expect("visible binding place"))
                    .expect("referenced root"),
            })
        })
        .collect()
}

fn refinement_facts(
    bindings: &PrivateBindings,
    roots: &ReferencedRoots,
) -> Vec<(NumericPlace, Type)> {
    let mut facts = bindings
        .match_refinements
        .numeric_shape_facts()
        .into_iter()
        .filter_map(|(place, ty)| Some((normalize_place(roots, place)?, ty)))
        .collect::<Vec<_>>();
    facts.sort_by(|a, b| {
        #[cfg(test)]
        crate::operator_rules::record_numeric_fact_work();
        a.0.cmp(&b.0)
    });
    facts
}

impl NumericCapture {
    fn read(index: usize, bindings: &PrivateBindings) -> Self {
        let binding = &bindings[index];
        Self {
            identity: binding.identity.clone(),
            ty: binding.ty.clone(),
            feasible: bindings
                .match_refinements
                .feasible_type(bindings.match_refinements.binding_place(index), bindings)
                .cloned(),
            field_backed: bindings
                .match_refinements
                .is_field_backed(bindings.match_refinements.binding_place(index)),
            defer_capture_position: bindings.defer_capture_position(index),
            outside_defer: bindings
                .defer_capture_boundary()
                .is_some_and(|boundary| index < boundary),
            scheme: binding
                .generic_scheme
                .as_ref()
                .map(|s| (s.node_id, s.target_name.clone())),
            call_bound_effect_row: binding.call_bound_effect_row.clone(),
            private_function_value: binding.private_function_value.clone(),
        }
    }

    fn intern(self, states: &mut BTreeMap<BindingIdentity, Rc<Self>>) -> Rc<Self> {
        match states.entry(self.identity.clone()) {
            std::collections::btree_map::Entry::Occupied(mut entry) => {
                if entry.get().as_ref() != &self {
                    entry.insert(Rc::new(self));
                }
                entry.get().clone()
            }
            std::collections::btree_map::Entry::Vacant(entry) => {
                entry.insert(Rc::new(self)).clone()
            }
        }
    }
}
