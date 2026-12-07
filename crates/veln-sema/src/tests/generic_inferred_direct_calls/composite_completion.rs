use super::*;

const EMPTY: &str = "fn empty<T>() -> Vec<T>\n []\nend\n";
const CELL: &str = "type Cell<T>\n Cell(read: fn() -> T, write: fn(T) -> ())\nend\nfn make<U>() -> Cell<Vec<U>>\n make<U>()\nend\nfn choose<T>(a: Cell<T>, b: Cell<T>) -> Cell<T>\n a\nend\n";

#[test]
fn completed_argument_local_keeps_the_generic_result_and_real_errors() {
    for annotation in ["", ": Int"] {
        let text = format!(
            "{IDENTITY}fn caller() -> ()\n let answer = identity(begin\n let x = None\n let fixed: Option<Int> = x\n 42\nend)\n let result{annotation} = answer\n ()\nend\n"
        );
        assert_eq!(checked_types(&text, 1), [Type::int()]);
        assert_instance_layers(&text, &["identity"]);
    }
    for (body, expected_message) in [
        (
            "let x = None\n let fixed: Option<Int> = x\n 42",
            "expected `String`, but found `Int`",
        ),
        (
            "let wrong: Bool = 7\n let x = None\n let fixed: Option<Int> = x\n 42",
            "expected `Bool`, but found `Int`",
        ),
        (
            "let x = None\n let fixed: Option<Int> = x\n let wrong: Bool = 7\n 42",
            "expected `Bool`, but found `Int`",
        ),
    ] {
        let (_, diagnostics) = analyze(&format!(
            "{IDENTITY}fn caller() -> ()\n let answer = identity(begin\n {body}\nend)\n let result: String = answer\n let good = identity(true)\n ()\nend\n"
        ));
        assert!(
            diagnostics.iter().all(|d| d.id == "type.mismatch"),
            "{diagnostics:#?}"
        );
        assert!(
            diagnostics.iter().any(|d| d.message == expected_message),
            "{diagnostics:#?}"
        );
        assert_eq!(diagnostics.len(), 1, "{diagnostics:#?}");
    }
}

#[test]
fn invariant_partial_bounds_complete_in_either_order() {
    for args in [
        "make(), known",
        "known, make()",
        "make<Int>(), known",
        "known, make<Int>()",
    ] {
        let text = format!(
            "{CELL}fn caller(known: Cell<Vec<Int>>) -> ()\n let result = choose({args})\n ()\nend\n"
        );
        let types = checked_types(&text, 1);
        assert_eq!(types[0].render(), "Cell<Vec<Int>>");
        if !args.contains("<Int>") {
            assert_instance_layers(&text, &["choose", "make"]);
        }
    }
}

#[test]
fn list_partial_sibling_fields_contribute_in_either_order() {
    for (params, args) in [
        (
            "a: Vec<{items: Vec<T>, label: U}>, b: Vec<{items: Vec<U>, label: T}>",
            "[{items: empty(), label: \"ok\"}], [{items: empty(), label: 42}]",
        ),
        (
            "b: Vec<{items: Vec<U>, label: T}>, a: Vec<{items: Vec<T>, label: U}>",
            "[{label: 42, items: empty()}], [{label: \"ok\", items: empty()}]",
        ),
        (
            "a: Vec<{items: Vec<T>, label: U}>, b: Vec<{items: Vec<U>, label: T}>",
            "[{label: \"ok\", items: empty()}, {items: empty(), label: \"yes\"}], [{label: 42, items: empty()}, {items: empty(), label: 7}]",
        ),
    ] {
        let text = format!(
            "{EMPTY}fn combine<T, U>({params}) -> ()\n ()\nend\nfn caller() -> ()\n let result = combine({args})\n ()\nend\n"
        );
        assert_eq!(checked_types(&text, 1), [Type::unit()]);
        let count = args.matches("empty()").count();
        let mut targets = vec!["combine"];
        targets.extend(vec!["empty"; count]);
        assert_instance_layers(&text, &targets);
    }
}

