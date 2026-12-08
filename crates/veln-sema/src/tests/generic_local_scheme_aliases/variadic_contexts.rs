use super::*;

#[test]
fn generic_local_scheme_aliases_variadic_consumers_transport_all_argument_contexts() {
    for variadic in [false, true] {
        for consumer in ["consume", "take"] {
            for call in [
                "noisy(identity)",
                "call(id)",
                "noisy<Int>(identity)",
                "call<Int>(id)",
            ] {
                for block in [false, true] {
                    for prefix in [false, true] {
                        let argument = if block {
                            format!("begin\n {call}\n end")
                        } else {
                            call.into()
                        };
                        let fixed = if prefix { "tag: Int, " } else { "" };
                        let tag = if prefix { "0, " } else { "" };
                        let rest = if variadic { "..." } else { "" };
                        let source = format!(
                            "{IDENTITY}fn noisy<T>(callback: fn(T) -> T) -> Vec<T> effects [stdio]\n []\nend\nfn consume({fixed}values: {rest}Vec<Int>) -> ()\n ()\nend\nfn wrapper() -> ()\n let id = identity\n let call = noisy\n let take = consume\n {consumer}({tag}{argument})\nend\npub fn entry() -> ()\n wrapper()\nend\n"
                        );
                        let (module, diagnostics) = analyze(&source);
                        assert_eq!(
                            wrapper_effects(&module),
                            ["stdio"],
                            "{source}\n{diagnostics:#?}"
                        );
                        assert_eq!(diagnostics.len(), 1, "{source}\n{diagnostics:#?}");
                        assert_eq!(diagnostics[0].id, "effect.missing_public");
                        let instances = binding_effects::binding_call_instances(&module);
                        assert_eq!(instances.len(), 1, "{source}");
                        assert_eq!(instances[0].0, "noisy");
                        assert_eq!(
                            instances[0].1.as_slice(),
                            [Type::function(vec![Type::int()], Type::int(), vec![])]
                        );
                        assert_eq!(instances[0].2, Type::vec(Type::int()));
                        let (module, diagnostics) = analyze(&source.replace(
                            "pub fn entry() -> ()",
                            "pub fn entry() -> () effects [stdio]",
                        ));
                        assert!(diagnostics.is_empty(), "{source}\n{diagnostics:#?}");
                        let lowered = lower_checked_surface_module(&module);
                        assert!(lowered.diagnostics.is_empty(), "{:#?}", lowered.diagnostics);
                        let core = lowered.core.unwrap();
                        let ir = lowered.ir.unwrap();
                        let core = core.functions.iter().find(|f| f.name == "wrapper").unwrap();
                        let ir = ir.functions.iter().find(|f| f.name == "wrapper").unwrap();
                        assert_eq!(core.effects, ["stdio"]);
                        assert_eq!(ir.effects, core.effects);
                        let CoreStmtKind::Return { expr } = &core.body[3].kind else {
                            panic!("{core:#?}")
                        };
                        let veln_ir::IrStmtKind::Return { value } = &ir.body[3].kind else {
                            panic!("{ir:#?}")
                        };
                        let CoreExprKind::Call { args, .. } = &expr.kind else {
                            panic!("{expr:#?}")
                        };
                        let veln_ir::IrExprKind::Call { args: ir_args, .. } = &value.kind else {
                            panic!("{value:#?}")
                        };
                        // Variadic lowering packs the tail into a List; fixed parameters do not.
                        let (core, ir) =
                            (&args[usize::from(prefix)], &ir_args[usize::from(prefix)]);
                        let (core, ir) = if variadic {
                            let CoreExprKind::ListCons { head, .. } = &core.kind else {
                                panic!("{core:#?}")
                            };
                            let veln_ir::IrExprKind::ListCons { head: ir_head, .. } = &ir.kind
                            else {
                                panic!("{ir:#?}")
                            };
                            (head.as_ref(), ir_head.as_ref())
                        } else {
                            (core, ir)
                        };
                        let (core, ir) = if block {
                            input_contexts::context_block_tail(core, ir)
                        } else {
                            (core, ir)
                        };
                        input_contexts::assert_context_instance(
                            core,
                            ir,
                            true,
                            &Type::vec(Type::int()),
                        );
                    }
                }
            }
        }
    }
}

#[test]
fn generic_local_scheme_aliases_variadic_contexts_keep_solved_rows() {
    for consumer in ["consume", "take"] {
        for block in [false, true] {
            let argument = if block {
                "begin\n call(id, callback)\n end"
            } else {
                "call(id, callback)"
            };
            let source = format!(
                "{IDENTITY}fn callback() -> Int effects [random]\n 1\nend\nfn noisy<T>(identity: fn(T) -> T, value: T) -> T effects [time]\n value\nend\nfn consume<effect E>(values: ...fn() -> Int effects [...E]) -> () effects [...E]\n ()\nend\nfn wrapper() -> ()\n let id = identity\n let call = noisy\n let take = consume\n {consumer}({argument})\nend\n"
            );
            let (module, diagnostics) = analyze(&source);
            assert!(diagnostics.is_empty(), "{source}\n{diagnostics:#?}");
            assert_eq!(wrapper_effects(&module), ["random", "time"], "{source}");
        }
    }
}
