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
                    let row = if rigid { "...R" } else { "random" };
                    let expected = if invoked {
                        Type::int()
                    } else {
                        Type::function(vec![], Type::int(), vec![row.into()])
                    };
                    let mut expected_effects = if invoked { vec![row] } else { vec![] };
                    if transport_effectful {
                        expected_effects.push("time");
                    }
                    expected_effects.sort();
                    assert_row_queries(&source, callee, &expected, &expected_effects);
                }
            }
        }
    }
}

fn assert_row_queries(
    source: &SourceFile,
    callee: &str,
    expected: &Type,
    expected_effects: &[&str],
) {
    assert_row_queries_and_regions(source, callee, expected, expected_effects, expected_effects);
}

fn assert_row_queries_and_regions(
    source: &SourceFile,
    callee: &str,
    expected: &Type,
    expected_effects: &[&str],
    region_effects: &[&str],
) {
    let parsed = parse(source);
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
        Some(adts),
        &environment,
        &explicit_calls,
    );
    let context = inference.function_context();
    let mut queried = 0;
    let mut body_effects = Vec::new();
    visit_function_body_expressions(
        &module.functions[0],
        &context,
        false,
        |expr, context, _, region_expected| {
            collect_expr_effects(expr, region_expected, context, &mut body_effects);
            if !matches!(&expr.kind, ExprKind::Call { callee: actual, .. }
                        if actual.callee_name_path().is_some_and(|path| path == [callee]))
            {
                return;
            }
            queried += 1;
            assert_row_query(expr, context, expected, expected_effects, source.text());
        },
    );
    assert_eq!(queried, 1);
    body_effects.sort();
    body_effects.dedup();
    assert_eq!(body_effects, region_effects, "{}", source.text());
}

fn assert_row_query(
    expr: &Expr,
    context: &ExprEffectContext<'_>,
    expected: &Type,
    expected_effects: &[&str],
    source: &str,
) {
    assert_eq!(
        value_type_for_effect_expr(expr, context),
        Some(expected.clone()),
        "{source}"
    );
    let mut effects = Vec::new();
    collect_expr_effects(expr, None, context, &mut effects);
    effects.sort();
    assert_eq!(effects, expected_effects, "{source}");
}

// Unlike the body checker, read-only queries cannot rely on recorded instances.
// Both branch forms must retain the concrete callback under a masked context.
#[test]
fn generic_local_scheme_aliases_row_queries_complete_record_branch_evidence() {
    for matched in [false, true] {
        for explicit in [false, true] {
            for effectful in [false, true] {
                for invoked in [false, true] {
                    let transport_effect = if effectful { " effects [time]" } else { "" };
                    let type_args = if explicit {
                        "<{call: fn(Int) -> Int effects [stdio]}>"
                    } else {
                        ""
                    };
                    let argument = format!("id{type_args}({{call: callback}})");
                    let argument = if matched {
                        format!("match true\n true => {argument}\n false => {argument}\n end")
                    } else {
                        format!("if true\n {argument}\n else\n {argument}\n end")
                    };
                    let (result, body, row) = if invoked {
                        ("Int", "let call = value.call\n call(1)", " effects [...E]")
                    } else {
                        ("{call: fn(Int) -> Int effects [...E]}", "value", "")
                    };
                    let source = SourceFile::new(
                        "main.veln",
                        format!(
                            "fn wrapper() -> () effects [stdio, time]\n let id = identity\n let n = invoke({argument})\n ()\nend\nfn identity<T>(value: T) -> T{transport_effect}\n value\nend\nfn callback(n: Int) -> Int effects [stdio]\n n\nend\nfn invoke<effect E>(value: {{call: fn(Int) -> Int effects [...E]}}) -> {result}{row}\n {body}\nend\n"
                        ),
                    );
                    let expected = if invoked {
                        Type::int()
                    } else {
                        Type::Record(vec![(
                            "call".into(),
                            Type::function(vec![Type::int()], Type::int(), vec!["stdio".into()]),
                        )])
                    };
                    let mut effects = Vec::new();
                    if invoked {
                        effects.push("stdio");
                    }
                    if effectful {
                        effects.push("time");
                    }
                    // If bodies are separate lexical regions; single-expression
                    // match arms are collected inline. Both traversals must
                    // retain transport effects without invoking a relayed callback.
                    let mut invocation = if invoked { vec!["stdio"] } else { vec![] };
                    if matched && effectful {
                        invocation.push("time");
                    }
                    assert_row_queries_and_regions(
                        &source,
                        "invoke",
                        &expected,
                        &invocation,
                        &effects,
                    );
                }
            }
        }
    }
}

#[test]
fn generic_local_scheme_aliases_row_queries_join_all_record_branch_callbacks() {
    for matched in [false, true] {
        for reversed in [false, true] {
            let (a, b) = if reversed {
                ("other", "callback")
            } else {
                ("callback", "other")
            };
            let argument = if matched {
                format!("match true\n true => id({{call: {a}}})\n false => id({{call: {b}}})\n end")
            } else {
                format!("if true\n id({{call: {a}}})\n else\n id({{call: {b}}})\n end")
            };
            let source = SourceFile::new(
                "main.veln",
                format!(
                    "fn wrapper() -> () effects [random, stdio]\n let id = identity\n let n = relay({argument})\n ()\nend\nfn identity<T>(value: T) -> T\n value\nend\nfn callback(n: Int) -> Int effects [stdio]\n n\nend\nfn other(n: Int) -> Int effects [random]\n n\nend\nfn relay<effect E>(value: {{call: fn(Int) -> Int effects [...E]}}) -> {{call: fn(Int) -> Int effects [...E]}}\n value\nend\n"
                ),
            );
            let expected = Type::Record(vec![(
                "call".into(),
                Type::function(
                    vec![Type::int()],
                    Type::int(),
                    vec!["random".into(), "stdio".into()],
                ),
            )]);
            assert_row_queries(&source, "relay", &expected, &[]);
        }
    }
}

