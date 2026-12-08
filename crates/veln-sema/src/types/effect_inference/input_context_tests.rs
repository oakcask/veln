use super::*;
use veln_ast::lower_surface_ast;
use veln_source::SourceFile;
use veln_syntax::parse;

// Query the effect pass's own lexical state: body recovery facts from a valid
// member of a rejected schema must not stand in for input admission here.
#[test]
fn generic_local_scheme_aliases_rejected_inputs_do_not_export_effect_query_completion() {
    for schema in [false, true] {
        for block in [false, true] {
            let (declaration, result, value, flag) = if schema {
                (
                    "schema Packet\n format binary\n count: UInt8\n items: Repeat(count, UInt8)\nend\n",
                    "List<T>",
                    "Nil",
                    "",
                )
            } else {
                (
                    "type Maybe<T>\n Present(value: T)\n Absent\nend\n",
                    "Maybe<T>",
                    "Absent",
                    ", flag: Bool",
                )
            };
            let input = if schema {
                "call(id, ys)"
            } else {
                "call(id, ys, 1)"
            };
            let input = if block {
                format!("begin\n {input}\n end")
            } else {
                input.into()
            };
            let operation = if schema {
                format!(
                    "let bad = encode Packet from {{count: begin\n observed()\n true\n end, items: {input}}}"
                )
            } else {
                format!(
                    "match {input}\n Present(42) => ()\n Present(_) => ()\n Absent => ()\n end\n observed()"
                )
            };
            let source = SourceFile::new(
                "main.veln",
                format!(
                    "{declaration}fn identity<T>(value: T) -> T\n value\nend\nfn noisy<T>(callback: fn(T) -> T, values: Vec<T>{flag}) -> {result} effects [time]\n {value}\nend\nfn observed() -> Int effects [random]\n 1\nend\nfn wrapper() -> ()\n let id = identity\n let call = noisy\n let xs = []\n let ys = xs\n {operation}\n let fixed: Vec<String> = ys\n let good = id(xs)\n ()\nend\n"
                ),
            );
            let parsed = parse(&source);
            assert!(parsed.diagnostics.is_empty());
            let module = lower_surface_ast(&parsed.tree);
            let environment = TypeEnvironment::from_module(&module);
            let mut functions = environment
                .published_functions()
                .cloned()
                .collect::<Vec<_>>();
            let explicit_calls = Arc::new(crate::call_resolution::generic::ExplicitCallTypes::new(
                &module,
                &functions,
                &environment,
            ));
            let inference = EffectInference::new(
                &module,
                &mut functions,
                &[],
                &mut [],
                Some(environment.adts.clone()),
                &explicit_calls,
            );
            let context = inference.function_context();
            let wrapper = module
                .functions
                .iter()
                .find(|f| f.name.as_deref() == Some("wrapper"))
                .unwrap();
            let mut effects = Vec::new();
            let mut queried = 0;
            visit_function_body_expressions(
                wrapper,
                &context,
                false,
                |expr, context, _, expected| {
                    collect_expr_effects(expr, expected, context, &mut effects);
                    if matches!(&expr.kind, ExprKind::Call {callee, ..} if callee.callee_name_path().is_some_and(|path| path == ["id"]))
                    {
                        queried += 1;
                        assert_eq!(
                            value_type_for_effect_expr(expr, context),
                            Some(Type::vec(Type::string())),
                            "{}",
                            source.text()
                        );
                    }
                },
            );
            assert_eq!(queried, 1);
            effects.sort();
            effects.dedup();
            assert_eq!(effects, ["random"], "{}", source.text());
        }
    }
}