#[test]
fn composite_arguments_have_bounded_analysis_work() {
    for private_result in [false, true] {
        for mode in [
            "success",
            "ambiguous",
            "explicit",
            "fallback-success",
            "fallback-ambiguous",
            "fallback-explicit",
        ] {
            let mut measurements: Vec<[usize; 3]> = Vec::new();
            for depth in [6, 8, 10, 12, 14, 16, 18, 20] {
                let next = measure_composite_inference(depth, mode, private_result);
                // Check each adjacent pair before generating a larger input, so
                // a regression fails without running the largest slow tree.
                if let Some(previous) = measurements.last() {
                    for metric in 0..3 {
                        assert!(
                            next[metric] <= previous[metric] * 2,
                            "{mode} private_result={private_result} metric={metric}: {measurements:?}, next={next:?}"
                        );
                    }
                }
                measurements.push(next);
            }
        }
    }
}

fn composite_inference_source(depth: usize, mode: &str, private_result: bool) -> String {
    let mut expr = if mode.ends_with("ambiguous") {
        "empty()"
    } else {
        "empty<Int>()"
    }
    .to_string();
    for _ in 0..depth {
        let call = if mode.ends_with("explicit") {
            "step<Int, Int>"
        } else {
            "step"
        };
        let hint = if mode.starts_with("fallback-") {
            "hint()?"
        } else {
            "42"
        };
        expr = format!("{call}({{items: {expr}, marker: empty()}}, {hint})");
    }
    let caller = if private_result && !mode.starts_with("fallback-") {
        format!("fn wrapper()\n {expr}\nend\nfn caller() -> ()\n wrapper()\n ()\nend\n")
    } else if private_result {
        format!(
            "fn wrapper()\n result({expr})\nend\nfn caller() -> Result<(), String>\n let value = wrapper()?\n Ok(())\nend\n"
        )
    } else {
        format!("fn caller() -> Result<(), String>\n let value = {expr}\n Ok(())\nend\n")
    };
    format!(
        "{EMPTY}fn hint() -> Result<Int, String>\n Ok(42)\nend\nfn result<T>(value: T) -> Result<T, String>\n Ok(value)\nend\nfn step<T, U>(value: {{items: Vec<T>, marker: Vec<U>}}, hint: U) -> Vec<T>\n value.items\nend\n{caller}"
    )
}

fn measure_composite_inference(depth: usize, mode: &str, private_result: bool) -> [usize; 3] {
    let text = composite_inference_source(depth, mode, private_result);
    let started = std::time::Instant::now();
    let parsed = parse(&SourceFile::new("main.veln", text));
    let parse_time = started.elapsed();
    assert!(parsed.diagnostics.is_empty());
    let started = std::time::Instant::now();
    let module = lower_surface_ast(&parsed.tree);
    let lower_time = started.elapsed();
    crate::call_resolution::generic::inference_work::take();
    crate::aggregate_type_join::reset_work();
    crate::aggregate_type_join::reset_bounded_frames();
    let started = std::time::Instant::now();
    let (diagnostics, clones) =
        crate::semantic_model::measure_type_clone_nodes(|| analyze_surface_module(&module));
    assert_eq!(
        diagnostics.is_empty(),
        !mode.ends_with("ambiguous"),
        "{diagnostics:#?}"
    );
    assert!(
        diagnostics.iter().all(|d| d.id == "type.generic_ambiguity"
            || (private_result
                && matches!(
                    d.id.as_str(),
                    "type.private_inference_incomplete" | "type.local_inference_incomplete"
                ))),
        "{diagnostics:#?}"
    );
    let work = clones
        + crate::aggregate_type_join::take_work()
        + crate::aggregate_type_join::take_bounded_frames();
    let visits = crate::call_resolution::generic::inference_work::take();
    assert!(
        visits.checker_visits > 0 && visits.instance_queries > 0,
        "{visits:?}"
    );
    if mode.starts_with("fallback-")
        && !mode.ends_with("explicit")
        && (!private_result || mode.ends_with("success"))
    {
        assert!(
            visits.probe_misses > 0,
            "the fallback must actually run: {visits:?}"
        );
    }
    eprintln!(
        "composite generic {mode} private_result={private_result} depth={depth}: parse={parse_time:?}, lower={lower_time:?}, analyze={:?}, work={work}, visits={visits:?}",
        started.elapsed()
    );
    [work, visits.checker_visits, visits.instance_queries]
}

