use super::*;
use veln_ast::{BodyLineKind, Expr, ExprKind};

const NOISY: &str =
    "fn noisy<T>(value: T) -> T effects [stdio]\n stdio::println(\"body\")\n value\nend\n";

fn assert_binding_instance(source: &str, expected: Type) {
    let (module, diagnostics) = analyze(source);
    assert_eq!(diagnostics.len(), 1, "{source}\n{diagnostics:#?}");
    assert_eq!(diagnostics[0].id, "effect.missing_public");
    assert_eq!(
        TypeEnvironment::from_module(&module)
            .function("wrapper")
            .unwrap()
            .effects,
        ["stdio"],
        "{source}"
    );
    let instances = binding_call_instances(&module);
    let instances = instances
        .iter()
        .filter(|i| i.0 == "noisy")
        .collect::<Vec<_>>();
    assert_eq!(instances.len(), 1, "{source}");
    assert_eq!(instances[0].1.as_slice(), std::slice::from_ref(&expected));
    assert_eq!(instances[0].2, expected);
    // Declaring the same effect at the public boundary is sufficient.
    let (_, diagnostics) = analyze(&source.replace(
        "pub fn entry() -> ()",
        "pub fn entry() -> () effects [stdio]",
    ));
    assert!(diagnostics.is_empty(), "{source}\n{diagnostics:#?}");
}

// Checked facts hold inferred/alias instances; explicit direct calls are
// recorded by ExplicitCallTypes. Collect both representations before asserting.
fn binding_call_instances(
    module: &SurfaceModule,
) -> Vec<(String, crate::semantic_model::TypeArgs, Type)> {
    let checked = facts(module, "wrapper");
    let mut instances = checked
        .generic
        .values()
        .map(|i| (i.target_name.clone(), i.params.clone(), i.result.clone()))
        .collect::<Vec<_>>();
    let env = TypeEnvironment::from_module(module);
    let explicit = crate::call_resolution::generic::ExplicitCallTypes::new(
        module,
        &[env.function("noisy").unwrap().clone()],
        &env,
    );
    fn collect(
        expr: &Expr,
        explicit: &crate::call_resolution::generic::ExplicitCallTypes,
        instances: &mut Vec<(String, crate::semantic_model::TypeArgs, Type)>,
    ) {
        if let ExprKind::Call { callee, .. } = &expr.kind
            && let Some(i) = explicit.get(callee, None, None)
        {
            instances.push((i.target_name.clone(), i.params.clone(), i.result.clone()));
        }
        expr.for_each_child(&mut |child| collect(child, explicit, instances));
    }
    let wrapper = module
        .functions
        .iter()
        .find(|f| f.name.as_deref() == Some("wrapper"))
        .unwrap();
    for line in &wrapper.body {
        match &line.kind {
            BodyLineKind::Let { expr, .. } | BodyLineKind::Expr { expr } => {
                collect(expr, &explicit, &mut instances)
            }
            _ => panic!(),
        }
    }
    instances
}

#[test]
fn generic_local_scheme_aliases_keep_known_local_argument_effects() {
    for callee in ["noisy", "call", "noisy<Int>", "call<Int>"] {
        for (binding, result) in [
            ("let n = 42", "let result"),
            ("let n: Int = 42", "let result"),
            ("let n = 42", "let result: Int"),
        ] {
            assert_binding_instance(
                &format!(
                    "{NOISY}fn wrapper() -> ()\n let call = noisy\n {binding}\n {result} = {callee}(n)\n ()\nend\npub fn entry() -> ()\n wrapper()\nend\n"
                ),
                Type::int(),
            );
        }
    }
}

#[test]
fn generic_local_scheme_aliases_keep_stored_initializer_types_and_effects() {
    for (initializer, expected, binding, argument) in [
        ("[42]", Type::vec(Type::int()), "let n = value", "n"),
        (
            "{x: 42}",
            Type::Record(vec![("x".into(), Type::int())]),
            "let n = value",
            "n",
        ),
        (
            "begin\n let x = 42\n x\n end",
            Type::int(),
            "let n = value",
            "n",
        ),
        (
            "if true\n 42\n else\n 43\n end",
            Type::int(),
            "let n = value",
            "n",
        ),
        ("42 |> identity()", Type::int(), "let n = value", "n"),
        ("{x: 42}", Type::int(), "let {x: n} = value", "n"),
    ] {
        for callee in ["noisy", "call"] {
            assert_binding_instance(
                &format!(
                    "{IDENTITY}{NOISY}fn wrapper() -> ()\n let call = noisy\n let value = {initializer}\n {binding}\n let result = {callee}({argument})\n ()\nend\npub fn entry() -> ()\n wrapper()\nend\n"
                ),
                expected.clone(),
            );
        }
    }
}

#[test]
fn generic_local_scheme_aliases_keep_match_pattern_argument_effects() {
    for callee in ["noisy", "call", "noisy<Int>", "call<Int>"] {
        for arm in [
            format!("{callee}(n)"),
            format!("begin\n let result = {callee}(n)\n result\n end"),
        ] {
            assert_binding_instance(
                &format!(
                    "{NOISY}fn wrapper() -> Int\n let call = noisy\n match Some(42)\n Some(n) => {arm}\n None => 0\n end\nend\npub fn entry() -> ()\n let result = wrapper()\n ()\nend\n"
                ),
                Type::int(),
            );
        }
    }
}

