use super::*;

#[test]
fn numeric_operators_complete_omitted_monomorphic_locals() {
    for expression in ["observed + 1", "-observed", "observed < 1"] {
        let (module, diagnostics) = analyze(&format!(
            "fn caller(counter: {{rx: Receiver<Int>}}) -> () effects [concurrency]\n \
             let observed = option_unwrap_or(channel::recv(counter.rx), 0)\n \
             let result = {expression}\n ()\nend\n"
        ));
        assert!(diagnostics.is_empty(), "{expression}: {diagnostics:#?}");
        let lowered = lower_checked_surface_module(&module);
        assert!(lowered.diagnostics.is_empty(), "{:#?}", lowered.diagnostics);
    }
}

#[test]
fn structural_float_results_reach_unannotated_numeric_operands() {
    for (left, right) in [
        ("identity(1.5 |> forward())", "identity(2.5 |> forward())"),
        ("identity(1.5 |> identity())", "identity(2.5 |> identity())"),
        (
            "identity<Float>(1.5 |> forward())",
            "identity<Float>(2.5 |> forward())",
        ),
        ("identity(forward(1.5))", "identity(forward(2.5))"),
        ("identity(-1.5)", "identity(-2.5)"),
        (
            "identity(begin\n let {x: x} = {x: 1.5}\n x\nend)",
            "identity(begin\n let {x: {y: x}} = {x: {y: 2.5}}\n x\nend)",
        ),
        (
            "identity(begin\n let {x: x} = {x: 42}\n 1.5\nend)",
            "identity(begin\n let _ = {x: 42}\n 2.5\nend)",
        ),
        (
            "identity(if true\n 1.5\nelse\n 2.5\nend)",
            "identity(match true\n true => 1.5\n false => 2.5\nend)",
        ),
        (
            "identity(match {x: 1.5}\n {x: x} => x\nend)",
            "identity(match Boxed(2.5)\n Boxed(x) => x\nend)",
        ),
        ("identity(-1.5 * 1.0)", "identity(-2.5 / 1.0)"),
        (
            "identity(begin\n let x = -1.5 + 0.0\n x\nend)",
            "identity(begin\n -2.5 - 0.0\nend)",
        ),
        (
            "identity(begin\n let x = -1.5\n x\nend)",
            "identity(begin\n let x = -2.5\n x\nend)",
        ),
        (
            "identity(begin\n let x = 1.5\n begin\n let inner = 2\n ()\nend\n x\nend)",
            "identity(begin\n let first = 2.5\n let alias = first\n alias\nend)",
        ),
        ("identity<Float>(-1.5)", "identity<Float>(-2.5)"),
        ("identity(begin\n 1.5\nend)", "identity(begin\n 2.5\nend)"),
        (
            "identity<Float>(begin\n 1.5\nend)",
            "identity<Float>(begin\n 2.5\nend)",
        ),
        ("unbox({x: 1.5})", "unbox({x: 2.5})"),
        ("unbox<Float>({x: 1.5})", "unbox<Float>({x: 2.5})"),
        ("unbox_adt(Boxed(1.5))", "unbox_adt(Boxed(2.5))"),
        ("invoke(first)", "invoke(second)"),
        ("use_values(empty(), 1.5)", "use_values(empty(), 2.5)"),
    ] {
        let (module, diagnostics) = analyze(&format!(
            "{IDENTITY}type Boxed<T>\n Boxed(value: T)\nend\n\
            fn unbox<T>(r: {{x: T}}) -> T\n r.x\nend\n\
            fn unbox_adt<T>(value: Boxed<T>) -> T\n match value\n Boxed(x) => x\nend\nend\n\
            fn empty<T>() -> Vec<T>\n []\nend\n\
            fn use_values<T>(items: Vec<T>, value: T) -> T\n value\nend\n\
            fn invoke<T>(f: fn() -> T) -> T\n f()\nend\n\
            fn forward(x: Float) -> Float\n x\nend\n\
            fn first() -> Float\n 1.5\nend\nfn second() -> Float\n 2.5\nend\n\
            fn caller() -> ()\n let x = {left} + {right}\n ()\nend\n"
        ));
        assert!(diagnostics.is_empty(), "{diagnostics:#?}");
        assert_float_operand_lowering(&module);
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
        assert!(
            facts
                .checked_call_types
                .generic
                .values()
                .all(|i| !i.result.contains_unknown())
        );
        assert!(
            facts
                .checked_call_types
                .generic
                .values()
                .any(|i| i.result == Type::float())
                || left.contains("<Float>")
        );
    }
}

