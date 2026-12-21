use super::*;
use crate::types::TypeEnvironment;

const PRODUCE: &str = "fn produce(x: Int)\n []\nend\n";

fn parse_module(source: &str) -> SurfaceModule {
    let source = veln_source::SourceFile::new("main.veln", source);
    let parsed = veln_syntax::parse(&source);
    assert!(parsed.diagnostics.is_empty(), "{:#?}", parsed.diagnostics);
    veln_ast::lower_surface_ast(&parsed.tree)
}

#[test]
fn callback_discovery_requires_an_argument_without_divisor_refusal() {
    let mut failures = Vec::new();
    for (name, expr, expected) in [
        ("admitted argument", "vec_map([x / 1], produce)", true),
        ("refused input", "vec_map([x / 0], produce)", false),
        (
            "refused callback expression",
            "vec_map([1], begin\n let _ = x / 0\n produce\n end)",
            false,
        ),
    ] {
        eprintln!("callback discovery: {name}");
        let source = format!("{PRODUCE}fn caller(x: Int) -> Vec<Vec<Int>>\n {expr}\nend\n");
        let module = parse_module(&source);
        let adts = AdtRegistry::from_module(&module);
        let functions = function_ast_map(&module);
        let callback = (None, None, "produce".to_string());
        let omitted_returns = BTreeSet::from([callback.clone()]);
        let returns = BTreeMap::from([(callback, Type::vec(Type::Unknown))]);
        let key = (None, None, "caller".to_string());
        let actual = private_prelude_callback_function_can_constrain(
            functions[&key],
            &key,
            &omitted_returns,
            &returns,
            &functions,
            &[],
            &adts,
            None,
        );
        if actual != expected {
            failures.push(format!("{name}: {expr}: expected {expected}, got {actual}"));
        }
    }
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}

#[test]
fn divisor_refusal_does_not_publish_a_prelude_callback_return() {
    let mut failures = Vec::new();
    let fixed = "fn fixed(x: Int) -> Int\n x\nend\n";
    let independent = "fn independent() -> Vec<Vec<Bool>>\n vec_map([1], produce)\nend\n";
    for (name, param, before, args, after, ids, accepted) in [
        (
            "literal zero",
            "x: Int",
            "",
            "[x / 0], produce",
            "",
            &["type.division_by_zero", "type.mismatch"][..],
            "independent",
        ),
        (
            "computed zero with an independent element",
            "x: Int",
            "",
            "[x % (1 - 1), 1], produce",
            "",
            &["type.remainder_by_zero", "type.mismatch"],
            "independent",
        ),
        (
            "saved divisor with inferred operand",
            "x",
            "let saved: Int = x / 0\n",
            "[saved], produce",
            "fn use_caller() -> ()\n caller(1)\nend\n",
            &["type.division_by_zero", "type.mismatch"],
            "independent",
        ),
        (
            "refused callback evaluation",
            "x: Int",
            "",
            "[1], begin\n let _ = x / 0\n produce\n end",
            "",
            &["type.division_by_zero", "type.mismatch"],
            "independent",
        ),
        (
            "declared call must evaluate its arguments",
            "x: Int",
            "",
            "[fixed(x / 0)], produce",
            "",
            &["type.division_by_zero", "type.mismatch"],
            "independent",
        ),
        (
            "saved result of a refused declared call",
            "x: Int",
            "let saved: Int = fixed(x / 0)\n",
            "[saved], produce",
            "",
            &["type.division_by_zero", "type.mismatch"],
            "independent",
        ),
        (
            "nonzero publishes its callback type",
            "x: Int",
            "",
            "[x / 1], produce",
            "",
            &[],
            "caller",
        ),
    ] {
        eprintln!("callback publication: {name}");
        let mut source = format!(
            "{PRODUCE}{fixed}fn caller({param}) -> ()\n {before} let selected: Vec<Vec<Int>> = vec_map({args})\n ()\nend\n{after}"
        );
        if accepted == "independent" {
            source.push_str(independent);
        }
        let module = parse_module(&source);
        let environment = TypeEnvironment::from_module(&module);
        let (diagnostics, facts) =
            crate::pipeline::analyze_surface_module_with_facts_for_test(&module, &environment);
        let expected = if accepted == "independent" {
            Type::vec(Type::bool())
        } else {
            Type::vec(Type::int())
        };
        let actual = &environment.function("produce").unwrap().return_type;
        let instances = |function: &str| {
            facts
                .get(&(None, None, function.to_owned()))
                .map_or(0, |facts| {
                    facts
                        .generic
                        .values()
                        .filter(|instance| instance.target_name == "vec_map")
                        .count()
                })
        };
        let expected_caller_instances = usize::from(accepted == "caller");
        let actual_ids = diagnostics
            .iter()
            .map(|d| d.id.as_str())
            .collect::<Vec<_>>();
        let independent_diagnostics = source.find("fn independent").is_some_and(|start| {
            diagnostics.iter().any(|d| {
                d.span
                    .as_ref()
                    .is_some_and(|span| span.start.offset >= start)
            })
        });
        if actual != &expected
            || independent_diagnostics
            || actual_ids != ids
            || instances(accepted) != 1
            || instances("caller") != expected_caller_instances
        {
            failures.push(format!(
                "{name}: expected {expected:?}, {ids:?}, one instance in {accepted}, and {expected_caller_instances} in caller; got {actual:?}, {actual_ids:?}, independent diagnostics={independent_diagnostics}, {} in {accepted}, and {} in caller\n{source}",
                instances(accepted),
                instances("caller"),
            ));
        }
    }
    assert!(failures.is_empty(), "{}", failures.join("\n\n"));
}

#[test]
fn equal_callback_return_reserves_the_first_monomorphic_constraint() {
    let source = veln_source::SourceFile::new("main.veln", "fn empty(value: Int)\n []\nend\n");
    let parsed = veln_syntax::parse(&source);
    assert!(parsed.diagnostics.is_empty());
    let module = veln_ast::lower_surface_ast(&parsed.tree);
    let function_by_path = function_ast_map(&module);
    let key = (None, None, "empty".to_string());
    let omitted_private_returns = BTreeSet::from([key.clone()]);
    let ints = Type::vec(Type::int());
    let mut returns_by_path = BTreeMap::from([(key.clone(), ints.clone())]);
    let mut selected_callback_returns = BTreeSet::new();
    let mut bindings = PrivateBindings::without_builtin(Vec::new());
    let type_parameters = TypeParameterIdentityContext::new(&[]);
    let adts = AdtRegistry::from_module(&module);
    let mut changed = false;
    let mut context = PrivatePreludeCallbackConstraintContext {
        current_module: None,
        current_package: None,
        uses: &[],
        type_parameters: &type_parameters,
        bindings: &mut bindings,
        function_by_path: &function_by_path,
        omitted_private_returns: &omitted_private_returns,
        returns_by_path: &mut returns_by_path,
        selected_callback_returns: &mut selected_callback_returns,
        adts: &adts,
        changed: &mut changed,
        divisor_probe: &PreludeCallbackDivisorProbe::new(&[], None),
    };
    let segments = ["empty".to_string()];
    for result in [ints.clone(), Type::vec(Type::string())] {
        collect_private_callback_return_constraint_for_segments(
            &segments,
            &Type::function(vec![Type::int()], result, Vec::new()),
            &mut context,
        );
        assert_eq!(context.returns_by_path.get(&key), Some(&ints));
        assert!(context.selected_callback_returns.contains(&key));
        assert!(!*context.changed);
    }
}
