//! Compiler publication/admission regressions, not standard-library API tests.

use crate::analysis::{VariantDiagnosticInterner, check_function_body_with_facts};
use crate::call_resolution::generic::ExplicitCallTypes;
use crate::semantic_model::{FunctionCallTypes, Type};
use crate::types::TypeEnvironment;
use crate::{analyze_surface_module, lower_checked_surface_module};
use std::sync::Arc;
use veln_ast::{SurfaceModule, lower_surface_ast};
use veln_source::SourceFile;
use veln_syntax::parse;

const STATE: &str = "pub type State\n pub Visible\n Hidden\nend\n";

fn module(source: &str) -> SurfaceModule {
    let parsed = parse(&SourceFile::new("main.veln", source));
    assert!(parsed.diagnostics.is_empty(), "{:#?}", parsed.diagnostics);
    lower_surface_ast(&parsed.tree)
}

fn extend_surface_module(module: &mut SurfaceModule, other: SurfaceModule) {
    module.uses.extend(other.uses);
    module.aliases.extend(other.aliases);
    module.effects.extend(other.effects);
    module.handlers.extend(other.handlers);
    module.schemas.extend(other.schemas);
    module.types.extend(other.types);
    module.module_values.extend(other.module_values);
    module.functions.extend(other.functions);
    module.invalid_names.extend(other.invalid_names);
}

fn owned_module(source: &str, package: &str, name: &str) -> SurfaceModule {
    let source = SourceFile::new(format!("{package}/{name}.veln"), source);
    let parsed = parse(&source);
    assert!(parsed.diagnostics.is_empty(), "{:#?}", parsed.diagnostics);
    let mut module = veln_ast::lower_surface_ast_with_package_module_identity(
        &parsed.tree,
        package.into(),
        name.into(),
        source.span(veln_source::TextRange::at(0)),
    );
    for import in &mut module.uses {
        import.name = format!(
            "{}::{}",
            import.package.as_deref().unwrap_or(package),
            import.written_name
        );
    }
    module
}

fn calls(module: &SurfaceModule, environment: &TypeEnvironment, name: &str) -> FunctionCallTypes {
    let function = module
        .functions
        .iter()
        .find(|function| function.name.as_deref() == Some(name))
        .unwrap();
    check_function_body_with_facts(
        function,
        environment,
        &mut VariantDiagnosticInterner::default(),
    )
    .checked_call_types
}

fn assert_rejected_aliases_have_no_early_scheme(module: &SurfaceModule, env: &TypeEnvironment) {
    // Recreate the pre-inference input: declaration signatures, without the
    // final accepted alias table. Final lookup alone cannot prove this gate.
    let functions = env
        .exportable_function_declarations()
        .filter(|function| function.alias_declaration.is_none())
        .cloned()
        .collect::<Vec<_>>();
    let explicit = Arc::new(ExplicitCallTypes::new(module, &functions, env));
    let private = crate::types::private_inference::signatures_by_path_with_aliases(
        module, &functions, &explicit,
    );
    for alias in super::function_alias_declarations(module, &functions) {
        let key = (
            alias.package_name.clone(),
            alias.module_name.clone(),
            alias.name.clone(),
        );
        if env
            .unqualified_function_in_owner(
                &alias.name,
                alias.module_name.as_deref(),
                alias.package_name.as_deref(),
            )
            .found()
            .is_none()
        {
            assert!(!explicit.supports_scheme(&alias), "{}", alias.name);
            assert!(!private.contains_key(&key), "{}", alias.name);
        }
    }
}

