use super::*;
use veln_ast::lower_surface_ast;
use veln_source::SourceFile;
use veln_syntax::parse;

#[test]
fn pipeline_dependencies_include_callee_and_both_argument_sources() {
    for (expression, targets) in [
        ("merge(seed(), extra())", vec!["seed", "merge", "extra"]),
        ("identity<Int>(seed())", vec!["seed", "identity"]),
        ("seed() |> merge(extra())", vec!["seed", "merge", "extra"]),
        (
            "seed() |> merge(extra() |> merge(seed()))",
            vec!["seed", "merge", "extra"],
        ),
        (
            "seed() |> choose()(extra())",
            vec!["seed", "choose", "extra"],
        ),
        ("seed() |> identity<Int>()", vec!["seed", "identity"]),
        (
            "let alias = merge\nseed() |> alias(extra())",
            vec!["seed", "merge", "extra"],
        ),
        (
            "seed() |> begin\nlet alias = merge\nalias\nend(extra())",
            vec!["seed", "merge", "extra"],
        ),
    ] {
        let source = SourceFile::new(
            "main.veln",
            format!(
                concat!(
                    "fn main() -> Int\n{}\nend\n",
                    "fn seed() -> Int\n1\nend\n",
                    "fn extra() -> Int\n2\nend\n",
                    "fn merge(left: Int, right: Int) -> Int\nleft + right\nend\n",
                    "fn choose() -> fn(Int, Int) -> Int\nmerge\nend\n",
                    "fn identity<T>(value: T) -> T\nvalue\nend\n",
                ),
                expression,
            ),
        );
        let parsed = parse(&source);
        assert!(
            parsed.diagnostics.is_empty(),
            "{expression}: {:?}",
            parsed.diagnostics
        );
        let module = lower_surface_ast(&parsed.tree);
        let adts = Arc::new(AdtRegistry::from_module(&module));
        let mut functions = signature_collection::ordinary_function_signatures(
            &module,
            signature_collection::FunctionSignaturePurpose::TypeChecking,
            &[],
            &adts,
            &BTreeMap::new(),
        );
        let explicit_calls =
            Arc::new(crate::call_resolution::generic::ExplicitCallTypes::default());
        let environment = TypeEnvironment::for_path_classification(&module);
        let inference = EffectInference::new(
            &module,
            &mut functions,
            &[],
            &mut [],
            Some(adts),
            &environment,
            &explicit_calls,
        );
        let actual =
            function_effect_dependencies(&module.functions[0], &inference.function_context());
        let expected = targets
            .into_iter()
            .map(|name| EffectDependencyNode::Function((None, None, name.to_string())))
            .collect::<BTreeSet<_>>();
        assert_eq!(actual, expected, "{expression}");
    }
}
