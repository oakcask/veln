//! Scoped test observations, not admission or lowering evidence.
use crate::semantic_model::Type;
use std::cell::RefCell;
use std::collections::BTreeMap;
use veln_ast::Expr;
use veln_source::SourcePath;

type Observations = BTreeMap<(SourcePath, usize, usize), Type>;
thread_local! {
    static ACTIVE: RefCell<Option<Observations>> = const { RefCell::new(None) };
}

pub(crate) fn with_call_type_observations<T>(run: impl FnOnce() -> T) -> (T, Observations) {
    struct Restore(Option<Observations>);
    impl Drop for Restore {
        fn drop(&mut self) {
            ACTIVE.with_borrow_mut(|active| *active = self.0.take());
        }
    }
    let previous = ACTIVE.with_borrow_mut(|active| active.replace(BTreeMap::new()));
    let _restore = Restore(previous);
    let result = run();
    let observations = ACTIVE.with_borrow_mut(|active| active.take().unwrap());
    (result, observations)
}

pub(super) fn record(expr: &Expr, ty: &Type) {
    ACTIVE.with_borrow_mut(|active| {
        if let Some(observations) = active {
            observations.insert(
                (
                    expr.span.file.clone(),
                    expr.span.start.offset,
                    expr.span.end.offset,
                ),
                ty.clone(),
            );
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn observation_scope_restores_nested_state_and_unwinds_without_leaking() {
        let key = (SourcePath::new("main.veln"), 0, 1);
        let ((), outer) = with_call_type_observations(|| {
            ACTIVE.with_borrow_mut(|active| {
                active.as_mut().unwrap().insert(key.clone(), Type::int());
            });
            let ((), inner) = with_call_type_observations(|| {
                ACTIVE.with_borrow_mut(|active| {
                    active.as_mut().unwrap().insert(key.clone(), Type::bool());
                });
            });
            assert_eq!(inner.get(&key), Some(&Type::bool()));
            let panic =
                std::panic::catch_unwind(|| with_call_type_observations(|| panic!("test unwind")));
            assert!(panic.is_err());
        });
        assert_eq!(outer.get(&key), Some(&Type::int()));
        ACTIVE.with_borrow(|active| assert!(active.is_none()));
    }
}