#[test]
fn probes_collect_all_list_members_without_fixing_a_prefix_context() {
    for items in ["Ready, Closed", "Closed, Ready"] {
        let text = format!(
            "{STATE}fn values<T>(items: Vec<T>) -> Vec<T>\n items\nend\nfn caller() -> ()\n let result = values([{items}])\n ()\nend\n"
        );
        assert_eq!(checked_types(&text, 1)[0].render(), "Vec<State>");
    }
}

#[test]
fn invariant_complementary_holes_complete_without_widening() {
    for args in ["left(), right()", "right(), left()"] {
        let text = format!(
            "type Cell<T>\n Cell(read: fn() -> T, write: fn(T) -> ())\nend\nfn left<U>() -> Cell<{{left: Vec<U>, right: Int}}>\n left<U>()\nend\nfn right<V>() -> Cell<{{left: Vec<Int>, right: V}}>\n right<V>()\nend\nfn choose<T>(a: Cell<T>, b: Cell<T>) -> Cell<T>\n a\nend\nfn caller() -> ()\n let result = choose({args})\n ()\nend\n"
        );
        assert_eq!(
            checked_types(&text, 1)[0].render(),
            "Cell<{left: Vec<Int>, right: Int}>"
        );
        assert_instance_layers(&text, &["choose", "left", "right"]);
    }
}

#[test]
fn rejected_composites_preserve_outer_aliases_and_later_instances() {
    for failed in [
        "choose(known, wrong)",
        "combine([{items: empty(), label: \"ok\"}, {items: empty(), label: true}], [{items: empty(), label: 42}])",
        "use_values(begin\n let x = None\n let fixed: Option<Int> = x\n alias\nend, 42, 7)",
        "use_values(begin\n let x = None\n let fixed: Option<Int> = x\n empty()\nend, 42, 7)",
    ] {
        let text = format!(
            "{CELL}{EMPTY}fn combine<T, U>(a: Vec<{{items: Vec<T>, label: U}}>, b: Vec<{{items: Vec<U>, label: T}}>) -> ()\n ()\nend\nfn use_values<T>(a: Vec<T>, b: T, fixed: Bool) -> T\n b\nend\nfn caller(known: Cell<Vec<Int>>, wrong: Cell<Vec<String>>) -> ()\n let xs = []\n let alias = xs\n let bad = {failed}\n let good: Vec<String> = alias\n let original: Vec<String> = xs\n let retry = use_values(empty(), \"ok\", true)\n ()\nend\n"
        );
        let (module, diagnostics) = analyze(&text);
        assert!(!diagnostics.is_empty());
        assert!(
            diagnostics.iter().any(|d| d.id == "type.mismatch"),
            "{diagnostics:#?}"
        );
        assert!(
            diagnostics
                .iter()
                .all(|d| d.id == "type.mismatch" || d.id == "type.generic_ambiguity"),
            "{diagnostics:#?}"
        );
        let good_line = text
            .lines()
            .position(|line| line.contains("let good:"))
            .unwrap()
            + 1;
        assert!(
            diagnostics
                .iter()
                .all(|d| d.span.as_ref().is_none_or(|s| s.start.line < good_line)),
            "{diagnostics:#?}"
        );
        let environment = TypeEnvironment::from_module(&module);
        let caller = module
            .functions
            .iter()
            .find(|f| f.name.as_deref() == Some("caller"))
            .unwrap();
        let facts = crate::analysis::check_function_body_with_facts(
            caller,
            &environment,
            &mut crate::analysis::VariantDiagnosticInterner::default(),
        );
        let bad = let_call_callee(&caller.body[2]);
        assert!(!facts.checked_call_types.generic.contains_key(&bad.node_id));
        let retry = let_call_callee(&caller.body[5]);
        assert_eq!(
            facts.checked_call_types.generic[&retry.node_id].result,
            Type::string()
        );
    }
}

