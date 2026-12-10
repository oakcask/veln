use super::*;

const SUPPORT: &str = "fn identity<T>(x: T) -> T\n x\nend\n\
    fn make<T>(x: T) -> fn(T) -> T\n identity\nend\n\
    fn consume<T, effect E>(x: T) -> () effects [net]\n ()\nend\npub fn sink = consume\n\
    fn evaluate() -> () effects [fs]\n ()\nend\n";

fn nested_type(bound: &str) -> String {
    // Only the returned callback is widened. The input callback stays pure,
    // exercising opposite polarities within the same monomorphic value.
    format!("fn(fn() -> Int) -> fn() -> Int effects [{bound}]")
}

fn source(callback: &str, wrapper: &str, reverse: bool, caller_effects: &str) -> String {
    format!(
        "{SUPPORT}{}{}pub fn caller() -> Int{caller_effects}\n wrapper()\nend\n",
        if reverse { wrapper } else { callback },
        if reverse { callback } else { wrapper },
    )
}

fn effects(env: &TypeEnvironment, name: &str) -> Vec<String> {
    let signature = env.function(name).unwrap();
    assert_eq!(signature.return_type, Type::int(), "{name}");
    let mut effects = signature.effects.clone();
    effects.sort();
    effects
}

#[test]
fn nested_callable_orbits_reject_public_local_and_direct_calls_in_both_orders() {
    for callee in ["consume", "sink", "local"] {
        for reverse in [false, true] {
            for written_callback in [false, true] {
                for (ty, value) in [
                    (nested_type(""), "produced"),
                    (nested_type(""), "holder.produced"),
                    (
                        format!("{{factory: {}}}", nested_type("")),
                        "{factory: produced}",
                    ),
                    (format!("Vec<{}>", nested_type("")), "[produced]"),
                ] {
                    let callback = format!(
                        "fn callback() -> Int{}\n wrapper()\nend\n",
                        if written_callback {
                            " effects [net]"
                        } else {
                            ""
                        },
                    );
                    let wrapper = format!(
                        "fn wrapper() -> Int\n let local = ((sink))\n let produced = make(callback)\n \
                         let holder = {{produced: produced}}\n {callee}<{ty}>({value})\n 1\nend\n"
                    );
                    let source = source(&callback, &wrapper, reverse, "");
                    let (module, diagnostics) = analyze(&source);
                    assert_eq!(diagnostics.len(), 1, "{source}\n{diagnostics:#?}");
                    assert_eq!(diagnostics[0].id, "type.mismatch", "{source}");
                    let span = diagnostics[0].span.as_ref().unwrap();
                    let failed_value = if value.starts_with(['{', '[']) {
                        "produced"
                    } else {
                        value
                    };
                    assert_eq!(&source[span.start.offset..span.end.offset], failed_value);
                    let env = TypeEnvironment::from_module(&module);
                    for name in ["wrapper", "caller"] {
                        assert!(effects(&env, name).is_empty(), "{name}: {source}");
                    }
                    assert_eq!(
                        effects(&env, "callback"),
                        if written_callback {
                            vec!["net"]
                        } else {
                            vec![]
                        },
                        "{source}"
                    );
                    let checked = facts(&module, "wrapper");
                    // The ordinary-only producer remains an accepted instance;
                    // rejecting the consumer must not erase an earlier call.
                    assert_eq!(checked.generic.len(), 1, "{source}");
                    assert_eq!(checked.generic.values().next().unwrap().target_name, "make");
                    assert!(checked.generic_values.is_empty());
                    assert!(checked.row_calls.is_empty());
                }
            }
        }
    }
}

