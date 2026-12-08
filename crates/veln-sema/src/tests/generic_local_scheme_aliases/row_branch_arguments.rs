use super::*;

fn branch(argument: &str, matched: bool) -> String {
    if matched {
        format!("match true\n true => {argument}\n false => {argument}\n end")
    } else {
        format!("if true\n {argument}\n else\n {argument}\n end")
    }
}

// The record is a monotype, not a container of schemes. Its callback's effects
// must survive a partially masked row context on either query path.
#[test]
fn generic_local_scheme_aliases_row_record_branches_preserve_effects_and_completion() {
    for matched in [false, true] {
        for argument in [
            "{call: callback}",
            "id({call: callback})",
            "id<{call: fn(Int) -> Int effects [stdio]}>({call: callback})",
        ] {
            for effectful in [false, true] {
                for pending in [false, true] {
                    for invoked in [false, true] {
                        let source =
                            record_branch_source(argument, matched, effectful, pending, invoked);
                        let (module, diagnostics) = analyze(&source);
                        let mut expected = Vec::new();
                        if invoked {
                            expected.push("stdio");
                        }
                        if effectful && argument.starts_with("id") {
                            expected.push("time");
                        }
                        assert_eq!(
                            wrapper_effects(&module),
                            expected,
                            "{source}\n{diagnostics:#?}"
                        );
                        assert_eq!(
                            diagnostics.len(),
                            expected.len(),
                            "{source}\n{diagnostics:#?}"
                        );
                        for (diagnostic, effect) in diagnostics.iter().zip(&expected) {
                            assert_eq!(diagnostic.id, "effect.missing_public", "{source}");
                            assert_eq!(
                                diagnostic.message,
                                format!("public function uses undeclared effect `{effect}`")
                            );
                            assert!(!diagnostic.related.is_empty());
                        }
                        let declaration = if expected.is_empty() {
                            "pub fn entry() -> ()".to_string()
                        } else {
                            format!("pub fn entry() -> () effects [{}]", expected.join(", "))
                        };
                        let declared = source.replace("pub fn entry() -> ()", &declaration);
                        let (_, diagnostics) = analyze(&declared);
                        assert!(diagnostics.is_empty(), "{declared}\n{diagnostics:#?}");
                    }
                }
            }
        }
    }
}

fn record_branch_source(
    argument: &str,
    matched: bool,
    effectful: bool,
    pending: bool,
    invoked: bool,
) -> String {
    let argument = branch(argument, matched);
    let effects = if effectful { " effects [time]" } else { "" };
    let (param, local, arg) = if pending {
        ("xs: Vec<Int>, ", " let xs = []\n", "xs, ")
    } else {
        ("", "", "")
    };
    let (result, body, row) = if invoked {
        ("Int", "let call = value.call\n call(1)", " effects [...E]")
    } else {
        ("{call: fn(Int) -> Int effects [...E]}", "value", "")
    };
    format!(
        "fn identity<T>(value: T) -> T{effects}\n value\nend\nfn callback(n: Int) -> Int effects [stdio]\n n\nend\nfn invoke<effect E>({param}value: {{call: fn(Int) -> Int effects [...E]}}) -> {result}{row}\n {body}\nend\nfn wrapper() -> ()\n let id = identity\n{local} let n = invoke({arg}{argument})\n ()\nend\npub fn entry() -> ()\n wrapper()\nend\n"
    )
}

#[test]
fn generic_local_scheme_aliases_row_record_branch_instances_agree_with_core_and_ir() {
    for matched in [false, true] {
        for argument in [
            "id({call: callback})",
            "id<{call: fn(Int) -> Int effects [stdio]}>({call: callback})",
        ] {
            for pending in [false, true] {
                let source = record_branch_source(argument, matched, true, pending, true).replace(
                    "pub fn entry() -> ()",
                    "pub fn entry() -> () effects [stdio, time]",
                );
                let (module, diagnostics) = analyze(&source);
                assert!(diagnostics.is_empty(), "{source}\n{diagnostics:#?}");
                let record = Type::Record(
                    vec![(
                        "call".into(),
                        Type::function(vec![Type::int()], Type::int(), vec!["stdio".into()]),
                    )]
                    .into(),
                );
                let checked = facts(&module, "wrapper");
                assert_eq!(checked.row_calls.len(), 1);
                let row = checked.row_calls.values().next().unwrap();
                assert_eq!(row.params.last(), Some(&record));
                assert_eq!(row.result, Type::int());
                assert_eq!(checked.generic.len(), 2);
                for instance in checked.generic.values() {
                    assert_eq!(instance.target_name, "identity");
                    assert_eq!(instance.params.as_slice(), std::slice::from_ref(&record));
                    assert_eq!(instance.result, record);
                }
                let lowered = lower_checked_surface_module(&module);
                assert!(lowered.diagnostics.is_empty(), "{:#?}", lowered.diagnostics);
                let core = lowered.core.unwrap();
                let ir = lowered.ir.unwrap();
                let core = core.functions.iter().find(|f| f.name == "wrapper").unwrap();
                let ir = ir.functions.iter().find(|f| f.name == "wrapper").unwrap();
                assert_eq!(core.effects, ir.effects);
                let mut effects = core.effects.clone();
                effects.sort();
                assert_eq!(effects, ["stdio", "time"]);
                let index = if pending { 2 } else { 1 };
                let CoreStmtKind::Let { expr, .. } = &core.body[index].kind else {
                    panic!()
                };
                let veln_ir::IrStmtKind::Let { value, .. } = &ir.body[index].kind else {
                    panic!()
                };
                let (owner, args) = super::row_arguments::core_call(expr);
                let (ir_owner, ir_args) = super::row_arguments::ir_call(value);
                assert_eq!(owner, "invoke");
                assert_eq!(ir_owner, owner);
                assert_eq!(expr.ty, veln_core::CoreType::int());
                assert_eq!(value.ty, expr.ty);
                assert_branch_lowering(
                    args.last().unwrap(),
                    ir_args.last().unwrap(),
                    &crate::type_lowering::core_type(&record),
                );
            }
        }
    }
}