fn assert_float_operand_lowering(module: &SurfaceModule) {
    let lowered = lower_checked_surface_module(module);
    assert!(lowered.diagnostics.is_empty(), "{:#?}", lowered.diagnostics);
    let core = lowered.core.unwrap();
    let core_caller = core.functions.iter().find(|f| f.name == "caller").unwrap();
    assert_lowered_type(&core_caller.body[0], &Type::float());
    let ir = lowered.ir.unwrap();
    let ir_caller = ir.functions.iter().find(|f| f.name == "caller").unwrap();
    let veln_ir::IrStmtKind::Let { value, .. } = &ir_caller.body[0].kind else {
        panic!()
    };
    assert_eq!(value.ty, crate::type_lowering::core_type(&Type::float()));
    let CoreStmtKind::Let { expr, .. } = &core_caller.body[0].kind else {
        panic!()
    };
    let CoreExprKind::Call {
        args: core_args, ..
    } = &expr.kind
    else {
        panic!()
    };
    let veln_ir::IrExprKind::Call { args: ir_args, .. } = &value.kind else {
        panic!()
    };
    assert_eq!(core_args.len(), 2);
    assert_eq!(ir_args.len(), 2);
    assert!(core_args.iter().all(|arg| arg.ty == value.ty));
    assert!(ir_args.iter().all(|arg| arg.ty == value.ty));
}

#[test]
fn structural_numeric_queries_do_not_complete_unconstrained_calls_or_fix_written_contexts() {
    let (_, diagnostics) = analyze(&format!(
        "{IDENTITY}fn empty<T>() -> Vec<T>\n []\nend\nfn unused<T>() -> ()\n ()\nend\n\
        fn caller() -> ()\n let xs = []\n let alias = xs\n\
        let bad = identity(begin\n let {{x: x}} = {{x: 1.5}}\n unused()\n x\nend) + identity(1.5)\n\
        let missing = empty()\n\
        let fixed: Int = identity(begin\n let {{x: x}} = {{x: 1.5}}\n x\nend)\n\
        let good: Vec<String> = alias\n let original: Vec<String> = xs\n let retry = identity(\"ok\")\n ()\nend\n"
    ));
    assert_eq!(
        diagnostics
            .iter()
            .filter(|d| d.id == "type.generic_ambiguity")
            .count(),
        1,
        "{diagnostics:#?}"
    );
    assert!(
        diagnostics
            .iter()
            .any(|d| d.id == "type.local_inference_incomplete")
    );
    assert_eq!(
        diagnostics
            .iter()
            .filter(|d| d.id == "type.mismatch")
            .count(),
        1,
        "{diagnostics:#?}"
    );
    assert_eq!(diagnostics.len(), 3, "{diagnostics:#?}");
}

