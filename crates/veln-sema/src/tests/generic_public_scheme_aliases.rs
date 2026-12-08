use super::generic_local_scheme_aliases::{facts, package_owned_module};
use super::*;
use crate::semantic_model::Type;
use crate::types::TypeEnvironment;

const API: &str = "pub fn renamed = chained\npub fn chained = identity\nfn identity<T>(value: T) -> T\n value\nend\npub fn pair_alias = pair\nfn pair<A, B>(left: A, right: B) -> {left: A, right: B}\n {left: left, right: right}\nend\npub type Item\n pub Item(value: Int)\nend\n";

fn project(dependency: bool, calls: &str) -> SurfaceModule {
    let app = format!(
        "type Item\n Item(value: String)\nend\nfn identity<T>(value: T) -> Bool\n false\nend\nfn caller() -> ()\n{calls} ()\nend\nfn invoke(f: fn(String) -> String) -> String\n f(\"callback\")\nend\n"
    );
    if dependency {
        let mut module = package_owned_module(
            &format!("use facade as selected from \"dependency/pkg\"\n{app}"),
            "consumer/pkg",
            "app",
        );
        extend_surface_module(
            &mut module,
            package_owned_module(
                "use api\npub fn exported = api::renamed\npub fn pair_alias = api::pair_alias\npub type Item = api::Item\n",
                "dependency/pkg",
                "facade",
            ),
        );
        extend_surface_module(
            &mut module,
            package_owned_module(API, "dependency/pkg", "api"),
        );
        // Same module and declaration spellings in another package must not win.
        extend_surface_module(
            &mut module,
            package_owned_module(
                "pub fn identity<T>(value: T) -> Bool\n false\nend\n",
                "other/pkg",
                "api",
            ),
        );
        module
    } else {
        merged_modules_with_identities(vec![
            (
                "app",
                SourceFile::new("app.veln", format!("use facade as selected\n{app}")),
            ),
            (
                "facade",
                SourceFile::new(
                    "facade.veln",
                    "use api\npub fn exported = api::renamed\npub fn pair_alias = api::pair_alias\npub type Item = api::Item\n",
                ),
            ),
            ("api", SourceFile::new("api.veln", API)),
        ])
    }
}

#[test]
fn generic_public_scheme_aliases_preserve_independent_instances_owners_and_binder_order() {
    for dependency in [false, true] {
        for calls in [
            " let a = selected::exported<Int>(42)\n let b = facade::exported(\"ok\")\n",
            " let a = facade::exported<String>(\"ok\")\n let b = selected::exported(42)\n",
        ] {
            let module = project(
                dependency,
                &format!(
                    "{calls} let f = selected::exported\n let g = (f)\n let fixed: fn(Int) -> Int = g\n let callback = invoke(g)\n let c: Item = g(Item(\"local\"))\n let d: selected::Item = g<selected::Item>(selected::Item(1))\n let ordered = selected::pair_alias<Int, String>(1, \"two\")\n let later: String = selected::exported(\"independent\")\n"
                ),
            );
            let diagnostics = analyze_surface_module(&module);
            assert!(diagnostics.is_empty(), "{diagnostics:#?}");
            let checked = facts(&module, "caller");
            assert_eq!(checked.generic.len(), 4);
            assert_eq!(checked.generic_values.len(), 2);
            let owner = if dependency {
                "dependency/pkg::api::identity"
            } else {
                "api::identity"
            };
            assert!(
                checked
                    .generic
                    .values()
                    .filter(|i| !i.target_name.ends_with("pair"))
                    .all(|i| i.target_name == owner)
            );
            assert!(
                checked
                    .generic_values
                    .values()
                    .all(|i| i.target_name == owner)
            );
            let env = TypeEnvironment::from_module(&module);
            let caller = module
                .functions
                .iter()
                .find(|f| f.name.as_deref() == Some("caller"))
                .unwrap();
            let ordered = caller
                .body
                .iter()
                .find_map(|line| {
                    let veln_ast::BodyLineKind::Let { expr, .. } = &line.kind else {
                        return None;
                    };
                    let veln_ast::ExprKind::Call { callee, .. } = &expr.kind else {
                        return None;
                    };
                    crate::call_resolution::generic::type_signature(callee, caller, &env)
                        .filter(|signature| signature.origin.symbol == "pair")
                })
                .unwrap();
            assert_eq!(ordered.params, vec![Type::int(), Type::string()]);
            assert_eq!(ordered.origin.span.file.as_str(), "api.veln");
            let items = checked
                .generic
                .values()
                .filter_map(|i| match &i.result {
                    Type::Named { name, identity, .. } if name.ends_with("Item") => Some(identity),
                    _ => None,
                })
                .collect::<Vec<_>>();
            assert_eq!(items.len(), 2);
            assert_ne!(items[0], items[1]);
            let lowered = lower_checked_surface_module(&module);
            assert!(lowered.diagnostics.is_empty(), "{:#?}", lowered.diagnostics);
            let core = lowered.core.unwrap();
            let ir = lowered.ir.unwrap();
            let core = core
                .functions
                .iter()
                .find(|f| f.name.ends_with("caller"))
                .unwrap();
            let ir = ir.functions.iter().find(|f| f.name == core.name).unwrap();
            for (core, ir) in core.body.iter().zip(&ir.body).take(2) {
                let CoreStmtKind::Let { expr, .. } = &core.kind else {
                    panic!()
                };
                let veln_ir::IrStmtKind::Let { value, .. } = &ir.kind else {
                    panic!()
                };
                assert_eq!(expr.ty, value.ty);
                assert!(
                    matches!(&expr.kind, CoreExprKind::Call { target: CoreCallTarget::Function(name), .. } if name == owner)
                );
                assert!(
                    matches!(&value.kind, veln_ir::IrExprKind::Call { target: veln_ir::IrCallTarget::Function(name), .. } if name == owner)
                );
            }
        }
    }
}

