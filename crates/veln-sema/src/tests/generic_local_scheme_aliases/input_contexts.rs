use super::*;

const MAYBE: &str = "type Maybe<T>\n Present(value: T)\n Absent\nend\n";
const PACKET: &str =
    "schema Packet\n format binary\n count: UInt8\n items: Repeat(count, UInt8)\nend\n";

// Context flows INTO the scrutinee / schema input, rather than out of a
// schema result or into a pattern arm. Compare facts and effect rows together.
#[test]
fn generic_local_scheme_aliases_keep_pattern_and_schema_input_effects() {
    for schema in [false, true] {
        for call in [
            "noisy(identity",
            "call(id",
            "noisy<Int>(identity",
            "call<Int>(id",
        ] {
            for block in [false, true] {
                for (annotated, constructor) in [(false, false), (true, false), (false, true)] {
                    let (source, result) =
                        contextual_source(schema, call, block, annotated, constructor);
                    let (module, diagnostics) = analyze(&source);
                    assert_eq!(
                        wrapper_effects(&module),
                        ["stdio"],
                        "{source}\n{diagnostics:#?}"
                    );
                    assert_eq!(diagnostics.len(), 1, "{source}\n{diagnostics:#?}");
                    assert_eq!(diagnostics[0].id, "effect.missing_public");
                    assert_eq!(diagnostics[0].related.len(), 1);
                    assert!(
                        diagnostics[0].related[0]
                            .to_json()
                            .contains("Call to `wrapper` requires this effect.")
                    );
                    let instances = binding_effects::binding_call_instances(&module);
                    assert_eq!(instances.len(), 1, "{source}");
                    let (owner, params, actual) = &instances[0];
                    assert_eq!(owner, "noisy");
                    let mut expected_params =
                        vec![Type::function(vec![Type::int()], Type::int(), vec![])];
                    if !schema {
                        expected_params.push(Type::vec(Type::int()));
                    }
                    assert_eq!(params.as_slice(), expected_params, "{source}");
                    assert_eq!(actual, &result, "{source}");
                    let accepted_source = source.replace(
                        "pub fn entry() -> ()",
                        "pub fn entry() -> () effects [stdio]",
                    );
                    let (accepted, diagnostics) = analyze(&accepted_source);
                    assert!(
                        diagnostics.is_empty(),
                        "{accepted_source}\n{diagnostics:#?}"
                    );
                    assert_context_lowering(
                        &accepted,
                        schema,
                        block,
                        annotated,
                        constructor,
                        &result,
                    );
                }
            }
        }
    }
}

fn contextual_source(
    schema: bool,
    call: &str,
    block: bool,
    annotated: bool,
    constructor: bool,
) -> (String, Type) {
    let (declarations, params, result, value) = if schema {
        (format!("{PACKET}{MAYBE}"), "", "List<T>", "Nil")
    } else {
        (MAYBE.to_string(), ", values: Vec<T>", "Maybe<T>", "Absent")
    };
    let call = format!("{call}{})", if schema { "" } else { ", []" });
    let expression = if block {
        format!("begin\n {call}\n end")
    } else {
        call
    };
    let annotation = if annotated {
        format!(
            " let selected: {} = {expression}\n",
            if schema { "List<Int>" } else { "Maybe<Int>" }
        )
    } else {
        String::new()
    };
    let expression = if annotated { "selected" } else { &expression };
    let expression = if constructor {
        if schema {
            format!("Cons(1, {expression})")
        } else {
            format!("With({expression})")
        }
    } else {
        expression.to_string()
    };
    let operation = if schema {
        format!("let encoded = encode Packet from {{count: 1, items: {expression}}}")
    } else {
        if constructor {
            format!(
                "match {expression}\n With(Present(42)) => ()\n With(Present(_)) => ()\n With(Absent) => ()\n Nothing => ()\n end"
            )
        } else {
            format!(
                "match {expression}\n Present(42) => ()\n Present(_) => ()\n Absent => ()\n end"
            )
        }
    };
    let source = format!(
        "{declarations}type Outer<T>\n With(value: Maybe<T>)\n Nothing\nend\n{IDENTITY}fn noisy<T>(callback: fn(T) -> T{params}) -> {result} effects [stdio]\n {value}\nend\nfn wrapper() -> ()\n let id = identity\n let call = noisy\n{annotation} {operation}\n ()\nend\npub fn entry() -> ()\n wrapper()\nend\n"
    );
    let env_module = lower_surface_ast(&parse(&SourceFile::new("main.veln", &source)).tree);
    let env = TypeEnvironment::from_module(&env_module);
    let result = env.canonicalize_type_annotation_in_owner(
        crate::type_syntax::parse_type_or_unknown(Some(if schema {
            "List<Int>"
        } else {
            "Maybe<Int>"
        })),
        None,
        None,
    );
    (source, result)
}

