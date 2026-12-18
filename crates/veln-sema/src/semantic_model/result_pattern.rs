use std::collections::HashMap;

use veln_ast::{Pattern, PatternKind};

use super::{Binding, ResultRecovery};

// Recovery follows record fields and positional constructor payloads.
pub(crate) fn apply_result_paths_to_pattern(
    pattern: &Pattern,
    fact: &ResultRecovery,
    bindings: &mut [Binding],
    mut store: impl FnMut(&mut Binding, &ResultRecovery),
) {
    let mut by_name = bindings
        .iter_mut()
        .map(|binding| (binding.name.clone(), binding))
        .collect::<HashMap<_, _>>();
    fn apply(
        pattern: &Pattern,
        fact: &ResultRecovery,
        by_name: &mut HashMap<String, &mut Binding>,
        store: &mut impl FnMut(&mut Binding, &ResultRecovery),
    ) {
        match &pattern.kind {
            PatternKind::Binding(name) => {
                if let Some(binding) = by_name.get_mut(name) {
                    store(binding, fact);
                }
            }
            PatternKind::Record(fields) => {
                for field in fields {
                    apply(&field.pattern, &fact.field(&field.name), by_name, store);
                }
            }
            PatternKind::Constructor { args, .. } => {
                for (index, arg) in args.iter().enumerate() {
                    apply(arg, &fact.field(&index.to_string()), by_name, store);
                }
            }
            _ => {}
        }
    }
    apply(pattern, fact, &mut by_name, &mut store);
}