#[test]
fn generic_public_scheme_aliases_support_bare_imports_and_same_module_chains() {
    let module = merged_modules_with_identities(vec![
        (
            "api",
            SourceFile::new(
                "api.veln",
                format!(
                    "{API}fn local() -> ()\n let a = renamed(1)\n let b = chained<String>(\"ok\")\n ()\nend\n"
                ),
            ),
        ),
        (
            "app",
            SourceFile::new(
                "app.veln",
                "use api\nfn caller() -> ()\n let a = renamed<Int>(1)\n let b = renamed(\"ok\")\n ()\nend\n",
            ),
        ),
    ]);
    let diagnostics = analyze_surface_module(&module);
    assert!(diagnostics.is_empty(), "{diagnostics:#?}");
    assert_eq!(facts(&module, "caller").generic.len(), 1);
    assert_eq!(facts(&module, "local").generic.len(), 1);
}

#[test]
fn generic_public_scheme_aliases_keep_rejected_instances_transactional_and_original_context() {
    let module = project(
        true,
        " let xs = []\n let bad_count = selected::exported<Int, String>(1)\n let bad = selected::pair_alias<Vec<Int>, Int>(xs, \"bad\")\n let good = selected::pair_alias<Vec<String>, Int>(xs, 1)\n let fixed: Vec<String> = xs\n let mismatch = selected::exported<Int>(\"bad\")\n let ambiguous = {callback: selected::exported}\n let later = selected::exported(\"ok\")\n",
    );
    let diagnostics = analyze_surface_module(&module);
    assert_eq!(diagnostics.len(), 4, "{diagnostics:#?}");
    let count = diagnostics
        .iter()
        .find(|d| d.id == "type.type_argument_count")
        .unwrap();
    let note = format!("{:?}", count.related[0]);
    assert!(note.contains("identity"), "{note}");
    assert!(note.contains("api.veln"), "{note}");
    let checked = facts(&module, "caller");
    assert_eq!(checked.generic.len(), 1);
    assert!(
        checked
            .generic
            .values()
            .all(|i| i.result == Type::string() || i.params[0] == Type::vec(Type::string()))
    );
}

#[test]
fn generic_public_scheme_aliases_reuse_pending_results_without_generalizing_them() {
    let source = "pub fn make = empty\nfn empty<T>() -> Vec<T>\n []\nend\nfn caller() -> ()\n let a = make()\n let alias = a\n let b = make()\n let ints: Vec<Int> = alias\n let texts: Vec<String> = b\n ()\nend\n";
    let parsed = parse(&SourceFile::new("main.veln", source));
    let module = lower_surface_ast(&parsed.tree);
    let diagnostics = analyze_surface_module(&module);
    assert!(diagnostics.is_empty(), "{diagnostics:#?}");
    assert_eq!(facts(&module, "caller").generic.len(), 2);
    let lowered = lower_checked_surface_module(&module);
    assert!(lowered.diagnostics.is_empty(), "{:#?}", lowered.diagnostics);
    let parsed = parse(&SourceFile::new(
        "main.veln",
        source.replace(" let texts: Vec<String> = b", " let texts: Vec<String> = a"),
    ));
    let diagnostics = analyze_surface_module(&lower_surface_ast(&parsed.tree));
    assert!(
        diagnostics.iter().any(|d| d.id == "type.mismatch"),
        "{diagnostics:#?}"
    );
}

