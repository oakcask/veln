use super::*;

const ROW_CALL: &str = concat!(
    "fn callback() -> Int effects [random]\n 1\nend\n",
    "fn invoke<effect E>(callback: fn() -> Int effects [...E]) -> Int effects [...E]\n callback()\nend\n",
);

const CALL_FORMS: [(&str, &str); 6] = [
    ("<T>", "noisy"),
    ("<T>", "f"),
    ("<T>", "noisy<Int>"),
    ("<T>", "f<Int>"),
    ("", "noisy"),
    ("", "f"),
];

const CALLBACK_ARGUMENTS: [&str; 3] = [
    "callback",
    "id(callback)",
    "id<fn() -> Int effects [random]>(callback)",
];

// The 72 call shapes (6 outer x 2 inner x 2 annotation x 3 callback)
// compare independent ordinary instantiation against direct/explicit controls.
// Missing-public expectations come from invoking the random callback, not from
// transporting it through identity. An annotation must not change that fact.
#[test]
fn generic_local_scheme_aliases_keep_row_argument_effects_during_completion() {
    for (binders, callee) in CALL_FORMS {
        for inner in ["invoke", "run"] {
            for annotation in ["", ": Vec<Int>"] {
                for callback in CALLBACK_ARGUMENTS {
                    for effects in ["stdio", "random, stdio"] {
                        let value = if binders.is_empty() { "Int" } else { "T" };
                        let source = format!(
                            "{IDENTITY}{ROW_CALL}fn noisy{binders}(xs: Vec<Int>, n: {value}) -> {value} effects [stdio]\n n\nend\nfn wrapper() -> ()\n let f = noisy\n let run = invoke\n let id = identity\n let xs{annotation} = []\n let n = {callee}(xs, {inner}({callback}))\n ()\nend\npub fn entry() -> () effects [{effects}]\n wrapper()\nend\n"
                        );
                        let (module, diagnostics) = analyze(&source);
                        assert_eq!(
                            wrapper_effects(&module),
                            ["random", "stdio"],
                            "{source}\n{diagnostics:#?}"
                        );
                        if effects == "stdio" {
                            assert_eq!(diagnostics.len(), 1, "{source}\n{diagnostics:#?}");
                            assert_eq!(diagnostics[0].id, "effect.missing_public");
                            assert_eq!(
                                diagnostics[0].message,
                                "public function uses undeclared effect `random`"
                            );
                            assert!(!diagnostics[0].related.is_empty());
                        } else {
                            assert!(diagnostics.is_empty(), "{source}\n{diagnostics:#?}");
                        }
                        assert_outer_instance(&module, binders, callee, Type::int(), &source);
                        let checked = facts(&module, "wrapper");
                        let instances = checked
                            .generic
                            .values()
                            .filter(|instance| instance.target_name == "identity")
                            .collect::<Vec<_>>();
                        assert_eq!(
                            instances.len(),
                            usize::from(callback != "callback"),
                            "{source}"
                        );
                        for instance in instances {
                            let callback_type =
                                Type::function(vec![], Type::int(), vec!["random".into()]);
                            assert_eq!(
                                instance.params.as_slice(),
                                std::slice::from_ref(&callback_type),
                                "{source}"
                            );
                            assert_eq!(instance.result, callback_type, "{source}");
                        }
                    }
                }
            }
        }
    }
}

