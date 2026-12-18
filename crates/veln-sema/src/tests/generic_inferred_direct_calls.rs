use super::*;
use crate::semantic_model::Type;
use crate::types::TypeEnvironment;

const IDENTITY: &str = "fn identity<T>(value: T) -> T\n value\nend\n";
const STATE: &str = "type State\n Ready\n Closed\nend\n";

fn analyze(text: &str) -> (SurfaceModule, Vec<Diagnostic>) {
    let parsed = parse(&SourceFile::new("main.veln", text));
    assert!(parsed.diagnostics.is_empty(), "{:#?}", parsed.diagnostics);
    let module = lower_surface_ast(&parsed.tree);
    let diagnostics = analyze_surface_module(&module);
    (module, diagnostics)
}

fn checked_types(text: &str, count: usize) -> Vec<Type> {
    let (module, diagnostics) = analyze(text);
    assert!(diagnostics.is_empty(), "{diagnostics:#?}");
    let lowered = lower_checked_surface_module(&module);
    assert!(lowered.diagnostics.is_empty(), "{:#?}", lowered.diagnostics);
    let core = lowered.core.unwrap();
    let caller_core = core.functions.iter().find(|f| f.name == "caller").unwrap();
    let caller = module
        .functions
        .iter()
        .find(|f| f.name.as_deref() == Some("caller"))
        .unwrap();
    let environment = TypeEnvironment::from_module(&module);
    let mut interner = crate::analysis::VariantDiagnosticInterner::default();
    let facts =
        crate::analysis::check_function_body_with_facts(caller, &environment, &mut interner);
    caller
        .body
        .iter()
        .zip(caller_core.body.iter())
        .take(count)
        .map(|(line, statement)| {
            let callee = let_call_callee(line);
            let ty = if let Some(instance) = facts.checked_call_types.generic.get(&callee.node_id) {
                instance.result.as_type().clone()
            } else {
                crate::call_resolution::generic::type_signature(callee, caller, &environment)
                    .unwrap()
                    .return_type
            };
            assert_lowered_type(statement, &ty);
            ty
        })
        .collect()
}

fn assert_lowered_type(statement: &veln_core::CoreStmt, ty: &Type) {
    let CoreStmtKind::Let { expr, .. } = &statement.kind else {
        panic!("{statement:?}")
    };
    assert_eq!(expr.ty, crate::type_lowering::core_type(ty));
}

fn let_call_callee(line: &veln_ast::BodyLine) -> &veln_ast::Expr {
    let veln_ast::BodyLineKind::Let { expr, .. } = &line.kind else {
        panic!("{line:?}")
    };
    let veln_ast::ExprKind::Call { callee, .. } = &expr.kind else {
        panic!("{expr:?}")
    };
    callee
}

#[test]
fn inferred_instances_are_independent_and_lower_with_rigid_declaration_unchanged() {
    for calls in [
        " let a = identity(42)\n let b = identity(\"hello\")\n",
        " let b = identity(\"hello\")\n let a = identity(42)\n",
    ] {
        let text = format!(
            "{IDENTITY}fn caller() -> ()\n{calls} let explicit = identity<Int>(43)\n ()\nend\n"
        );
        let types = checked_types(&text, 3);
        assert_eq!(types[2], Type::int());
        let expected = if calls.starts_with(" let a") {
            [Type::int(), Type::string()]
        } else {
            [Type::string(), Type::int()]
        };
        assert_eq!(&types[..2], &expected);
        let (module, _) = analyze(&text);
        let env = TypeEnvironment::from_module(&module);
        let signature = env.function("identity").unwrap();
        assert_eq!(signature.params[0], signature.return_type);
        assert!(
            matches!(&signature.return_type, Type::Named { identity, .. } if identity.as_ref() == signature.type_parameters[0].identity)
        );
    }
}