#[test]
fn generic_public_scheme_aliases_cannot_bypass_rigid_recursion_or_generalize_values() {
    for body in [
        " let fixed: fn(Int) -> Int = renamed\n let mono = fixed\n let bad = mono<String>(\"no\")\n",
        " let record = {call: renamed}\n",
        " let factory = begin\n renamed\n end\n",
        " let branch = if true\n renamed\n else\n renamed\n end\n",
        " let values = [renamed]\n",
        " let result = renamed(1)\n let bad: String = result\n",
    ] {
        let source = format!("{API}fn caller() -> ()\n{body} ()\nend\n");
        let parsed = parse(&SourceFile::new("main.veln", source));
        assert!(parsed.diagnostics.is_empty(), "{:#?}", parsed.diagnostics);
        assert!(
            !analyze_surface_module(&lower_surface_ast(&parsed.tree)).is_empty(),
            "{body}"
        );
    }
    for expr in [
        "renamed<Int>(1)",
        "renamed(1)",
        "begin\n let f: fn(Int) -> Int = renamed\n f(1)\n end",
    ] {
        let parsed = parse(&SourceFile::new(
            "main.veln",
            format!(
                "pub fn renamed = recursive\nfn recursive<T>(value: T) -> T\n let bad = {expr}\n value\nend\n"
            ),
        ));
        let diagnostics = analyze_surface_module(&lower_surface_ast(&parsed.tree));
        assert!(
            diagnostics
                .iter()
                .any(|d| d.id == "type.polymorphic_recursion"),
            "{expr}: {diagnostics:#?}"
        );
    }
}

#[test]
fn generic_public_scheme_aliases_preserve_visibility_and_concrete_effects() {
    let module = merged_modules_with_identities(vec![
        (
            "api",
            SourceFile::new(
                "api.veln",
                "type Hidden\n Hidden\nend\nfn private<T>(value: T) -> T\n value\nend\npub fn leaked = private\npub fn invalid<T>(value: Hidden, other: T) -> T\n other\nend\npub fn invalid_alias = invalid\npub fn noisy<T>(value: T) -> T effects [stdio]\n stdio::println(\"called\")\n value\nend\npub fn noisy_alias = noisy\n",
            ),
        ),
        (
            "app",
            SourceFile::new(
                "app.veln",
                "use api\npub fn forbidden = api::private\npub fn caller() -> ()\n let bad = api::private<Int>(1)\n let rejected: fn(Int) -> Int = api::noisy_alias\n let required = api::noisy_alias(1)\n ()\nend\n",
            ),
        ),
    ]);
    let diagnostics = analyze_surface_module(&module);
    assert!(
        diagnostics.iter().any(|d| d.id == "effect.missing_public"),
        "{diagnostics:#?}"
    );
    assert!(
        diagnostics.iter().any(|d| d.id == "type.mismatch"),
        "{diagnostics:#?}"
    );
    let env = TypeEnvironment::from_module(&module);
    assert!(
        env.function_path_in_owner(&["api".into(), "private".into()], Some("app"), None)
            .is_none()
    );
    assert!(env.function("forbidden").is_none());
    assert!(!diagnostics.is_empty());
}

#[test]
fn generic_public_scheme_aliases_infer_private_wrapper_types_and_effects() {
    for call in [
        "exported(1)",
        "exported<Int>(1)",
        "api::exported<Int>(1)",
        "api::exported(1)",
        "begin\n let f = api::exported\n f(1)\n end",
        "begin\n let f: fn(Int) -> Int effects [stdio] = api::exported\n f(1)\n end",
    ] {
        let module = merged_modules_with_identities(vec![
            (
                "api",
                SourceFile::new(
                    "api.veln",
                    "pub fn exported = original\nfn original<T>(value: T) -> T\n stdio::println(\"body\")\n value\nend\n",
                ),
            ),
            (
                "app",
                SourceFile::new(
                    "app.veln",
                    format!(
                        "use api\nfn wrapper()\n {call}\nend\npub fn main() -> Int\n wrapper()\nend\n"
                    ),
                ),
            ),
        ]);
        let env = TypeEnvironment::from_module(&module);
        let wrapper = env.function("wrapper").unwrap();
        assert_eq!(wrapper.return_type, Type::int(), "{call}");
        assert_eq!(wrapper.effects, ["stdio"], "{call}");
        let diagnostics = analyze_surface_module(&module);
        assert_eq!(diagnostics.len(), 1, "{call}: {diagnostics:#?}");
        assert_eq!(diagnostics[0].id, "effect.missing_public");
    }
}