fn assert_context_lowering(
    module: &SurfaceModule,
    schema: bool,
    block: bool,
    annotated: bool,
    constructor: bool,
    result: &Type,
) {
    let lowered = lower_checked_surface_module(module);
    assert!(lowered.diagnostics.is_empty(), "{:#?}", lowered.diagnostics);
    let core = lowered.core.unwrap();
    let ir = lowered.ir.unwrap();
    let core = core.functions.iter().find(|f| f.name == "wrapper").unwrap();
    let ir = ir.functions.iter().find(|f| f.name == "wrapper").unwrap();
    assert_eq!(core.effects, ["stdio"]);
    assert_eq!(ir.effects, core.effects);
    let core = core_context_input(&core.body[2].kind, schema, annotated);
    let ir = ir_context_input(&ir.body[2].kind, schema, annotated);
    let (core, ir) = if constructor && schema {
        let CoreExprKind::ListCons { tail, .. } = &core.kind else {
            panic!("{core:#?}")
        };
        let veln_ir::IrExprKind::ListCons { tail: ir_tail, .. } = &ir.kind else {
            panic!("{ir:#?}")
        };
        (tail.as_ref(), ir_tail.as_ref())
    } else if constructor {
        let CoreExprKind::AdtVariant {
            payloads: payload, ..
        } = &core.kind
        else {
            panic!("{core:#?}")
        };
        let veln_ir::IrExprKind::AdtVariant {
            payloads: ir_payload,
            ..
        } = &ir.kind
        else {
            panic!("{ir:#?}")
        };
        (
            &payload[usize::from(schema)],
            &ir_payload[usize::from(schema)],
        )
    } else {
        (core, ir)
    };
    let (core, ir) = if block {
        context_block_tail(core, ir)
    } else {
        (core, ir)
    };
    assert_context_instance(core, ir, schema, result);
}

fn core_context_input(stmt: &CoreStmtKind, schema: bool, annotated: bool) -> &veln_core::CoreExpr {
    if annotated {
        let CoreStmtKind::Let { expr, .. } = stmt else {
            panic!()
        };
        expr
    } else if schema {
        let CoreStmtKind::Let { expr, .. } = stmt else {
            panic!()
        };
        let CoreExprKind::Call { args, .. } = &expr.kind else {
            panic!("{expr:#?}")
        };
        let CoreExprKind::Record(fields) = &args[0].kind else {
            panic!()
        };
        &fields.iter().find(|f| f.name == "items").unwrap().expr
    } else {
        let CoreStmtKind::Expr { expr } = stmt else {
            panic!()
        };
        let CoreExprKind::Match { scrutinee, .. } = &expr.kind else {
            panic!()
        };
        scrutinee
    }
}

fn ir_context_input(stmt: &veln_ir::IrStmtKind, schema: bool, annotated: bool) -> &veln_ir::IrExpr {
    if annotated {
        let veln_ir::IrStmtKind::Let { value, .. } = stmt else {
            panic!()
        };
        value
    } else if schema {
        let veln_ir::IrStmtKind::Let { value, .. } = stmt else {
            panic!()
        };
        let veln_ir::IrExprKind::Call { args, .. } = &value.kind else {
            panic!()
        };
        let veln_ir::IrExprKind::Record(fields) = &args[0].kind else {
            panic!()
        };
        &fields.iter().find(|f| f.name == "items").unwrap().value
    } else {
        let veln_ir::IrStmtKind::Expr { value } = stmt else {
            panic!()
        };
        let veln_ir::IrExprKind::Match { scrutinee, .. } = &value.kind else {
            panic!()
        };
        scrutinee
    }
}

