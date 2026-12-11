use super::*;
use veln_ast::BodyLineKind;

const DECLARATIONS: &str = "fn head<T>(xs: Vec<T>) -> T\n head<T>(xs)\nend\nfn noisy<T>(x: T) -> T effects [random]\n x\nend\nfn argument() -> Int effects [fs]\n 1\nend\nfn keep<T, effect E>(xs: Vec<T>) -> Vec<T> effects [stdio]\n xs\nend\npub fn kept = keep\n";

fn block(callee: &str, nested_alias: bool) -> String {
    let rejected = if nested_alias {
        "begin\n let alias = xs\n let rejected: String = "
    } else {
        "let rejected: String = "
    };
    format!(
        "(begin\n let xs = []\n {rejected}{callee}<Float>({})\n{} let fixed: Vec<Int> = xs\n kept<Int>(xs)\n head(xs)\nend)",
        if nested_alias { "alias" } else { "xs" },
        if nested_alias {
            " let completed: Vec<Int> = alias\n ()\nend\n"
        } else {
            ""
        }
    )
}

#[test]
fn rejected_results_roll_back_numeric_prefix_completion_and_keep_sibling_effects() {
    for callee in ["keep", "kept", "local"] {
        for order in ["sum", "reversed", "separate"] {
            for nested_alias in [false, true] {
                let block = block(callee, nested_alias);
                let expr = match order {
                    "sum" => format!("{block} + noisy(argument())"),
                    "reversed" => format!("noisy(argument()) + {block}"),
                    _ => format!("{block}\n let independent = noisy(argument())"),
                };
                // Check the accepted later joint instance, then remove it to
                // distinguish its stdio effect from a rejected-call leak.
                let source = format!(
                    "{DECLARATIONS}fn wrapper() -> ()\n let local = ((kept))\n let value = {expr}\n ()\nend\npub fn caller() -> ()\n wrapper()\nend\n"
                );
                let (module, diagnostics) = analyze(&source);
                let mismatches = diagnostics
                    .iter()
                    .filter(|d| d.id == "type.mismatch")
                    .collect::<Vec<_>>();
                assert_eq!(mismatches.len(), 1, "{source}\n{diagnostics:#?}");
                assert!(
                    mismatches[0]
                        .message
                        .contains("expected `String`, but found `Vec<Float>`"),
                    "{diagnostics:#?}"
                );
                assert_eq!(diagnostics.len(), 4, "{source}\n{diagnostics:#?}");
                super::argument_admission::assert_effects(
                    &module,
                    &["fs", "random", "stdio"],
                    &source,
                );
                assert_numeric_instances(&module, &source);
                // Without the later accepted joint call there must be no stdio.
                let source = source.replace(" kept<Int>(xs)\n", "");
                let (module, diagnostics) = analyze(&source);
                assert_eq!(diagnostics.len(), 3, "{source}\n{diagnostics:#?}");
                super::argument_admission::assert_effects(&module, &["fs", "random"], &source);
                assert!(
                    !facts(&module, "wrapper")
                        .generic
                        .values()
                        .any(|i| i.target_name == "keep"),
                    "{source}"
                );
            }
        }
    }
}

fn assert_numeric_instances(module: &SurfaceModule, source: &str) {
    let checked = facts(module, "wrapper");
    for (target, parameter, result) in [
        ("head", Type::vec(Type::int()), Type::int()),
        ("noisy", Type::int(), Type::int()),
        ("keep", Type::vec(Type::int()), Type::vec(Type::int())),
    ] {
        let instances = checked
            .generic
            .values()
            .filter(|i| i.target_name == target)
            .collect::<Vec<_>>();
        assert_eq!(instances.len(), 1, "{source}");
        assert_eq!(instances[0].params.as_slice(), &[parameter]);
        assert_eq!(instances[0].result, result);
    }
}

#[test]
fn rejected_result_numeric_snapshots_agree_with_cold_and_reused_queries() {
    for accepted in [false, true] {
        let source = format!(
            "{DECLARATIONS}fn wrapper() -> ()\n let local = ((kept))\n let value = {}\n ()\nend\n",
            if accepted {
                block("kept", true)
                    .replace("let rejected: String", "let rejected: Vec<Float>")
                    .replace("Vec<Int>", "Vec<Float>")
                    .replace("kept<Int>", "kept<Float>")
            } else {
                block("kept", true)
            }
        );
        let (module, _) = analyze(&source);
        let function = module
            .functions
            .iter()
            .find(|f| f.name.as_deref() == Some("wrapper"))
            .unwrap();
        let BodyLineKind::Let { expr, .. } = &function.body[1].kind else {
            panic!()
        };
        let environment = TypeEnvironment::from_module(&module);
        let parameters = crate::types::TypeParameterIdentityContext::for_function(function);
        let mut cache = None;
        for cached in [false, true, true, false, true] {
            let snapshot = crate::types::PrivateBindings::for_numeric_shape(
                function,
                vec![],
                vec![],
                &mut Default::default(),
            );
            assert_eq!(
                environment.numeric_operand_shape(
                    expr,
                    function,
                    &parameters,
                    snapshot,
                    false,
                    cached.then_some(&mut cache)
                ),
                if accepted { Type::float() } else { Type::int() }
            );
        }
    }
}

#[test]
fn accepted_result_prefixes_still_supply_float_context_to_sibling_calls() {
    for reversed in [false, true] {
        let block = block("kept", true)
            .replace("let rejected: String", "let rejected: Vec<Float>")
            .replace("Vec<Int>", "Vec<Float>")
            .replace("kept<Int>", "kept<Float>");
        let expression = if reversed {
            format!("noisy(argument()) + {block}")
        } else {
            format!("{block} + noisy(argument())")
        };
        let source = format!(
            "{DECLARATIONS}fn wrapper() -> ()\n let value = {expression}\n ()\nend\npub fn caller() -> ()\n wrapper()\nend\n"
        );
        let (module, diagnostics) = analyze(&source);
        assert_eq!(diagnostics.len(), 3, "{source}\n{diagnostics:#?}");
        let mismatches = diagnostics
            .iter()
            .filter(|d| d.id == "type.mismatch")
            .collect::<Vec<_>>();
        assert_eq!(mismatches.len(), 1, "{diagnostics:#?}");
        assert_eq!(mismatches[0].message, "expected `Float`, but found `Int`");
        super::argument_admission::assert_effects(&module, &["fs", "stdio"], &source);
        let checked = facts(&module, "wrapper");
        assert!(!checked.generic.values().any(|i| i.target_name == "noisy"));
        let keeps = checked
            .generic
            .values()
            .filter(|i| i.target_name == "keep")
            .collect::<Vec<_>>();
        assert_eq!(keeps.len(), 2);
        assert!(keeps.iter().all(|i| i.result == Type::vec(Type::float())));
    }
}
