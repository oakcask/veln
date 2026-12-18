use super::*;
use crate::semantic_model::{ResultRecovery, take_field_work};
use std::fmt::Write;
use veln_source::SourceFile;

#[derive(Debug)]
struct Work {
    visits: usize,
    retained: usize,
}

fn infer(source: String) -> (PrivateBindings, PrivateExprInference, Work) {
    let parsed = veln_syntax::parse(&SourceFile::new("main.veln", source));
    assert!(parsed.diagnostics.is_empty(), "{:?}", parsed.diagnostics);
    let module = veln_ast::lower_surface_ast(&parsed.tree);
    let function = &module.functions[0];
    let signatures = FunctionSignatureMap::default();
    let mut bindings = private_function_body_bindings(function, &signatures);
    let adts = AdtRegistry::from_module(&module);
    take_field_work();
    let (result, _) = infer_private_body_type(
        &function.body,
        None,
        None,
        None,
        &[],
        None,
        &mut bindings,
        Some(&signatures),
        &BTreeMap::new(),
        &adts,
        &mut 0,
    );
    let visits = take_field_work();
    let retained = ResultRecovery::count_nodes(bindings.iter().flat_map(|binding| {
        [
            &binding.private_recovery_only,
            &binding.selection_prefix_refusal,
        ]
        .into_iter()
        .chain(binding.private_selected_constraints.iter())
    }));
    (bindings, result, Work { visits, retained })
}

#[test]
fn recursive_constructor_reuses_joins_of_the_same_children() {
    let small = tree(10, true, 0);
    let large = tree(12, true, 0);
    assert!(large.visits > 12 && large.retained > 12, "{large:?}");
    assert!(
        large.visits <= 2 * small.visits && large.retained <= 2 * small.retained,
        "two additional levels: {small:?} -> {large:?}"
    );
    let independent = tree(12, false, 0);
    let admitted = tree(12, true, 1);
    assert_eq!(admitted.retained, 0, "{admitted:?}");
    eprintln!(
        "constructor joins: {small:?} -> {large:?}; independent: {independent:?}; admitted: {admitted:?}"
    );
}

fn tree(depth: usize, shared_child: bool, divisor: usize) -> Work {
    let mut text = format!(
        "type Tree\n Leaf(value: Int)\n Branch(left: Tree, right: Tree)\nend\n\
         fn producer(x: Int)\n let a_0 = Leaf(x % {divisor})\n"
    );
    for level in 1..=depth {
        let left = format!("a_{}", level - 1);
        let right = if shared_child { &left } else { "Leaf(1)" };
        writeln!(text, " let a_{level} = Branch({left}, {right})").unwrap();
    }
    writeln!(text, " a_{depth}\nend").unwrap();
    let (bindings, result, work) = infer(text);
    let constraints = &bindings.last().unwrap().private_selected_constraints;
    assert_eq!(constraints.is_some(), divisor == 0);
    let leaf = |first: &str| {
        let mut node = constraints
            .as_ref()
            .map_or_else(ResultRecovery::default, |fact| fact.field(first));
        for _ in 0..depth {
            node = node.field("0");
        }
        node.refusal()
    };
    let expected = if divisor == 0 {
        ValueRefusal::ZeroDivisor
    } else {
        ValueRefusal::None
    };
    assert_eq!(leaf("0"), expected);
    assert_eq!(
        leaf("1"),
        if shared_child {
            expected
        } else {
            ValueRefusal::None
        }
    );
    assert_eq!(result.value_refusal(), expected);
    assert_eq!(result.accepted, divisor != 0);
    work
}

#[test]
fn repeated_joins_of_saved_maps_retain_one_result() {
    let width = 96;
    let once = record_maps(width, 1, true);
    let repeated = record_maps(width, width, true);
    let more = record_maps(width, 2 * width, true);
    let wider = record_maps(2 * width, 2 * width, true);
    let fixed = record_maps(width, width, false);
    eprintln!(
        "record joins: once={once:?} repeated={repeated:?} more={more:?} wider={wider:?} fixed={fixed:?}"
    );
    assert_eq!(once.retained, repeated.retained);
    assert_eq!(once.retained, more.retained);
    // The inputs are already built: no additional field traversal for each
    // rejoin, even though every resulting local remains in scope.
    assert_eq!(once.visits, repeated.visits);
    assert_eq!(once.visits, more.visits);
    assert!(wider.visits < 3 * repeated.visits && wider.retained < 3 * repeated.retained);
    assert!(fixed.retained < repeated.retained);
}

#[test]
fn checker_shares_join_work_across_recovery_queries() {
    fn check(width: usize, repeats: usize) -> usize {
        let text = record_maps_source(width, repeats, true);
        let parsed = veln_syntax::parse(&SourceFile::new("main.veln", text));
        assert!(parsed.diagnostics.is_empty(), "{:?}", parsed.diagnostics);
        let module = veln_ast::lower_surface_ast(&parsed.tree);
        take_field_work();
        let diagnostics = crate::analyze_surface_module(&module);
        let work = take_field_work();
        assert_eq!(diagnostics.len(), 2 * width, "{diagnostics:?}");
        assert!(diagnostics.iter().all(|d| d.id == "type.remainder_by_zero"));
        work
    }

    let width = 96;
    let once = check(width, 1);
    let repeated = check(width, width);
    let more = check(width, 2 * width);
    eprintln!("checker joins: once={once} repeated={repeated} more={more}");
    // Rechecking a different let can do constant work, but must not
    // traverse both saved maps again for every result binding.
    assert!(more <= repeated + 16 * width);
}

fn record_maps_source(width: usize, repeats: usize, distinct: bool) -> String {
    let mut text =
        String::from("fn producer(flag: Bool, x: Int)\n let a_0 = {clean: x}\n let b_0 = a_0\n");
    for previous in 0..width {
        for (name, side) in [('a', 0), ('b', 1)] {
            let field = if distinct { 2 * previous + side } else { side };
            writeln!(
                text,
                " let {name}_{} = if flag\n  {name}_{previous}\n else\n  {{f_{field:04}: x % 0}}\n end",
                previous + 1,
            )
            .unwrap();
        }
    }
    for i in 0..repeats {
        writeln!(
            text,
            " let r_{i} = if flag\n  a_{width}\n else\n  b_{width}\n end"
        )
        .unwrap();
    }
    writeln!(text, " r_{}.clean\nend", repeats - 1).unwrap();
    text
}

fn record_maps(width: usize, repeats: usize, distinct: bool) -> Work {
    let (bindings, result, work) = infer(record_maps_source(width, repeats, distinct));
    let prefix =
        |name: &str| &bindings[bindings.visible_index(name).unwrap()].selection_prefix_refusal;
    let a = prefix(&format!("a_{width}"));
    let b = prefix(&format!("b_{width}"));
    let r = prefix(&format!("r_{}", repeats - 1));
    for i in 0..if distinct { width } else { 1 } {
        let left = format!("f_{:04}", 2 * i);
        let right = format!("f_{:04}", 2 * i + 1);
        assert!(a.field(&left).has_recovery() && !a.field(&right).has_recovery());
        assert!(b.field(&right).has_recovery() && !b.field(&left).has_recovery());
        assert!(r.field(&left).has_recovery() && r.field(&right).has_recovery());
    }
    assert!(!prefix("a_0").has_recovery());
    assert_eq!(result.ty, Type::int());
    assert_eq!(result.value_refusal(), ValueRefusal::None);
    assert!(!result.accepted);
    work
}