pub(super) fn context_block_tail<'a>(
    core: &'a veln_core::CoreExpr,
    ir: &'a veln_ir::IrExpr,
) -> (&'a veln_core::CoreExpr, &'a veln_ir::IrExpr) {
    let CoreExprKind::CleanupRegion { region } = &core.kind else {
        panic!()
    };
    let veln_ir::IrExprKind::CleanupRegion { region: ir_region } = &ir.kind else {
        panic!()
    };
    let CoreStmtKind::Return { expr } = &region.last().unwrap().kind else {
        panic!()
    };
    let veln_ir::IrStmtKind::Return { value } = &ir_region.last().unwrap().kind else {
        panic!()
    };
    (expr, value)
}

pub(super) fn assert_context_instance(
    core: &veln_core::CoreExpr,
    ir: &veln_ir::IrExpr,
    schema: bool,
    result: &Type,
) {
    let CoreExprKind::Call { target, args } = &core.kind else {
        panic!()
    };
    let veln_ir::IrExprKind::Call {
        target: ir_target,
        args: ir_args,
    } = &ir.kind
    else {
        panic!()
    };
    assert!(
        matches!(target, CoreCallTarget::Function(name) | CoreCallTarget::CallbackBoundary {target: veln_core::CoreCallbackTarget::Function(name), ..} if name == "noisy")
    );
    assert!(
        matches!(ir_target, veln_ir::IrCallTarget::Function(name) | veln_ir::IrCallTarget::CallbackBoundary {target: veln_ir::IrCallbackTarget::Function(name), ..} if name == "noisy")
    );
    assert_eq!(core.ty, crate::type_lowering::core_type(result));
    assert_eq!(ir.ty, core.ty);
    assert_eq!(
        args[0].ty,
        CoreType::Function {
            params: vec![CoreType::int()],
            variadic: None,
            return_type: Box::new(CoreType::int()),
            effects: vec![]
        }
    );
    assert_eq!(ir_args[0].ty, args[0].ty);
    if !schema {
        assert_eq!(args[1].ty, CoreType::vec(CoreType::int()));
        assert_eq!(ir_args[1].ty, args[1].ty);
    }
}

#[test]
fn generic_local_scheme_aliases_rejected_input_contexts_keep_independent_effects_and_recover() {
    for schema in [false, true] {
        let (declarations, params, result, value, operations) = if schema {
            (
                PACKET,
                "",
                "List<T>",
                "Nil",
                vec![
                    "let bad = encode Missing from {count: observed(), items: call(id)}",
                    "let bad = encode Packet from {count: begin\n observed()\n true\n end, items: call(id)}",
                ],
            )
        } else {
            (
                MAYBE,
                ", values: Vec<T>",
                "Maybe<T>",
                "Absent",
                vec![
                    "match call(id, 42)\n Present(42) => ()\n Present(_) => ()\n Absent => ()\n end",
                    "match begin\n observed()\n call(id, [])\n end\n Present(_) => ()\n Absent => ()\n end",
                    "match begin\n observed()\n call(id, [])\n end\n _ => ()\n end",
                    "match begin\n observed()\n call(id, [])\n end\n Present(42) => ()\n Some(42) => ()\n _ => ()\n end",
                ],
            )
        };
        for operation in operations {
            let source = format!(
                "{declarations}{IDENTITY}fn noisy<T>(callback: fn(T) -> T{params}) -> {result} effects [time]\n {value}\nend\nfn observed() -> Int effects [random]\n 1\nend\nfn wrapper() -> ()\n let id = identity\n let call = noisy\n let xs = []\n let ys = xs\n {operation}\n let fixed: Vec<String> = ys\n let good = id(xs)\n let other = id(42)\n ()\nend\n"
            );
            let (module, diagnostics) = analyze(&source);
            assert!(!diagnostics.is_empty(), "{source}");
            let effects = wrapper_effects(&module);
            assert!(
                !effects.iter().any(|e| e == "time"),
                "{source}: {effects:?}"
            );
            if operation.contains("observed()") {
                assert_eq!(effects, ["random"], "{source}");
            }
            let checked = facts(&module, "wrapper");
            // The body may retain a valid member's own instance even when
            // another schema field fails. It must not complete unrelated
            // locals or authorize the failed schema's contextual effects.
            let mut results = checked
                .generic
                .values()
                .filter(|i| i.target_name == "identity")
                .map(|i| i.result.render())
                .collect::<Vec<_>>();
            for instance in checked
                .generic
                .values()
                .filter(|i| i.target_name == "noisy")
            {
                assert!(schema && operation.contains("encode Packet"), "{source}");
                assert!(!instance.result.contains_unknown());
            }
            results.sort();
            assert_eq!(results, ["Int", "Vec<String>"], "{source}");
        }
    }
}

