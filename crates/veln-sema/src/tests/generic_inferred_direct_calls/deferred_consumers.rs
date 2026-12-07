use super::*;

#[test]
fn deferred_sibling_bounds_can_widen_a_provisional_lower_candidate() {
    for (params, args) in [
        (
            "value: T, other: {value: T, items: Vec<U>}, item: U",
            "Closed, make(), 42",
        ),
        (
            "other: {value: T, items: Vec<U>}, item: U, value: T",
            "make(), 42, Closed",
        ),
        (
            "item: U, value: T, other: {value: T, items: Vec<U>}",
            "42, Closed, make()",
        ),
    ] {
        let text = format!(
            "{STATE}\
            fn make<U>() -> {{value: State, items: Vec<U>}}\n {{value: Ready, items: []}}\nend\n\
            fn select<T, U>({params}) -> T\n other.value\nend\n\
            fn caller() -> ()\n let result = select({args})\n ()\nend\n"
        );
        let types = checked_types(&text, 1);
        assert_eq!(types[0].render(), "State");
        assert_deferred_instance_types(&text);
    }
}

fn assert_deferred_instance_types(text: &str) {
    let (module, diagnostics) = analyze(text);
    assert!(diagnostics.is_empty());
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
    let select = facts
        .checked_call_types
        .generic
        .values()
        .find(|i| i.target_name == "select")
        .unwrap();
    let mut params = select.params.iter().map(Type::render).collect::<Vec<_>>();
    params.sort();
    assert_eq!(params, ["Int", "State", "{value: State, items: Vec<Int>}"]);
    let make = facts
        .checked_call_types
        .generic
        .values()
        .find(|i| i.target_name == "make")
        .unwrap();
    assert_eq!(make.result.render(), "{value: State, items: Vec<Int>}");
    assert_deferred_lowering(&module, &select.result, &make.result);
}

fn assert_deferred_lowering(module: &SurfaceModule, result: &Type, nested: &Type) {
    let lowered = lower_checked_surface_module(module);
    assert!(lowered.diagnostics.is_empty(), "{:#?}", lowered.diagnostics);
    let core = lowered.core.unwrap();
    let ir = lowered.ir.unwrap();
    let core_caller = core.functions.iter().find(|f| f.name == "caller").unwrap();
    let ir_caller = ir.functions.iter().find(|f| f.name == "caller").unwrap();
    let CoreStmtKind::Let { expr, .. } = &core_caller.body[0].kind else {
        panic!()
    };
    let veln_ir::IrStmtKind::Let { value, .. } = &ir_caller.body[0].kind else {
        panic!()
    };
    assert_eq!(expr.ty, crate::type_lowering::core_type(result));
    assert_eq!(value.ty, expr.ty);
    let CoreExprKind::Call {
        args: core_args, ..
    } = &expr.kind
    else {
        panic!()
    };
    let veln_ir::IrExprKind::Call { args: ir_args, .. } = &value.kind else {
        panic!()
    };
    for (core_arg, ir_arg) in core_args.iter().zip(ir_args) {
        assert_eq!(core_arg.ty, ir_arg.ty);
        if matches!(core_arg.kind, CoreExprKind::Call { .. }) {
            assert_eq!(core_arg.ty, crate::type_lowering::core_type(nested));
        }
    }
}

#[test]
fn private_return_inference_completes_expression_local_deferred_calls() {
    let text = concat!(
        "fn empty<T>() -> Vec<T>\n []\nend\n",
        "fn use_values<T>(a: Vec<T>, b: T) -> T\n b\nend\n",
        "fn wrapper()\n use_values(empty(), 42)\nend\n",
        "fn caller() -> ()\n let x = wrapper()\n ()\nend\n",
    );
    let (module, diagnostics) = analyze(text);
    assert!(diagnostics.is_empty(), "{diagnostics:#?}");
    let environment = TypeEnvironment::from_module(&module);
    assert_eq!(
        environment.function("wrapper").unwrap().return_type,
        Type::int()
    );
    let lowered = lower_checked_surface_module(&module);
    assert!(lowered.diagnostics.is_empty(), "{:#?}", lowered.diagnostics);
    assert_eq!(
        lowered
            .ir
            .as_ref()
            .unwrap()
            .functions
            .iter()
            .find(|f| f.name == "wrapper")
            .unwrap()
            .return_type,
        crate::type_lowering::core_type(&Type::int())
    );
    assert_eq!(
        lowered
            .core
            .unwrap()
            .functions
            .iter()
            .find(|f| f.name == "wrapper")
            .unwrap()
            .return_type,
        crate::type_lowering::core_type(&Type::int())
    );
}

