use super::*;

const EMPTY: &str = "fn empty<T>() -> Vec<T>\n []\nend\n";

#[test]
fn later_contexts_complete_independent_monomorphic_instances_and_aliases() {
    for context in [
        "let fixed: Vec<Int> = alias",
        "takes(alias)",
        "let inferred = infer(alias, 1)",
        "let record: {items: Vec<Int>} = {items: alias}",
        "let values: Vec<Vec<Int>> = [alias]",
        "let value: Option<Vec<Int>> = Some(alias)",
        "let value: Vec<Int> = if true\n alias\nelse\n [1]\nend",
        "let value: Vec<Int> = match true\n true => alias\n false => [1]\nend",
    ] {
        let text = format!(
            "{EMPTY}fn takes(value: Vec<Int>) -> ()\n ()\nend\nfn infer<T>(items: Vec<T>, value: T) -> T\n value\nend\nfn caller() -> ()\n let xs = empty()\n let other = empty()\n let alias = xs\n {context}\n let original: Vec<Int> = xs\n let text: Vec<String> = other\n ()\nend\n"
        );
        assert_eq!(
            checked_types(&text, 2),
            [Type::vec(Type::int()), Type::vec(Type::string())]
        );
    }
    checked_types(
        &format!("{EMPTY}fn caller() -> Vec<Int>\n let xs = empty()\n xs\nend\n"),
        1,
    );
    let (_, diagnostics) = analyze(&format!(
        "{EMPTY}fn caller() -> ()\n let xs = empty()\n let alias = xs\n let first: Vec<Int> = alias\n let bad: Vec<String> = xs\n ()\nend\n"
    ));
    assert_eq!(diagnostics.len(), 1, "{diagnostics:#?}");
    assert_eq!(diagnostics[0].id, "type.mismatch");
}

#[test]
fn unresolved_binding_reports_initializer_and_only_unresolved_binders_without_checked_facts() {
    let (module, diagnostics) = analyze(
        "fn pair<T, U>(value: T) -> {value: T, items: Vec<U>}\n {value: value, items: []}\nend\nfn caller() -> ()\n let pending = pair(42)\n ()\nend\n",
    );
    assert_eq!(diagnostics.len(), 1, "{diagnostics:#?}");
    let diagnostic = &diagnostics[0];
    assert_eq!(diagnostic.id, "type.local_inference_incomplete");
    assert_eq!(diagnostic.span.as_ref().unwrap().start.line, 5);
    assert_eq!(diagnostic.span.as_ref().unwrap().start.column, 6);
    let rendered = format!("{:?}", diagnostic.related);
    assert!(
        rendered.contains("generic_initializer") && rendered.contains("parameter `U`"),
        "{rendered}"
    );
    assert!(!rendered.contains("parameter `T`"));
    let facts = facts(&module);
    assert!(facts.generic.is_empty());
}

pub(super) fn facts(module: &SurfaceModule) -> crate::semantic_model::FunctionCallTypes {
    let environment = TypeEnvironment::from_module(module);
    let caller = module
        .functions
        .iter()
        .find(|f| f.name.as_deref() == Some("caller"))
        .unwrap();
    crate::analysis::check_function_body_with_facts(caller, &environment, &mut Default::default())
        .checked_call_types
}

#[test]
fn non_result_binders_standalone_and_nested_ambiguities_are_not_deferred() {
    for statement in [
        "let missing = unused()",
        "empty()",
        "let nested = identity(empty())",
        "let ignored = pair(empty())",
    ] {
        let (module, diagnostics) = analyze(&format!(
            "{EMPTY}{IDENTITY}fn unused<T>() -> ()\n ()\nend\nfn pair<T>(items: Vec<T>) -> Vec<T>\n items\nend\nfn caller() -> ()\n {statement}\n ()\nend\n"
        ));
        assert_eq!(diagnostics.len(), 1, "{statement}: {diagnostics:#?}");
        assert_eq!(diagnostics[0].id, "type.generic_ambiguity");
        assert!(facts(&module).generic.is_empty());
    }
}