#[test]
fn generic_local_scheme_aliases_input_completion_reaches_later_uses_without_leaking_block_locals() {
    for schema in [false, true] {
        for initializer in ["[]", "empty()"] {
            for block in [false, true] {
                let (declarations, result, value) = if schema {
                    (PACKET, "List<T>", "Nil")
                } else {
                    (MAYBE, "Maybe<T>", "Absent")
                };
                let input = if block {
                    "begin\n let inside = [1]\n call(id, ys)\n end"
                } else {
                    "call(id, ys)"
                };
                let operation = if schema {
                    format!("let encoded = encode Packet from {{count: 0, items: {input}}}")
                } else {
                    format!(
                        "match {input}\n Present(42) => ()\n Present(_) => ()\n Absent => ()\n end"
                    )
                };
                let source = format!(
                    "{declarations}{IDENTITY}fn empty<T>() -> Vec<T>\n []\nend\nfn noisy<T>(callback: fn(T) -> T, values: Vec<T>) -> {result} effects [stdio]\n {value}\nend\nfn wrapper() -> ()\n let id = identity\n let call = noisy\n let xs = {initializer}\n let ys = xs\n {operation}\n let later = id(xs)\n let inside = []\n let fixed: Vec<String> = inside\n let independent = id(inside)\n ()\nend\n"
                );
                let (module, diagnostics) = analyze(&source);
                assert!(diagnostics.is_empty(), "{source}\n{diagnostics:#?}");
                assert_eq!(wrapper_effects(&module), ["stdio"], "{source}");
                let checked = facts(&module, "wrapper");
                for ty in [Type::vec(Type::int()), Type::vec(Type::string())] {
                    assert!(
                        checked
                            .generic
                            .values()
                            .any(|i| i.target_name == "identity" && i.result == ty),
                        "{source}"
                    );
                }
            }
        }
    }
}

#[test]
fn generic_local_scheme_aliases_schema_input_context_uses_visible_imported_owner() {
    for visibility in ["pub ", ""] {
        let module = merged_modules_with_identities(vec![
            (
                "api",
                SourceFile::new("api.veln", format!("{visibility}{PACKET}")),
            ),
            (
                "app",
                SourceFile::new(
                    "app.veln",
                    format!(
                        "use api as selected\nschema Packet\n format binary\n items: UInt8\nend\n{IDENTITY}fn noisy<T>(callback: fn(T) -> T) -> List<T> effects [stdio]\n Nil\nend\nfn wrapper() -> ()\n let id = identity\n let call = noisy\n let encoded = encode selected::Packet from {{count: 0, items: begin\n call(id)\n end}}\n ()\nend\n"
                    ),
                ),
            ),
        ]);
        let diagnostics = analyze_surface_module(&module);
        let env = TypeEnvironment::from_module(&module);
        let effects = &env
            .function_path_in_owner(&["wrapper".into()], Some("app"), None)
            .unwrap()
            .effects;
        if visibility.is_empty() {
            assert!(!diagnostics.is_empty());
            assert!(effects.is_empty());
        } else {
            assert!(diagnostics.is_empty(), "{diagnostics:#?}");
            assert_eq!(effects, &["stdio"]);
            let checked = facts(&module, "wrapper");
            let instance = checked.generic.values().next().unwrap();
            assert_eq!(
                instance.target_name,
                env.function_path_in_owner(&["noisy".into()], Some("app"), None)
                    .unwrap()
                    .target_name
            );
            assert_eq!(instance.result, Type::list(Type::int()));
        }
    }
}
