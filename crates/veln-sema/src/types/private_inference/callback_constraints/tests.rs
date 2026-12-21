use super::*;
use crate::semantic_model::CheckedCallTypes;
use crate::types::TypeEnvironment;
use veln_diagnostics::Diagnostic;

const PRODUCE: &str = "fn produce(x: Int)\n []\nend\n";
const INDEPENDENT: &str = "fn independent() -> Vec<Vec<Bool>>\n vec_map([1], produce)\nend\n";
const MATCH_DIVISION: &str = "match {data: [x / 0]}\n {data: data} => vec_map(data, produce)\n end";
const MATCH_REMAINDER: &str =
    "match {data: [x % 0]}\n {data: data} => vec_map(data, produce)\n end";
const MATCH_NONZERO: &str = "match {data: [x / 1]}\n {data: data} => vec_map(data, produce)\n end";
const MATCH_CLEAN_FIELD: &str =
    "match {dirty: x / 0, data: [1]}\n {data: data} => vec_map(data, produce)\n end";
const MATCH_NEXT_ARM: &str = "match {flag: true, item: 1}\n {flag: true, item: produce} => []\n _ => vec_map([1], produce)\n end";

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
        ("bound refused division", MATCH_DIVISION, false),
        ("bound refused remainder", MATCH_REMAINDER, false),
        ("bound admitted input", MATCH_NONZERO, true),
        ("bound clean sibling", MATCH_CLEAN_FIELD, true),
        (
            "arm binding hides the module callback",
            "match {item: 1}\n {item: produce} => vec_map([1], produce)\n end",
            false,
        ),
        ("arm binding cannot hide a later arm", MATCH_NEXT_ARM, true),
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
            source.push_str(INDEPENDENT);
        }
        let observed = observe_callback_publication(&source);
        let expected = if accepted == "independent" {
            Type::vec(Type::bool())
        } else {
            Type::vec(Type::int())
        };
        let accepted_instances = if accepted == "caller" {
            observed.caller_instances
        } else {
            observed.independent_instances
        };
        let expected_caller_instances = usize::from(accepted == "caller");
        let CallbackPublication {
            result: actual,
            ids: actual_ids,
            caller_instances,
            independent_diagnostics,
            ..
        } = observed;
        if actual != expected
            || independent_diagnostics
            || actual_ids != ids
            || accepted_instances != 1
            || caller_instances != expected_caller_instances
        {
            failures.push(format!(
                "{name}: expected {expected:?}, {ids:?}, one instance in {accepted}, and {expected_caller_instances} in caller; got {actual:?}, {actual_ids:?}, independent diagnostics={independent_diagnostics}, {accepted_instances} in {accepted}, and {caller_instances} in caller\n{source}",
            ));
        }
    }
    assert!(failures.is_empty(), "{}", failures.join("\n\n"));
}

