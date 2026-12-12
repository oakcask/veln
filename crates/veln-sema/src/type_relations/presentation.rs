use super::*;
use std::borrow::Cow;

#[cfg(test)]
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub(crate) struct TypePresentationWork {
    pub(crate) conflict_lookups: usize,
    pub(crate) conflict_insertions: usize,
    pub(crate) child_lookups: usize,
    pub(crate) child_insertions: usize,
}

#[cfg(test)]
thread_local! {
    static TYPE_PRESENTATION_WORK: std::cell::Cell<TypePresentationWork> =
        const { std::cell::Cell::new(TypePresentationWork {
            conflict_lookups: 0,
            conflict_insertions: 0,
            child_lookups: 0,
            child_insertions: 0,
        }) };
}

#[cfg(test)]
pub(crate) fn reset_type_presentation_work() {
    TYPE_PRESENTATION_WORK.with(|work| work.set(TypePresentationWork::default()));
}

#[cfg(test)]
pub(crate) fn take_type_presentation_work() -> TypePresentationWork {
    TYPE_PRESENTATION_WORK.with(|work| work.replace(TypePresentationWork::default()))
}

#[cfg(test)]
fn update_type_presentation_work(update: impl FnOnce(&mut TypePresentationWork)) {
    TYPE_PRESENTATION_WORK.with(|work| {
        let mut current = work.get();
        update(&mut current);
        work.set(current);
    });
}

#[inline(always)]
fn record_type_presentation_conflict_lookup() {
    #[cfg(test)]
    update_type_presentation_work(|work| work.conflict_lookups += 1);
}

#[inline(always)]
fn record_type_presentation_conflict_insertion() {
    #[cfg(test)]
    update_type_presentation_work(|work| work.conflict_insertions += 1);
}

#[inline(always)]
fn record_type_presentation_child_lookup() {
    #[cfg(test)]
    update_type_presentation_work(|work| work.child_lookups += 1);
}

#[inline(always)]
fn record_type_presentation_child_insertions(inserted: usize) {
    #[cfg(test)]
    update_type_presentation_work(|work| work.child_insertions += inserted);
    #[cfg(not(test))]
    let _ = inserted;
}

#[derive(Clone, Default)]
struct TypePresentationState {
    conflicted: bool,
    children: Vec<TypePresentationState>,
}

impl Drop for TypePresentationState {
    fn drop(&mut self) {
        let mut pending = std::mem::take(&mut self.children);
        while let Some(mut state) = pending.pop() {
            pending.append(&mut state.children);
        }
    }
}

impl TypePresentationState {
    #[cfg(test)]
    fn retained_nodes(&self) -> usize {
        let mut count = 0;
        let mut pending = vec![self];
        while let Some(state) = pending.pop() {
            count += 1;
            pending.extend(&state.children);
        }
        count
    }
}

#[derive(Clone, Default)]
pub(crate) struct TypePresentationJoin {
    state: TypePresentationState,
}

impl TypePresentationJoin {
    pub(crate) fn merge(&mut self, joined: &mut Type, actual: &Type) -> bool {
        let mut changed = false;
        let mut pending = vec![(joined, actual, &mut self.state)];
        while let Some((joined, actual, state)) = pending.pop() {
            changed |= merge_type_presentation(joined, actual, state, &mut pending);
        }
        changed
    }

    pub(crate) fn absorb(&mut self, joined: &mut Type, other: &Self) -> bool {
        let mut changed = false;
        let mut pending = vec![(joined, &mut self.state, &other.state)];
        while let Some((joined, state, other)) = pending.pop() {
            if other.conflicted {
                if let Some((name, identity, _)) = mutable_presentation_named_parts(joined) {
                    let canonical = identity.rsplit("::").next().unwrap_or(name).to_string();
                    if *name != canonical {
                        *name = canonical.into();
                        changed = true;
                    }
                }
                state.conflicted = true;
            }
            prepare_presentation_children(state, other.children.len(), other.children.len());
            extend_presentation_state_children(&mut pending, joined, state, other);
        }
        changed
    }

    #[cfg(test)]
    pub(crate) fn retained_nodes(&self) -> usize {
        self.state.retained_nodes()
    }
}

fn mutable_presentation_named_parts(
    ty: &mut Type,
) -> Option<(&mut Cow<'static, str>, &str, &mut [Type])> {
    match ty {
        Type::Named {
            name,
            identity,
            args,
        }
        | Type::VariantRefinement {
            name,
            identity,
            args,
            ..
        } => Some((name, identity, args)),
        _ => None,
    }
}