#[test]
fn deferred_failures_keep_independent_errors_and_rollback_outer_aliases() {
    let (_, diagnostics) = analyze(concat!(
        "fn empty<T>() -> Vec<T>\n []\nend\n",
        "fn use_values<T>(a: Vec<T>, b: T, fixed: Bool) -> T\n b\nend\n",
        "fn wrapper()\n use_values(empty(), 42, 7)\nend\n",
        "fn caller() -> ()\n let xs = []\n let alias = xs\n",
        " let bad = use_values(begin\n use_values(empty(), 42, true)\n alias\nend, 42, 7)\n",
        " let good: Vec<String> = alias\n let original: Vec<String> = xs\n",
        " let retry = use_values(empty(), \"ok\", true)\n ()\nend\n",
    ));
    assert_eq!(diagnostics.len(), 3, "{diagnostics:#?}");
    assert_eq!(
        diagnostics
            .iter()
            .filter(|d| d.id == "type.mismatch" && d.message == "expected `Bool`, but found `Int`")
            .count(),
        2,
        "{diagnostics:#?}"
    );
    assert_eq!(
        diagnostics
            .iter()
            .filter(|d| d.id == "type.private_inference_incomplete")
            .count(),
        1,
        "{diagnostics:#?}"
    );

    let (_, diagnostics) = analyze(concat!(
        "fn empty<T>() -> Vec<T>\n []\nend\n",
        "fn use_values<T>(a: Vec<T>, fixed: Bool) -> T\n use_values(a, fixed)\nend\n",
        "fn wrapper()\n use_values(empty(), 7)\nend\n",
    ));
    assert!(
        diagnostics.iter().any(|d| d.id == "type.generic_ambiguity"),
        "{diagnostics:#?}"
    );
    assert!(
        diagnostics
            .iter()
            .any(|d| d.id == "type.mismatch" && d.message == "expected `Bool`, but found `Int`"),
        "{diagnostics:#?}"
    );
}

#[test]
fn fixed_result_context_still_rejects_late_wider_bounds() {
    let (_, diagnostics) = analyze(&format!(
        "{STATE}\
        fn make<U>() -> {{value: State, items: Vec<U>}}\n {{value: Ready, items: []}}\nend\n\
        fn select<T, U>(value: T, other: {{value: T, items: Vec<U>}}, item: U) -> T\n other.value\nend\n\
        fn caller() -> ()\n let bad: State::Closed = select(Closed, make(), 42)\n ()\nend\n"
    ));
    assert!(
        diagnostics.iter().any(|d| d.id == "type.mismatch"
            && d.message.contains("State::Closed")
            && d.message.contains("found `{value: State")),
        "{diagnostics:#?}"
    );
}