#[test]
fn rejected_publication_cannot_reappear_through_local_schemes_or_public_chains() {
    for joint in [false, true] {
        for inferred_wrapper in [false, true] {
            for (bindings, call) in [
                ("", "renamed<Int>(42)"),
                ("", "chained<Int>(42)"),
                (" let local = renamed\n", "local<Int>(42)"),
                (
                    " let local = ((chained))\n let next = local\n",
                    "next<Int>(42)",
                ),
            ] {
                let source = format!(
                    "{STATE}fn original<T{}>(value: T) -> State::Hidden effects [net]\n Hidden\nend\n\
                     pub fn renamed = original\npub fn chained = renamed\n\
                     fn wrapper(){}\n{bindings} {call}\n ()\nend\n\
                     pub fn main() -> ()\n wrapper()\nend\n",
                    if joint { ", effect E" } else { "" },
                    if inferred_wrapper { "" } else { " -> ()" },
                );
                let module = module(&source);
                let diagnostics = analyze_surface_module(&module);
                assert!(
                    diagnostics
                        .iter()
                        .any(|d| d.id == "type.variant_refinement_private"),
                    "{source}\n{diagnostics:#?}"
                );
                assert!(
                    diagnostics.iter().any(|d| d.id == "name.unresolved"),
                    "{source}\n{diagnostics:#?}"
                );
                assert!(
                    !diagnostics.iter().any(|d| d.id == "effect.missing_public"),
                    "{source}\n{diagnostics:#?}"
                );
                let env = TypeEnvironment::from_module(&module);
                for name in ["renamed", "chained"] {
                    assert!(env.function(name).is_none(), "{name}");
                }
                assert!(env.function("original").is_some());
                assert_eq!(env.function("wrapper").unwrap().return_type, Type::unit());
                assert!(
                    env.function("wrapper").unwrap().effects.is_empty(),
                    "{source}"
                );
                let checked = calls(&module, &env, "wrapper");
                assert!(checked.generic.is_empty());
                assert!(checked.generic_values.is_empty());
                assert!(checked.row_calls.is_empty());
                assert_rejected_aliases_have_no_early_scheme(&module, &env);
                let lowered = lower_checked_surface_module(&module);
                assert!(lowered.core.is_none());
                assert!(lowered.ir.is_none());
            }
        }
    }
}

#[test]
fn rejected_alias_does_not_contaminate_later_legal_export_or_private_original_use() {
    for private_original in [false, true] {
        for local in [false, true] {
            let target = if private_original {
                "original"
            } else {
                "rejected"
            };
            let (binding, callee) = if local {
                (format!(" let local = {target}\n"), "local")
            } else {
                (String::new(), target)
            };
            let source = format!(
                "{STATE}fn original<T, effect E>(value: T) -> State::Hidden effects [net]\n Hidden\nend\n\
                 pub fn rejected = original\nfn identity<T, effect E>(value: T) -> T effects [stdio]\n value\nend\n\
                 pub fn good = identity\nfn wrapper()\n{binding} {callee}<Int>(42)\n\
                 let later: String = good<String>(\"ok\")\n ()\nend\n\
                 pub fn main() -> () effects [stdio{}]\n wrapper()\nend\n",
                if private_original { ", net" } else { "" },
            );
            let module = module(&source);
            let diagnostics = analyze_surface_module(&module);
            assert!(
                diagnostics
                    .iter()
                    .any(|d| d.id == "type.variant_refinement_private")
            );
            assert!(
                !diagnostics.iter().any(|d| d.id == "effect.missing_public"),
                "{source}\n{diagnostics:#?}"
            );
            if private_original {
                assert_eq!(diagnostics.len(), 1, "{source}\n{diagnostics:#?}");
            }
            let env = TypeEnvironment::from_module(&module);
            let mut effects = env.function("wrapper").unwrap().effects.clone();
            effects.sort();
            assert_eq!(
                effects,
                if private_original {
                    vec!["net", "stdio"]
                } else {
                    vec!["stdio"]
                }
            );
            let checked = calls(&module, &env, "wrapper");
            assert_eq!(checked.generic.len(), if private_original { 2 } else { 1 });
            assert!(
                checked
                    .generic
                    .values()
                    .any(|instance| instance.target_name == "identity"
                        && instance.result == Type::string())
            );
            assert_eq!(
                checked
                    .generic
                    .values()
                    .filter(|instance| instance.target_name == "original")
                    .count(),
                usize::from(private_original)
            );
        }
    }
}