#[test]
fn inferred_constraints_cross_records_adts_callbacks_and_result_context() {
    checked_types(
        concat!(
            "type Boxed<T>\n Boxed(value: T)\nend\n",
            "fn wrap<T>(value: T) -> Option<T>\n Some(value)\nend\n",
            "fn empty<T>() -> Vec<T>\n []\nend\n",
            "fn record<T>(value: {item: T}) -> {item: T}\n value\nend\n",
            "fn nested<T>(value: Boxed<Option<Vec<T>>>) -> Boxed<Option<Vec<T>>>\n value\nend\n",
            "fn callback<T>(value: fn(T) -> T) -> fn(T) -> T\n value\nend\n",
            "fn increment(value: Int) -> Int\n value + 1\nend\n",
            "fn caller() -> ()\n",
            " let a: Option<Int> = wrap(42)\n",
            " let b: Vec<Int> = empty()\n",
            " let c = record({item: \"ok\"})\n",
            " let d = nested(Boxed(Some([42])))\n",
            " let e = callback(increment)\n",
            " ()\nend\n",
        ),
        5,
    );
}

#[test]
fn singleton_context_projection_and_complete_bounded_joins_are_order_independent() {
    for args in ["Ready, Closed", "Closed, Ready"] {
        let types = checked_types(
            &format!(
                "{STATE}{IDENTITY}\
            fn choose<T>(a: T, b: T) -> T\n a\nend\n\
            fn caller() -> ()\n let singleton = identity(Ready)\n let base: State = identity(Ready)\n let joined = choose({args})\n ()\nend\n"
            ),
            3,
        );
        assert!(types[0].render().contains("Ready"), "{types:?}");
        assert_eq!(types[1].render(), "State");
        assert_eq!(types[2].render(), "State");
    }
    for args in ["{x: 1}, {x: 2, y: \"ok\"}", "{x: 2, y: \"ok\"}, {x: 1}"] {
        let types = checked_types(
            &format!(
                "fn choose<T>(a: T, b: T) -> T\n a\nend\nfn caller() -> ()\n let r = choose({args})\n ()\nend\n"
            ),
            1,
        );
        assert_eq!(types[0], Type::Record(vec![("x".into(), Type::int())]));
    }
}

#[test]
fn callback_polarities_select_lower_join_upper_meet_and_double_reversal() {
    let text = format!(
        "{STATE}\
        fn choose<T>(value: T, consume: fn(T) -> ()) -> T\n value\nend\n\
        fn upper<T>(a: fn(T) -> (), b: fn(T) -> ()) -> Vec<T>\n []\nend\n\
        fn twice<T>(f: fn(fn(T) -> ()) -> ()) -> Vec<T>\n []\nend\n\
        fn state(value: State) -> ()\n ()\nend\n\
        fn ready(value: State::Ready) -> ()\n ()\nend\n\
        fn higher(value: fn(State::Ready) -> ()) -> ()\n ()\nend\n\
        fn caller() -> ()\n let lower = choose(Ready, state)\n let meet = upper(state, ready)\n let reverse = upper(ready, state)\n let double = twice(higher)\n ()\nend\n"
    );
    let types = checked_types(&text, 4);
    assert_eq!(types[0].render(), "State::Ready");
    for ty in &types[1..] {
        assert_eq!(ty.render(), "Vec<State::Ready>");
    }
}

#[test]
fn nested_calls_wait_for_independent_argument_facts_in_either_order() {
    for (params, args) in [
        ("values: Vec<T>, value: T", "empty(), 42"),
        ("value: T, values: Vec<T>", "42, empty()"),
    ] {
        checked_types(
            &format!(
                "fn empty<T>() -> Vec<T>\n []\nend\n\
            fn use_values<T>({params}) -> Vec<T>\n values\nend\n\
            fn caller() -> ()\n let resolved = use_values({args})\n ()\nend\n"
            ),
            1,
        );
    }
}

#[test]
fn unresolved_local_instances_and_immediate_calls_have_distinct_boundaries() {
    let (_, diagnostics) = analyze(
        "fn empty<T>() -> Vec<T>\n []\nend\nfn unused<T>() -> ()\n ()\nend\nfn caller() -> ()\n let xs = empty()\n unused()\n ()\nend\n",
    );
    let ambiguous = diagnostics
        .iter()
        .filter(|d| d.id == "type.generic_ambiguity")
        .collect::<Vec<_>>();
    assert_eq!(ambiguous.len(), 1, "{diagnostics:#?}");
    assert_eq!(ambiguous[0].span.as_ref().unwrap().start.line, 9);
    let incomplete = diagnostics
        .iter()
        .find(|d| d.id == "type.local_inference_incomplete")
        .unwrap();
    assert_eq!(incomplete.span.as_ref().unwrap().start.line, 8);
    assert!(ambiguous.iter().all(|d| d.related.len() >= 2));
}

