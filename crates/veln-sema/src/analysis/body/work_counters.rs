use super::*;

#[cfg(test)]
pub(super) fn record_alias_group_created() {
    transparent_alias_work::group_created();
}

#[cfg(not(test))]
pub(super) fn record_alias_group_created() {}

#[cfg(test)]
pub(super) fn record_alias_group_released() {
    transparent_alias_work::group_released();
}

#[cfg(not(test))]
pub(super) fn record_alias_group_released() {}

#[cfg(test)]
pub(super) fn record_alias_member_retained() {
    transparent_alias_work::member_retained();
}

#[cfg(not(test))]
pub(super) fn record_alias_member_retained() {}

#[cfg(test)]
pub(super) fn record_alias_member_released() {
    transparent_alias_work::member_released();
}

#[cfg(not(test))]
pub(super) fn record_alias_member_released() {}

#[cfg(test)]
pub(super) fn record_alias_group_lookup() {
    transparent_alias_work::group_lookup();
}

#[cfg(not(test))]
pub(super) fn record_alias_group_lookup() {}

#[cfg(test)]
pub(super) fn record_alias_member_lookup() {
    transparent_alias_work::member_lookup();
}

#[cfg(not(test))]
pub(super) fn record_alias_member_lookup() {}

#[cfg(test)]
pub(super) fn record_alias_refinement_retained() {
    transparent_alias_work::refinement_retained();
}

#[cfg(not(test))]
pub(super) fn record_alias_refinement_retained() {}

#[cfg(test)]
pub(super) fn record_alias_refinement_released() {
    transparent_alias_work::refinement_released();
}

#[cfg(not(test))]
pub(super) fn record_alias_refinement_released() {}

#[cfg(test)]
pub(super) fn record_stable_place_root_created() {
    stable_place_work::root_created();
}

#[cfg(not(test))]
pub(super) fn record_stable_place_root_created() {}

#[cfg(test)]
pub(super) fn record_stable_place_key_created() {
    stable_place_work::key_created();
}

#[cfg(not(test))]
pub(super) fn record_stable_place_key_created() {}

#[cfg(test)]
pub(super) fn record_stable_place_key_lookup() {
    stable_place_work::key_lookup();
}

#[cfg(not(test))]
pub(super) fn record_stable_place_key_lookup() {}

#[cfg(test)]
pub(super) fn record_stable_place_segment_discovered() {
    stable_place_work::segment_discovered();
}

#[cfg(not(test))]
pub(super) fn record_stable_place_segment_discovered() {}

#[cfg(test)]
pub(super) fn clone_stable_place_feasible_type(ty: &Type) -> Type {
    let (cloned, nodes) = crate::semantic_model::measure_type_clone_nodes(|| ty.clone());
    stable_place_work::feasible_type_nodes_cloned(nodes);
    cloned
}

#[cfg(not(test))]
pub(super) fn clone_stable_place_feasible_type(ty: &Type) -> Type {
    ty.clone()
}

#[cfg(test)]
pub(super) fn record_stable_place_refinement_retained() {
    stable_place_work::refinement_retained();
}

#[cfg(not(test))]
pub(super) fn record_stable_place_refinement_retained() {}

#[cfg(test)]
pub(super) fn record_stable_place_refinement_released() {
    stable_place_work::refinement_released();
}

#[cfg(not(test))]
pub(super) fn record_stable_place_refinement_released() {}

#[cfg(test)]
#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct TransparentAliasWork {
    pub(crate) group_lookups: usize,
    pub(crate) member_lookups: usize,
    pub(crate) groups_created: usize,
    pub(crate) peak_retained_groups: usize,
    pub(crate) peak_retained_members: usize,
    pub(crate) peak_active_refinements: usize,
    pub(crate) retained_groups: usize,
    pub(crate) retained_members: usize,
    pub(crate) active_refinements: usize,
}

#[cfg(test)]
pub(crate) fn reset_transparent_alias_work() {
    transparent_alias_work::reset();
}

#[cfg(test)]
pub(crate) fn take_transparent_alias_work() -> TransparentAliasWork {
    transparent_alias_work::take()
}

#[cfg(test)]
#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct StablePlaceWork {
    pub(crate) key_lookups: usize,
    pub(crate) segments_discovered: usize,
    pub(crate) roots_created: usize,
    pub(crate) keys_created: usize,
    pub(crate) feasible_type_clone_nodes: usize,
    pub(crate) peak_retained_roots: usize,
    pub(crate) peak_retained_keys: usize,
    pub(crate) peak_active_refinements: usize,
    pub(crate) peak_active_frames: usize,
    pub(crate) retained_roots: usize,
    pub(crate) retained_keys: usize,
    pub(crate) active_refinements: usize,
    pub(crate) active_frames: usize,
}

