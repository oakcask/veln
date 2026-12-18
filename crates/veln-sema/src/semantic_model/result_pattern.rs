use std::collections::HashMap;

use veln_ast::{Pattern, PatternKind};

use super::{Binding, ResultRecovery};

// Recovery follows record fields and positional constructor payloads.
pub(crate) fn apply_result_paths_to_pattern(
    pattern: &Pattern,
    fact: &ResultRecovery,
    bindings: &mut [Binding],
    store: impl FnMut(&mut Binding, &ResultRecovery),
) {
    apply_selected_paths_to_pattern(pattern, fact, bindings, ResultRecovery::field, store);
}

pub(crate) fn apply_selected_paths_to_pattern<F>(
    pattern: &Pattern,
    fact: &F,
    bindings: &mut [Binding],
    select: impl Fn(&F, &str) -> F,
    mut store: impl FnMut(&mut Binding, &F),
) {
    let mut by_name = bindings
        .iter_mut()
        .map(|binding| (binding.name.clone(), binding))
        .collect::<HashMap<_, _>>();
    fn apply<F>(
        pattern: &Pattern,
        fact: &F,
        by_name: &mut HashMap<String, &mut Binding>,
        select: &impl Fn(&F, &str) -> F,
        store: &mut impl FnMut(&mut Binding, &F),
    ) {
        match &pattern.kind {
            PatternKind::Binding(name) => {
                if let Some(binding) = by_name.get_mut(name) {
                    store(binding, fact);
                }
            }
            PatternKind::Record(fields) => {
                for field in fields {
                    apply(
                        &field.pattern,
                        &select(fact, &field.name),
                        by_name,
                        select,
                        store,
                    );
                }
            }
            PatternKind::Constructor { args, .. } => {
                for (index, arg) in args.iter().enumerate() {
                    apply(
                        arg,
                        &select(fact, &index.to_string()),
                        by_name,
                        select,
                        store,
                    );
                }
            }
            _ => {}
        }
    }
    apply(pattern, fact, &mut by_name, &select, &mut store);
}