#[test]
fn inferred_conflicts_reject_invariants_outer_shapes_and_incompatible_bounds() {
    let text = format!(
        "{STATE}{IDENTITY}\
        type Cell<T>\n Cell(read: fn() -> T, write: fn(T) -> ())\nend\n\
        type Other<T>\n Other(value: T)\nend\n\
        fn same<T>(a: T, b: T) -> T\n a\nend\n\
        fn invariant_call<T>(a: Cell<T>, b: Cell<T>) -> ()\n ()\nend\n\
        fn shape<T>(a: Option<T>, b: T) -> T\n b\nend\n\
        fn choose<T>(a: T, f: fn(T) -> ()) -> T\n a\nend\n\
        fn ready(value: State::Ready) -> ()\n ()\nend\n\
        fn caller(a: Cell<State::Ready>, b: Cell<State::Closed>, value: State) -> ()\n\
         let bad_pair = same(1, \"wrong\")\n invariant_call(a, b)\n let bad_shape = shape(Other(1), 1)\n let bad_bound = choose(value, ready)\n\
         let conflict: String = identity(42)\n let good: Bool = identity(true)\n ()\nend\n"
    );
    let (_, diagnostics) = analyze(&text);
    let mismatches = diagnostics
        .iter()
        .filter(|d| d.id == "type.mismatch")
        .collect::<Vec<_>>();
    assert_eq!(mismatches.len(), 5, "{diagnostics:#?}");
    assert_eq!(diagnostics.len(), 5, "{diagnostics:#?}");
    assert!(mismatches.iter().all(|d| !d.related.is_empty()));
}

#[test]
fn rejected_instance_preserves_incomplete_enclosing_local_and_independent_diagnostics() {
    let (_, diagnostics) = analyze(concat!(
        "fn use_values<T>(a: Vec<T>, b: T, bad: Bool) -> T\n b\nend\n",
        "fn caller() -> ()\n let xs = []\n",
        " let failed = use_values(xs, 1, \"bad\")\n",
        " let good: Vec<String> = xs\n",
        " let other = use_values([], \"ok\", true)\n ()\nend\n",
    ));
    assert_eq!(diagnostics.len(), 1, "{diagnostics:#?}");
    assert_eq!(diagnostics[0].id, "type.mismatch");
    assert_eq!(diagnostics[0].span.as_ref().unwrap().start.line, 6);
}

#[test]
fn inferred_recursion_keeps_the_group_rigid() {
    let (_, diagnostics) = analyze(&format!(
        "{IDENTITY}\
        fn helper<T>(value: T) -> T\n identity(value)\nend\n\
        fn same<T>(value: T) -> T\n same(value)\nend\n\
        fn growing<T>(value: T) -> ()\n growing([value])\nend\n\
        fn left<T>(value: T) -> ()\n right([value])\nend\n\
        fn right<U>(value: U) -> ()\n left(value)\nend\n"
    ));
    assert_eq!(diagnostics.len(), 2, "{diagnostics:#?}");
    assert!(
        diagnostics
            .iter()
            .all(|d| d.id == "type.polymorphic_recursion")
    );
}

#[test]
fn incomplete_prefix_bounds_are_kept_until_all_contributions_arrive() {
    for args in [
        "{x: 1}, {y: true}, {}",
        "{}, {x: 1}, {y: true}",
        "{y: true}, {}, {x: 1}",
    ] {
        let types = checked_types(
            &format!(
                "fn choose<T>(a: T, b: T, c: T) -> T\n a\nend\nfn caller() -> ()\n let r = choose({args})\n ()\nend\n"
            ),
            1,
        );
        assert_eq!(types[0], Type::Record(vec![]));
    }
}