#[test]
fn structural_numeric_queries_have_bounded_analysis_work() {
    // Measure analysis work, not the default libtest stack size. Unoptimized
    // builds use larger frames for these deliberately deep source expressions.
    let measurements = std::thread::Builder::new()
        .stack_size(4 * 1024 * 1024)
        .spawn(|| {
            [16, 32, 64, 128].map(|depth| {
                let mut expr = "begin\n let {x: x} = {x: 1.5}\n x\nend".to_string();
                for _ in 0..depth {
                    expr = format!("identity({expr}) + 0.0");
                }
                let parsed = parse(&SourceFile::new(
                    "main.veln",
                    format!("{IDENTITY}fn caller() -> ()\n let value = {expr}\n ()\nend\n"),
                ));
                assert!(parsed.diagnostics.is_empty());
                let module = lower_surface_ast(&parsed.tree);
                crate::aggregate_type_join::reset_work();
                crate::aggregate_type_join::reset_bounded_frames();
                let started = std::time::Instant::now();
                let (diagnostics, clones) = crate::semantic_model::measure_type_clone_nodes(|| {
                    analyze_surface_module(&module)
                });
                assert!(diagnostics.is_empty(), "{diagnostics:#?}");
                let work = clones
                    + crate::aggregate_type_join::take_work()
                    + crate::aggregate_type_join::take_bounded_frames();
                eprintln!(
                    "structural numeric depth={depth}: analyze={:?}, work={work}",
                    started.elapsed()
                );
                work
            })
        })
        .expect("structural numeric measurement worker should start")
        .join()
        .unwrap_or_else(|panic| std::panic::resume_unwind(panic));
    for pair in measurements.windows(2) {
        // Repeated read-only numeric queries revisit descendants, but must not
        // introduce speculative full-body rechecking at each enclosing call.
        assert!(pair[1] <= pair[0] * 5, "{measurements:?}");
    }
}

#[test]
fn unknown_numeric_query_does_not_supply_a_fixed_generic_result_context() {
    for expression in [
        "identity(value()?) + identity(value()?)",
        "-identity(value()?)",
        "identity(value()?) < identity(value()?)",
    ] {
        let (module, diagnostics) = analyze(&format!(
            "{IDENTITY}fn value() -> Result<Float, String>\n Ok(1.5)\nend\n\
             fn caller() -> Result<(), String>\n let result = {expression}\n Ok(())\nend\n"
        ));
        assert!(diagnostics.is_empty(), "{expression}: {diagnostics:#?}");
        let lowered = lower_checked_surface_module(&module);
        assert!(lowered.diagnostics.is_empty(), "{:#?}", lowered.diagnostics);
        let expected = if expression.contains(" < ") {
            Type::bool()
        } else {
            Type::float()
        };
        let core = lowered.core.unwrap();
        assert_lowered_type(
            &core
                .functions
                .iter()
                .find(|f| f.name == "caller")
                .unwrap()
                .body[0],
            &expected,
        );
        let ir = lowered.ir.unwrap();
        let caller = ir.functions.iter().find(|f| f.name == "caller").unwrap();
        let veln_ir::IrStmtKind::Let { value, .. } = &caller.body[0].kind else {
            panic!()
        };
        assert_eq!(value.ty, crate::type_lowering::core_type(&expected));
    }
    let (_, diagnostics) = analyze(&format!(
        "{IDENTITY}fn empty<T>() -> T\n empty<T>()\nend\n\
         fn caller() -> ()\n let bad = identity(empty()) + identity(empty())\n let good = identity(1.5)\n ()\nend\n"
    ));
    assert!(!diagnostics.is_empty());
    assert!(
        diagnostics.iter().all(|d| d.id == "type.generic_ambiguity"),
        "{diagnostics:#?}"
    );
}

#[test]
fn pipe_numeric_results_still_reject_a_written_int_context() {
    for expression in [
        "identity(1.5 |> forward()) + identity(2.5 |> forward())",
        "identity(1.5 |> forward())",
    ] {
        let (_, diagnostics) = analyze(&format!(
            "{IDENTITY}fn forward(x: Float) -> Float\n x\nend\n\
             fn caller() -> ()\n let bad: Int = {expression}\n let good = identity(\"ok\")\n ()\nend\n"
        ));
        assert!(!diagnostics.is_empty());
        assert!(
            diagnostics.iter().all(|d| d.id == "type.mismatch"),
            "{diagnostics:#?}"
        );
    }
}