#[test]
fn retained_upper_bounds_reject_a_context_then_accept_an_explicit_common_subtype() {
    for args in ["left, right", "right, left"] {
        let (module, diagnostics) = analyze(&format!(
            "fn upper<T>(a: fn(T) -> (), b: fn(T) -> ()) -> Vec<T>\n []\nend\nfn left(x: {{left: Int}}) -> ()\n ()\nend\nfn right(x: {{right: String}}) -> ()\n ()\nend\nfn caller() -> ()\n let pending = upper({args})\n let alias = pending\n let bad: Vec<{{left: Int}}> = alias\n let good: Vec<{{left: Int, right: String}}> = pending\n let both: Vec<{{left: Int, right: String}}> = alias\n ()\nend\n"
        ));
        assert_eq!(diagnostics.len(), 1, "{diagnostics:#?}");
        assert_eq!(diagnostics[0].id, "type.mismatch");
        assert_eq!(diagnostics[0].span.as_ref().unwrap().start.line, 13);
        let facts = facts(&module);
        assert_eq!(facts.generic.len(), 1);
        let instance = facts.generic.values().next().unwrap();
        assert_eq!(instance.result.render(), "Vec<{left: Int, right: String}>");
        assert!(
            instance
                .params
                .iter()
                .all(|p| p.render().contains("{left: Int, right: String}"))
        );
    }
}

#[test]
fn independent_argument_shape_errors_reject_initializer_instead_of_becoming_pending() {
    let (module, diagnostics) = analyze(
        "fn make<T>(fixed: Bool) -> Vec<T>\n []\nend\nfn caller() -> ()\n let bad = make(1)\n ()\nend\n",
    );
    assert_eq!(diagnostics.len(), 1, "{diagnostics:#?}");
    assert_eq!(diagnostics[0].id, "type.mismatch");
    assert!(facts(&module).generic.is_empty());
}

#[test]
fn completed_initializers_keep_core_and_typed_ir_signatures() {
    let (module, diagnostics) = analyze(&format!(
        "{EMPTY}fn caller() -> ()\n let pending = empty()\n let result: Vec<Int> = pending\n ()\nend\n"
    ));
    assert!(diagnostics.is_empty(), "{diagnostics:#?}");
    let lowered = lower_checked_surface_module(&module);
    assert!(lowered.diagnostics.is_empty(), "{:#?}", lowered.diagnostics);
    let core = lowered.core.unwrap();
    let ir = lowered.ir.unwrap();
    let checked = core.functions.iter().find(|f| f.name == "caller").unwrap();
    let typed = ir.functions.iter().find(|f| f.name == "caller").unwrap();
    let CoreStmtKind::Let { expr, .. } = &checked.body[0].kind else {
        panic!()
    };
    let veln_ir::IrStmtKind::Let { value, .. } = &typed.body[0].kind else {
        panic!()
    };
    assert_eq!(
        expr.ty,
        crate::type_lowering::core_type(&Type::vec(Type::int()))
    );
    assert_eq!(expr.ty, value.ty);
}

#[test]
fn pending_initializers_keep_declared_argument_and_returned_callback_effects() {
    let source = "fn hint() -> Bool effects [stdio]\n true\nend\nfn action() -> () effects [fs]\n ()\nend\nfn make<T>(fixed: Bool) -> {items: Vec<T>, action: fn() -> () effects [fs]} effects [concurrency]\n {items: [], action: action}\nend\nfn private() -> ()\n let pending = make(hint())\n let fixed: {items: Vec<Int>, action: fn() -> () effects [fs]} = pending\n let callback = fixed.action\n callback()\nend\npub fn caller() -> ()\n private()\nend\n";
    let (_, diagnostics) = analyze(source);
    let missing = diagnostics
        .iter()
        .filter(|d| d.id == "effect.missing_public")
        .collect::<Vec<_>>();
    assert!(!missing.is_empty(), "{diagnostics:#?}");
    let rendered = format!("{missing:#?}");
    for effect in ["stdio", "fs", "concurrency"] {
        assert!(rendered.contains(effect), "missing {effect}: {rendered}");
    }
    let (_, diagnostics) = analyze(&source.replace(
        "pub fn caller() -> ()",
        "pub fn caller() -> () effects [stdio, fs, concurrency]",
    ));
    assert!(diagnostics.is_empty(), "{diagnostics:#?}");
}

