use super::*;

fn list_source(argument: &str, pending: bool, annotated: bool, invoked: bool) -> String {
    let (param, local, arg) = if pending {
        (
            "xs: Vec<Int>, ",
            if annotated {
                " let xs: Vec<Int> = []\n"
            } else {
                " let xs = []\n"
            },
            "xs, ",
        )
    } else {
        ("", "", "")
    };
    let list = "Vec<{call: fn(Int) -> Int effects [...E]}>";
    let (result, body, row) = if invoked {
        ("Int", "1", " effects [...E]")
    } else {
        (list, "value", "")
    };
    format!(
        "fn identity<T>(value: T) -> T effects [stdio]\n value\nend\nfn callback(n: Int) -> Int effects [time]\n n\nend\nfn invoke<effect E>({param}value: {list}) -> {result}{row}\n {body}\nend\nfn wrapper() -> ()\n let id = identity\n{local} let n = invoke({arg}{argument})\n ()\nend\npub fn entry() -> ()\n wrapper()\nend\n"
    )
}

#[test]
fn generic_local_scheme_aliases_row_lists_preserve_partial_context_and_effects() {
    for (pending, annotated) in [(false, false), (true, false), (true, true)] {
        for argument in [
            "[id({call: callback})]",
            "begin\n [id({call: callback})]\n end",
            "begin\n [id<{call: fn(Int) -> Int effects [time]}>({call: callback})]\n end",
            "begin\n [{call: callback}]\n end",
            "begin\n let values: Vec<{call: fn(Int) -> Int effects [time]}> = [id({call: callback})]\n values\n end",
        ] {
            for invoked in [false, true] {
                let source = list_source(argument, pending, annotated, invoked);
                let (module, diagnostics) = analyze(&source);
                let mut effects = Vec::new();
                if argument.contains("id(") || argument.contains("id<") {
                    effects.push("stdio");
                }
                if invoked {
                    effects.push("time");
                }
                assert_eq!(
                    wrapper_effects(&module),
                    effects,
                    "{source}\n{diagnostics:#?}"
                );
                assert_eq!(
                    diagnostics.len(),
                    effects.len(),
                    "{source}\n{diagnostics:#?}"
                );
                for effect in &effects {
                    let diagnostic = diagnostics
                        .iter()
                        .find(|d| {
                            d.message
                                == format!("public function uses undeclared effect `{effect}`")
                        })
                        .unwrap();
                    assert_eq!(diagnostic.id, "effect.missing_public");
                    assert_eq!(
                        diagnostic.message,
                        format!("public function uses undeclared effect `{effect}`")
                    );
                    assert!(!diagnostic.related.is_empty());
                }
                let declared = if effects.is_empty() {
                    source.clone()
                } else {
                    source.replace(
                        "pub fn entry() -> ()",
                        &format!("pub fn entry() -> () effects [{}]", effects.join(", ")),
                    )
                };
                let (_, diagnostics) = analyze(&declared);
                assert!(diagnostics.is_empty(), "{declared}\n{diagnostics:#?}");
            }
        }
    }
}

fn nested_branch_source(matched: bool) -> String {
    let record = "{items: [id({call: callback})]}";
    let argument = if matched {
        format!("match true\n true => {record}\n false => {record}\n end")
    } else {
        format!("if true\n {record}\n else\n {record}\n end")
    };
    list_source(&argument, false, false, true).replace(
        "value: Vec<{call: fn(Int) -> Int effects [...E]}>",
        "value: {items: Vec<{call: fn(Int) -> Int effects [...E]}>}",
    )
}

#[test]
fn generic_local_scheme_aliases_row_lists_nested_branches_keep_both_effects() {
    for matched in [false, true] {
        let source = nested_branch_source(matched);
        let (module, diagnostics) = analyze(&source);
        assert_eq!(
            wrapper_effects(&module),
            ["stdio", "time"],
            "{source}\n{diagnostics:#?}"
        );
        assert_eq!(diagnostics.len(), 2, "{diagnostics:#?}");
        assert!(
            diagnostics
                .iter()
                .all(|d| d.id == "effect.missing_public" && !d.related.is_empty())
        );
    }
}

#[test]
fn generic_local_scheme_aliases_row_lists_instances_agree_with_core_and_ir() {
    let record = Type::Record(vec![(
        "call".into(),
        Type::function(vec![Type::int()], Type::int(), vec!["time".into()]),
    )]);
    let list = Type::vec(record.clone());
    for (source, parameter, count, index) in [
        (
            list_source("begin\n [id({call: callback})]\n end", false, false, true),
            list.clone(),
            1,
            1,
        ),
        (
            list_source(
                "[id<{call: fn(Int) -> Int effects [time]}>({call: callback})]",
                true,
                false,
                true,
            ),
            list.clone(),
            1,
            2,
        ),
        (
            nested_branch_source(false),
            Type::Record(vec![("items".into(), list.clone())]),
            2,
            1,
        ),
        (
            nested_branch_source(true),
            Type::Record(vec![("items".into(), list.clone())]),
            2,
            1,
        ),
    ] {
        let source = source.replace(
            "pub fn entry() -> ()",
            "pub fn entry() -> () effects [stdio, time]",
        );
        let (module, diagnostics) = analyze(&source);
        assert!(diagnostics.is_empty(), "{source}\n{diagnostics:#?}");
        assert_list_instance_facts(&module, &record, &parameter, count);
        assert_list_wrapper_lowering(&module, &record, &parameter, index);
    }
}