fn extend_presentation_state_children<'a>(
    pending: &mut Vec<(
        &'a mut Type,
        &'a mut TypePresentationState,
        &'a TypePresentationState,
    )>,
    joined: &'a mut Type,
    state: &'a mut TypePresentationState,
    other: &'a TypePresentationState,
) {
    match joined {
        Type::InferenceSlot(_) | Type::RecoverySlot(_) => {}
        Type::Named { args, .. } | Type::VariantRefinement { args, .. } => {
            pending.extend(
                args.iter_mut()
                    .zip(&mut state.children)
                    .zip(&other.children)
                    .map(|((joined, state), other)| (joined, state, other)),
            );
        }
        Type::Record(fields) => {
            pending.extend(
                fields
                    .iter_mut()
                    .map(|(_, field)| field)
                    .zip(&mut state.children)
                    .zip(&other.children)
                    .map(|((joined, state), other)| (joined, state, other)),
            );
        }
        Type::Function {
            params,
            variadic,
            return_type,
            ..
        } => {
            extend_function_presentation_state_children(
                pending,
                MutableFunctionPresentationParts {
                    params,
                    variadic,
                    return_type,
                },
                state,
                other,
            );
        }
        Type::Unknown => {}
    }
}

fn extend_function_presentation_state_children<'a>(
    pending: &mut Vec<(
        &'a mut Type,
        &'a mut TypePresentationState,
        &'a TypePresentationState,
    )>,
    joined: MutableFunctionPresentationParts<'a>,
    state: &'a mut TypePresentationState,
    other: &'a TypePresentationState,
) {
    let MutableFunctionPresentationParts {
        params,
        variadic,
        return_type,
    } = joined;
    if other.children.is_empty() {
        return;
    }
    let parameter_count = params.len();
    let (parameter_states, remaining_states) = state.children.split_at_mut(parameter_count);
    let (other_parameter_states, other_remaining_states) = other
        .children
        .split_at(parameter_count.min(other.children.len()));
    let (variadic_states, return_states) = remaining_states.split_at_mut(1);
    let (other_variadic_states, other_return_states) =
        other_remaining_states.split_at(1.min(other_remaining_states.len()));
    pending.extend(
        params
            .iter_mut()
            .zip(parameter_states)
            .zip(other_parameter_states)
            .map(|((joined, state), other)| (joined, state, other)),
    );
    if let (Some(joined), Some(state), Some(other)) = (
        variadic.as_deref_mut(),
        variadic_states.first_mut(),
        other_variadic_states.first(),
    ) {
        pending.push((joined, state, other));
    }
    if let (Some(state), Some(other)) = (return_states.first_mut(), other_return_states.first()) {
        pending.push((return_type, state, other));
    }
}

fn merge_type_presentation<'a>(
    joined: &'a mut Type,
    actual: &'a Type,
    state: &'a mut TypePresentationState,
    pending: &mut Vec<(&'a mut Type, &'a Type, &'a mut TypePresentationState)>,
) -> bool {
    match (joined, actual) {
        (
            Type::Named {
                name: joined_name,
                identity: joined_identity,
                args: joined_args,
            }
            | Type::VariantRefinement {
                name: joined_name,
                identity: joined_identity,
                args: joined_args,
                ..
            },
            actual,
        ) => merge_named_type_presentation(
            joined_name,
            joined_identity,
            joined_args,
            actual,
            state,
            pending,
        ),
        (Type::Record(joined_fields), Type::Record(actual_fields)) => {
            merge_record_type_presentation(joined_fields, actual_fields, state, pending);
            false
        }
        (
            Type::Function {
                params: joined_params,
                variadic: joined_variadic,
                return_type: joined_return,
                ..
            },
            Type::Function {
                params: actual_params,
                variadic: actual_variadic,
                return_type: actual_return,
                ..
            },
        ) if joined_params.len() == actual_params.len() => {
            merge_function_type_presentation(
                MutableFunctionPresentationParts {
                    params: joined_params,
                    variadic: joined_variadic,
                    return_type: joined_return,
                },
                FunctionPresentationParts {
                    params: actual_params,
                    variadic: actual_variadic,
                    return_type: actual_return,
                },
                state,
                pending,
            );
            false
        }
        _ => false,
    }
}