#[test]
fn nested_callable_orbits_keep_widening_written_independent_and_later_effects() {
    for callee in ["consume", "sink", "local"] {
        for reverse in [false, true] {
            for (bound, written, argument, later, rejected, required) in [
                ("net", "", "", "", false, "net"),
                ("", " effects [net]", "", "", true, "net"),
                ("fs", "", "evaluate()", "", true, "fs"),
                ("", "", "", "sink<String>(\"later\")", true, "net"),
            ] {
                let ty = nested_type(bound);
                let wrapper = format!(
                    "fn wrapper() -> Int{written}\n let local = ((sink))\n let produced = make(callback)\n \
                     {callee}<{ty}>(begin\n {argument}\n produced\n end)\n {later}\n 1\nend\n"
                );
                let source = source(
                    "fn callback() -> Int\n wrapper()\nend\n",
                    &wrapper,
                    reverse,
                    "",
                );
                let (module, diagnostics) = analyze(&source);
                assert_eq!(
                    diagnostics.len(),
                    1 + usize::from(rejected),
                    "{source}\n{diagnostics:#?}"
                );
                assert_eq!(
                    diagnostics
                        .iter()
                        .filter(|d| d.id == "type.mismatch")
                        .count(),
                    usize::from(rejected),
                    "{source}\n{diagnostics:#?}"
                );
                let missing = diagnostics
                    .iter()
                    .filter(|d| d.id == "effect.missing_public")
                    .collect::<Vec<_>>();
                assert_eq!(missing.len(), 1, "{source}\n{diagnostics:#?}");
                assert!(
                    missing[0].message.contains(&format!("`{required}`")),
                    "{diagnostics:#?}"
                );
                let env = TypeEnvironment::from_module(&module);
                for name in ["wrapper", "callback", "caller"] {
                    assert_eq!(effects(&env, name), [required], "{name}: {source}");
                }
                let checked = facts(&module, "wrapper");
                assert_eq!(
                    checked.generic.len(),
                    1 + usize::from(!rejected || !later.is_empty()),
                    "{source}"
                );
                let consumers = checked
                    .generic
                    .values()
                    .filter(|i| i.target_name == "consume")
                    .collect::<Vec<_>>();
                assert_eq!(
                    consumers.len(),
                    usize::from(!rejected || !later.is_empty()),
                    "{source}"
                );
                if !later.is_empty() {
                    assert_eq!(consumers[0].params.as_slice(), &[Type::string()]);
                }
                assert!(checked.generic_values.is_empty());
                assert!(checked.row_calls.is_empty());
            }
        }
    }
}

#[test]
fn nested_callable_orbits_rollback_rejected_completion_and_commit_widened_completion() {
    for callee in ["consume", "sink", "local"] {
        for reverse in [false, true] {
            for accepted in [false, true] {
                let ty = nested_type(if accepted { "fs, db, net" } else { "fs, db" });
                let later_type = if accepted { "Int" } else { "String" };
                let wrapper = format!(
                    "fn wrapper() -> Int\n let local = ((sink))\n let xs = []\n let produced = make(callback)\n \
                     {callee}<{ty}>(begin\n evaluate()\n let alias = xs\n identity<Vec<Int>>(alias)\n produced\n end)\n \
                     let good: Vec<{later_type}> = kept<{later_type}>(xs)\n let fixed: Vec<{later_type}> = xs\n 1\nend\n"
                );
                let source = format!(
                    "fn keep<T, effect E>(xs: Vec<T>) -> Vec<T> effects [db]\n xs\nend\npub fn kept = keep\n{}",
                    source(
                        "fn callback() -> Int\n wrapper()\nend\n",
                        &wrapper,
                        reverse,
                        if accepted {
                            " effects [db, fs, net]"
                        } else {
                            " effects [db, fs]"
                        },
                    )
                );
                let (module, diagnostics) = analyze(&source);
                assert_eq!(
                    diagnostics.len(),
                    usize::from(!accepted),
                    "{source}\n{diagnostics:#?}"
                );
                if !accepted {
                    assert_eq!(diagnostics[0].id, "type.mismatch", "{source}");
                }
                let env = TypeEnvironment::from_module(&module);
                let required = if accepted {
                    vec!["db", "fs", "net"]
                } else {
                    vec!["db", "fs"]
                };
                for name in ["wrapper", "callback", "caller"] {
                    assert_eq!(effects(&env, name), required, "{name}: {source}");
                }
                let checked = facts(&module, "wrapper");
                assert_eq!(
                    checked.generic.len(),
                    if accepted { 3 } else { 2 },
                    "{source}"
                );
                let kept = checked
                    .generic
                    .values()
                    .find(|i| i.target_name == "keep")
                    .unwrap();
                let completed = Type::vec(if accepted {
                    Type::int()
                } else {
                    Type::string()
                });
                assert_eq!(kept.params.as_slice(), std::slice::from_ref(&completed));
                assert_eq!(kept.result, completed);
                assert_eq!(
                    checked.generic.values().any(|i| i.target_name == "consume"),
                    accepted,
                    "{source}"
                );
                // The direct ordinary-only identity call uses its signature
                // query during lowering, not the joint/local instance table.
                assert!(
                    !checked
                        .generic
                        .values()
                        .any(|i| i.target_name == "identity")
                );
                assert!(checked.generic_values.is_empty());
                assert!(checked.row_calls.is_empty());
                if accepted {
                    let lowered = lower_checked_surface_module(&module);
                    assert!(
                        lowered.diagnostics.is_empty(),
                        "{source}\n{:#?}",
                        lowered.diagnostics
                    );
                    assert!(lowered.core.is_some());
                    assert!(lowered.ir.is_some());
                }
            }
        }
    }
}

