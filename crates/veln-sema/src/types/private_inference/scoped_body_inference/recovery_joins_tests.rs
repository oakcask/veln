use super::*;
use crate::semantic_model::{ResultRecovery, take_deferred_work, take_field_work};
use std::fmt::Write;
use veln_source::SourceFile;

#[derive(Debug)]
struct Work {
    visits: usize,
    retained: usize,
}

fn parse_module(source: String) -> veln_ast::SurfaceModule {
    let parsed = veln_syntax::parse(&SourceFile::new("main.veln", source));
    assert!(parsed.diagnostics.is_empty(), "{:?}", parsed.diagnostics);
    veln_ast::lower_surface_ast(&parsed.tree)
}

fn infer(source: String) -> (PrivateBindings, PrivateExprInference, Work) {
    let module = parse_module(source);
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
    let retained = ResultRecovery::count_nodes(
        binding_recovery_roots(&bindings)
            .chain([&result.recovery_only, &result.selection_prefix_refusal])
            .chain(result.selected_constraints.iter()),
    );
    (bindings, result, Work { visits, retained })
}

fn binding_recovery_roots(bindings: &[Binding]) -> impl Iterator<Item = &ResultRecovery> {
    bindings.iter().flat_map(|binding| {
        [
            &binding.private_recovery_only,
            &binding.selection_prefix_refusal,
        ]
        .into_iter()
        .chain(binding.private_selected_constraints.iter())
    })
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

#[derive(Clone, Copy, Debug)]
enum DeepTree {
    SingleRefused,
    JoinedRefused,
    JoinedAdmitted,
}

impl DeepTree {
    fn chains(self) -> &'static [char] {
        match self {
            Self::SingleRefused => &['a'],
            Self::JoinedRefused | Self::JoinedAdmitted => &['a', 'b'],
        }
    }

    fn zero_divisors(self) -> usize {
        match self {
            Self::SingleRefused => 1,
            Self::JoinedRefused => 2,
            Self::JoinedAdmitted => 0,
        }
    }

    fn source(self, depth: usize, return_annotation: &str) -> String {
        let divisor = usize::from(self.zero_divisors() == 0);
        let mut text = format!(
            "type Tree\n Leaf(value: Int)\n Branch(left: Tree, right: Tree)\nend\n\
             fn producer(flag: Bool, x: Int){return_annotation}\n"
        );
        for name in self.chains() {
            writeln!(text, " let {name}_0 = Leaf(x / {divisor})").unwrap();
            for prev in 0..depth {
                writeln!(
                    text,
                    " let {name}_{} = Branch({name}_{prev}, {name}_{prev})",
                    prev + 1
                )
                .unwrap();
            }
        }
        if let Self::SingleRefused = self {
            writeln!(text, " a_{depth}\nend").unwrap();
        } else {
            writeln!(text, " if flag\n  a_{depth}\n else\n  b_{depth}\n end\nend").unwrap();
        }
        text
    }

    fn assert_paths(self, root: &ResultRecovery, depth: usize) {
        if self.zero_divisors() == 0 {
            assert!(!root.has_recovery());
            return;
        }
        // Check both sides of the first payload selection. Alternate sides
        // deeper down, then distinguish the sole Leaf payload from a missing one.
        for first in 0..2 {
            let mut current = root.clone();
            for level in 0..depth {
                assert!(!current.is_whole(), "early whole refusal at level {level}");
                current = current.field(if (first + level) % 2 == 0 { "0" } else { "1" });
            }
            assert!(
                !current.field("1").has_recovery(),
                "Leaf has no second payload"
            );
            let value = current.field("0");
            assert!(value.is_whole());
            assert_eq!(value.refusal(), ValueRefusal::ZeroDivisor);
        }
    }

    fn assert_bound_paths(self, bindings: &[Binding], depth: usize) {
        let last = |name| {
            let name = format!("{name}_{depth}");
            bindings
                .iter()
                .find(|binding| binding.name == name)
                .unwrap()
        };
        for &name in self.chains() {
            let binding = last(name);
            assert_eq!(
                binding.argument_refusal(),
                if self.zero_divisors() == 0 {
                    ValueRefusal::None
                } else {
                    ValueRefusal::ZeroDivisor
                }
            );
            self.assert_paths(&binding.private_recovery_only, depth);
            if self.zero_divisors() != 0 {
                let selected = binding.private_selected_constraints.as_ref().unwrap();
                self.assert_paths(selected, depth);
            }
        }
        if let Self::JoinedRefused = self {
            assert!(
                !last('a')
                    .private_recovery_only
                    .shares_root(&last('b').private_recovery_only)
            );
        }
    }
}