// Check nested instances, not just the outer unit result. Core and IR calls
// retain the call node's type, while semantic facts are indexed by its callee.
fn assert_instance_layers(text: &str, expected_targets: &[&str]) {
    let (module, diagnostics) = analyze(text);
    assert!(diagnostics.is_empty(), "{diagnostics:#?}");
    let environment = TypeEnvironment::from_module(&module);
    let caller = module
        .functions
        .iter()
        .find(|f| f.name.as_deref() == Some("caller"))
        .unwrap();
    let facts = crate::analysis::check_function_body_with_facts(
        caller,
        &environment,
        &mut crate::analysis::VariantDiagnosticInterner::default(),
    );
    assert_instance_targets(&facts.checked_call_types, expected_targets);
    let veln_ast::BodyLineKind::Let { expr, .. } = &caller.body[0].kind else {
        panic!()
    };
    let instances = collect_instance_types(expr, &facts.checked_call_types);
    assert_eq!(instances.len(), expected_targets.len());
    assert_lowered_instances(&module, &instances);
}

type InstanceTypes = std::collections::HashMap<veln_ast::NodeId, veln_core::CoreType>;

fn assert_instance_targets(
    facts: &crate::semantic_model::FunctionCallTypes,
    expected_targets: &[&str],
) {
    let mut targets = facts
        .generic
        .values()
        .map(|i| i.target_name.as_str())
        .collect::<Vec<_>>();
    targets.sort();
    let mut expected_targets = expected_targets.to_vec();
    expected_targets.sort();
    assert_eq!(targets, expected_targets);
}

fn collect_instance_types(
    expr: &veln_ast::Expr,
    facts: &crate::semantic_model::FunctionCallTypes,
) -> InstanceTypes {
    let mut instances = InstanceTypes::new();
    collect_instance_types_into(expr, facts, &mut instances);
    instances
}

fn collect_instance_types_into(
    expr: &veln_ast::Expr,
    facts: &crate::semantic_model::FunctionCallTypes,
    result: &mut InstanceTypes,
) {
    if let veln_ast::ExprKind::Call { callee, .. } = &expr.kind
        && let Some(instance) = facts.generic.get(&callee.node_id)
    {
        assert!(!instance.result.contains_unknown());
        assert!(instance.params.iter().all(|t| !t.contains_unknown()));
        result.insert(
            expr.node_id,
            crate::type_lowering::core_type(&instance.result),
        );
    }
    expr.for_each_child(&mut |child| collect_instance_types_into(child, facts, result));
}

fn assert_lowered_instances(module: &SurfaceModule, instances: &InstanceTypes) {
    let lowered = lower_checked_surface_module(module);
    assert!(lowered.diagnostics.is_empty(), "{:#?}", lowered.diagnostics);
    let core = lowered.core.unwrap();
    let ir = lowered.ir.unwrap();
    let core = core.functions.iter().find(|f| f.name == "caller").unwrap();
    let ir = ir.functions.iter().find(|f| f.name == "caller").unwrap();
    let CoreStmtKind::Let { expr, .. } = &core.body[0].kind else {
        panic!()
    };
    let veln_ir::IrStmtKind::Let { value, .. } = &ir.body[0].kind else {
        panic!()
    };
    assert_eq!(
        check_instance_types(expr, value, instances),
        instances.len()
    );
}

fn check_instance_types(
    core: &veln_core::CoreExpr,
    ir: &veln_ir::IrExpr,
    instances: &InstanceTypes,
) -> usize {
    assert_eq!(core.ty, ir.ty);
    let mut count = 0;
    if let Some(ty) = instances.get(&core.node_id) {
        assert_eq!(&core.ty, ty);
        count += 1;
    }
    match (&core.kind, &ir.kind) {
        (CoreExprKind::Call { args: a, .. }, veln_ir::IrExprKind::Call { args: b, .. })
        | (CoreExprKind::List(a), veln_ir::IrExprKind::List(b)) => {
            for (a, b) in a.iter().zip(b) {
                count += check_instance_types(a, b, instances);
            }
        }
        (CoreExprKind::Record(a), veln_ir::IrExprKind::Record(b)) => {
            for (a, b) in a.iter().zip(b) {
                count += check_instance_types(&a.expr, &b.value, instances);
            }
        }
        _ => {}
    }
    count
}

