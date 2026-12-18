use super::*;
use crate::semantic_model::{ResultRecovery, take_field_work};
use crate::types::TypeEnvironment;
use std::fmt::Write;
use veln_source::SourceFile;

#[test]
fn shared_constructor_branches_preserve_mixed_refusals_with_linear_work() {
    for (case, mixed, branch) in [
        ("mixed branch", true, true),
        ("mixed tail", true, false),
        ("pure branch", false, true),
        ("pure tail", false, false),
    ] {
        eprintln!("{case}");
        let small = measure_shared_tree(12, mixed, branch);
        // Fail at the small size before attempting the larger size if the
        // projection visits expanded paths rather than shared nodes.
        assert!(small.0 <= 1024 && small.1 <= 256, "{case}: {small:?}");
        let large = measure_shared_tree(24, mixed, branch);
        assert!(
            large.0 <= 2 * small.0 && large.1 <= 2 * small.1,
            "{case}: (field visits, retained nodes) {small:?} -> {large:?}"
        );
    }
}

#[test]
fn deep_mixed_constructor_branch_reports_both_refusals_on_bounded_stack() {
    // Source expressions are shallow: only the graph of selected constructor
    // payloads is deep. The first projection must not recurse along it.
    std::thread::Builder::new()
        .stack_size(2 * 1024 * 1024)
        .spawn(|| {
            let parsed = veln_syntax::parse(&shared_tree_source(4096, true, true));
            assert!(parsed.diagnostics.is_empty(), "{:?}", parsed.diagnostics);
            let module = veln_ast::lower_surface_ast(&parsed.tree);
            assert_diagnostics(&crate::analyze_surface_module(&module), true);
        })
        .unwrap()
        .join()
        .unwrap();
}

fn shared_tree_source(depth: usize, mixed: bool, branch: bool) -> SourceFile {
    let other = if mixed { "unconstrained<Int>()" } else { "1" };
    let mut text = format!(
        "fn unconstrained<T, U>() -> Int\n  1\nend\n\
         type Tree\n  Pair(left: Int, right: Int)\n  Branch(left: Tree, right: Tree)\nend\n\
         fn producer(flag: Bool, x: Int)\n  let a_0 = Pair(x % 0, {other})\n"
    );
    for previous in 0..depth {
        writeln!(
            text,
            "  let a_{} = Branch(a_{previous}, a_{previous})",
            previous + 1
        )
        .unwrap();
    }
    if branch {
        writeln!(
            text,
            "  if flag\n    a_{depth}\n  else\n    a_{depth}\n  end\nend"
        )
        .unwrap();
    } else {
        writeln!(text, "  a_{depth}\nend").unwrap();
    }
    SourceFile::new("main.veln", text)
}

fn assert_body_diagnostics(
    function: &veln_ast::Function,
    environment: &TypeEnvironment,
    mixed: bool,
) {
    let diagnostics =
        crate::analysis::check_function_body(function, environment, &mut Default::default());
    assert_diagnostics(&diagnostics, mixed);
}

fn assert_diagnostics(diagnostics: &[veln_diagnostics::Diagnostic], mixed: bool) {
    let mut ids: Vec<&str> = diagnostics.iter().map(|d| d.id.as_ref()).collect();
    ids.sort_unstable();
    let expected: &[_] = if mixed {
        &["type.remainder_by_zero", "type.type_argument_count"]
    } else {
        &["type.remainder_by_zero"]
    };
    assert_eq!(ids, expected, "{diagnostics:?}");
}

fn measure_shared_tree(depth: usize, mixed: bool, branch: bool) -> (usize, usize) {
    let parsed = veln_syntax::parse(&shared_tree_source(depth, mixed, branch));
    assert!(parsed.diagnostics.is_empty(), "{:?}", parsed.diagnostics);
    let module = veln_ast::lower_surface_ast(&parsed.tree);
    let environment = TypeEnvironment::from_module(&module);
    let function = &module.functions[1];
    assert_body_diagnostics(function, &environment, mixed);
    let mut signatures = FunctionSignatureMap::default();
    let generic = environment.function("unconstrained").unwrap().clone();
    signatures
        .signatures
        .insert((None, None, generic.name.clone()), generic);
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
    let retained = retained_nodes(&bindings, &result);
    assert_selected_refusals(result, depth, mixed);
    (visits, retained)
}

fn retained_nodes(bindings: &PrivateBindings, result: &PrivateExprInference) -> usize {
    ResultRecovery::count_nodes(
        bindings
            .iter()
            .flat_map(|binding| {
                [
                    &binding.private_recovery_only,
                    &binding.selection_prefix_refusal,
                ]
                .into_iter()
                .chain(binding.private_selected_constraints.iter())
            })
            .chain([&result.recovery_only, &result.selection_prefix_refusal])
            .chain(result.selected_constraints.iter()),
    )
}

fn assert_selected_refusals(result: PrivateExprInference, depth: usize, mixed: bool) {
    assert!(!result.accepted);
    assert_eq!(result.argument_refusal(), ValueRefusal::ZeroDivisor);
    let mut evidence = result
        .selected_constraints
        .expect("constructor payload evidence");
    for i in 0..depth {
        evidence = evidence.field(if i % 2 == 0 { "0" } else { "1" });
    }
    assert_eq!(evidence.field("0").refusal(), ValueRefusal::ZeroDivisor);
    assert_eq!(evidence.field("1").refusal(), ValueRefusal::from(mixed));
}
