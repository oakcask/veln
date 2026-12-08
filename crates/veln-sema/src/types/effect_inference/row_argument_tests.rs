use super::*;
use veln_ast::lower_surface_ast;
use veln_source::SourceFile;
use veln_syntax::parse;

// No outer ordinary call or completion can repair these queries. The row-only
// call itself must return the concrete type and require exactly the effects of
// invocation, not the effects of a callback it only transports.
#[test]
fn generic_local_scheme_aliases_row_queries_preserve_independent_callback_instances() {
    for transport_effectful in [false, true] {
        for rigid in [false, true] {
            for (target, result, invoked) in [
                ("invoke", "Int", true),
                ("relay", "fn() -> Int effects [...E]", false),
            ] {
                for callee in [target, "run"] {
                    let header = if rigid {
                        "fn wrapper<effect R>(callback: fn() -> Int effects [...R]) -> () effects [...R]"
                    } else {
                        "fn wrapper() -> () effects [random]"
                    };
                    let identity_effects = if transport_effectful {
                        " effects [time]"
                    } else {
                        ""
                    };
                    let source = SourceFile::new(
                        "main.veln",
                        format!(
                            "{header}\n let id = identity\n let run = {target}\n let n = {callee}(id(callback))\n ()\nend\nfn identity<T>(value: T) -> T{identity_effects}\n value\nend\nfn callback() -> Int effects [random]\n 1\nend\nfn {target}<effect E>(callback: fn() -> Int effects [...E]) -> {result}{}\n {}\nend\n",
                            if invoked { " effects [...E]" } else { "" },
                            if invoked { "callback()" } else { "callback" },
                        ),
                    );
                    let parsed = parse(&source);
                    assert!(parsed.diagnostics.is_empty(), "{:#?}", parsed.diagnostics);
                    let module = lower_surface_ast(&parsed.tree);
                    assert!(
                        crate::analyze_surface_module(&module).is_empty(),
                        "{}",
                        source.text()
                    );
                    let adts = Arc::new(AdtRegistry::from_module(&module));
                    let mut functions = signature_collection::ordinary_function_signatures(
                        &module,
                        signature_collection::FunctionSignaturePurpose::TypeChecking,
                        &[],
                        &adts,
                        &BTreeMap::new(),
                    );
                    let environment = TypeEnvironment::from_module(&module);
                    let explicit_calls =
                        Arc::new(crate::call_resolution::generic::ExplicitCallTypes::new(
                            &module,
                            &functions,
                            &environment,
                        ));
                    let inference = EffectInference::new(
                        &module,
                        &mut functions,
                        &[],
                        &mut [],
                        Some(adts),
                        &explicit_calls,
                    );
                    let context = inference.function_context();
                    let mut queried = 0;
                    visit_function_body_expressions(
                        &module.functions[0],
                        &context,
                        false,
                        |expr, context, _, _| {
                            if !matches!(&expr.kind, ExprKind::Call { callee: actual, .. }
                        if actual.callee_name_path().is_some_and(|path| path == [callee]))
                            {
                                return;
                            }
                            queried += 1;
                            let row = if rigid { "...R" } else { "random" };
                            let expected = if invoked {
                                Type::int()
                            } else {
                                Type::function(vec![], Type::int(), vec![row.into()])
                            };
                            assert_eq!(
                                value_type_for_effect_expr(expr, context),
                                Some(expected),
                                "{}",
                                source.text()
                            );
                            let mut effects = Vec::new();
                            collect_expr_effects(expr, None, context, &mut effects);
                            effects.sort();
                            let mut expected_effects = if invoked { vec![row] } else { vec![] };
                            if transport_effectful {
                                expected_effects.push("time");
                            }
                            expected_effects.sort();
                            assert_eq!(effects, expected_effects, "{}", source.text());
                        },
                    );
                    assert_eq!(queried, 1);
                }
            }
        }
    }
}