// Count the real discovery work, not just type clones: query starts, private
// inference visits, reference discovery visits and syntax-shape probes. Literal
// arithmetic must not re-enter a fresh lexical query for every enclosing node.
#[test]
fn literal_numeric_chains_have_linear_shape_discovery_work() {
    let measurements = [64, 128, 256].map(|depth| {
        let source = format!(
            "fn wrapper() -> ()\n let value = 1{}\n ()\nend\n",
            " + 1".repeat(depth)
        );
        let parsed = parse(&SourceFile::new("main.veln", source));
        assert!(parsed.diagnostics.is_empty());
        let module = lower_surface_ast(&parsed.tree);
        crate::operator_rules::take_numeric_shape_work();
        let started = std::time::Instant::now();
        let diagnostics = analyze_surface_module(&module);
        let work = crate::operator_rules::take_numeric_shape_work();
        assert!(diagnostics.is_empty(), "{diagnostics:#?}");
        eprintln!(
            "literal numeric depth={depth}: analyze={:?}, shape_work={work}",
            started.elapsed()
        );
        assert!(work > depth, "counter must cover the actual analysis");
        work
    });
    for pair in measurements.windows(2) {
        assert!(pair[1] <= pair[0] * 2 + 32, "{measurements:?}");
    }
}

// Count visits, dependency name insertion/copy and lexical capture construction.
// Both repeated and distinct local names must avoid overlapping scratch queries.
#[test]
fn lexical_numeric_chains_have_linear_shape_discovery_work() {
    for distinct in [false, true] {
        let measurements = [64, 128, 256].map(|depth| {
            let names = (0..=depth).map(|i| if distinct { format!("x{i}") } else { "x".to_owned() }).collect::<Vec<_>>();
            let declarations = if distinct {
                names.iter().map(|name| format!(" let {name} = 1\n")).collect::<String>()
            } else { " let x = 1\n".to_owned() };
            let source = format!("fn wrapper() -> ()\n{declarations} let value = {}\n ()\nend\n", names.join(" + "));
            let parsed = parse(&SourceFile::new("main.veln", source));
            assert!(parsed.diagnostics.is_empty());
            let module = lower_surface_ast(&parsed.tree);
            crate::operator_rules::take_numeric_shape_work();
            let started = std::time::Instant::now();
            let diagnostics = analyze_surface_module(&module);
            let work = crate::operator_rules::take_numeric_shape_work();
            assert!(diagnostics.is_empty(), "{diagnostics:#?}");
            eprintln!("lexical numeric distinct={distinct} depth={depth}: analyze={:?}, shape_work={work}", started.elapsed());
            assert!(work > depth, "counter must cover actual analysis");
            work
        });
        for pair in measurements.windows(2) {
            assert!(
                pair[1] <= pair[0] * 2 + 32,
                "distinct={distinct}: {measurements:?}"
            );
        }
    }
}

#[test]
fn lexical_numeric_modes_keep_closed_locals_and_lowered_float_operands() {
    let (module, diagnostics) = analyze(
        "fn caller(small: Int, large: Float) -> ()\n \
         let value = -large * large / 2.0\n let unchanged: Int = small\n ()\nend\n",
    );
    assert!(diagnostics.is_empty(), "{diagnostics:#?}");
    let lowered = lower_checked_surface_module(&module);
    assert!(lowered.diagnostics.is_empty(), "{:#?}", lowered.diagnostics);
    let core = lowered.core.unwrap();
    let ir = lowered.ir.unwrap();
    let core_caller = core.functions.iter().find(|f| f.name == "caller").unwrap();
    let ir_caller = ir.functions.iter().find(|f| f.name == "caller").unwrap();
    for (name, expected) in [("value", Type::float()), ("unchanged", Type::int())] {
        let core_value = core_caller
            .body
            .iter()
            .find_map(|stmt| match &stmt.kind {
                CoreStmtKind::Let {
                    name: binding,
                    expr,
                    ..
                } if binding == name => Some(expr),
                _ => None,
            })
            .unwrap();
        let ir_value = ir_caller
            .body
            .iter()
            .find_map(|stmt| match &stmt.kind {
                veln_ir::IrStmtKind::Let {
                    name: binding,
                    value,
                    ..
                } if binding == name => Some(value),
                _ => None,
            })
            .unwrap();
        assert_eq!(core_value.ty, crate::type_lowering::core_type(&expected));
        assert_eq!(ir_value.ty, core_value.ty);
        if name == "value" {
            let CoreExprKind::Call { args, .. } = &core_value.kind else {
                panic!()
            };
            assert_eq!(args[0].ty, core_value.ty);
            assert_eq!(args[1].ty, core_value.ty);
        }
    }
}

