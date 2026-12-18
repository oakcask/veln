use std::collections::HashMap;

use veln_ast::{Pattern, PatternKind};

use super::{Binding, ResultRecovery, Type};

// A known record cannot test or bind an absent field. Do not force a
// deferred join for such a path, but retain whole-value refusal and do not
// treat an unknown shape as proof of absence.
pub(crate) fn select_pattern_field<'a>(
    ty: Option<&'a Type>,
    fact: &ResultRecovery,
    name: &str,
) -> (Option<&'a Type>, ResultRecovery) {
    let field = ty.and_then(|ty| ty.record_field(name));
    let selected = if field.is_none() && matches!(ty, Some(Type::Record(_))) && !fact.is_whole() {
        ResultRecovery::default()
    } else {
        fact.field(name)
    };
    (field, selected)
}

// Recovery follows record fields and positional constructor payloads.
pub(crate) fn apply_result_paths_to_pattern(
    pattern: &Pattern,
    ty: Option<&Type>,
    fact: &ResultRecovery,
    bindings: &mut [Binding],
    mut store: impl FnMut(&mut Binding, &ResultRecovery),
) {
    if bindings.is_empty() {
        return;
    }
    let mut by_name = bindings
        .iter_mut()
        .map(|binding| (binding.name.clone(), binding))
        .collect::<HashMap<_, _>>();
    fn apply(
        pattern: &Pattern,
        ty: Option<&Type>,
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
                    let (ty, selected) = select_pattern_field(ty, fact, &field.name);
                    apply(&field.pattern, ty, &selected, by_name, store);
                }
            }
            PatternKind::Constructor { args, .. } => {
                for (index, arg) in args.iter().enumerate() {
                    apply(arg, None, &fact.field(&index.to_string()), by_name, store);
                }
            }
            _ => {}
        }
    }
    apply(pattern, ty, fact, &mut by_name, &mut store);
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::semantic_model::ValueRefusal;

    #[test]
    fn record_pattern_field_selection_preserves_whole_and_unknown_recovery() {
        let prefix = ResultRecovery::whole(ValueRefusal::ZeroDivisor);
        let record = ResultRecovery::record(vec![("bad".into(), prefix.clone())]);
        let ty = Type::Record(vec![
            ("bad".into(), Type::int()),
            ("good".into(), Type::bool()),
        ]);
        for (label, ty, root, name, selected_type, refusal) in [
            (
                "refused field",
                &ty,
                &record,
                "bad",
                Some(Type::int()),
                ValueRefusal::ZeroDivisor,
            ),
            (
                "independent sibling",
                &ty,
                &record,
                "good",
                Some(Type::bool()),
                ValueRefusal::None,
            ),
            (
                "known absence",
                &ty,
                &record,
                "absent",
                None,
                ValueRefusal::None,
            ),
            (
                "unknown record",
                &Type::Unknown,
                &record,
                "bad",
                None,
                ValueRefusal::ZeroDivisor,
            ),
            (
                "whole refusal",
                &ty,
                &prefix,
                "absent",
                None,
                ValueRefusal::ZeroDivisor,
            ),
        ] {
            let (selected, fact) = select_pattern_field(Some(ty), root, name);
            assert_eq!(
                (selected.cloned(), fact.refusal()),
                (selected_type, refusal),
                "{label}"
            );
        }
    }
}
