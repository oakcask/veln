use super::*;
use veln_ast::lower_surface_ast;
use veln_source::SourceFile;
use veln_syntax::parse;

fn with_pipeline_context(
    expression: &str,
    test: impl FnOnce(&Function, &FunctionEffectContext<'_>),
) {
    let source = SourceFile::new(
        "main.veln",
        format!(
            concat!(
                "fn main() -> Int\n{}\nend\n",
                "fn io_job() -> Int effects [stdio]\n1\nend\n",
                "fn make_job() -> fn() -> Int effects [stdio] effects [random]\nio_job\nend\n",
                "fn extra() -> Int effects [fs]\n2\nend\n",
                "fn consume<effect E>(job: fn() -> Int effects [...E], value: Int) -> Int effects [time, ...E]\nvalue\nend\n",
                "fn consume_many<effect E>(job: fn() -> Int effects [...E], values: ...Int) -> Int effects [time, ...E]\n1\nend\n",
                "fn consume_second<effect E>(value: Int, job: fn() -> Int effects [...E]) -> Int effects [time, ...E]\nvalue\nend\n",
                "fn finish(left: Int, right: Int) -> Int effects [db]\nleft + right\nend\n",
            ),
            expression,
        ),
    );
    let parsed = parse(&source);
    assert!(parsed.diagnostics.is_empty(), "{:?}", parsed.diagnostics);
    let module = lower_surface_ast(&parsed.tree);
    let adts = Arc::new(AdtRegistry::from_module(&module));
    let mut functions = signature_collection::ordinary_function_signatures(
        &module,
        signature_collection::FunctionSignaturePurpose::TypeChecking,
        &[],
        &adts,
        &BTreeMap::new(),
    );
    let explicit_calls = Arc::new(crate::call_resolution::generic::ExplicitCallTypes::default());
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
    test(&module.functions[0], &inference.function_context());
}

#[test]
fn pipeline_effects_keep_argument_positions_and_callee_first_order() {
    for (expression, expected) in [
        ("consume(io_job, extra())", vec!["time", "stdio", "fs"]),
        ("io_job |> consume(extra())", vec!["time", "stdio", "fs"]),
        (
            "make_job() |> consume(extra())",
            vec!["time", "stdio", "random", "fs"],
        ),
        (
            "make_job() |> consume_many(extra(), 3)",
            vec!["time", "stdio", "random", "fs"],
        ),
        (
            "let alias = consume\nmake_job() |> alias(extra())",
            vec!["time", "stdio", "random", "fs"],
        ),
        (
            "make_job() |> consume(extra()) |> finish(extra())",
            vec!["db", "time", "stdio", "random", "fs"],
        ),
        (
            "extra() |> consume_second(io_job)",
            vec!["time", "stdio", "fs"],
        ),
        ("io_job |> task::spawn()", vec!["concurrency", "stdio"]),
        ("make_job() |> consume()", vec!["random"]),
        ("1 |> consume(extra())", vec!["fs"]),
        (
            "make_job() |> consume(extra(), extra())",
            vec!["random", "fs"],
        ),
        // An indirect target is still traversed for recovery, not accepted as
        // a pipeline call. Only the argument expressions contribute effects.
        ("make_job() |> make_job()(extra())", vec!["random", "fs"]),
    ] {
        with_pipeline_context(expression, |function, context| {
            assert_eq!(
                collect_function_body_effects(function, context),
                expected,
                "{expression}",
            );
        });
    }
}

#[test]
fn nested_pipeline_collection_preserves_effects_at_adjacent_sizes() {
    for stages in [16, 32, 64] {
        let expression = format!("extra(){}", " |> finish(extra())".repeat(stages));
        with_pipeline_context(&expression, |function, context| {
            assert_eq!(
                collect_function_body_effects(function, context),
                ["db", "fs"]
            );
        });
    }
}
