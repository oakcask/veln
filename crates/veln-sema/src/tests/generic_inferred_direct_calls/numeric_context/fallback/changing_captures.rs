use super::*;

// Distinct captures change the reference set at every arithmetic prefix. The
// alias variant also changes the remapped equivalence-class membership.
fn changing_local_source(aliases: bool, deferred: bool, terms: usize, element: &str) -> String {
    let names = (0..terms).map(|i| format!("x{i}")).collect::<Vec<_>>();
    let mut source = "fn caller() -> ()\n let x0 = []\n".to_owned();
    for name in &names[1..] {
        source.push_str(&format!(
            " let {name} = {}\n",
            if aliases { "x0" } else { "[]" }
        ));
    }
    let expression = names
        .iter()
        .map(|name| format!("(if true\n vec_len({name})\nelse\n vec_len({name})\nend)"))
        .collect::<Vec<_>>()
        .join(" + ");
    if deferred {
        source.push_str(" defer\n");
    }
    source.push_str(&format!(" let sum = {expression}\n ()\n"));
    if deferred {
        source.push_str(" end\n");
    }
    if !element.is_empty() {
        let mut sorted = names;
        sorted.sort();
        for (i, name) in sorted.iter().enumerate() {
            source.push_str(&format!(" let fixed{i}: Vec<{element}> = {name}\n"));
        }
    }
    source.push_str(" ()\nend\n");
    source
}

#[test]
fn changing_pending_locals_bound_fallback_preparation() {
    bound_fallback_preparation(false, false);
}

#[test]
fn changing_pending_locals_deferred_bound_fallback_preparation() {
    bound_fallback_preparation(false, true);
}

#[test]
fn changing_pending_aliases_bound_fallback_preparation() {
    bound_fallback_preparation(true, false);
}

#[test]
fn changing_pending_aliases_deferred_bound_fallback_preparation() {
    bound_fallback_preparation(true, true);
}

fn bound_fallback_preparation(aliases: bool, deferred: bool) {
    let label = format!(
        "changing-{}-{}",
        if aliases { "aliases" } else { "locals" },
        if deferred { "defer" } else { "normal" }
    );
    let mut previous: Option<[usize; 5]> = None;
    for terms in SIZES {
        let work = measure(
            &label,
            terms,
            &parsed_module(&changing_local_source(aliases, deferred, terms, "Int")),
            false,
        );
        if let Some(previous) = previous {
            for category in 0..CATEGORIES.len() {
                assert!(
                    work[category] <= previous[category] * 4 + 64,
                    "{label} terms={terms} category={}: {previous:?} -> {work:?}",
                    CATEGORIES[category]
                );
            }
        }
        previous = Some(work);
    }
}

macro_rules! checked_captures_test {
    ($name:ident, $aliases:expr, $deferred:expr) => {
        #[test]
        fn $name() {
            check_completed_captures($aliases, $deferred);
        }
    };
}
checked_captures_test!(
    changing_pending_captures_preserve_completion_and_checked_lowering,
    false,
    false
);
checked_captures_test!(
    changing_pending_deferred_locals_preserve_checked_lowering,
    false,
    true
);
checked_captures_test!(
    changing_pending_aliases_preserve_checked_lowering,
    true,
    false
);
checked_captures_test!(
    changing_pending_deferred_aliases_preserve_checked_lowering,
    true,
    true
);

fn check_completed_captures(aliases: bool, deferred: bool) {
    // The largest scaling input must also reach both checked forms.
    // A different later element type independently guards against
    // numeric discovery silently fixing the vector element to Int.
    for (terms, annotation, element) in [(128, "Int", Type::int()), (3, "String", Type::string())] {
        let source = changing_local_source(aliases, deferred, terms, annotation);
        let module = parsed_module(&source);
        let lowered = lower_checked_surface_module(&module);
        assert!(lowered.diagnostics.is_empty(), "{:#?}", lowered.diagnostics);
        let core = lowered.core.expect("completed vectors reach core");
        let ir = lowered.ir.expect("completed vectors reach typed IR");
        let caller = core.functions.iter().find(|f| f.name == "caller").unwrap();
        let typed = ir.functions.iter().find(|f| f.name == "caller").unwrap();
        let vector = crate::type_lowering::core_type(&Type::vec(element));
        assert_completed_vectors(&caller.body, &typed.body, &vector, terms);
        if deferred {
            assert_deferred_vectors(caller, typed, terms);
        } else {
            assert_numeric_sum(&caller.body, &typed.body);
        }
    }
}

