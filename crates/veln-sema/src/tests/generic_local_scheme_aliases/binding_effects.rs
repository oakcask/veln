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
    assert_eq!(
        instances[0].1.as_slice(),
        std::slice::from_ref(&instances[0].2),
        "{source}"
    );
    // Completion through a parameter may widen None to Option; both retain
    // the same ADT owner and fully concrete ordinary arguments.
    let result = match &instances[0].2 {
        Type::VariantRefinement {
            name,
            identity,
            args,
            ..
        } => Type::resolved_named(name.clone(), identity.clone(), args.to_vec()),
        result => result.clone(),
    };
    assert_eq!(result, expected, "{source}");
    // Declaring the same effect at the public boundary is sufficient.
    let (_, diagnostics) = analyze(&source.replace(
        "pub fn entry() -> ()",
        "pub fn entry() -> () effects [stdio]",
    ));
    assert!(diagnostics.is_empty(), "{source}\n{diagnostics:#?}");
}

// Checked facts hold inferred/alias instances; explicit direct calls are
// recorded by ExplicitCallTypes. Collect both representations before asserting.
pub(super) fn binding_call_instances(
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
fn generic_local_scheme_aliases_keep_completed_local_argument_effects() {
    for (initializer, expected, ty) in [
        ("let xs = []", Type::vec(Type::int()), "Vec<Int>"),
        (
            "let xs = {}",
            Type::dict(Type::string(), Type::int()),
            "Dict<String, Int>",
        ),
        (
            "let xs = None",
            Type::resolved_named("Option", "internal:compiler::Option", vec![Type::int()]),
            "Option<Int>",
        ),
        (
            "let make = empty\n let xs = make()",
            Type::vec(Type::int()),
            "Vec<Int>",
        ),
    ] {
        for completion in [
            format!("let fixed: {ty} = xs"),
            format!("let ys = xs\n let fixed: {ty} = ys"),
            "consume(xs)".to_string(),
            "let ys = xs\n consume(ys)".to_string(),
            format!("let ys = xs\n let zs = ys\n let fixed: {ty} = zs"),
            "begin\n let ys = xs\n consume(ys)\n ()\n end".to_string(),
            "consume(begin\n let ys = xs\n ys\n end)".to_string(),
        ] {
            for callee in [
                "noisy".to_string(),
                "call".to_string(),
                format!("call<{ty}>"),
            ] {
                assert_binding_instance(
                    &format!(
                        "{NOISY}fn empty<T>() -> Vec<T>\n []\nend\nfn consume(value: {ty}) -> ()\n ()\nend\nfn wrapper() -> ()\n let call = noisy\n {initializer}\n {completion}\n let result = {callee}(xs)\n ()\nend\npub fn entry() -> ()\n wrapper()\nend\n"
                    ),
                    expected.clone(),
                );
            }
        }
    }
}

#[test]
fn generic_local_scheme_aliases_complete_arguments_from_current_call_context() {
    for callee in ["noisy", "call", "noisy<Vec<Int>>", "call<Vec<Int>>"] {
        for binding in ["let xs = []", "let xs: Vec<Int> = []"] {
            assert_binding_instance(
                &format!(
                    "{NOISY}fn wrapper() -> ()\n let call = noisy\n {binding}\n let result: Vec<Int> = {callee}(xs)\n ()\nend\npub fn entry() -> ()\n wrapper()\nend\n"
                ),
                Type::vec(Type::int()),
            );
        }
    }
}

#[test]
fn generic_local_scheme_aliases_completion_keeps_failed_constraints_out_of_alias_groups() {
    for callee in ["rejected", "reject"] {
        for argument in ["ys", "begin\n let selected: Vec<String> = ys\n ys\n end"] {
            let source = format!(
                "fn marked<T>(items: Vec<Int>, value: T) -> T effects [stdio]\n value\nend\nfn rejected<T>(items: Vec<T>, value: T, flag: Bool) -> T effects [time]\n value\nend\nfn wrapper() -> ()\n let call = marked\n let reject = rejected\n let xs = []\n let ys = xs\n let bad = {callee}({argument}, \"wrong\", 42)\n let fixed: Vec<Int> = xs\n let result = call(ys, 42)\n ()\nend\npub fn entry() -> () effects [stdio]\n wrapper()\nend\n"
            );
            let (module, diagnostics) = analyze(&source);
            assert_eq!(diagnostics.len(), 1, "{source}\n{diagnostics:#?}");
            assert_eq!(diagnostics[0].id, "type.mismatch");
            assert_eq!(
                TypeEnvironment::from_module(&module)
                    .function("wrapper")
                    .unwrap()
                    .effects,
                ["stdio"]
            );
            let checked = facts(&module, "wrapper");
            assert_eq!(checked.generic.len(), 1);
            let instance = checked.generic.values().next().unwrap();
            assert_eq!(instance.target_name, "marked");
            assert_eq!(instance.params, [Type::vec(Type::int()), Type::int()]);
            assert_eq!(instance.result, Type::int());
        }
    }
}

#[test]
fn generic_local_scheme_aliases_completion_restores_lexical_groups() {
    let source = format!(
        "{NOISY}fn wrapper() -> ()\n let call = noisy\n begin\n let xs = []\n let ys = xs\n let fixed: Vec<String> = ys\n let result = call(xs)\n ()\n end\n begin\n let xs = []\n let ys = xs\n let fixed: Vec<Int> = ys\n let result = call(xs)\n ()\n end\n ()\nend\npub fn entry() -> () effects [stdio]\n wrapper()\nend\n"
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
    assert_eq!(checked.generic.len(), 2);
    for ty in [Type::int(), Type::string()] {
        assert!(
            checked
                .generic
                .values()
                .any(|instance| instance.target_name == "noisy"
                    && instance.params == [Type::vec(ty.clone())]
                    && instance.result == Type::vec(ty.clone()))
        );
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
    for mode in [
        "locals",
        "match",
        "match_region",
        "completion",
        "completion_alias",
        "completion_chain",
        "completion_nested",
        "same_call",
        "same_call_alias",
        "same_call_result",
        "dictionary_completion_alias",
        "dictionary_completion_chain",
        "dictionary_completion_nested",
    ] {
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
    let dictionary = mode.starts_with("dictionary_");
    let mode = mode.strip_prefix("dictionary_").unwrap_or(mode);
    let mut body = String::new();
    if mode == "completion_chain" {
        body.push_str(" let value = []\n let saved0 = value\n");
        for index in 1..count {
            body.push_str(&format!(" let saved{index} = saved{}\n", index - 1));
        }
        body.push_str(&format!(
            " let fixed: Vec<Int> = saved{}\n let _ = call(value)\n",
            count - 1
        ));
    } else if mode == "completion_nested" {
        body.push_str(" let value = []\n let saved = value\n");
        body.push_str(&" begin\n".repeat(count));
        body.push_str(" let fixed: Vec<Int> = saved\n ()\n");
        body.push_str(&" end\n ()\n".repeat(count));
        body.push_str(" let _ = call(value)\n");
    } else {
        for index in 0..count {
            body.push_str(&binding_query_statement(mode, index));
        }
    }
    if dictionary {
        body = body
            .replace("[]", "{}")
            .replace("Vec<Int>", "Dict<String, Int>");
    }
    let (declarations, aliases) = if mode.starts_with("same_call") {
        (
            "fn choose<T>(fixed: Vec<Int>, value: T) -> T effects [stdio]\n value\nend\nfn choose_pure<T>(fixed: Vec<Int>, value: T) -> T\n value\nend\n",
            " let pick = choose\n let pure_pick = choose_pure\n",
        )
    } else {
        ("", "")
    };
    SourceFile::new(
        "main.veln",
        format!(
            "{NOISY}{declarations}fn wrapper(input: Option<Int>) -> ()\n let call = noisy\n{aliases}{body} ()\nend\n"
        ),
    )
}

// Repeated local and match probes are independent of chain/nested-scope layout.
fn binding_query_statement(mode: &str, index: usize) -> String {
    match mode {
        "same_call" => {
            format!(" let value{index} = []\n let _ = pick(value{index}, value{index})\n")
        }
        "same_call_alias" => format!(
            " let value{index} = []\n let saved{index} = value{index}\n let _ = pick(value{index}, saved{index})\n"
        ),
        "same_call_result" => format!(
            " let value{index} = []\n let saved{index} = value{index}\n let result{index} = pure_pick(value{index}, saved{index})\n let _ = call(result{index})\n"
        ),
        "locals" => format!(
            " let value{index} = begin\n let item = [42]\n item\n end\n let saved{index} = value{index}\n let _ = call(saved{index})\n"
        ),
        "completion" => format!(
            " let value{index} = []\n let fixed{index}: Vec<Int> = value{index}\n let _ = call(value{index})\n"
        ),
        "completion_alias" => format!(
            " let value{index} = []\n let saved{index} = value{index}\n let fixed{index}: Vec<Int> = saved{index}\n let _ = call(value{index})\n"
        ),
        "match" => format!(
            " let value{index} = input\n let _ = match value{index}\n Some(n) => call(n)\n None => 0\n end\n"
        ),
        "match_region" => format!(
            " let value{index} = input\n let _ = match value{index}\n Some(n) => begin\n let saved = n\n call(saved)\n end\n None => 0\n end\n"
        ),
        _ => unreachable!(),
    }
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