#[test]
fn completing_a_partial_result_preserves_already_known_monomorphic_fields() {
    let text = format!(
        "{STATE}fn make<T, U>(value: T) -> {{value: T, items: Vec<U>}}\n {{value: value, items: []}}\nend\nfn caller() -> ()\n let pending = make(Ready)\n let alias = pending\n let fixed: {{value: State, items: Vec<Int>}} = alias\n let narrow: {{value: State::Ready, items: Vec<Int>}} = pending\n ()\nend\n"
    );
    let types = checked_types(&text, 1);
    assert_eq!(types[0].render(), "{value: State::Ready, items: Vec<Int>}");
}

#[test]
fn pending_local_analysis_work_scales_with_independent_instances_and_aliases() {
    let measurements = [32, 64, 128].map(|count| {
        let mut body = String::new();
        for index in 0..count {
            body.push_str(&format!(" let pending{index} = empty()\n let alias{index} = pending{index}\n let fixed{index}: Vec<Int> = alias{index}\n"));
        }
        let parsed = parse(&SourceFile::new("main.veln", format!("{EMPTY}fn caller() -> ()\n{body} ()\nend\n")));
        assert!(parsed.diagnostics.is_empty());
        let module = lower_surface_ast(&parsed.tree);
        crate::aggregate_type_join::reset_work();
        let started = std::time::Instant::now();
        let (diagnostics, clones) = crate::semantic_model::measure_type_clone_nodes(|| analyze_surface_module(&module));
        assert!(diagnostics.is_empty(), "{diagnostics:#?}");
        let work = clones + crate::aggregate_type_join::take_work();
        eprintln!("pending generic instances={count}: analyze={:?}, work={work}, cloned_nodes={clones}", started.elapsed());
        work
    });
    for pair in measurements.windows(2) {
        assert!(pair[1] <= pair[0] * 3, "{measurements:?}");
    }
}

#[test]
fn failed_fixed_result_shape_is_reported_once_and_does_not_complete_the_instance() {
    let (module, diagnostics) = analyze(
        "fn make<T>() -> {items: Vec<T>, fixed: Bool}\n {items: [], fixed: true}\nend\nfn caller() -> ()\n let pending = make()\n let bad: {items: Vec<Int>, fixed: Int} = pending\n let good: {items: Vec<String>, fixed: Bool} = pending\n ()\nend\n",
    );
    assert_eq!(diagnostics.len(), 1, "{diagnostics:#?}");
    assert_eq!(diagnostics[0].id, "type.mismatch");
    let facts = facts(&module);
    assert_eq!(facts.generic.len(), 1);
    assert_eq!(
        facts.generic.values().next().unwrap().result.render(),
        "{items: Vec<String>, fixed: Bool}"
    );
}

#[test]
fn nested_local_holes_complete_through_aliases_in_private_and_checked_results() {
    for (initializer, annotation, expected) in [
        (
            "{items: []}",
            "{items: Vec<Int>}",
            Type::Record(vec![("items".into(), Type::vec(Type::int()))]),
        ),
        (
            "Some([])",
            "Option<Vec<Int>>",
            Type::resolved_variant_refinement(
                "Option",
                Type::COMPILER_OPTION_IDENTITY,
                vec![Type::vec(Type::int())],
                vec!["Some".into()],
            ),
        ),
        ("[[]]", "Vec<Vec<Int>>", Type::vec(Type::vec(Type::int()))),
    ] {
        let source = format!(
            "fn build()\n let pending = {initializer}\n let alias = pending\n let fixed: {annotation} = alias\n pending\nend\nfn caller() -> {annotation}\n let value = build()\n value\nend\n"
        );
        let (module, diagnostics) = analyze(&source);
        assert!(diagnostics.is_empty(), "{source}\n{diagnostics:#?}");
        let environment = TypeEnvironment::from_module(&module);
        assert_eq!(environment.function("build").unwrap().return_type, expected);
        let lowered = lower_checked_surface_module(&module);
        assert!(lowered.diagnostics.is_empty(), "{:#?}", lowered.diagnostics);
        let core = lowered.core.unwrap();
        let caller = core
            .functions
            .iter()
            .find(|function| function.name == "caller")
            .unwrap();
        assert_lowered_type(&caller.body[0], &expected);

        let unresolved = source.replace(&format!(" let fixed: {annotation} = alias\n"), "");
        let (_, diagnostics) = analyze(&unresolved);
        assert!(
            diagnostics
                .iter()
                .any(|diagnostic| diagnostic.id == "type.local_inference_incomplete"),
            "{unresolved}\n{diagnostics:#?}"
        );
    }
}
