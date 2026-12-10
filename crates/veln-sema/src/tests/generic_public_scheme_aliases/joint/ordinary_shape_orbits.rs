use super::*;

fn source(route: &str, control: &str, reverse: bool) -> String {
    let wide = control == "widened";
    let callback = if wide {
        "fn() -> Int effects [net]"
    } else {
        "fn() -> Int"
    };
    let consumer = match route {
        "ordinary" => "fn consume<T>(x: T) -> Int effects [net]".to_owned(),
        "monomorphic" => format!("fn consume(x: {callback}) -> Int effects [net]"),
        _ => "fn consume<T, effect E>(x: T) -> Int effects [net]".to_owned(),
    };
    let callee = match route {
        "direct" => "consume",
        "local" => "local",
        _ => "sink",
    };
    let arguments = if route == "monomorphic" {
        String::new()
    } else {
        format!("<{callback}>")
    };
    let factory = format!(
        "fn factory(){}\n wrapper\nend\n",
        if control == "factory_written" {
            " -> fn() -> Int effects [net]"
        } else {
            ""
        },
    );
    let wrapper = format!(
        "fn wrapper(){}\n let local = ((sink))\n {callee}{arguments}({})\n{}end\n",
        if control == "wrapper_written" {
            " -> Int"
        } else {
            ""
        },
        if control == "direct_callback" {
            "wrapper"
        } else {
            "factory()"
        },
        if control == "clean_tail" { " 1\n" } else { "" },
    );
    format!(
        "{consumer}\n 1\nend\npub fn sink = consume\n{}{}pub fn caller() -> (){}\n wrapper()\n ()\nend\n",
        if reverse { &wrapper } else { &factory },
        if reverse { &factory } else { &wrapper },
        if wide { " effects [net]" } else { "" },
    )
}

#[test]
fn ordinary_shape_orbits_terminate_without_rejected_constraints_or_invocation_effects() {
    for route in ["public", "direct", "local", "ordinary", "monomorphic"] {
        for reverse in [false, true] {
            for control in [
                "omitted",
                "wrapper_written",
                "factory_written",
                "direct_callback",
                "clean_tail",
                "widened",
            ] {
                let source = source(route, control, reverse);
                let (module, diagnostics) = analyze(&source);
                let wide = control == "widened";
                let mismatches = diagnostics
                    .iter()
                    .filter(|d| d.id == "type.mismatch")
                    .collect::<Vec<_>>();
                assert_eq!(
                    mismatches.len(),
                    usize::from(!wide),
                    "{route}/{control}: {source}\n{diagnostics:#?}"
                );
                assert!(
                    diagnostics.iter().all(|d| matches!(
                        d.id.as_str(),
                        "type.mismatch" | "type.private_inference_incomplete"
                    )),
                    "{source}\n{diagnostics:#?}"
                );
                if wide {
                    assert!(diagnostics.is_empty(), "{source}\n{diagnostics:#?}");
                }
                if let Some(diagnostic) = mismatches.first() {
                    let span = diagnostic.span.as_ref().unwrap();
                    assert_eq!(
                        &source[span.start.offset..span.end.offset],
                        if control == "direct_callback" {
                            "wrapper"
                        } else {
                            "factory()"
                        }
                    );
                }
                let environment = TypeEnvironment::from_module(&module);
                for name in ["wrapper", "caller"] {
                    assert_eq!(
                        environment.function(name).unwrap().effects,
                        if wide { vec!["net"] } else { vec![] },
                        "{name}: {source}"
                    );
                }
                // A monomorphic parameter independently supplies the callback
                // result constraint, even if invocation is rejected. In the
                // other omitted-result cases no accepted constraint supplies
                // Int: the recovery signature must remain unknown.
                if control == "omitted" && route != "monomorphic" {
                    assert_eq!(
                        environment.function("wrapper").unwrap().return_type,
                        Type::Unknown,
                        "{source}"
                    );
                    assert_eq!(
                        environment.function("factory").unwrap().return_type,
                        Type::function(vec![], Type::Unknown, vec![]),
                        "{source}"
                    );
                    assert!(
                        diagnostics
                            .iter()
                            .any(|d| d.id == "type.private_inference_incomplete"),
                        "{source}\n{diagnostics:#?}"
                    );
                } else {
                    assert_eq!(
                        environment.function("wrapper").unwrap().return_type,
                        Type::int(),
                        "{source}"
                    );
                }
                let checked = facts(&module, "wrapper");
                assert_eq!(
                    checked.generic.len(),
                    usize::from(wide && !["ordinary", "monomorphic"].contains(&route)),
                    "{source}"
                );
                assert!(checked.row_calls.is_empty(), "{source}");
                if let Some(instance) = checked.generic.values().next() {
                    assert_eq!(instance.target_name, "consume");
                }
            }
        }
    }
}