#[test]
fn generic_public_scheme_aliases_cannot_republish_quarantined_signatures() {
    let module = merged_modules_with_identities(vec![
        (
            "api",
            SourceFile::new(
                "api.veln",
                "pub type State\n pub Ready\n Hidden\nend\npub fn invalid<T>(value: State::Hidden, other: T) -> T\n other\nend\npub fn first = invalid\npub fn second = first\n",
            ),
        ),
        (
            "app",
            SourceFile::new(
                "app.veln",
                "use api\npub fn exported = api::second\nfn caller(value: api::State) -> ()\n let bad = exported(value, 1)\n ()\nend\n",
            ),
        ),
    ]);
    let diagnostics = analyze_surface_module(&module);
    assert!(
        diagnostics
            .iter()
            .any(|d| d.id == "type.variant_refinement_private"),
        "{diagnostics:#?}"
    );
    let env = TypeEnvironment::from_module(&module);
    for name in ["first", "second", "exported"] {
        assert!(env.function(name).is_none(), "{name}");
    }
    let lowered = lower_checked_surface_module(&module);
    assert!(lowered.core.is_none());
    assert!(lowered.ir.is_none());
}

#[test]
fn generic_public_scheme_aliases_forward_chains_have_bounded_analysis_work() {
    for reverse in [false, true] {
        let work = [32, 64, 128].map(|count| {
            let mut aliases = (0..count).map(|index| {
                let target = if index + 1 == count { "identity".into() } else { format!("alias{}", index + 1) };
                format!("pub fn alias{index} = {target}\n")
            }).collect::<Vec<_>>();
            if reverse { aliases.reverse(); }
            let source = SourceFile::new("main.veln", format!("{}fn identity<T>(value: T) -> T\n value\nend\nfn caller() -> ()\n let a = alias0<Int>(1)\n let b = alias0(\"ok\")\n ()\nend\n", aliases.concat()));
            let start = std::time::Instant::now();
            let parsed = parse(&source);
            assert!(parsed.diagnostics.is_empty());
            let parse_time = start.elapsed();
            let start = std::time::Instant::now();
            let module = lower_surface_ast(&parsed.tree);
            let lower_time = start.elapsed();
            let start = std::time::Instant::now();
            let (diagnostics, clones) = crate::semantic_model::measure_type_clone_nodes(|| analyze_surface_module(&module));
            assert!(diagnostics.is_empty(), "{diagnostics:#?}");
            eprintln!("public aliases reverse={reverse} n={count}: parse={parse_time:?} lower={lower_time:?} analyze={:?} clone_nodes={clones}", start.elapsed());
            clones
        });
        for adjacent in work.windows(2) {
            assert!(adjacent[1] <= adjacent[0] * 3, "{work:?}");
        }
    }
}

#[test]
fn generic_public_scheme_aliases_cycles_do_not_create_schemes() {
    let source = SourceFile::new(
        "main.veln",
        "pub fn first = second\npub fn second = first\nfn caller() -> ()\n let bad = first<Int>(1)\n ()\nend\n",
    );
    let parsed = parse(&source);
    assert!(parsed.diagnostics.is_empty());
    let module = lower_surface_ast(&parsed.tree);
    let diagnostics = analyze_surface_module(&module);
    assert!(diagnostics.iter().any(|d| d.id == "name.unresolved"));
    assert!(facts(&module, "caller").generic.is_empty());
    let env = TypeEnvironment::from_module(&module);
    assert!(env.function("first").is_none());
    assert!(env.function("second").is_none());
}

#[test]
fn generic_public_scheme_aliases_select_aggregate_members_but_not_factory_result_schemes() {
    let source = SourceFile::new(
        "main.veln",
        format!(
            "{API}fn factory() -> fn(Int) -> Int\n renamed\nend\nfn caller() -> ()\n let record: {{call: fn(Int) -> Int}} = {{call: renamed}}\n let list: Vec<fn(String) -> String> = [chained]\n let produced = factory()\n let number = produced(1)\n let rejected = produced<String>(\"no\")\n let later = renamed(\"independent\")\n ()\nend\n"
        ),
    );
    let parsed = parse(&source);
    assert!(parsed.diagnostics.is_empty());
    let module = lower_surface_ast(&parsed.tree);
    let diagnostics = analyze_surface_module(&module);
    assert_eq!(diagnostics.len(), 1, "{diagnostics:#?}");
    assert_eq!(diagnostics[0].id, "type.explicit_type_arguments");
    assert_eq!(
        diagnostics[0].message,
        "monomorphic value does not accept type arguments"
    );
    let checked = facts(&module, "caller");
    assert_eq!(checked.generic.len(), 1);
    assert_eq!(
        checked.generic.values().next().unwrap().result,
        Type::string()
    );
    assert_eq!(checked.generic_values.len(), 2);
}