fn assert_list_instance_facts(
    module: &SurfaceModule,
    record: &Type,
    parameter: &Type,
    count: usize,
) {
    let checked = facts(module, "wrapper");
    assert_eq!(checked.generic.len(), count);
    for instance in checked.generic.values() {
        assert_eq!(instance.target_name, "identity");
        assert_eq!(instance.params.as_slice(), std::slice::from_ref(record));
        assert_eq!(&instance.result, record);
    }
    assert_eq!(checked.row_calls.len(), 1);
    let row = checked.row_calls.values().next().unwrap();
    assert_eq!(row.params.last(), Some(parameter));
    assert_eq!(row.result, Type::int());
}

fn assert_list_wrapper_lowering(
    module: &SurfaceModule,
    record: &Type,
    parameter: &Type,
    index: usize,
) {
    let lowered = lower_checked_surface_module(module);
    assert!(lowered.diagnostics.is_empty(), "{:#?}", lowered.diagnostics);
    let core = lowered.core.unwrap();
    let ir = lowered.ir.unwrap();
    let core = core.functions.iter().find(|f| f.name == "wrapper").unwrap();
    let ir = ir.functions.iter().find(|f| f.name == "wrapper").unwrap();
    assert_eq!(core.effects, ir.effects);
    let mut effects = core.effects.clone();
    effects.sort();
    assert_eq!(effects, ["stdio", "time"]);
    let CoreStmtKind::Let { expr, .. } = &core.body[index].kind else {
        panic!()
    };
    let veln_ir::IrStmtKind::Let { value, .. } = &ir.body[index].kind else {
        panic!()
    };
    assert_list_invocation_lowering(expr, value, record, parameter);
}

fn assert_list_invocation_lowering(
    expr: &veln_core::CoreExpr,
    value: &veln_ir::IrExpr,
    record: &Type,
    parameter: &Type,
) {
    let (owner, args) = super::row_arguments::core_call(expr);
    let (ir_owner, ir_args) = super::row_arguments::ir_call(value);
    assert_eq!(owner, "invoke");
    assert_eq!(owner, ir_owner);
    assert_eq!(expr.ty, veln_core::CoreType::int());
    assert_eq!(expr.ty, value.ty);
    assert_list_argument_lowering(
        args.last().unwrap(),
        ir_args.last().unwrap(),
        &crate::type_lowering::core_type(parameter),
        &crate::type_lowering::core_type(record),
    );
}

fn assert_list_argument_lowering(
    core: &veln_core::CoreExpr,
    ir: &veln_ir::IrExpr,
    expected: &veln_core::CoreType,
    record: &veln_core::CoreType,
) {
    assert_eq!(&core.ty, expected);
    assert_eq!(core.ty, ir.ty);
    match (&core.kind, &ir.kind) {
        (
            CoreExprKind::CleanupRegion { region },
            veln_ir::IrExprKind::CleanupRegion { region: ir_region },
        ) => {
            let (CoreStmtKind::Expr { expr } | CoreStmtKind::Return { expr }) =
                &region.last().unwrap().kind
            else {
                panic!()
            };
            let (veln_ir::IrStmtKind::Expr { value } | veln_ir::IrStmtKind::Return { value }) =
                &ir_region.last().unwrap().kind
            else {
                panic!()
            };
            assert_list_argument_lowering(expr, value, expected, record);
        }
        (CoreExprKind::Match { arms, .. }, veln_ir::IrExprKind::Match { arms: ir_arms, .. }) => {
            assert_eq!(arms.len(), 2);
            assert_eq!(arms.len(), ir_arms.len());
            for (arm, ir_arm) in arms.iter().zip(ir_arms) {
                assert_list_argument_lowering(&arm.expr, &ir_arm.value, expected, record);
            }
        }
        (CoreExprKind::Record(fields), veln_ir::IrExprKind::Record(ir_fields)) => {
            assert_eq!(fields.len(), 1);
            assert_eq!(fields[0].name, "items");
            assert_eq!(fields[0].name, ir_fields[0].name);
            assert_list_argument_lowering(
                &fields[0].expr,
                &ir_fields[0].value,
                &veln_core::CoreType::vec(record.clone()),
                record,
            );
        }
        (CoreExprKind::List(items), veln_ir::IrExprKind::List(ir_items)) => {
            assert_eq!(items.len(), 1);
            assert_eq!(items.len(), ir_items.len());
            assert_list_argument_lowering(&items[0], &ir_items[0], record, record);
        }
        (CoreExprKind::Call { .. }, veln_ir::IrExprKind::Call { .. }) => {
            assert_list_transport_lowering(core, ir, record);
        }
        _ => panic!("{core:#?}\n{ir:#?}"),
    }
}