#[cfg(test)]
thread_local! {
    static ORDERED_HANDLER_EFFECT_WORK: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

#[cfg(test)]
pub(crate) fn reset_ordered_handler_effect_work() {
    ORDERED_HANDLER_EFFECT_WORK.set(0);
}

#[cfg(test)]
pub(crate) fn take_ordered_handler_effect_work() -> usize {
    ORDERED_HANDLER_EFFECT_WORK.replace(0)
}

#[cfg(test)]
pub(super) fn record_ordered_handler_effect_work() {
    ORDERED_HANDLER_EFFECT_WORK.set(ORDERED_HANDLER_EFFECT_WORK.get() + 1);
}

#[cfg(not(test))]
pub(super) fn record_ordered_handler_effect_work() {}

#[cfg(test)]
pub(crate) fn reset_stable_place_work() {
    stable_place_work::reset();
}

#[cfg(test)]
pub(crate) fn take_stable_place_work() -> StablePlaceWork {
    stable_place_work::take()
}

#[cfg(test)]
pub(super) mod transparent_alias_work {
    use super::TransparentAliasWork;
    use std::cell::Cell;

    thread_local! {
        static WORK: Cell<TransparentAliasWork> = Cell::new(TransparentAliasWork::default());
    }

    fn update(f: impl FnOnce(&mut TransparentAliasWork)) {
        WORK.set({
            let mut work = WORK.get();
            f(&mut work);
            work
        });
    }

    pub(in crate::analysis::body) fn reset() {
        WORK.set(TransparentAliasWork::default());
    }

    pub(in crate::analysis::body) fn take() -> TransparentAliasWork {
        WORK.replace(TransparentAliasWork::default())
    }

    pub(in crate::analysis::body) fn group_created() {
        update(|work| {
            work.groups_created += 1;
            work.retained_groups += 1;
            work.peak_retained_groups = work.peak_retained_groups.max(work.retained_groups);
        });
    }

    pub(in crate::analysis::body) fn group_released() {
        update(|work| work.retained_groups -= 1);
    }

    pub(in crate::analysis::body) fn member_retained() {
        update(|work| {
            work.retained_members += 1;
            work.peak_retained_members = work.peak_retained_members.max(work.retained_members);
        });
    }

    pub(in crate::analysis::body) fn member_released() {
        update(|work| work.retained_members -= 1);
    }

    pub(in crate::analysis::body) fn group_lookup() {
        update(|work| work.group_lookups += 1);
    }

    pub(in crate::analysis::body) fn member_lookup() {
        update(|work| work.member_lookups += 1);
    }

    pub(in crate::analysis::body) fn refinement_retained() {
        update(|work| {
            work.active_refinements += 1;
            work.peak_active_refinements =
                work.peak_active_refinements.max(work.active_refinements);
        });
    }

    pub(in crate::analysis::body) fn refinement_released() {
        update(|work| work.active_refinements -= 1);
    }
}

#[cfg(test)]
pub(super) mod stable_place_work {
    use super::{StablePlaceKey, StablePlaceWork};
    use std::cell::Cell;
    use std::collections::HashMap;

    thread_local! {
        static WORK: Cell<StablePlaceWork> = Cell::new(StablePlaceWork::default());
    }

    fn update(f: impl FnOnce(&mut StablePlaceWork)) {
        WORK.set({
            let mut work = WORK.get();
            f(&mut work);
            work
        });
    }

    pub(in crate::analysis::body) fn reset() {
        WORK.set(StablePlaceWork::default());
    }

    pub(in crate::analysis::body) fn take() -> StablePlaceWork {
        WORK.replace(StablePlaceWork::default())
    }

    pub(in crate::analysis::body) fn root_created() {
        update(|work| {
            work.roots_created += 1;
            work.retained_roots += 1;
            work.peak_retained_roots = work.peak_retained_roots.max(work.retained_roots);
        });
    }

    pub(in crate::analysis::body) fn key_created() {
        update(|work| {
            work.keys_created += 1;
            work.retained_keys += 1;
            work.peak_retained_keys = work.peak_retained_keys.max(work.retained_keys);
        });
    }

    pub(in crate::analysis::body) fn key_lookup() {
        update(|work| work.key_lookups += 1);
    }

    pub(in crate::analysis::body) fn segment_discovered() {
        update(|work| work.segments_discovered += 1);
    }

    pub(in crate::analysis::body) fn feasible_type_nodes_cloned(nodes: usize) {
        update(|work| work.feasible_type_clone_nodes += nodes);
    }

    pub(in crate::analysis::body) fn refinement_retained() {
        update(|work| {
            work.active_refinements += 1;
            work.active_frames += 1;
            work.peak_active_refinements =
                work.peak_active_refinements.max(work.active_refinements);
            work.peak_active_frames = work.peak_active_frames.max(work.active_frames);
        });
    }

    pub(in crate::analysis::body) fn refinement_released() {
        update(|work| {
            work.active_refinements -= 1;
            work.active_frames -= 1;
        });
    }

    pub(in crate::analysis::body) fn release_keys(keys: &HashMap<StablePlaceKey, usize>) {
        let roots = keys
            .keys()
            .filter(|key| {
                matches!(
                    key,
                    StablePlaceKey::Root(_) | StablePlaceKey::ModuleValue(_)
                )
            })
            .count();
        let fields = keys.len() - roots;
        update(|work| {
            work.retained_roots -= roots;
            work.retained_keys -= fields;
        });
    }
}