#[test]
fn private_results_and_concrete_effects_keep_inferred_instances() {
    let (module, diagnostics) = analyze(&format!(
        "{IDENTITY}\
        fn echo<T>(value: T) -> T effects [stdio]\n stdio::println(\"body\")\n value\nend\n\
        fn private_number()\n identity(42)\nend\n\
        fn private_text()\n echo(\"hello\")\nend\n\
        fn empty<T>() -> Vec<T> effects [stdio]\n stdio::println(\"empty\")\n []\nend\n\
        fn contextual() -> Vec<Int>\n empty()\nend\n\
        pub fn caller() -> () effects [stdio]\n let a: Int = private_number()\n let b: String = private_text()\n let c: Vec<Int> = contextual()\n ()\nend\n"
    ));
    assert!(diagnostics.is_empty(), "{diagnostics:#?}");
    let env = TypeEnvironment::from_module(&module);
    assert_eq!(
        env.function("private_number").unwrap().return_type,
        Type::int()
    );
    assert_eq!(
        env.function("private_text").unwrap().return_type,
        Type::string()
    );
    assert_eq!(env.function("private_text").unwrap().effects, ["stdio"]);
    assert_eq!(env.function("contextual").unwrap().effects, ["stdio"]);
}

#[test]
fn independent_errors_survive_conflicting_bounds_and_unconstrained_binders() {
    let (_, diagnostics) = analyze(
        "fn same<T>(a: T, b: T, fixed: Bool) -> T\n a\nend\nfn caller() -> ()\n let bad = same(1, \"wrong\", 7)\n let good = same(true, false, true)\n ()\nend\n",
    );
    assert_eq!(diagnostics.len(), 2, "{diagnostics:#?}");
    assert!(diagnostics.iter().all(|d| d.id == "type.mismatch"));
    let spans = diagnostics
        .iter()
        .map(|d| d.span.as_ref().unwrap().start.column)
        .collect::<Vec<_>>();
    assert!(spans.contains(&20) && spans.contains(&29), "{spans:?}");
}

#[test]
fn result_projection_rejects_repeated_conflicts_and_no_outer_bound_is_invented() {
    let (_, diagnostics) = analyze(
        "fn both<T>(value: T) -> {a: T, b: T}\n {a: value, b: value}\nend\nfn caller() -> ()\n let bad: {a: Int, b: String} = both(42)\n let good: {a: Bool, b: Bool} = both(true)\n ()\nend\n",
    );
    assert_eq!(diagnostics.len(), 1, "{diagnostics:#?}");
    assert_eq!(diagnostics[0].id, "type.mismatch");
}

#[test]
fn failed_bound_reports_the_conflicting_contribution_not_an_unrelated_last_argument() {
    let (_, diagnostics) = analyze(
        "fn choose<T>(a: T, b: T, c: T, fixed: Bool) -> T\n a\nend\nfn caller() -> ()\n let bad = choose(1, \"wrong\", 1, true)\n ()\nend\n",
    );
    assert_eq!(diagnostics.len(), 1, "{diagnostics:#?}");
    assert_eq!(diagnostics[0].message, "expected `Int`, but found `String`");
    assert_eq!(diagnostics[0].span.as_ref().unwrap().start.column, 22);
}

#[test]
fn irrelevant_positions_can_wait_for_local_completion_but_do_not_default() {
    let (_, diagnostics) = analyze(concat!(
        "type Phantom<T>\n Phantom\nend\n",
        "fn phantom<T>(value: Phantom<T>) -> Phantom<T>\n value\nend\n",
        "fn caller(value: Phantom<Int>) -> ()\n",
        " let unresolved = phantom(value)\n",
        " let contextual: Phantom<Int> = phantom(value)\n",
        " let explicit = phantom<Int>(value)\n ()\nend\n",
    ));
    assert_eq!(diagnostics.len(), 1, "{diagnostics:#?}");
    assert_eq!(diagnostics[0].id, "type.local_inference_incomplete");
}

mod imports;

#[test]
fn inferred_argument_count_rejection_does_not_complete_an_outer_local() {
    let (module, diagnostics) = analyze(concat!(
        "fn first<T>(values: Vec<T>, value: T) -> T\n value\nend\n",
        "fn caller() -> ()\n let xs = []\n let bad = first(xs, 1, 2)\n let good: Vec<String> = xs\n ()\nend\n",
    ));
    assert_eq!(diagnostics.len(), 1, "{diagnostics:#?}");
    assert_eq!(diagnostics[0].id, "core.call_arity_mismatch");
    let lowered = lower_checked_surface_module(&module);
    assert!(
        lowered
            .diagnostics
            .iter()
            .any(|d| d.id == "core.call_arity_mismatch"),
        "{:#?}",
        lowered.diagnostics
    );
}