#[test]
fn nested_callable_orbits_release_collateral_comparisons() {
    for reverse in [false, true] {
        let callback = format!(
            "fn callback() -> Int\n wrapper()\n let produced = make(callback)\n \
             harmless<{}>(produced)\n 1\nend\n",
            nested_type("")
        );
        let wrapper = format!(
            "fn wrapper() -> Int\n let produced = make(callback)\n sink<{}>(produced)\n 1\nend\n",
            nested_type("")
        );
        let source = format!(
            "fn harmless<T, effect E>(x: T) -> ()\n ()\nend\n{}",
            source(&callback, &wrapper, reverse, "")
        );
        let (module, diagnostics) = analyze(&source);
        assert_eq!(diagnostics.len(), 1, "{source}\n{diagnostics:#?}");
        assert_eq!(diagnostics[0].id, "type.mismatch");
        let span = diagnostics[0].span.as_ref().unwrap();
        assert!(
            span.start.offset > source.find("fn wrapper()").unwrap(),
            "{diagnostics:#?}"
        );
        let env = TypeEnvironment::from_module(&module);
        for name in ["wrapper", "callback", "caller"] {
            assert!(effects(&env, name).is_empty(), "{name}: {source}");
        }
        let wrapper_facts = facts(&module, "wrapper");
        assert_eq!(wrapper_facts.generic.len(), 1);
        assert_eq!(
            wrapper_facts.generic.values().next().unwrap().target_name,
            "make"
        );
        let callback_facts = facts(&module, "callback");
        assert_eq!(callback_facts.generic.len(), 2);
        assert!(
            callback_facts
                .generic
                .values()
                .any(|i| i.target_name == "harmless")
        );
    }
}

fn callback_type(effects: &[&str]) -> Type {
    Type::function(
        vec![],
        Type::int(),
        effects.iter().map(|e| (*e).to_owned()).collect(),
    )
}

fn factory_type(input: Type, output: Type) -> Type {
    Type::function(vec![input], output, vec![])
}