fn assert_linear_deep_tree_work(measure: impl Fn(DeepTree, usize) -> Work) {
    for shape in [
        DeepTree::SingleRefused,
        DeepTree::JoinedRefused,
        DeepTree::JoinedAdmitted,
    ] {
        // Fail at the first over-budget depth rather than risk running the
        // larger inputs with an already regressed recovery implementation.
        for depth in [256, 512, 1024] {
            eprintln!("{shape:?} depth={depth}");
            let work = measure(shape, depth);
            eprintln!("{work:?}");
            if shape.zero_divisors() == 0 {
                assert_eq!(work.retained, 0);
                assert_eq!(work.visits, 0);
            } else {
                let levels = (depth + 1) * shape.chains().len();
                assert!(work.visits >= levels);
                assert!(work.retained >= levels);
                // A level contributes two ordinal edges and their map nodes.
                // Allow constant work from the terminal join and checker queries.
                assert!(
                    work.visits <= 16 * levels && work.retained <= 8 * levels,
                    "{shape:?} depth={depth}: repeated work over the saved graph: {work:?}"
                );
            }
        }
    }
}

#[test]
fn private_constructor_chain_recovery_scales_with_depth() {
    assert_linear_deep_tree_work(|shape, depth| {
        let (bindings, tail, work) = infer(shape.source(depth, ""));
        let admitted = shape.zero_divisors() == 0;
        assert_eq!(tail.accepted, admitted);
        assert_eq!(
            tail.value_refusal(),
            if admitted {
                ValueRefusal::None
            } else {
                ValueRefusal::ZeroDivisor
            }
        );
        shape.assert_paths(&tail.selected_argument_recovery(&bindings), depth);
        shape.assert_bound_paths(&bindings, depth);
        work
    });
}

#[test]
fn isolated_body_checker_constructor_chain_recovery_scales_with_depth() {
    assert_linear_deep_tree_work(|shape, depth| {
        let module = parse_module(shape.source(depth, " -> Tree"));
        // Keep environment work outside the body checker measurement; its
        // declared return is not discovered by private inference.
        let environment = crate::types::TypeEnvironment::from_module(&module);
        take_field_work();
        crate::analysis::observe_checked_body_recovery(
            &module.functions[0],
            &environment,
            |bindings, diagnostics, tail, refuses_tail| {
                let visits = take_field_work();
                let retained =
                    ResultRecovery::count_nodes(binding_recovery_roots(bindings).chain([tail]));
                assert_eq!(diagnostics.len(), shape.zero_divisors(), "{diagnostics:?}");
                assert!(
                    diagnostics.iter().all(|d| d.id == "type.division_by_zero"),
                    "{diagnostics:?}"
                );
                assert_eq!(refuses_tail, shape.zero_divisors() != 0);
                shape.assert_paths(tail, depth);
                shape.assert_bound_paths(bindings, depth);
                Work { visits, retained }
            },
        )
    });
}

#[test]
fn absent_record_pattern_fields_do_not_revisit_or_cache_recovery_joins() {
    fn check(depth: usize, misses: usize) -> (usize, usize) {
        let mut source = String::from(
            "pub fn probe(flag: Bool, x: Int) -> Int\n let r_0 = {child: {bad: x, good: x}}\n",
        );
        for previous in 0..depth {
            writeln!(source, " let r_{} = if flag\n r_{previous}\n else\n {{child: {{bad: x / 0, good: x}}}}\n end", previous + 1).unwrap();
        }
        write!(source, " match r_{depth}\n {{child: {{good: good").unwrap();
        for key in 0..misses {
            write!(source, ", absent_{key}: 1").unwrap();
        }
        source.push_str("}} => good\n _ => x\n end\nend\n");
        let module = parse_module(source);
        take_field_work();
        take_deferred_work();
        let diagnostics = crate::analyze_surface_module(&module);
        let work = (take_field_work(), take_deferred_work());
        let count = |id| diagnostics.iter().filter(|d| d.id == id).count();
        assert_eq!(count("type.division_by_zero"), depth);
        assert_eq!(count("type.field_missing"), misses);
        assert_eq!(diagnostics.len(), depth + misses, "{diagnostics:?}");
        work
    }
    // The valid sibling uses the same recovery graph. Missing fields must
    // neither visit its nodes nor add negative entries to their caches.
    let shallow = check(32, 1);
    let deep = check(64, 1);
    let wide = check(32, 64);
    let deep_wide = check(64, 64);
    eprintln!(
        "record pattern recovery (field visits, deferred work): {shallow:?} {deep:?} {wide:?} {deep_wide:?}"
    );
    assert!(shallow.1 > 0 && deep.1 > shallow.1);
    assert_eq!(shallow, wide);
    assert_eq!(deep, deep_wide);
}
