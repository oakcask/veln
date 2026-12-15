use super::*;
use crate::semantic_model::Type;
use crate::tests::support::{empty_surface_module, extend_surface_module, package_module};
use crate::types::TypeEnvironment;
use std::collections::BTreeMap;

fn fixture(path: &str, package: &str, module: &str, peer: &str, rejected: bool) -> SurfaceModule {
    package_module(
        path,
        &format!(
            "fn identity<T>(x: T) -> T effects [random]\n x\nend\n\
             pub fn caller(known: Float) -> ()\n let value = (-{peer} + {}) < identity({})\n ()\nend\n",
            match peer {
                "1" => "0",
                "1.0" => "0.0",
                _ => "known",
            },
            if rejected || peer == "1" { "1" } else { "1.0" },
        ),
        package,
        module,
    )
}

// NodeIds are source-local, and dependency paths are package-relative. Exercise
// all three cache answers (Int, Float, None), including a nonliteral Float peer.
fn sources(same_path: bool, same_package: bool, rejected: bool) -> Vec<SurfaceModule> {
    ["1", "1.0", "known"]
        .into_iter()
        .enumerate()
        .map(|(index, peer)| {
            fixture(
                if same_path {
                    "main.veln"
                } else {
                    ["int.veln", "float.veln", "lexical.veln"][index]
                },
                if same_package {
                    "owner/pkg"
                } else {
                    ["int/pkg", "float/pkg", "lexical/pkg"][index]
                },
                if same_package {
                    ["ints", "floats", "lexical"][index]
                } else {
                    "main"
                },
                peer,
                rejected,
            )
        })
        .collect()
}

type Instances = Vec<(veln_ast::NodeId, String, Vec<Type>, Type)>;

type SourceOwner = (Option<String>, Option<String>);
type SourceEvidence = BTreeMap<SourceOwner, (Vec<String>, Instances)>;

fn evidence(module: &SurfaceModule) -> SourceEvidence {
    let environment = TypeEnvironment::from_module(module);
    let mut interner = crate::analysis::VariantDiagnosticInterner::default();
    module
        .functions
        .iter()
        .filter(|function| function.name.as_deref() == Some("caller"))
        .map(|function| {
            let facts = crate::analysis::check_function_body_with_facts(
                function,
                &environment,
                &mut interner,
            );
            let diagnostics = diagnostic_facts(facts.diagnostics);
            let mut instances = facts
                .checked_call_types
                .generic
                .into_iter()
                .map(|(id, instance)| {
                    (
                        id,
                        instance.target_name.clone(),
                        instance.params.to_vec(),
                        instance.result.as_type().clone(),
                    )
                })
                .collect::<Vec<_>>();
            instances.sort_by_key(|instance| instance.0);
            (
                (function.package_name.clone(), function.module_name.clone()),
                (diagnostics, instances),
            )
        })
        .collect()
}

fn diagnostic_facts(diagnostics: Vec<Diagnostic>) -> Vec<String> {
    let mut diagnostics = diagnostics
        .into_iter()
        .map(|d| format!("{d:?}"))
        .collect::<Vec<_>>();
    diagnostics.sort();
    diagnostics
}

#[test]
fn numeric_syntax_source_identity_matches_independent_modules() {
    assert_independent_sources(false, true);
}

#[test]
fn numeric_syntax_source_identity_matches_same_named_dependency_sources() {
    assert_independent_sources(true, false);
}

fn assert_independent_sources(same_path: bool, same_package: bool) {
    for rejected in [false, true] {
        let sources = sources(same_path, same_package, rejected);
        assert_operand_ids_collide(&sources);

        let mut expected = BTreeMap::new();
        let mut expected_diagnostics = Vec::new();
        for (index, source) in sources.iter().enumerate() {
            let facts = evidence(source);
            let (diagnostics, instances) = facts.values().next().unwrap();
            assert_source_outcome(diagnostics, instances, rejected && index != 0, index == 0);
            expected.extend(facts);
            expected_diagnostics.extend(diagnostic_facts(analyze_surface_module(source)));
        }
        expected_diagnostics.sort();
        for order in [[0, 1, 2], [2, 1, 0], [1, 0, 2]] {
            let mut combined = empty_surface_module();
            for index in order {
                extend_surface_module(&mut combined, sources[index].clone());
            }
            assert_eq!(
                evidence(&combined),
                expected,
                "order={order:?}, rejected={rejected}"
            );
            assert_eq!(
                diagnostic_facts(analyze_surface_module(&combined)),
                expected_diagnostics,
                "pipeline order={order:?}, rejected={rejected}"
            );
        }
    }
}

fn assert_operand_ids_collide(sources: &[SurfaceModule]) {
    // Deliberately aligned ASTs: the cached operand IDs collide despite
    // denoting different syntax in independently lowered sources.
    let operand_ids = sources
        .iter()
        .map(|module| {
            let caller = module.functions.last().unwrap();
            let veln_ast::BodyLineKind::Let { expr, .. } = &caller.body[0].kind else {
                panic!()
            };
            let veln_ast::ExprKind::Binary { left, .. } = &expr.kind else {
                panic!()
            };
            left.node_id
        })
        .collect::<Vec<_>>();
    assert!(operand_ids.windows(2).all(|pair| pair[0] == pair[1]));
}

fn assert_source_outcome(
    diagnostics: &[String],
    instances: &Instances,
    rejected: bool,
    integer: bool,
) {
    assert_eq!(diagnostics.len(), 1, "{diagnostics:#?}");
    if rejected {
        assert!(
            diagnostics.iter().any(|d| d.contains("type.mismatch")),
            "fixed Int cannot satisfy Float mode: {diagnostics:#?}"
        );
        assert!(
            instances.is_empty(),
            "rejected call must not publish an instance"
        );
    } else {
        assert!(
            diagnostics
                .iter()
                .all(|d| d.contains("effect.missing_public")),
            "{diagnostics:#?}"
        );
        assert_eq!(instances.len(), 1);
        assert_eq!(
            instances[0].3,
            if integer { Type::int() } else { Type::float() }
        );
    }
}

#[test]
fn numeric_syntax_source_identity_keeps_all_three_cached_answers_separate() {
    for (same_path, same_package) in [(false, true), (true, false)] {
        let sources = sources(same_path, same_package, false);
        for order in [[0, 1, 2], [2, 1, 0], [1, 0, 2]] {
            let shapes = crate::operator_rules::NumericSyntaxShapes::default();
            for index in order.into_iter().chain(order) {
                let function = sources[index].functions.last().unwrap();
                let veln_ast::BodyLineKind::Let { expr, .. } = &function.body[0].kind else {
                    panic!()
                };
                let veln_ast::ExprKind::Binary { left, .. } = &expr.kind else {
                    panic!()
                };
                assert_eq!(
                    shapes.shape(
                        left,
                        function.module_name.as_deref(),
                        function.package_name.as_deref()
                    ),
                    [Some(Type::int()), Some(Type::float()), None][index],
                    "source={index}, order={order:?}",
                );
            }
        }
    }
}