#[test]
fn generic_local_scheme_aliases_restore_pattern_scopes_and_shadowing() {
    let source = format!(
        "{NOISY}fn n() -> String\n \"outer\"\nend\nfn wrapper() -> ()\n let call = noisy\n let matched = match Some(42)\n Some(n) => begin\n let _ = call(n)\n ()\n end\n None => begin\n let _ = noisy(n)\n ()\n end\n end\n let _ = call(n)\n ()\nend\n"
    );
    let (module, diagnostics) = analyze(&source);
    assert!(diagnostics.is_empty(), "{diagnostics:#?}");
    assert_eq!(
        TypeEnvironment::from_module(&module)
            .function("wrapper")
            .unwrap()
            .effects,
        ["stdio"]
    );
    let checked = facts(&module, "wrapper");
    let mut results = checked
        .generic
        .values()
        .map(|i| {
            assert_eq!(i.target_name, "noisy");
            assert_eq!(i.params.as_slice(), std::slice::from_ref(&i.result));
            i.result.render()
        })
        .collect::<Vec<_>>();
    results.sort();
    assert_eq!(results, ["Int", "fn() -> String", "fn() -> String"]);
}

#[test]
fn generic_local_scheme_aliases_binding_queries_have_bounded_work() {
    for mode in ["locals", "match", "match_region"] {
        let mut measurements = Vec::new();
        for count in [32, 64, 128] {
            let source = binding_query_workload(mode, count);
            let work = measure_binding_query_work(&source, mode, count);
            measurements.push(work);
        }
        for pair in measurements.windows(2) {
            assert!(pair[1] <= pair[0] * 3, "{mode}: {measurements:?}");
        }
    }
}

fn binding_query_workload(mode: &str, count: usize) -> SourceFile {
    let mut body = String::new();
    for index in 0..count {
        match mode {
            "locals" => body.push_str(&format!(" let value{index} = begin\n let item = [42]\n item\n end\n let saved{index} = value{index}\n let _ = call(saved{index})\n")),
            "match" => body.push_str(&format!(" let value{index} = input\n let _ = match value{index}\n Some(n) => call(n)\n None => 0\n end\n")),
            "match_region" => body.push_str(&format!(" let value{index} = input\n let _ = match value{index}\n Some(n) => begin\n let saved = n\n call(saved)\n end\n None => 0\n end\n")),
            _ => unreachable!(),
        }
    }
    SourceFile::new(
        "main.veln",
        format!("{NOISY}fn wrapper(input: Option<Int>) -> ()\n let call = noisy\n{body} ()\nend\n"),
    )
}

fn measure_binding_query_work(source: &SourceFile, mode: &str, count: usize) -> usize {
    let started = std::time::Instant::now();
    let parsed = parse(source);
    assert!(parsed.diagnostics.is_empty());
    let parse_time = started.elapsed();
    let started = std::time::Instant::now();
    let module = lower_surface_ast(&parsed.tree);
    let lower_time = started.elapsed();
    crate::aggregate_type_join::reset_work();
    let started = std::time::Instant::now();
    let (diagnostics, clones) =
        crate::semantic_model::measure_type_clone_nodes(|| analyze_surface_module(&module));
    assert!(diagnostics.is_empty(), "{diagnostics:#?}");
    let work = clones + crate::aggregate_type_join::take_work();
    eprintln!(
        "generic effect binding {mode} count={count}: parse={parse_time:?}, lower={lower_time:?}, analyze={:?}, work={work}",
        started.elapsed()
    );
    assert_eq!(
        TypeEnvironment::from_module(&module)
            .function("wrapper")
            .unwrap()
            .effects,
        ["stdio"]
    );
    work
}

#[test]
fn generic_local_scheme_aliases_pattern_parameters_keep_module_adt_owners() {
    let module = merged_modules_with_identities(vec![
        (
            "api",
            SourceFile::new(
                "api.veln",
                format!(
                    "{NOISY}type Wrapped<T>\n Wrapped(value: T)\nend\nfn wrapper(value: Wrapped<Int>) -> Int\n let call = noisy\n match value\n Wrapped(n) => call(n)\n end\nend\npub fn entry(value: Wrapped<Int>) -> Int\n wrapper(value)\nend\n"
                ),
            ),
        ),
        (
            "other",
            SourceFile::new(
                "other.veln",
                "type Wrapped<T>\n Wrapped(value: String)\nend\nfn noisy<T>(value: T) -> T\n value\nend\n",
            ),
        ),
    ]);
    let diagnostics = analyze_surface_module(&module);
    assert_eq!(diagnostics.len(), 1, "{diagnostics:#?}");
    assert_eq!(diagnostics[0].id, "effect.missing_public");
    let env = TypeEnvironment::from_module(&module);
    let wrapper = module
        .functions
        .iter()
        .find(|f| f.name.as_deref() == Some("wrapper"))
        .unwrap();
    assert_eq!(env.function_for(wrapper).unwrap().effects, ["stdio"]);
    let checked = facts(&module, "wrapper");
    let instance = checked.generic.values().next().unwrap();
    assert_eq!(instance.target_name, "api::noisy");
    assert_eq!(instance.params, [Type::int()]);
    assert_eq!(instance.result, Type::int());
}