#[test]
fn lexical_numeric_defer_capture_and_shadow_keep_independent_primitive_instances() {
    let source = "fn witness<T>(x: T) -> T effects [net]\n x\nend\n\
         pub fn caller() -> () effects [net]\n let x = 1\n defer\n \
         let captured = witness(x + -x)\n ()\nend\n \
         let x = 1.5\n let current = witness(x + -x)\n ()\nend\n";
    let (module, diagnostics) = analyze(source);
    assert!(diagnostics.is_empty(), "{diagnostics:#?}");
    let (_, missing_effect) = analyze(&source.replace(
        "pub fn caller() -> () effects [net]",
        "pub fn caller() -> ()",
    ));
    assert_eq!(missing_effect.len(), 1, "{missing_effect:#?}");
    assert_eq!(missing_effect[0].id, "effect.missing_public");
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
    assert!(facts.diagnostics.is_empty(), "{:#?}", facts.diagnostics);
    let instances = facts
        .checked_call_types
        .generic
        .values()
        .collect::<Vec<_>>();
    assert_eq!(instances.len(), 2);
    assert!(
        instances
            .iter()
            .any(|instance| instance.result == Type::float())
    );
    assert!(
        instances
            .iter()
            .any(|instance| instance.result == Type::int())
    );
    let lowered = lower_checked_surface_module(&module);
    assert!(lowered.diagnostics.is_empty(), "{:#?}", lowered.diagnostics);
    assert!(lowered.core.is_some() && lowered.ir.is_some());
}

// A stable structured leaf still uses lexical inference, but only once per
// arithmetic region. Count the preparation *before* cache lookup, including
// reference walks, scoped capture/fact construction, and private inference.
// A private-visit or binding-clone-only counter missed the original regression.
#[test]
fn structured_numeric_chains_have_linear_shape_discovery_work() {
    for leaf in [
        "field",
        "distinct-field",
        "deferred-field",
        "deferred-distinct-field",
        "deferred-call",
        "deferred-block",
        "deferred-remainder",
        "call",
        "block",
        "remainder",
        "refined-call",
    ] {
        let measurements =
            [32, 64, 128, 256].map(|terms| measure_structured_numeric_work(leaf, terms));
        for pair in measurements.windows(2) {
            for category in 0..pair[0].len() {
                assert!(
                    pair[1][category] <= pair[0][category] * 2 + 64,
                    "leaf={leaf}, category={category}: {measurements:?}"
                );
            }
        }
    }
}