#[test]
fn inferred_repeated_constraint_work_scales_with_complete_contributions() {
    let measurements = [32, 64, 128].map(|count| {
        let parameters = (0..count).map(|i| format!("value{i}: T")).collect::<Vec<_>>().join(", ");
        let args = vec!["{x: 1, y: true}"; count].join(", ");
        let source = SourceFile::new("main.veln", format!("fn choose<T>({parameters}) -> T\n value0\nend\nfn caller() -> ()\n let r = choose({args})\n ()\nend\n"));
        let parsed = parse(&source);
        assert!(parsed.diagnostics.is_empty());
        let module = lower_surface_ast(&parsed.tree);
        crate::aggregate_type_join::reset_work();
        crate::aggregate_type_join::reset_bounded_frames();
        let started = std::time::Instant::now();
        let (diagnostics, clones) = crate::semantic_model::measure_type_clone_nodes(|| analyze_surface_module(&module));
        assert!(diagnostics.is_empty(), "{diagnostics:#?}");
        let work = clones + crate::aggregate_type_join::take_work() + crate::aggregate_type_join::take_bounded_frames();
        eprintln!("inferred generic contributions={count}: analyze={:?}, work={work}, cloned_nodes={clones}", started.elapsed());
        work
    });
    for pair in measurements.windows(2) {
        assert!(pair[1] <= pair[0] * 3, "{measurements:?}");
    }
}

#[test]
fn rejected_inferred_calls_do_not_publish_the_declarations_concrete_effects() {
    let (_, diagnostics) = analyze(concat!(
        "fn same<T>(a: T, b: T) -> T effects [stdio]\n stdio::println(\"body\")\n a\nend\n",
        "fn private_bad() -> ()\n let bad = same(1, \"wrong\")\n ()\nend\n",
        "pub fn caller() -> ()\n private_bad()\nend\n",
    ));
    assert_eq!(diagnostics.len(), 1, "{diagnostics:#?}");
    assert_eq!(diagnostics[0].id, "type.mismatch");
}

#[test]
fn unrelated_upper_bounds_are_ambiguous_and_wrong_outer_shapes_do_not_infer_a_payload() {
    let (_, diagnostics) = analyze(concat!(
        "type Other<T>\n Other(value: T)\nend\n",
        "fn upper<T>(a: fn(T) -> (), b: fn(T) -> ()) -> Vec<T>\n []\nend\n",
        "fn option<T>(value: Option<T>) -> T\n match value\n Some(x) => x\n None => option(value)\nend\nend\n",
        "fn ints(x: Int) -> ()\n ()\nend\nfn strings(x: String) -> ()\n ()\nend\n",
        "fn caller() -> ()\n let a = upper(ints, strings)\n let b = option(Other(1))\n ()\nend\n",
    ));
    assert_eq!(diagnostics.len(), 2, "{diagnostics:#?}");
    assert_eq!(diagnostics[0].id, "type.mismatch");
    assert_eq!(diagnostics[1].id, "type.local_inference_incomplete");
}

#[test]
fn partial_parameter_context_and_independent_sibling_fields_complete_one_instance() {
    checked_types(
        concat!(
            "type Pair<A, B>\n Pair(left: A, right: B)\nend\n",
            "fn empty<T>() -> Vec<T>\n []\nend\n",
            "fn record<T, U>(value: {items: Vec<T>, label: U}) -> Vec<T>\n value.items\nend\n",
            "fn pair<T, U>(value: Pair<Vec<T>, U>) -> Vec<T>\n match value\n Pair(left, right) => left\nend\nend\n",
            "fn caller() -> ()\n let a: Vec<Int> = record({items: empty(), label: \"ok\"})\n let b: Vec<Int> = pair(Pair(empty(), \"ok\"))\n ()\nend\n",
        ),
        2,
    );
}

#[test]
fn partial_context_reaches_collection_members_without_erasing_sibling_constraints() {
    checked_types(
        concat!(
            "fn empty<T>() -> Vec<T>\n []\nend\n",
            "fn many<T, U>(values: Vec<{items: Vec<T>, label: U}>) -> Vec<T>\n empty()\nend\n",
            "fn caller() -> ()\n let a: Vec<Int> = many([{items: empty(), label: \"ok\"}])\n ()\nend\n",
        ),
        1,
    );
}

mod deferred_consumers;

mod numeric_context;

mod composite_completion;

mod pending_local;

mod probe_admission;

mod refused_record_argument;