fn assert_outer_instance(
    module: &SurfaceModule,
    binders: &str,
    callee: &str,
    result: Type,
    source: &str,
) {
    let env = TypeEnvironment::from_module(module);
    let owner = env.function("noisy").unwrap();
    let checked = facts(module, "wrapper");
    let outer_instances = checked
        .generic
        .values()
        .filter(|instance| instance.target_name == owner.target_name)
        .collect::<Vec<_>>();
    if !binders.is_empty() && !callee.starts_with("noisy<") {
        assert_eq!(outer_instances.len(), 1, "{source}");
        let instance = outer_instances[0];
        assert_eq!(instance.target_name, owner.target_name, "{source}");
        assert_eq!(
            instance.params,
            [Type::vec(Type::int()), result.clone()],
            "{source}"
        );
        assert_eq!(instance.result, result, "{source}");
    } else {
        assert!(outer_instances.is_empty(), "{source}");
        let (node_id, params, return_type) = if binders.is_empty() {
            (
                owner.node_id,
                owner.params.clone(),
                owner.return_type.clone(),
            )
        } else {
            let signature = explicit_outer_signature(module, &env);
            (
                signature.origin.node_id,
                signature.params,
                signature.return_type,
            )
        };
        assert_eq!(node_id, owner.node_id, "{source}");
        assert_eq!(params, [Type::vec(Type::int()), result.clone()], "{source}");
        assert_eq!(return_type, result, "{source}");
    }
}

// Explicit direct calls publish their signature through the declaration query,
// rather than the inferred-instance facts used by scheme aliases.
fn explicit_outer_signature(
    module: &SurfaceModule,
    env: &TypeEnvironment,
) -> crate::call_resolution::TypeCallSignature {
    let caller = module
        .functions
        .iter()
        .find(|f| f.name.as_deref() == Some("wrapper"))
        .unwrap();
    let expr = caller
        .body
        .iter()
        .find_map(|line| match &line.kind {
            veln_ast::BodyLineKind::Let { expr, .. }
                if matches!(&expr.kind, veln_ast::ExprKind::Call { callee, .. }
                if callee.callee_name_path().is_some_and(|path| path == ["noisy"])) =>
            {
                Some(expr)
            }
            _ => None,
        })
        .expect("expected the explicit outer call initializer");
    let veln_ast::ExprKind::Call { callee, .. } = &expr.kind else {
        panic!("expected an outer call")
    };
    crate::call_resolution::generic::type_signature(callee, caller, env).unwrap()
}

#[test]
fn generic_local_scheme_aliases_substitute_rows_in_argument_results() {
    for (binders, callee) in CALL_FORMS {
        let result_source = "fn() -> Int effects [random]";
        let callee = callee.replace("<Int>", &format!("<{result_source}>"));
        let value = if binders.is_empty() {
            result_source
        } else {
            "T"
        };
        for inner in ["relay", "run"] {
            for annotation in ["", ": Vec<Int>"] {
                for callback in CALLBACK_ARGUMENTS {
                    let source = format!(
                        "{IDENTITY}fn callback() -> Int effects [random]\n 1\nend\nfn relay<effect E>(callback: fn() -> Int effects [...E]) -> fn() -> Int effects [...E]\n callback\nend\nfn noisy{binders}(xs: Vec<Int>, n: {value}) -> {value} effects [stdio]\n n\nend\nfn wrapper() -> ()\n let f = noisy\n let run = relay\n let id = identity\n let xs{annotation} = []\n let n = {callee}(xs, {inner}({callback}))\n n()\n ()\nend\npub fn entry() -> () effects [random, stdio]\n wrapper()\nend\n"
                    );
                    let (module, diagnostics) = analyze(&source);
                    assert!(diagnostics.is_empty(), "{source}\n{diagnostics:#?}");
                    assert_eq!(wrapper_effects(&module), ["random", "stdio"], "{source}");
                    let result = Type::function(vec![], Type::int(), vec!["random".into()]);
                    assert_outer_instance(&module, binders, &callee, result, &source);
                }
            }
        }
    }
}