#[test]
fn private_callback_transport_is_pure_but_invocation_keeps_concrete_effects() {
    for call in [
        "identity(begin\n make()\nend)",
        "identity(if true\n make()\nelse\n make()\nend)",
        "identity<fn() -> () effects [stdio]>(begin\n make()\nend)",
        "identity(make())",
        "identity(noisy)",
        "identity(match true\n true => noisy\n false => noisy\nend)",
        "identity(if true\n noisy\nelse\n noisy\nend)",
        "identity(begin\n noisy\nend)",
        "identity<fn() -> () effects [stdio]>(match true\n true => noisy\n false => noisy\nend)",
        "identity(begin\n let noisy: fn() -> () effects [stdio] = noisy\n noisy\nend)",
        "identity<fn() -> () effects [stdio]>(noisy)",
        "unbox({x: noisy})",
        "unbox_adt(Boxed(noisy))",
        "unbox_adt(identity(Boxed(noisy)))",
        "unbox_adt(identity<Boxed<fn() -> () effects [stdio]>>(Boxed(noisy)))",
        "unbox_adt<fn() -> () effects [stdio]>(identity(Boxed(noisy)))",
    ] {
        for invoke in [false, true] {
            let (module, diagnostics) = analyze(&format!(
                "{IDENTITY}\
                type Boxed<T>\n Boxed(value: T)\nend\n\
                fn unbox<T>(r: {{x: T}}) -> T\n r.x\nend\n\
                fn unbox_adt<T>(value: Boxed<T>) -> T\n match value\n Boxed(x) => x\nend\nend\n\
                fn noisy() -> () effects [stdio]\n stdio::println(\"noise\")\nend\n\
                fn factory() -> fn() -> () effects [stdio]\n noisy\nend\n\
                fn make() -> String\n \"shadowed\"\nend\n\
                fn wrapper() -> ()\n let make = factory\n let f = {call}\n {}\nend\n\
                pub fn caller() -> ()\n wrapper()\nend\n",
                if invoke { "f()" } else { "()" }
            ));
            let environment = TypeEnvironment::from_module(&module);
            assert_eq!(
                environment.function("wrapper").unwrap().effects,
                if invoke { vec!["stdio"] } else { vec![] },
                "{call}"
            );
            assert_eq!(diagnostics.len(), usize::from(invoke), "{diagnostics:#?}");
            if invoke {
                assert_eq!(diagnostics[0].id, "effect.missing_public");
            }
        }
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
fn nested_success_and_ambiguity_have_bounded_analysis_work() {
    for resolved in [false, true] {
        let measurements = [8, 12, 16, 20, 24].map(|depth| {
            let mut expr = if resolved { "empty<Int>()" } else { "empty()" }.to_string();
            for _ in 0..depth { expr = format!("identity({expr})"); }
            let source = format!("{IDENTITY}fn empty<T>() -> Vec<T>\n []\nend\nfn caller() -> ()\n let v = {expr}\n ()\nend\n");
            let parsed = parse(&SourceFile::new("main.veln", source));
            assert!(parsed.diagnostics.is_empty());
            let module = lower_surface_ast(&parsed.tree);
            crate::aggregate_type_join::reset_work();
            crate::aggregate_type_join::reset_bounded_frames();
            let started = std::time::Instant::now();
            let (diagnostics, clones) = crate::semantic_model::measure_type_clone_nodes(|| analyze_surface_module(&module));
            assert_eq!(diagnostics.is_empty(), resolved, "{diagnostics:#?}");
            assert!(diagnostics.iter().all(|d| d.id == "type.generic_ambiguity"));
            let work = clones + crate::aggregate_type_join::take_work() + crate::aggregate_type_join::take_bounded_frames();
            eprintln!("nested inferred resolved={resolved} depth={depth}: analyze={:?}, work={work}, cloned_nodes={clones}", started.elapsed());
            work
        });
        for pair in measurements.windows(2) {
            assert!(pair[1] <= pair[0] * 3, "{measurements:?}");
        }
    }
}

#[test]
fn partial_structural_lower_bounds_survive_until_sibling_completion() {
    for (params, args) in [
        (
            "value: T, other: {whole: T, marker: Vec<U>}, item: U",
            "{value: Closed, items: [1]}, make(), 42",
        ),
        (
            "other: {whole: T, marker: Vec<U>}, item: U, value: T",
            "make(), 42, {value: Closed, items: [1]}",
        ),
        (
            "item: U, value: T, other: {whole: T, marker: Vec<U>}",
            "42, {value: Closed, items: [1]}, make()",
        ),
    ] {
        for make in ["make()", "make<Int>()"] {
            let args = args.replace("make()", make);
            let text = format!(
                "{STATE}\
                fn make<U>() -> {{whole: {{value: State, items: Vec<U>}}, marker: Vec<U>}}\n {{whole: {{value: Ready, items: []}}, marker: []}}\nend\n\
                fn select<T, U>({params}) -> T\n other.whole\nend\n\
                fn caller() -> ()\n let result = select({args})\n ()\nend\n"
            );
            let types = checked_types(&text, 1);
            assert_eq!(types[0].render(), "{items: Vec<Int>, value: State}");
            let (module, diagnostics) = analyze(&text);
            assert!(diagnostics.is_empty());
            let nested = assert_partial_structural_instance_types(&module, make == "make()");
            assert_deferred_lowering(&module, &types[0], &nested);
            let fixed = text.replace(
                "let result =",
                "let result: {value: State::Closed, items: Vec<Int>} =",
            );
            let (_, diagnostics) = analyze(&fixed);
            assert!(
                diagnostics.iter().any(|d| d.id == "type.mismatch"),
                "{diagnostics:#?}"
            );
        }
    }
}

fn assert_partial_structural_instance_types(module: &SurfaceModule, inferred_make: bool) -> Type {
    let environment = TypeEnvironment::from_module(module);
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
    let select = facts
        .checked_call_types
        .generic
        .values()
        .find(|i| i.target_name == "select")
        .unwrap();
    let mut params = select.params.iter().map(Type::render).collect::<Vec<_>>();
    params.sort();
    assert_eq!(
        params,
        [
            "Int",
            "{items: Vec<Int>, value: State}",
            "{whole: {items: Vec<Int>, value: State}, marker: Vec<Int>}"
        ]
    );
    let (_, nested) = crate::call_resolution::generic::instantiate(
        environment.function("make").unwrap(),
        &[Type::int()],
    );
    if inferred_make {
        let make = facts
            .checked_call_types
            .generic
            .values()
            .find(|i| i.target_name == "make")
            .unwrap();
        assert!(crate::type_relations::invariant_args_match(
            std::slice::from_ref(&make.result),
            std::slice::from_ref(&nested)
        ));
    }
    nested
}

#[test]
fn private_generic_list_arguments_join_without_a_fixed_element_context() {
    for items in ["Ready, Closed", "Closed, Ready"] {
        for (call, annotation) in [
            ("values", ""),
            ("values<State>", ""),
            ("values", " -> Vec<State>"),
        ] {
            let text = format!(
                "{STATE}\
                fn values<T>(items: Vec<T>) -> Vec<T>\n items\nend\n\
                fn wrapper(){annotation}\n {call}([{items}])\nend\n\
                fn caller() -> ()\n let result = wrapper()\n ()\nend\n"
            );
            let (module, diagnostics) = analyze(&text);
            assert!(diagnostics.is_empty(), "{diagnostics:#?}");
            let environment = TypeEnvironment::from_module(&module);
            let ty = environment.function("wrapper").unwrap().return_type.clone();
            assert_eq!(ty.render(), "Vec<State>");
            let lowered = lower_checked_surface_module(&module);
            assert!(lowered.diagnostics.is_empty(), "{:#?}", lowered.diagnostics);
            let core = lowered.core.unwrap();
            let ir = lowered.ir.unwrap();
            for name in ["wrapper", "caller"] {
                let core_fn = core.functions.iter().find(|f| f.name == name).unwrap();
                let ir_fn = ir.functions.iter().find(|f| f.name == name).unwrap();
                assert_eq!(core_fn.return_type, ir_fn.return_type);
                if name == "wrapper" {
                    assert_eq!(core_fn.return_type, crate::type_lowering::core_type(&ty));
                } else {
                    assert_lowered_type(&core_fn.body[0], &ty);
                    let veln_ir::IrStmtKind::Let { value, .. } = &ir_fn.body[0].kind else {
                        panic!()
                    };
                    assert_eq!(value.ty, crate::type_lowering::core_type(&ty));
                }
            }
        }
    }
    for (items, annotation) in [
        ("Ready, Closed", " -> Vec<State::Ready>"),
        ("1, \"bad\"", ""),
    ] {
        let (_, diagnostics) = analyze(&format!(
            "{STATE}\
            fn values<T>(items: Vec<T>) -> Vec<T>\n items\nend\n\
            fn wrapper(){annotation}\n values([{items}])\nend\n"
        ));
        assert!(
            diagnostics.iter().any(|d| d.id == "type.mismatch"),
            "{diagnostics:#?}"
        );
    }
}

#[test]
fn private_wrappers_return_completed_callable_values() {
    for argument in [
        "answer",
        "match true\n true => answer\n false => answer\nend",
        "if true\n answer\nelse\n answer\nend",
        "begin\n let alias = answer\n alias\nend",
        "begin\n make()\nend",
        "if true\n make()\nelse\n make()\nend",
    ] {
        for call in [
            format!("identity({argument})"),
            format!("identity<fn() -> Int>({argument})"),
        ] {
            let (module, diagnostics) = analyze(&format!(
                "{IDENTITY}fn answer() -> Int\n 42\nend\nfn factory() -> fn() -> Int\n answer\nend\nfn make() -> String\n \"shadowed\"\nend\nfn wrapper()\n let make = factory\n {call}\nend\nfn caller() -> ()\n let f = wrapper()\n let result: Int = f()\n ()\nend\n"
            ));
            assert!(diagnostics.is_empty(), "{call}: {diagnostics:#?}");
            let environment = TypeEnvironment::from_module(&module);
            assert_eq!(
                environment
                    .function("wrapper")
                    .unwrap()
                    .return_type
                    .render(),
                "fn() -> Int"
            );
            let lowered = lower_checked_surface_module(&module);
            assert!(lowered.diagnostics.is_empty(), "{:#?}", lowered.diagnostics);
            let core = lowered.core.unwrap();
            let ir = lowered.ir.unwrap();
            let expected =
                crate::type_lowering::core_type(&Type::function(vec![], Type::int(), vec![]));
            assert_eq!(
                core.functions
                    .iter()
                    .find(|f| f.name == "wrapper")
                    .unwrap()
                    .return_type,
                expected
            );
            assert_eq!(
                ir.functions
                    .iter()
                    .find(|f| f.name == "wrapper")
                    .unwrap()
                    .return_type,
                expected
            );
        }
    }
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
        2,
        "{diagnostics:#?}"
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
    let measurements = [16, 32, 64, 128].map(|depth| {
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
        let (diagnostics, clones) =
            crate::semantic_model::measure_type_clone_nodes(|| analyze_surface_module(&module));
        assert!(diagnostics.is_empty(), "{diagnostics:#?}");
        let work = clones
            + crate::aggregate_type_join::take_work()
            + crate::aggregate_type_join::take_bounded_frames();
        eprintln!(
            "structural numeric depth={depth}: analyze={:?}, work={work}",
            started.elapsed()
        );
        work
    });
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