fn assert_completed_vectors(
    core: &[veln_core::CoreStmt],
    ir: &[veln_ir::IrStmt],
    vector: &veln_core::CoreType,
    terms: usize,
) {
    let core_fixed = core
        .iter()
        .filter_map(|s| match &s.kind {
            CoreStmtKind::Let { name, ty, expr } if name.starts_with("fixed") => {
                Some((ty, &expr.ty))
            }
            _ => None,
        })
        .collect::<Vec<_>>();
    let ir_fixed = ir
        .iter()
        .filter_map(|s| match &s.kind {
            veln_ir::IrStmtKind::Let { name, ty, value } if name.starts_with("fixed") => {
                Some((ty, &value.ty))
            }
            _ => None,
        })
        .collect::<Vec<_>>();
    assert_eq!(core_fixed.len(), terms);
    assert!(core_fixed.iter().all(|pair| *pair == (vector, vector)));
    assert_eq!(ir_fixed, core_fixed);
}

fn assert_deferred_vectors(
    caller: &veln_core::CoreFunction,
    typed: &veln_ir::IrFunction,
    terms: usize,
) {
    let block = caller
        .body
        .iter()
        .find_map(|s| match &s.kind {
            CoreStmtKind::Defer(block) => Some(block),
            _ => None,
        })
        .unwrap();
    let ir_block = typed
        .body
        .iter()
        .find_map(|s| match &s.kind {
            veln_ir::IrStmtKind::Defer(block) => Some(block),
            _ => None,
        })
        .unwrap();
    assert_eq!(block.captures.len(), terms);
    assert_eq!(ir_block.captures.len(), terms);
    let pending = crate::type_lowering::core_type(&Type::vec(Type::Unknown));
    for (capture, typed_capture) in block.captures.iter().zip(&ir_block.captures) {
        assert_eq!(capture.ty, pending);
        assert_eq!(typed_capture.ty, pending);
        assert_eq!(capture.name, typed_capture.name);
    }
    assert_numeric_sum(&block.body, &ir_block.body);
}

#[test]
fn changing_pending_captures_still_need_element_constraints() {
    for aliases in [false, true] {
        for deferred in [false, true] {
            let (_, diagnostics) = analyze(&changing_local_source(aliases, deferred, 3, ""));
            assert!(!diagnostics.is_empty());
            assert!(
                diagnostics
                    .iter()
                    .all(|d| d.id == "type.local_inference_incomplete"),
                "{diagnostics:#?}"
            );
        }
    }
}

#[test]
fn changing_pending_captures_keep_completion_between_evaluated_siblings() {
    for aliases in [false, true] {
        for deferred in [false, true] {
            let sum = " let sum = (if true\n vec_len(x0)\nelse\n vec_len(x1)\nend) + (begin\n let fixed: Vec<Float> = x1\n 1\nend) + first(x1)\n ()\n";
            let body: String = if deferred {
                format!(" defer\n{sum} end\n")
            } else {
                sum.into()
            };
            let source = format!(
                "fn first<T>(values: Vec<T>) -> T\n first<T>(values)\nend\n fn caller() -> ()\n let x0 = []\n let x1 = {}\n {body} let fixed: Vec<{}> = x0\n ()\nend\n",
                if aliases { "x0" } else { "[]" },
                if aliases { "Float" } else { "String" }
            );
            let lowered = lower_checked_surface_module(&parsed_module(&source));
            assert!(
                lowered.diagnostics.is_empty(),
                "{source}\n{:#?}",
                lowered.diagnostics
            );
            let core = lowered.core.unwrap();
            let caller = core.functions.iter().find(|f| f.name == "caller").unwrap();
            let body: &[veln_core::CoreStmt] = if deferred {
                &caller
                    .body
                    .iter()
                    .find_map(|s| match &s.kind {
                        CoreStmtKind::Defer(block) => Some(block),
                        _ => None,
                    })
                    .unwrap()
                    .body
            } else {
                &caller.body
            };
            let sum = body
                .iter()
                .find(|s| matches!(&s.kind, CoreStmtKind::Let { name, .. } if name == "sum"))
                .unwrap();
            assert_lowered_type(sum, &Type::float());
            assert!(lowered.ir.is_some());
        }
    }
}