fn assert_branch_lowering(
    core: &veln_core::CoreExpr,
    ir: &veln_ir::IrExpr,
    record: &veln_core::CoreType,
) {
    assert_eq!(&core.ty, record);
    assert_eq!(&ir.ty, record);
    match (&core.kind, &ir.kind) {
        (CoreExprKind::Match { arms, .. }, veln_ir::IrExprKind::Match { arms: ir_arms, .. }) => {
            assert_eq!(arms.len(), 2);
            assert_eq!(ir_arms.len(), 2);
            for (arm, ir_arm) in arms.iter().zip(ir_arms) {
                assert_branch_lowering(&arm.expr, &ir_arm.value, record);
            }
        }
        (
            CoreExprKind::CleanupRegion { region },
            veln_ir::IrExprKind::CleanupRegion { region: ir_region },
        ) => {
            let (CoreStmtKind::Expr { expr } | CoreStmtKind::Return { expr }) =
                &region.last().unwrap().kind
            else {
                panic!("{region:#?}")
            };
            let (veln_ir::IrStmtKind::Expr { value } | veln_ir::IrStmtKind::Return { value }) =
                &ir_region.last().unwrap().kind
            else {
                panic!("{ir_region:#?}")
            };
            assert_branch_lowering(expr, value, record);
        }
        (CoreExprKind::Call { .. }, veln_ir::IrExprKind::Call { .. }) => {
            let (owner, args) = super::row_arguments::core_call(core);
            let (ir_owner, ir_args) = super::row_arguments::ir_call(ir);
            assert_eq!(owner, "identity");
            assert_eq!(ir_owner, owner);
            assert_eq!(&args[0].ty, record);
            assert_eq!(&ir_args[0].ty, record);
        }
        _ => panic!("{core:#?}\n{ir:#?}"),
    }
}

#[test]
fn generic_local_scheme_aliases_row_record_branches_reject_without_leaking_instances() {
    for matched in [false, true] {
        for (consumer, flag) in [("accepts_pure", "true"), ("accepts_stdio", "1")] {
            let argument = branch("id({call: callback})", matched);
            let source = format!(
                "fn identity<T>(value: T) -> T effects [time]\n value\nend\nfn callback(n: Int) -> Int effects [stdio]\n n\nend\nfn accepts_pure(callback: fn(Int) -> Int) -> ()\n ()\nend\nfn accepts_stdio(callback: fn(Int) -> Int effects [stdio]) -> ()\n ()\nend\nfn constrained<effect E>(xs: Vec<Int>, value: {{call: fn(Int) -> Int effects [...E]}}, consume: fn(fn(Int) -> Int effects [...E]) -> (), flag: Bool) -> Int effects [net, ...E]\n 1\nend\nfn wrapper() -> ()\n let id = identity\n let xs = []\n let bad = constrained(xs, {argument}, {consumer}, {flag})\n let fixed: Vec<String> = xs\n let good = id(xs)\n let other = id(true)\n ()\nend\npub fn entry() -> () effects [time]\n wrapper()\nend\n"
            );
            let (module, diagnostics) = analyze(&source);
            assert_eq!(diagnostics.len(), 1, "{source}\n{diagnostics:#?}");
            assert_eq!(diagnostics[0].id, "type.mismatch", "{source}");
            // The rejected row call never invokes the callback or its own body;
            // evaluating the independent, accepted transport still requires time.
            assert_eq!(wrapper_effects(&module), ["time"], "{source}");
            let checked = facts(&module, "wrapper");
            assert!(checked.row_calls.is_empty(), "{source}");
            assert_eq!(checked.generic.len(), 2, "{source}");
            for result in [Type::vec(Type::string()), Type::bool()] {
                assert!(
                    checked
                        .generic
                        .values()
                        .any(|instance| instance.target_name == "identity"
                            && instance.params == [result.clone()]
                            && instance.result == result),
                    "{source}"
                );
            }
        }
    }
}

#[test]
fn generic_local_scheme_aliases_row_record_branches_have_bounded_work() {
    for matched in [false, true] {
        let mut measurements = Vec::new();
        for count in [16, 32, 64] {
            let call = format!(
                " let n = invoke({})\n",
                branch("id({call: callback})", matched)
            );
            let source = record_branch_source("id({call: callback})", matched, true, false, true)
                .replace(&call, &format!(" begin\n{call} ()\n end\n").repeat(count))
                .replace(
                    "pub fn entry() -> ()",
                    "pub fn entry() -> () effects [stdio, time]",
                );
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
                "row record matched={matched} count={count}: parse={parse_time:?}, lower={lower_time:?}, analyze={:?}, work={work}",
                started.elapsed()
            );
            measurements.push(work);
        }
        for pair in measurements.windows(2) {
            assert!(pair[1] <= pair[0] * 3, "{measurements:?}");
        }
    }
}