#[test]
fn nested_callable_witnesses_recompare_observations_without_unioning_polarities() {
    use crate::types::call_query_facts::{EffectArgumentObservations, cyclic_effect_argument};
    use veln_ast::BodyLineKind;

    let (module, diagnostics) = analyze("fn probe() -> ()\n ()\nend\n");
    assert!(diagnostics.is_empty());
    let BodyLineKind::Expr { expr } = &module.functions[0].body[0].kind else {
        panic!()
    };
    let pure = callback_type(&[]);
    let net = callback_type(&["net"]);
    // When net is required in the input, the pure/pure observation fails
    // contravariantly. Unioning it with net/net would hide that actual failure.
    // The dual comparison fails only covariantly in the result.
    for (expected, accepted, rejected) in [
        (
            factory_type(net.clone(), net.clone()),
            factory_type(net.clone(), net.clone()),
            factory_type(pure.clone(), pure.clone()),
        ),
        (
            factory_type(pure.clone(), pure.clone()),
            factory_type(pure.clone(), pure.clone()),
            factory_type(net.clone(), net.clone()),
        ),
    ] {
        for reverse in [false, true] {
            let mut observations = EffectArgumentObservations::default();
            let values = if reverse {
                [&rejected, &accepted]
            } else {
                [&accepted, &rejected]
            };
            for value in values {
                observations.record(expr, Some(&expected), value, None, None);
            }
            let witness = cyclic_effect_argument(
                &observations.arguments,
                expr,
                Some(&expected),
                &accepted,
                None,
                None,
                |actual| !crate::type_relations::is_assignable(&expected, actual),
            );
            assert_eq!(witness, Some(&rejected));
            let widened = factory_type(pure.clone(), net.clone());
            assert!(
                cyclic_effect_argument(
                    &observations.arguments,
                    expr,
                    Some(&widened),
                    &accepted,
                    None,
                    None,
                    |actual| !crate::type_relations::is_assignable(&widened, actual),
                )
                .is_none(),
                "expected-type changes cannot borrow an older comparison"
            );
            let different_snapshot = factory_type(Type::Unknown, pure.clone());
            assert!(
                cyclic_effect_argument(
                    &observations.arguments,
                    expr,
                    Some(&expected),
                    &different_snapshot,
                    None,
                    None,
                    |_| true,
                )
                .is_none(),
                "private ordinary-type snapshots must match exactly"
            );
            assert!(
                cyclic_effect_argument(
                    &observations.arguments,
                    expr,
                    Some(&expected),
                    &accepted,
                    Some("another"),
                    None,
                    |_| true,
                )
                .is_none(),
                "comparison ownership must match"
            );
        }
    }
}

#[test]
fn nested_callable_shapes_preserve_nominal_and_private_structure() {
    use crate::types::call_query_facts::same_callable_shape;

    let pure = callback_type(&[]);
    let net = callback_type(&["net"]);
    assert!(same_callable_shape(
        &factory_type(pure.clone(), pure.clone()),
        &factory_type(net.clone(), net.clone())
    ));
    assert!(same_callable_shape(
        &Type::variadic_function(vec![], pure.clone(), pure.clone(), vec![]),
        &Type::variadic_function(vec![], net.clone(), net.clone(), vec!["fs".to_owned()]),
    ));
    assert!(!same_callable_shape(
        &Type::variadic_function(vec![], pure.clone(), pure.clone(), vec![]),
        &Type::function(vec![], net.clone(), vec![]),
    ));
    assert!(!same_callable_shape(
        &factory_type(Type::Unknown, pure.clone()),
        &factory_type(Type::int(), net.clone()),
    ));
    let nominal = |owner: &str, argument: Type| Type::resolved_named("Item", owner, vec![argument]);
    assert!(same_callable_shape(
        &nominal("a::Item", pure.clone()),
        &nominal("a::Item", net.clone())
    ));
    assert!(!same_callable_shape(
        &nominal("a::Item", pure.clone()),
        &nominal("b::Item", net.clone())
    ));
    assert!(!same_callable_shape(
        &factory_type(nominal("a::Item", pure.clone()), pure.clone()),
        &factory_type(nominal("b::Item", net.clone()), net.clone()),
    ));
    assert!(!same_callable_shape(
        &factory_type(pure.clone(), Type::Record(vec![("old".to_owned(), pure)])),
        &factory_type(net.clone(), Type::Record(vec![("new".to_owned(), net)])),
    ));
}