#[test]
fn generic_local_scheme_aliases_row_record_branches_keep_known_selection_context() {
    for matched in [false, true] {
        let record = "{call: callback, select: id}";
        let branch = if matched {
            format!("match true\n true => {record}\n false => {record}\n end")
        } else {
            format!("if true\n {record}\n else\n {record}\n end")
        };
        let result = "{call: fn(Int) -> Int effects [...E], select: fn(String) -> String}";
        let source = SourceFile::new(
            "main.veln",
            format!(
                "fn wrapper() -> ()\n let id = identity\n let n = relay({branch})\n ()\nend\nfn identity<T>(value: T) -> T\n value\nend\nfn callback(n: Int) -> Int effects [stdio]\n n\nend\nfn relay<effect E>(value: {result}) -> {result}\n value\nend\n"
            ),
        );
        let expected = Type::Record(vec![
            (
                "call".into(),
                Type::function(vec![Type::int()], Type::int(), vec!["stdio".into()]),
            ),
            (
                "select".into(),
                Type::function(vec![Type::string()], Type::string(), vec![]),
            ),
        ]);
        assert_row_queries(&source, "relay", &expected, &[]);
    }
}

#[test]
fn generic_local_scheme_aliases_row_queries_complete_list_evidence_and_known_selection() {
    for aggregate in [
        "[{call: callback, select: id}, {call: other, select: id}]",
        "{\"first\": {call: callback, select: id}, \"second\": {call: other, select: id}}",
    ] {
        let dictionary = aggregate.starts_with('{');
        let element = "{call: fn(Int) -> Int effects [...E], select: fn(String) -> String}";
        let result = if dictionary {
            format!("Dict<String, {element}>")
        } else {
            format!("Vec<{element}>")
        };
        let source = SourceFile::new(
            "main.veln",
            format!(
                "fn wrapper() -> ()\n let id = identity\n let n = relay(begin\n {aggregate}\n end)\n ()\nend\nfn identity<T>(value: T) -> T\n value\nend\nfn callback(n: Int) -> Int effects [time]\n n\nend\nfn other(n: Int) -> Int effects [random]\n n\nend\nfn relay<effect E>(value: {result}) -> {result}\n value\nend\n"
            ),
        );
        let record = Type::Record(vec![
            (
                "call".into(),
                Type::function(
                    vec![Type::int()],
                    Type::int(),
                    vec!["random".into(), "time".into()],
                ),
            ),
            (
                "select".into(),
                Type::function(vec![Type::string()], Type::string(), vec![]),
            ),
        ]);
        let expected = if dictionary {
            Type::dict(Type::string(), record)
        } else {
            Type::vec(record)
        };
        assert_row_queries(&source, "relay", &expected, &[]);
    }
}

#[test]
fn generic_local_scheme_aliases_row_queries_complete_list_transport_evidence() {
    for argument in [
        "[{call: callback}]",
        "[id({call: callback})]",
        "[id<{call: fn(Int) -> Int effects [time]}>({call: callback})]",
    ] {
        for pending in [false, true] {
            for invoked in [false, true] {
                let list = "Vec<{call: fn(Int) -> Int effects [...E]}>";
                let (result, body, row) = if invoked {
                    ("Int", "1", " effects [...E]")
                } else {
                    (list, "value", "")
                };
                let (param, bindings, args) = if pending {
                    (
                        "xs: Vec<Int>, ",
                        " let xs = []\n",
                        format!("xs, {argument}"),
                    )
                } else {
                    ("", "", format!("begin\n {argument}\n end"))
                };
                let source = SourceFile::new(
                    "main.veln",
                    format!(
                        "fn wrapper() -> () effects [stdio, time]\n let id = identity\n{bindings} let n = invoke({args})\n ()\nend\nfn identity<T>(value: T) -> T effects [stdio]\n value\nend\nfn callback(n: Int) -> Int effects [time]\n n\nend\nfn invoke<effect E>({param}value: {list}) -> {result}{row}\n {body}\nend\n"
                    ),
                );
                let expected = if invoked {
                    Type::int()
                } else {
                    Type::vec(Type::Record(vec![(
                        "call".into(),
                        Type::function(vec![Type::int()], Type::int(), vec!["time".into()]),
                    )]))
                };
                let mut all = Vec::new();
                if argument.contains("id") {
                    all.push("stdio");
                }
                if invoked {
                    all.push("time");
                }
                // A begin body is visited separately. The pending-sibling call
                // collects its direct list's transport inline instead.
                let invocation = if pending {
                    all.clone()
                } else if invoked {
                    vec!["time"]
                } else {
                    vec![]
                };
                assert_row_queries_and_regions(&source, "invoke", &expected, &invocation, &all);
            }
        }
    }
}