fn assert_list_transport_lowering(
    core: &veln_core::CoreExpr,
    ir: &veln_ir::IrExpr,
    record: &veln_core::CoreType,
) {
    let (owner, args) = super::row_arguments::core_call(core);
    let (ir_owner, ir_args) = super::row_arguments::ir_call(ir);
    assert_eq!(owner, "identity");
    assert_eq!(owner, ir_owner);
    assert_eq!(&args[0].ty, record);
    assert_eq!(args[0].ty, ir_args[0].ty);
}

#[test]
fn generic_local_scheme_aliases_row_lists_reject_without_leaking_completion() {
    for argument in [
        "begin\n [id({call: callback})]\n end",
        "[id({call: callback})]",
    ] {
        for (consumer, flag) in [("accepts_pure", "true"), ("accepts_time", "evaluated()")] {
            let source = format!(
                "fn identity<T>(value: T) -> T effects [stdio]\n value\nend\nfn callback(n: Int) -> Int effects [time]\n n\nend\nfn evaluated() -> Int effects [fs]\n 1\nend\nfn accepts_pure(callback: fn(Int) -> Int) -> ()\n ()\nend\nfn accepts_time(callback: fn(Int) -> Int effects [time]) -> ()\n ()\nend\nfn constrained<effect E>(xs: Vec<Int>, value: Vec<{{call: fn(Int) -> Int effects [...E]}}>, consume: fn(fn(Int) -> Int effects [...E]) -> (), flag: Bool) -> Int effects [net, ...E]\n 1\nend\nfn wrapper() -> ()\n let id = identity\n let xs = []\n let bad = constrained(xs, {argument}, {consumer}, {flag})\n let fixed: Vec<String> = xs\n let good = id(xs)\n let other = id(true)\n ()\nend\npub fn entry() -> () effects [stdio, fs]\n wrapper()\nend\n"
            );
            let (module, diagnostics) = analyze(&source);
            assert_eq!(diagnostics.len(), 1, "{source}\n{diagnostics:#?}");
            assert_eq!(diagnostics[0].id, "type.mismatch");
            let expected = if flag == "true" {
                vec!["stdio"]
            } else {
                vec!["fs", "stdio"]
            };
            assert_eq!(wrapper_effects(&module), expected, "{source}");
            let checked = facts(&module, "wrapper");
            assert!(checked.row_calls.is_empty());
            assert_eq!(checked.generic.len(), 2);
            for result in [Type::vec(Type::string()), Type::bool()] {
                assert!(checked.generic.values().any(|i| i.target_name == "identity"
                    && i.params == [result.clone()]
                    && i.result == result));
            }
        }
    }
}

#[test]
fn generic_local_scheme_aliases_row_lists_have_bounded_work() {
    for pending in [false, true] {
        let mut measurements = Vec::new();
        for count in [16, 32, 64] {
            let source = repeated_list_source(pending, count);
            let started = std::time::Instant::now();
            let parsed = parse(&SourceFile::new("main.veln", source));
            assert!(parsed.diagnostics.is_empty());
            let parse_time = started.elapsed();
            let started = std::time::Instant::now();
            let module = lower_surface_ast(&parsed.tree);
            let lower_time = started.elapsed();
            crate::aggregate_type_join::reset_work();
            let started = std::time::Instant::now();
            let (diagnostics, clones) =
                crate::semantic_model::measure_type_clone_nodes(|| analyze_surface_module(&module));
            assert!(diagnostics.is_empty(), "{diagnostics:#?}");
            let work = clones + crate::aggregate_type_join::take_work();
            eprintln!(
                "row list pending={pending} count={count}: parse={parse_time:?}, lower={lower_time:?}, analyze={:?}, work={work}",
                started.elapsed()
            );
            measurements.push(work);
        }
        for pair in measurements.windows(2) {
            assert!(pair[1] <= pair[0] * 3, "{measurements:?}");
        }
    }
}

fn repeated_list_source(pending: bool, count: usize) -> String {
    let source = list_source("begin\n [id({call: callback})]\n end", pending, false, true);
    let (before, wrapper) = source.split_once("fn wrapper() -> ()\n").unwrap();
    let (body, after) = wrapper.split_once("pub fn entry() -> ()").unwrap();
    let body = body.strip_suffix("end\n").unwrap();
    format!(
        "{before}fn wrapper() -> ()\n{}end\npub fn entry() -> () effects [stdio, time]{after}",
        format!(" begin\n{body} end\n").repeat(count)
    )
}