#[test]
fn ordinary_shape_evidence_does_not_replay_across_shape_context_occurrence_or_owner() {
    use crate::types::call_query_facts::{
        CyclicEffectArgument, ExplicitCallSite, ExplicitCallTypes,
    };
    let (module, _) = analyze("fn probe() -> ()\n ()\n ()\nend\n");
    let veln_ast::BodyLineKind::Expr { expr } = &module.functions[0].body[0].kind else {
        panic!()
    };
    let veln_ast::BodyLineKind::Expr { expr: other_expr } = &module.functions[0].body[1].kind
    else {
        panic!()
    };
    let expected = Type::function(vec![], Type::int(), vec![]);
    let actual = Type::function(vec![], Type::Unknown, vec!["net".to_owned()]);
    let mut calls = ExplicitCallTypes::default();
    std::sync::Arc::make_mut(&mut calls.cyclic_effect_arguments).insert(
        ExplicitCallSite::new(expr, Some("owner"), Some("package")),
        vec![CyclicEffectArgument {
            expected: expected.clone(),
            actual: actual.clone(),
            row: None,
        }],
    );
    let adts = crate::adt::registry::AdtRegistry::from_module(&module);
    let pure_unknown = Type::function(vec![], Type::Unknown, vec![]);
    for (expr, expected, shape, owner, package, replays) in [
        (expr, &expected, &pure_unknown, "owner", "package", true),
        (expr, &expected, &expected, "owner", "package", false),
        (expr, &expected, &pure_unknown, "other", "package", false),
        (expr, &expected, &pure_unknown, "owner", "other", false),
        (
            other_expr,
            &expected,
            &pure_unknown,
            "owner",
            "package",
            false,
        ),
        (expr, &actual, &pure_unknown, "owner", "package", false),
    ] {
        let replay = calls.cyclic_effect_argument(
            expr,
            Some(expected),
            shape,
            Some(owner),
            Some(package),
            |actual| !crate::type_relations::is_assignable_with_registry(expected, actual, &adts),
        );
        assert_eq!(replay.is_some(), replays);
    }
}

#[test]
fn ordinary_shape_orbits_keep_evaluation_effects_and_later_valid_instances() {
    for callee in ["sink", "consume", "local"] {
        let source = format!(
            "fn consume<T, effect E>(x: T) -> Int effects [net]\n 1\nend\npub fn sink = consume\n\
             fn evaluate() -> () effects [fs]\n ()\nend\n\
             fn factory()\n evaluate()\n wrapper\nend\n\
             fn wrapper()\n let local = ((sink))\n {callee}<fn() -> Int effects [fs]>(factory())\nend\n\
             fn later() -> Int effects [net]\n let local = ((sink))\n {callee}<String>(\"independent\")\nend\n\
             pub fn caller() -> () effects [fs]\n wrapper()\n ()\nend\n"
        );
        let (module, diagnostics) = analyze(&source);
        assert_eq!(
            diagnostics
                .iter()
                .filter(|d| d.id == "type.mismatch")
                .count(),
            1,
            "{source}\n{diagnostics:#?}"
        );
        assert!(
            !diagnostics.iter().any(|d| d.id == "effect.missing_public"),
            "{source}\n{diagnostics:#?}"
        );
        let env = TypeEnvironment::from_module(&module);
        for name in ["wrapper", "factory", "caller"] {
            assert_eq!(
                env.function(name).unwrap().effects,
                ["fs"],
                "{name}: {source}"
            );
        }
        assert_eq!(env.function("wrapper").unwrap().return_type, Type::Unknown);
        assert!(facts(&module, "wrapper").generic.is_empty());
        let checked = facts(&module, "later");
        assert_eq!(checked.generic.len(), 1);
        let instance = checked.generic.values().next().unwrap();
        assert_eq!(instance.target_name, "consume");
        assert_eq!(instance.params.as_slice(), &[Type::string()]);
        assert_eq!(env.function("later").unwrap().effects, ["net"]);
    }
}