#[test]
fn generic_local_scheme_aliases_reject_rows_without_publishing_completion_or_effects() {
    for (binders, callee) in CALL_FORMS {
        let callee = callee.replace("<Int>", "<fn() -> Int effects [net]>");
        let value = if binders.is_empty() {
            "fn() -> Int effects [net]"
        } else {
            "T"
        };
        for inner in ["constrained", "run"] {
            for (consumer, flag) in [("accepts_stdio", "true"), ("accepts_net", "1")] {
                for annotation in ["", ": Vec<Int>"] {
                    for callback in ["callback", "id(callback)"] {
                        let recovery = if annotation.is_empty() {
                            "String"
                        } else {
                            "Int"
                        };
                        let source = format!(
                            "{IDENTITY}fn callback() -> Int effects [net]\n 1\nend\nfn observed() -> () effects [random]\n ()\nend\nfn accepts_stdio(callback: fn() -> Int effects [stdio]) -> ()\n ()\nend\nfn accepts_net(callback: fn() -> Int effects [net]) -> ()\n ()\nend\nfn constrained<effect E>(xs: Vec<Int>, produce: fn() -> Int effects [...E], consume: fn(fn() -> Int effects [...E]) -> (), flag: Bool) -> fn() -> Int effects [...E] effects [time, ...E]\n produce\nend\nfn noisy{binders}(xs: Vec<Int>, n: {value}) -> {value} effects [stdio]\n n\nend\nfn wrapper() -> ()\n let f = noisy\n let run = constrained\n let id = identity\n let xs{annotation} = []\n let ys = xs\n let bad = {callee}(xs, {inner}(ys, {callback}, {consumer}, begin\n observed()\n {flag}\n end))\n let fixed: Vec<{recovery}> = ys\n let good = id(xs)\n let other = id(true)\n ()\nend\npub fn entry() -> () effects [random]\n wrapper()\nend\n"
                        );
                        let (module, diagnostics) = analyze(&source);
                        assert_eq!(diagnostics.len(), 1, "{source}\n{diagnostics:#?}");
                        assert_eq!(diagnostics[0].id, "type.mismatch", "{source}");
                        assert_eq!(wrapper_effects(&module), ["random"], "{source}");
                        let checked = facts(&module, "wrapper");
                        assert!(checked.row_calls.is_empty(), "{source}");
                        assert_eq!(checked.generic.len(), 2, "{source}");
                        let mut results = checked
                            .generic
                            .values()
                            .map(|instance| {
                                assert_eq!(instance.target_name, "identity", "{source}");
                                instance.result.render()
                            })
                            .collect::<Vec<_>>();
                        results.sort();
                        assert_eq!(
                            results,
                            ["Bool".into(), format!("Vec<{recovery}>")],
                            "{source}"
                        );
                    }
                }
            }
        }
    }
}

#[test]
fn generic_local_scheme_aliases_row_calls_complete_their_own_siblings() {
    for callee in ["constrained", "run"] {
        for annotation in ["", ": Vec<Int>"] {
            let source = format!(
                "{ROW_CALL}fn accepts_random(callback: fn() -> Int effects [random]) -> ()\n ()\nend\nfn constrained<effect E>(xs: Vec<Int>, produce: fn() -> Int effects [...E], consume: fn(fn() -> Int effects [...E]) -> ()) -> fn() -> Int effects [...E] effects [stdio, ...E]\n produce\nend\nfn wrapper() -> ()\n let run = constrained\n let xs{annotation} = []\n let n = {callee}(xs, callback, accepts_random)\n n()\n ()\nend\npub fn entry() -> () effects [random, stdio]\n wrapper()\nend\n"
            );
            let (module, diagnostics) = analyze(&source);
            assert!(diagnostics.is_empty(), "{source}\n{diagnostics:#?}");
            assert_eq!(wrapper_effects(&module), ["random", "stdio"], "{source}");
        }
    }
}