fn structured_numeric_source(leaf: &str, terms: usize) -> String {
    let deferred = leaf.starts_with("deferred-");
    let leaf = leaf.strip_prefix("deferred-").unwrap_or(leaf);
    let declarations = if leaf == "distinct-field" {
        (0..terms)
            .map(|i| format!(" let x{i} = {{value: 1}}\n"))
            .collect::<String>()
    } else {
        " let x = {value: 1}\n".to_owned()
    };
    let expression = (0..terms)
        .map(|i| match leaf {
            "field" => "x.value".to_owned(),
            "distinct-field" => format!("x{i}.value"),
            "call" => "mono(x.value)".to_owned(),
            "refined-call" => "mono(x.state)".to_owned(),
            "block" => "begin\n let y = x.value\n y\nend".to_owned(),
            "remainder" => "(x.value % 2)".to_owned(),
            _ => branches::numeric_branch_leaf(leaf),
        })
        .collect::<Vec<_>>()
        .join(" + ");
    if leaf == "refined-call" {
        format!(
            "pub type State\n Ready\n Closed\nend\n\
             fn mono(x: State::Ready) -> Int\n 1\nend\n\
             fn value(state: State) -> Int\n let x = {{state: state}}\n\
             match x.state\n Ready => {expression}\n Closed => 0\nend\nend\n"
        )
    } else if deferred {
        format!(
            "fn mono(x: Int) -> Int\n x\nend\n\
             fn value() -> ()\n{declarations} defer\n let sum = {expression}\n ()\nend\n ()\nend\n"
        )
    } else {
        format!(
            "fn mono(x: Int) -> Int\n x\nend\n\
             fn value() -> Int\n{declarations} {expression}\nend\n"
        )
    }
}

fn measure_structured_numeric_work(leaf: &str, terms: usize) -> [usize; 5] {
    let source = structured_numeric_source(leaf, terms);
    measure_structured_numeric_source(leaf, terms, &source)
}

fn measure_structured_numeric_source(leaf: &str, terms: usize, source: &str) -> [usize; 5] {
    let parsed = parse(&SourceFile::new("main.veln", source));
    assert!(parsed.diagnostics.is_empty(), "{:#?}", parsed.diagnostics);
    let module = lower_surface_ast(&parsed.tree);
    crate::operator_rules::take_numeric_shape_work();
    crate::operator_rules::take_numeric_shape_work_details();
    let started = std::time::Instant::now();
    let diagnostics = analyze_surface_module(&module);
    let total = crate::operator_rules::take_numeric_shape_work();
    let work = crate::operator_rules::take_numeric_shape_work_details();
    assert!(diagnostics.is_empty(), "{leaf}: {diagnostics:#?}");
    eprintln!(
        "structured leaf={leaf} terms={terms}: analyze={:?}, total={total}, {work:?}",
        started.elapsed()
    );
    assert!(work.references >= terms, "reference walks must be observed");
    if leaf.contains("literal") {
        assert_eq!(work.captures, 0, "literal branches have no lexical inputs");
        assert_eq!(work.facts, 0, "literal branches have no scoped places");
    } else {
        assert!(
            work.captures >= terms,
            "snapshot construction must be observed"
        );
        assert!(work.facts >= terms, "scoped place facts must be observed");
    }
    assert!(
        work.private_visits >= terms,
        "private inference must be observed"
    );
    [
        total,
        work.references,
        work.captures,
        work.facts,
        work.private_visits,
    ]
}

#[test]
fn structured_numeric_regions_freeze_pending_input_eligibility_at_entry() {
    let parsed = parse(&SourceFile::new(
        "main.veln",
        "fn value() -> Int\n x.value + x.value\nend\n",
    ));
    assert!(parsed.diagnostics.is_empty());
    let module = lower_surface_ast(&parsed.tree);
    let veln_ast::BodyLineKind::Expr { expr } = &module.functions[0].body[0].kind else {
        panic!()
    };
    let mut frozen_before_completion = crate::operator_rules::LexicalNumericShapes::default();
    let mut bound = Type::Record(vec![("value".into(), Type::Unknown)]);
    frozen_before_completion.enter(expr, |_| Some(bound.clone()));
    bound = Type::Record(vec![("value".into(), Type::float())]);
    let mut probes = 0;
    assert_eq!(
        frozen_before_completion.shape_with_stable_leaves(expr, |_| {
            probes += 1;
            bound.record_field("value").cloned()
        }),
        None
    );
    assert_eq!(
        probes, 0,
        "pending entry inputs must not launch retained probes"
    );

    let mut fresh_after_completion = crate::operator_rules::LexicalNumericShapes::default();
    fresh_after_completion.enter(expr, |_| Some(bound.clone()));
    for _ in 0..3 {
        assert_eq!(
            fresh_after_completion.shape_with_stable_leaves(expr, |_| {
                probes += 1;
                bound.record_field("value").cloned()
            }),
            Some(Type::float())
        );
    }
    assert_eq!(probes, 2);
}