#[test]
fn imported_rejected_chains_do_not_select_same_named_legal_package_or_leak_effects() {
    for reverse in [false, true] {
        let mut module = owned_module(
            "use facade as selected from \"dependency/pkg\"\nuse api as accepted from \"other/pkg\"\n\
             fn wrapper()\n let local = selected::exported\n local<Int>(42)\n\
             let good: String = accepted::renamed<String>(\"ok\")\n ()\nend\n\
             pub fn main() -> () effects [stdio]\n wrapper()\nend\n",
            "consumer/pkg",
            "app",
        );
        let mut dependencies = vec![
            owned_module(
                "use api\npub fn exported = api::chained\n",
                "dependency/pkg",
                "facade",
            ),
            owned_module(
                &format!(
                    "{STATE}fn original<T, effect E>(value: T) -> State::Hidden effects [net]\n Hidden\nend\npub fn renamed = original\npub fn chained = renamed\n"
                ),
                "dependency/pkg",
                "api",
            ),
            owned_module(
                "fn original<T, effect E>(value: T) -> T effects [stdio]\n value\nend\npub fn renamed = original\n",
                "other/pkg",
                "api",
            ),
        ];
        if reverse {
            dependencies.reverse();
        }
        for dependency in dependencies {
            extend_surface_module(&mut module, dependency);
        }
        let diagnostics = analyze_surface_module(&module);
        assert!(
            diagnostics
                .iter()
                .any(|d| d.id == "type.variant_refinement_private")
        );
        assert!(
            !diagnostics.iter().any(|d| d.id == "effect.missing_public"),
            "{diagnostics:#?}"
        );
        let env = TypeEnvironment::from_module(&module);
        assert_eq!(env.function("wrapper").unwrap().effects, ["stdio"]);
        let checked = calls(&module, &env, "wrapper");
        assert_eq!(checked.generic.len(), 1);
        assert!(checked.generic.values().all(|instance| instance.target_name
            == "other/pkg::api::original"
            && instance.result == Type::string()));
        assert_rejected_aliases_have_no_early_scheme(&module, &env);
    }
}

#[test]
fn merged_and_inherited_quarantined_dependencies_use_the_same_early_publication_gate() {
    for inherited in [false, true] {
        let dependency = owned_module(
            &format!("{STATE}pub type Broken\n pub Broken(hidden: State::Hidden)\nend\n"),
            "dependency/pkg",
            "api",
        );
        let mut module = owned_module(
            "use api as selected from \"dependency/pkg\"\n\
             fn original<T, effect E>(value: selected::Broken, other: T) -> T effects [net]\n other\nend\n\
             pub fn renamed = original\npub fn chained = renamed\n\
             fn wrapper(value: selected::Broken) -> ()\n let local = chained\n local<Int>(value, 1)\n ()\nend\n",
            "consumer/pkg",
            "app",
        );
        let env = if inherited {
            let base = TypeEnvironment::from_module(&dependency);
            TypeEnvironment::from_module_with_base_for_test(&module, &base)
        } else {
            extend_surface_module(&mut module, dependency);
            TypeEnvironment::from_module(&module)
        };
        assert!(env.function("original").is_some());
        assert!(env.function("renamed").is_none());
        assert!(env.function("chained").is_none());
        assert!(
            env.function("wrapper").unwrap().effects.is_empty(),
            "inherited={inherited}"
        );
        assert!(calls(&module, &env, "wrapper").generic.is_empty());
        assert_rejected_aliases_have_no_early_scheme(&module, &env);
    }
}

#[test]
fn admitted_alias_snapshots_refresh_after_private_terminal_types_stabilize() {
    for reverse in [false, true] {
        let declarations = [
            "fn original()\n 1\nend\n",
            "fn wrapper()\n chained()\nend\n",
        ];
        let source = format!(
            "pub fn chained = renamed\npub fn renamed = original\n{}{}pub fn main() -> Int\n wrapper()\nend\n",
            declarations[usize::from(reverse)],
            declarations[usize::from(!reverse)],
        );
        let module = module(&source);
        let diagnostics = analyze_surface_module(&module);
        assert!(diagnostics.is_empty(), "{source}\n{diagnostics:#?}");
        let env = TypeEnvironment::from_module(&module);
        for name in ["original", "renamed", "chained", "wrapper"] {
            assert_eq!(
                env.function(name).unwrap().return_type,
                Type::int(),
                "{name}"
            );
        }
        let lowered = lower_checked_surface_module(&module);
        assert!(lowered.core.is_some());
        assert!(lowered.ir.is_some());
    }
}