#[test]
fn generic_local_scheme_aliases_row_completion_has_bounded_work() {
    for inner in ["invoke", "run"] {
        for callback in ["callback", "id(callback)"] {
            let mut measurements = Vec::new();
            for count in [16, 32, 64] {
                let mut body = String::new();
                for _ in 0..count {
                    body.push_str(&format!(
                        " begin\n let xs = []\n let n = f(xs, {inner}({callback}))\n ()\n end\n"
                    ));
                }
                let source = SourceFile::new(
                    "main.veln",
                    format!(
                        "{IDENTITY}{ROW_CALL}fn noisy<T>(xs: Vec<Int>, n: T) -> T effects [stdio]\n n\nend\nfn wrapper() -> ()\n let f = noisy\n let run = invoke\n let id = identity\n{body} ()\nend\npub fn entry() -> () effects [random, stdio]\n wrapper()\nend\n"
                    ),
                );
                let started = std::time::Instant::now();
                let parsed = parse(&source);
                assert!(parsed.diagnostics.is_empty());
                let parse_time = started.elapsed();
                let started = std::time::Instant::now();
                let module = lower_surface_ast(&parsed.tree);
                let lower_time = started.elapsed();
                crate::aggregate_type_join::reset_work();
                let started = std::time::Instant::now();
                let (diagnostics, clones) = crate::semantic_model::measure_type_clone_nodes(|| {
                    analyze_surface_module(&module)
                });
                assert!(diagnostics.is_empty(), "{diagnostics:#?}");
                let work = clones + crate::aggregate_type_join::take_work();
                eprintln!(
                    "row completion {inner}({callback}) count={count}: parse={parse_time:?}, lower={lower_time:?}, analyze={:?}, work={work}",
                    started.elapsed()
                );
                measurements.push(work);
            }
            for pair in measurements.windows(2) {
                assert!(
                    pair[1] <= pair[0] * 3,
                    "{inner}({callback}): {measurements:?}"
                );
            }
        }
    }
}

#[test]
fn generic_local_scheme_aliases_row_callback_instances_keep_core_ir_types_and_owners() {
    for (target, returns_callback) in [("invoke", false), ("relay", true)] {
        let source = format!(
            "{IDENTITY}{ROW_CALL}fn relay<effect E>(callback: fn() -> Int effects [...E]) -> fn() -> Int effects [...E]\n callback\nend\nfn noisy<T>(xs: Vec<Int>, n: T) -> T effects [stdio]\n n\nend\nfn wrapper() -> ()\n let f = noisy\n let id = identity\n let xs = []\n let n = f(xs, {target}(id(callback)))\n ()\nend\npub fn entry() -> () effects [random, stdio]\n wrapper()\nend\n"
        );
        let (module, diagnostics) = analyze(&source);
        assert!(diagnostics.is_empty(), "{source}\n{diagnostics:#?}");
        let expected_effects = if returns_callback {
            vec!["stdio"]
        } else {
            vec!["random", "stdio"]
        };
        assert_eq!(wrapper_effects(&module), expected_effects);
        let lowered = lower_checked_surface_module(&module);
        assert!(lowered.diagnostics.is_empty(), "{:#?}", lowered.diagnostics);
        let core = lowered.core.unwrap();
        let ir = lowered.ir.unwrap();
        let core = core.functions.iter().find(|f| f.name == "wrapper").unwrap();
        let ir = ir.functions.iter().find(|f| f.name == "wrapper").unwrap();
        assert_eq!(core.effects, ir.effects);
        let mut effects = ir.effects.iter().map(String::as_str).collect::<Vec<_>>();
        effects.sort();
        assert_eq!(effects, expected_effects);
        assert_row_call_chain(&core.body[3], &ir.body[3], target, returns_callback);
    }
}

fn assert_row_call_chain(
    core: &veln_core::CoreStmt,
    ir: &veln_ir::IrStmt,
    target: &str,
    returns_callback: bool,
) {
    let callback = crate::type_lowering::core_type(&Type::function(
        vec![],
        Type::int(),
        vec!["random".into()],
    ));
    let result = if returns_callback {
        callback.clone()
    } else {
        veln_core::CoreType::int()
    };
    let CoreStmtKind::Let { expr, .. } = &core.kind else {
        panic!()
    };
    let veln_ir::IrStmtKind::Let { value, .. } = &ir.kind else {
        panic!()
    };
    let (owner, args) = core_call(expr);
    let (ir_owner, ir_args) = ir_call(value);
    assert_eq!(owner, "noisy");
    assert_eq!(owner, ir_owner);
    for ty in [&expr.ty, &value.ty, &args[1].ty, &ir_args[1].ty] {
        assert_eq!(*ty, result);
    }
    let (owner, args) = core_call(&args[1]);
    let (ir_owner, ir_args) = ir_call(&ir_args[1]);
    assert_eq!(owner, target);
    assert_eq!(owner, ir_owner);
    assert_eq!(args[0].ty, callback);
    assert_eq!(ir_args[0].ty, callback);
    assert_eq!(core_call(&args[0]).0, "identity");
    assert_eq!(ir_call(&ir_args[0]).0, "identity");
}