#[test]
fn deferred_structured_shape_discovery_does_not_capture_a_later_reference_early() {
    for reference in [
        "x.value",
        "mono(x.value)",
        "begin\n let y = x.value\n y\nend",
        "(x.value % 2)",
    ] {
        for reference_first in [false, true] {
            let shadow = "begin\n let x = {value: 2}\n x.value\nend";
            let expression = if reference_first {
                format!("{reference} + ({shadow}) + {reference}")
            } else {
                format!("({shadow}) + {reference} + {reference}")
            };
            let source = format!(
                "fn mono(x: Int) -> Int\n x\nend\n\
             fn caller() -> ()\n let x = {{value: 1}}\n defer\n\
             let sum = {expression}\n ()\nend\n\
             let x = {{value: 2.5}}\n let current: Float = x.value + x.value\n ()\nend\n"
            );
            let (module, diagnostics) = analyze(&source);
            if reference_first {
                assert!(diagnostics.is_empty(), "{source}\n{diagnostics:#?}");
                assert!(lower_checked_surface_module(&module).diagnostics.is_empty());
            } else {
                assert_eq!(diagnostics.len(), 1, "{source}\n{diagnostics:#?}");
                assert_eq!(diagnostics[0].id, "name.duplicate");
            }
        }
    }
}

// Capture safety is not a synonym for a fixed result type. An external name
// collision or nested cleanup must still use ordered discovery, even when the
// surrounding arithmetic could otherwise retain a structured leaf's shape.
#[test]
fn deferred_numeric_shape_capture_guard_distinguishes_scoped_work() {
    for (leaf, safe) in [
        ("mono(x.value)", true),
        ("begin\n let y = x.value\n y\nend", true),
        ("(x.value % 2)", true),
        ("mono(begin\n let x = {value: 1}\n x.value\nend)", false),
        ("begin\n let x = {value: 1}\n x.value\nend", false),
        ("(begin\n let x = {value: 1}\n x.value\nend % 2)", false),
        ("begin\n defer\n ()\nend\n x.value\nend", false),
    ] {
        let parsed = parse(&SourceFile::new(
            "main.veln",
            format!("fn value() -> Int\n {leaf}\nend\n"),
        ));
        assert!(
            parsed.diagnostics.is_empty(),
            "{leaf}: {:#?}",
            parsed.diagnostics
        );
        let module = lower_surface_ast(&parsed.tree);
        let veln_ast::BodyLineKind::Expr { expr } = &module.functions[0].body[0].kind else {
            panic!()
        };
        assert_eq!(
            crate::operator_rules::capture_independent_numeric_leaf(expr, |name| name == "x"),
            safe,
            "{leaf}"
        );
    }
}

mod branches;
mod fallback;

#[test]
fn structural_numeric_queries_remain_independent_of_rejected_value_prefixes() {
    for depth in [16, 32, 64] {
        let mut expr = "begin\n let {x: x} = {x: 1.5}\n x\nend".to_owned();
        for _ in 0..depth {
            expr = format!("identity({expr}) + 0.0");
        }
        eprintln!("numeric tree after rejected prefix: depth={depth}");
        let source = format!(
            "{IDENTITY}fn original<T, effect E>() -> Int effects [net]\n 1\nend\npub fn renamed = original\nfn caller() -> ()\n let rejected = {{bad: renamed}}.bad\n let value = {expr}\n ()\nend\n"
        );
        let (_, diagnostics) = analyze(&source);
        assert_eq!(diagnostics.len(), 1, "depth={depth}: {diagnostics:#?}");
        assert_eq!(diagnostics[0].id, "type.explicit_type_arguments");
    }
}