#[test]
fn match_bindings_scope_prelude_callback_return_publication() {
    let mut failures = Vec::new();
    let scan_support = "fn support(x: Int)\n []\nend\nfn fixed(x: Int) -> Int\n x\nend\n";
    // This admitted call selects the caller for publication even if the
    // refused arm has no eligible callback constraint of its own.
    let proof = "let witness: Vec<Vec<Bool>> = vec_map([1], support)\n";
    for (name, before, expr, after, result_element, ids, caller_instances) in [
        (
            "selected division refusal",
            "",
            MATCH_DIVISION,
            INDEPENDENT,
            Type::bool(),
            &["type.division_by_zero", "type.mismatch"][..],
            0,
        ),
        (
            "selected remainder refusal",
            "",
            MATCH_REMAINDER,
            INDEPENDENT,
            Type::bool(),
            &["type.remainder_by_zero", "type.mismatch"],
            0,
        ),
        (
            "discovery through a different callback still gates publication",
            proof,
            "match {data: [fixed(x / 0)]}\n {data: data} => vec_map(data, produce)\n end",
            INDEPENDENT,
            Type::bool(),
            &["type.division_by_zero", "type.mismatch"],
            1,
        ),
        (
            "selected admitted input publishes the callback result",
            "",
            MATCH_NONZERO,
            "",
            Type::int(),
            &[],
            1,
        ),
        (
            "sibling field refusal does not taint the selected field",
            "",
            MATCH_CLEAN_FIELD,
            "",
            Type::int(),
            &["type.division_by_zero"],
            1,
        ),
        (
            "binding ends before next arm",
            "",
            MATCH_NEXT_ARM,
            "",
            Type::int(),
            &[],
            1,
        ),
        (
            "a preceding match binding does not hide the later callback",
            "let _ = match 1\n produce => produce\n end\n",
            "vec_map([1], produce)",
            "",
            Type::int(),
            &[],
            1,
        ),
    ] {
        eprintln!("match callback publication: {name}");
        let support = if before == proof { scan_support } else { "" };
        let source = format!(
            "{PRODUCE}{support}fn caller(x: Int) -> Vec<Vec<Int>>\n {before}{expr}\nend\n{after}"
        );
        let observed = observe_callback_publication(&source);
        let expected = Type::vec(result_element);
        let expected_independent_instances = usize::from(!after.is_empty());
        let CallbackPublication {
            result: actual,
            ids: actual_ids,
            caller_instances: actual_caller_instances,
            independent_instances,
            independent_diagnostics,
        } = observed;
        if actual != expected
            || actual_ids != ids
            || actual_caller_instances != caller_instances
            || independent_instances != expected_independent_instances
            || independent_diagnostics
        {
            failures.push(format!(
                "{name}: expected {expected:?}, {ids:?}, {caller_instances} caller instances, and {expected_independent_instances} independent instances; got {actual:?}, {actual_ids:?}, {actual_caller_instances} caller instances, and {independent_instances} independent instances (independent diagnostics={independent_diagnostics})\n{source}"
            ));
        }
    }
    assert!(failures.is_empty(), "{}", failures.join("\n\n"));
}

struct CallbackPublication {
    result: Type,
    ids: Vec<String>,
    caller_instances: usize,
    independent_instances: usize,
    independent_diagnostics: bool,
}

fn observe_callback_publication(source: &str) -> CallbackPublication {
    let module = parse_module(source);
    let environment = TypeEnvironment::from_module(&module);
    let (diagnostics, facts) =
        crate::pipeline::analyze_surface_module_with_facts_for_test(&module, &environment);
    CallbackPublication {
        result: environment.function("produce").unwrap().return_type.clone(),
        ids: diagnostics
            .iter()
            .map(|d| d.id.as_str().to_owned())
            .collect(),
        caller_instances: vec_map_instance_count(&facts, "caller"),
        independent_instances: vec_map_instance_count(&facts, "independent"),
        independent_diagnostics: has_independent_diagnostics(source, &diagnostics),
    }
}

fn vec_map_instance_count(facts: &CheckedCallTypes, function: &str) -> usize {
    facts
        .get(&(None, None, function.to_owned()))
        .map_or(0, |facts| {
            facts
                .generic
                .values()
                .filter(|instance| instance.target_name == "vec_map")
                .count()
        })
}

fn has_independent_diagnostics(source: &str, diagnostics: &[Diagnostic]) -> bool {
    source.find("fn independent").is_some_and(|start| {
        diagnostics.iter().any(|d| {
            d.span
                .as_ref()
                .is_some_and(|span| span.start.offset >= start)
        })
    })
}

#[test]
fn equal_callback_return_reserves_the_first_monomorphic_constraint() {
    let module = parse_module("fn empty(value: Int)\n []\nend\n");
    let function_by_path = function_ast_map(&module);
    let key = (None, None, "empty".to_string());
    let omitted_private_returns = BTreeSet::from([key.clone()]);
    let ints = Type::vec(Type::int());
    let mut returns_by_path = BTreeMap::from([(key.clone(), ints.clone())]);
    let mut selected_callback_returns = BTreeSet::new();
    let mut changed = false;
    let mut context = PrivatePreludeCallbackConstraintContext {
        current_module: None,
        current_package: None,
        uses: &[],
        type_parameters: &TypeParameterIdentityContext::new(&[]),
        bindings: &mut PrivateBindings::without_builtin(Vec::new()),
        function_by_path: &function_by_path,
        omitted_private_returns: &omitted_private_returns,
        returns_by_path: &mut returns_by_path,
        selected_callback_returns: &mut selected_callback_returns,
        adts: &AdtRegistry::from_module(&module),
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