pub(super) fn core_call(expr: &veln_core::CoreExpr) -> (&str, &[veln_core::CoreExpr]) {
    let CoreExprKind::Call { target, args } = &expr.kind else {
        panic!("{expr:#?}")
    };
    let owner = match target {
        CoreCallTarget::Function(owner)
        | CoreCallTarget::CallbackBoundary {
            target: veln_core::CoreCallbackTarget::Function(owner),
            ..
        } => owner,
        _ => panic!("{target:#?}"),
    };
    (owner, args)
}

pub(super) fn ir_call(expr: &veln_ir::IrExpr) -> (&str, &[veln_ir::IrExpr]) {
    let veln_ir::IrExprKind::Call { target, args } = &expr.kind else {
        panic!("{expr:#?}")
    };
    let owner = match target {
        veln_ir::IrCallTarget::Function(owner)
        | veln_ir::IrCallTarget::CallbackBoundary {
            target: veln_ir::IrCallbackTarget::Function(owner),
            ..
        } => owner,
        _ => panic!("{target:#?}"),
    };
    (owner, args)
}

#[test]
fn generic_local_scheme_aliases_row_instances_roll_back_with_rejected_outer_calls() {
    for inner in ["invoke", "run"] {
        let source = format!(
            "{IDENTITY}{ROW_CALL}fn noisy<T>(xs: Vec<Int>, n: T, flag: Bool) -> T effects [stdio]\n n\nend\nfn wrapper() -> ()\n let f = noisy\n let id = identity\n let run = invoke\n let xs = []\n let bad = f(xs, {inner}(id(callback)), 1)\n let fixed: Vec<String> = xs\n let good = id(xs)\n let other = id(true)\n ()\nend\npub fn entry() -> () effects [random]\n wrapper()\nend\n"
        );
        let (module, diagnostics) = analyze(&source);
        assert_eq!(diagnostics.len(), 1, "{source}\n{diagnostics:#?}");
        assert_eq!(diagnostics[0].id, "type.mismatch");
        // The rejected outer body never runs, but the accepted inner invocation
        // is independently evaluated and still calls the random callback.
        assert_eq!(wrapper_effects(&module), ["random"], "{source}");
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

#[test]
fn generic_local_scheme_aliases_row_mask_does_not_relax_rigid_upper_bounds() {
    let source = format!(
        "{IDENTITY}fn accepts_pure(callback: fn() -> Int) -> ()\n ()\nend\nfn constrained<effect E>(produce: fn() -> Int effects [...E], consume: fn(fn() -> Int effects [...E]) -> ()) -> () effects [time, ...E]\n ()\nend\nfn wrapper<effect R>(callback: fn() -> Int effects [...R]) -> () effects [...R]\n let id = identity\n constrained(id(callback), accepts_pure)\n let good = id(1)\n let other = id(true)\n ()\nend\n"
    );
    let (module, diagnostics) = analyze(&source);
    assert_eq!(diagnostics.len(), 1, "{source}\n{diagnostics:#?}");
    assert_eq!(diagnostics[0].id, "type.mismatch");
    assert_eq!(wrapper_effects(&module), ["...R"]);
    let checked = facts(&module, "wrapper");
    assert!(checked.row_calls.is_empty());
    assert_eq!(checked.generic.len(), 2);
    assert!(
        checked
            .generic
            .values()
            .all(|instance| instance.target_name == "identity"
                && [Type::int(), Type::bool()].contains(&instance.result))
    );
}