fn merge_named_type_presentation<'a>(
    joined_name: &'a mut Cow<'static, str>,
    joined_identity: &str,
    joined_args: &'a mut [Type],
    actual: &'a Type,
    state: &'a mut TypePresentationState,
    pending: &mut Vec<(&'a mut Type, &'a Type, &'a mut TypePresentationState)>,
) -> bool {
    let Some((actual_name, actual_identity, actual_args)) = presentation_named_parts(actual) else {
        return false;
    };
    if !same_type_identity(joined_name, joined_identity, actual_name, actual_identity)
        || joined_args.len() != actual_args.len()
    {
        return false;
    }
    let canonical_name = joined_identity
        .rsplit("::")
        .next()
        .unwrap_or(joined_name)
        .to_string();
    let changed = reconcile_presentation_name(
        joined_name,
        actual_name,
        &canonical_name,
        &mut state.conflicted,
    );
    prepare_presentation_children(state, joined_args.len(), joined_args.len());
    pending.extend(
        joined_args
            .iter_mut()
            .zip(actual_args)
            .zip(state.children.iter_mut())
            .map(|((joined, actual), state)| (joined, actual, state)),
    );
    changed
}

fn merge_record_type_presentation<'a>(
    joined_fields: &'a mut [(String, Type)],
    actual_fields: &'a [(String, Type)],
    state: &'a mut TypePresentationState,
    pending: &mut Vec<(&'a mut Type, &'a Type, &'a mut TypePresentationState)>,
) {
    let actual_by_name = index_record_fields(actual_fields);
    let actual = joined_fields
        .iter()
        .map(|(name, _)| indexed_record_field(&actual_by_name, name))
        .collect::<Vec<_>>();
    let child_count = actual
        .iter()
        .rposition(Option::is_some)
        .map_or(0, |index| index + 1);
    prepare_presentation_children(
        state,
        child_count,
        actual.iter().filter(|actual| actual.is_some()).count(),
    );
    pending.extend(
        joined_fields
            .iter_mut()
            .zip(actual)
            .zip(state.children.iter_mut())
            .filter_map(|(((.., joined), actual), state)| {
                actual.map(|actual| (joined, actual, state))
            }),
    );
}

struct MutableFunctionPresentationParts<'a> {
    params: &'a mut [Type],
    variadic: &'a mut Option<Box<Type>>,
    return_type: &'a mut Type,
}

#[derive(Clone, Copy)]
struct FunctionPresentationParts<'a> {
    params: &'a [Type],
    variadic: &'a Option<Box<Type>>,
    return_type: &'a Type,
}

fn merge_function_type_presentation<'a>(
    joined: MutableFunctionPresentationParts<'a>,
    actual: FunctionPresentationParts<'a>,
    state: &'a mut TypePresentationState,
    pending: &mut Vec<(&'a mut Type, &'a Type, &'a mut TypePresentationState)>,
) {
    let variadic_count = usize::from(joined.variadic.is_some() && actual.variadic.is_some());
    let return_index = joined.params.len() + 1;
    prepare_presentation_children(
        state,
        return_index + 1,
        joined.params.len() + variadic_count + 1,
    );
    let (param_states, remaining_states) = state.children.split_at_mut(joined.params.len());
    let (variadic_states, return_states) = remaining_states.split_at_mut(1);
    pending.extend(
        joined
            .params
            .iter_mut()
            .zip(actual.params)
            .zip(param_states)
            .map(|((joined, actual), state)| (joined, actual, state)),
    );
    if let (Some(joined), Some(actual)) =
        (joined.variadic.as_deref_mut(), actual.variadic.as_deref())
    {
        pending.push((joined, actual, &mut variadic_states[0]));
    }
    pending.push((
        joined.return_type,
        actual.return_type,
        &mut return_states[0],
    ));
}

fn presentation_named_parts(ty: &Type) -> Option<(&str, &str, &[Type])> {
    match ty {
        Type::Named {
            name,
            identity,
            args,
        }
        | Type::VariantRefinement {
            name,
            identity,
            args,
            ..
        } => Some((name, identity, args)),
        _ => None,
    }
}

fn prepare_presentation_children(
    state: &mut TypePresentationState,
    required_len: usize,
    lookups: usize,
) {
    for _ in 0..lookups {
        record_type_presentation_child_lookup();
    }
    if state.children.len() < required_len {
        let inserted = required_len - state.children.len();
        record_type_presentation_child_insertions(inserted);
        state
            .children
            .resize_with(required_len, TypePresentationState::default);
    }
}

fn reconcile_presentation_name(
    joined: &mut Cow<'static, str>,
    actual: &str,
    canonical: &str,
    conflicted: &mut bool,
) -> bool {
    record_type_presentation_conflict_lookup();
    if *conflicted {
        if joined == canonical {
            return false;
        }
        *joined = canonical.to_string().into();
        return true;
    }
    if actual == canonical {
        return false;
    }
    if joined == canonical {
        *joined = actual.to_string().into();
        return true;
    }
    if joined == actual {
        return false;
    }
    *joined = canonical.to_string().into();
    *conflicted = true;
    record_type_presentation_conflict_insertion();
    true
}