#[test]
fn pending_list_fields_survive_when_the_probe_cannot_read_a_label() {
    let text = format!(
        "{EMPTY}fn text() -> Result<String, String>\n Ok(\"ok\")\nend\nfn number() -> Result<Int, String>\n Ok(42)\nend\nfn combine<T, U>(a: Vec<{{items: Vec<T>, label: U}}>, b: Vec<{{items: Vec<U>, label: T}}>) -> ()\n ()\nend\nfn caller() -> Result<(), String>\n let result = combine([{{items: empty(), label: text()?}}], [{{items: empty(), label: number()?}}])\n Ok(())\nend\n"
    );
    assert_eq!(checked_types(&text, 1), [Type::unit()]);
    assert_instance_layers(&text, &["combine", "empty", "empty"]);
}

#[test]
fn deferred_diagnostic_moves_do_not_suppress_a_later_independent_error() {
    let text = format!(
        "{EMPTY}fn pending<T>(items: Vec<T>, fixed: Bool) -> Vec<T>\n items\nend\nfn caller() -> ()\n let value = pending(begin\n let x = None\n let fixed: Option<Int> = x\n empty()\nend, 7)\n let good: Bool = true\n ()\nend\n"
    );
    let (_, diagnostics) = analyze(&text);
    assert_eq!(diagnostics.len(), 2, "{diagnostics:#?}");
    assert!(
        diagnostics
            .iter()
            .any(|d| d.id == "type.generic_ambiguity" && d.span.as_ref().unwrap().start.line == 11),
        "{diagnostics:#?}"
    );
    assert!(
        diagnostics
            .iter()
            .any(|d| d.message == "expected `Bool`, but found `Int`"
                && d.span.as_ref().unwrap().start.line == 12),
        "{diagnostics:#?}"
    );
}

const FALLBACK_STEP: &str = "fn hint() -> Result<Int, String>\n Ok(42)\nend\nfn step<T, U>(value: {items: Vec<T>, marker: Vec<U>}, hint: U) -> Vec<T>\n value.items\nend\n";

#[test]
fn fallback_completion_retains_every_nested_instance_through_typed_ir() {
    for leaf in ["identity([42])", "identity([\"ok\"])"] {
        for fields in [
            format!("items: step({{items: {leaf}, marker: empty()}}, hint()?), marker: empty()"),
            format!("marker: empty(), items: step({{marker: empty(), items: {leaf}}}, hint()?)"),
        ] {
            let text = format!(
                "{IDENTITY}{EMPTY}{FALLBACK_STEP}fn caller() -> Result<(), String>\n let value = step({{{fields}}}, hint()?)\n Ok(())\nend\n"
            );
            let ty = if leaf.contains("42") {
                Type::int()
            } else {
                Type::string()
            };
            assert_eq!(checked_types(&text, 1), [Type::vec(ty)]);
            assert_instance_layers(&text, &["step", "step", "empty", "empty", "identity"]);
        }
    }
}

#[test]
fn rejected_fallback_discards_nested_checked_facts_and_restores_outer_aliases() {
    let text = format!(
        "{EMPTY}{FALLBACK_STEP}fn checked<T, U>(value: {{items: Vec<T>, marker: Vec<U>}}, hint: U, fixed: Bool) -> Vec<T>\n value.items\nend\nfn caller() -> Result<(), String>\n let xs = []\n let alias = xs\n let bad: Vec<Int> = checked({{items: step({{items: alias, marker: empty()}}, hint()?), marker: empty()}}, hint()?, 7)\n let good: Vec<String> = alias\n let original: Vec<String> = xs\n let retry = step({{items: [\"ok\"], marker: empty()}}, hint()?)\n Ok(())\nend\n"
    );
    let (module, diagnostics) = analyze(&text);
    assert_eq!(diagnostics.len(), 1, "{diagnostics:#?}");
    assert_eq!(diagnostics[0].message, "expected `Bool`, but found `Int`");
    let environment = TypeEnvironment::from_module(&module);
    let caller = module
        .functions
        .iter()
        .find(|f| f.name.as_deref() == Some("caller"))
        .unwrap();
    let facts = crate::analysis::check_function_body_with_facts(
        caller,
        &environment,
        &mut Default::default(),
    );
    // Neither the rejected parent nor successful speculative descendants escape.
    assert_instance_targets(&facts.checked_call_types, &["step", "empty"]);
    let retry = let_call_callee(&caller.body[5]);
    assert_eq!(
        facts.checked_call_types.generic[&retry.node_id].result,
        Type::vec(Type::string())
    );
}

mod provisional_bounds;
