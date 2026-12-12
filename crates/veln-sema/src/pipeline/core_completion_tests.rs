use super::*;
use veln_source::SourceFile;

#[test]
fn incomplete_core_refuses_ir_with_the_original_type_span() {
    let source = SourceFile::new("main.veln", "fn main(value: Int) -> Int\n value\nend\n");
    let parsed = veln_syntax::parse(&source);
    let module = veln_ast::lower_surface_ast(&parsed.tree);
    let lowered = crate::lower_checked_surface_module(&module);
    assert!(lowered.diagnostics.is_empty(), "{:#?}", lowered.diagnostics);
    let core = lowered.core.unwrap();
    let mut diagnostics = Vec::new();
    assert!(complete_core_for_ir(&core, &mut diagnostics).is_some());
    let mut parts = core.into_parts();
    let parameter = &mut parts.functions[0].params[0];
    let span = parameter.span.clone();
    parameter.ty = veln_core::CoreType::vec(veln_core::CoreType::Unknown);
    let core = veln_core::CheckedProgram::new(parts);
    assert!(complete_core_for_ir(&core, &mut diagnostics).is_none());
    assert_eq!(diagnostics.len(), 1);
    assert_eq!(diagnostics[0].id, "core.type_incomplete");
    assert_eq!(diagnostics[0].span.as_ref(), Some(&span));
    assert_eq!(
        diagnostics[0].message,
        "type is unresolved at the checked-core boundary"
    );
    assert!(
        diagnostics[0].related[0]
            .to_json()
            .contains("before IR lowering")
    );
}

#[test]
fn equality_retains_owner_matched_empty_constructor_contexts() {
    for (annotation, expected, empty) in [
        (
            "Option<String>",
            veln_core::CoreType::option(veln_core::CoreType::string()),
            "None",
        ),
        (
            "Option<Float>",
            veln_core::CoreType::option(veln_core::CoreType::float()),
            "None",
        ),
        (
            "List<Int>",
            veln_core::CoreType::named("List", vec![veln_core::CoreType::int()]),
            "Nil",
        ),
        (
            "Chain<String>",
            veln_core::CoreType::named("Chain", vec![veln_core::CoreType::string()]),
            "Stop",
        ),
    ] {
        for comparison in [format!("value == {empty}"), format!("{empty} != value")] {
            let source = SourceFile::new(
                "main.veln",
                format!(
                    "type Chain<A>\n Stop\n Link(head: A, tail: Chain<A>)\nend\nfn main(value: {annotation}) -> Bool\n {comparison}\nend\n"
                ),
            );
            let parsed = veln_syntax::parse(&source);
            assert!(parsed.diagnostics.is_empty());
            let lowered =
                crate::lower_checked_surface_module(&veln_ast::lower_surface_ast(&parsed.tree));
            assert!(
                lowered.diagnostics.is_empty(),
                "{comparison}: {:#?}",
                lowered.diagnostics
            );
            let core = lowered.core.unwrap();
            let veln_core::CoreStmtKind::Return { expr } = &core.functions[0].body[0].kind else {
                panic!()
            };
            let veln_core::CoreExprKind::Binary { left, right, .. } = &expr.kind else {
                panic!()
            };
            assert_eq!(left.ty, expected);
            assert_eq!(right.ty, expected);
            assert!(lowered.ir.is_some());
        }
    }
}

#[test]
fn rejected_parent_does_not_publish_empty_comparison_context() {
    let source = SourceFile::new(
        "main.veln",
        concat!(
            "fn consume<T>(flag: Bool, value: T) -> T\n value\nend\n",
            "fn caller(value: Option<String>) -> ()\n",
            " let before = value == None\n",
            " let bad = consume<Int>(value == None, \"wrong\")\n",
            " let after = None != value\n ()\nend\n",
        ),
    );
    let parsed = veln_syntax::parse(&source);
    let module = veln_ast::lower_surface_ast(&parsed.tree);
    let environment = crate::types::TypeEnvironment::from_module(&module);
    let checked = crate::analysis::check_function_body_with_facts(
        module.functions.last().unwrap(),
        &environment,
        &mut Default::default(),
    );
    assert!(checked.diagnostics.iter().any(|d| d.id == "type.mismatch"));
    assert_eq!(checked.checked_call_types.equality_operands.len(), 2);
    assert!(
        checked
            .checked_call_types
            .equality_operands
            .values()
            .all(|ty| ty.as_type()
                == &crate::semantic_model::Type::option(crate::semantic_model::Type::string()))
    );
    assert!(crate::lower_checked_surface_module(&module).ir.is_none());
}

#[test]
fn equality_context_does_not_constrain_the_compared_variant() {
    for comparison in ["Some(1) == None", "None != Some(1)"] {
        let source = SourceFile::new(
            "main.veln",
            format!("fn main() -> Bool\n {comparison}\nend\n"),
        );
        let parsed = veln_syntax::parse(&source);
        let lowered =
            crate::lower_checked_surface_module(&veln_ast::lower_surface_ast(&parsed.tree));
        assert!(
            lowered.diagnostics.is_empty(),
            "{comparison}: {:#?}",
            lowered.diagnostics
        );
        assert!(lowered.ir.is_some());
    }
}

#[test]
fn equality_does_not_default_two_unconstrained_empty_constructors() {
    for comparison in ["None == None", "Nil != Nil"] {
        let source = SourceFile::new(
            "main.veln",
            format!("fn main() -> Bool\n {comparison}\nend\n"),
        );
        let parsed = veln_syntax::parse(&source);
        assert!(parsed.diagnostics.is_empty());
        let lowered =
            crate::lower_checked_surface_module(&veln_ast::lower_surface_ast(&parsed.tree));
        assert!(!lowered.diagnostics.is_empty(), "{comparison}");
        assert!(lowered.ir.is_none(), "{comparison}");
    }
}

#[test]
fn nested_pattern_bindings_retain_the_checked_declaration_owner() {
    for reverse in [false, true] {
        let mut modules = [
            SourceFile::new(
                "first.veln",
                "mod first\ntype State\n State(value: Int)\nend\n",
            ),
            SourceFile::new(
                "second.veln",
                concat!(
                    "mod second\ntype State\n State(items: List<String>)\nend\n",
                    "fn inspect(value: Option<State>) -> List<String>\n",
                    " match value\n Some(State(items)) => items\n None => Nil\n end\nend\n",
                ),
            ),
        ]
        .map(|source| {
            let parsed = veln_syntax::parse(&source);
            assert!(parsed.diagnostics.is_empty());
            veln_ast::lower_surface_ast(&parsed.tree)
        });
        if reverse {
            modules.reverse();
        }
        let [mut module, other] = modules;
        module.types.extend(other.types);
        module.functions.extend(other.functions);
        let lowered = crate::lower_checked_surface_module(&module);
        assert!(lowered.diagnostics.is_empty(), "{:#?}", lowered.diagnostics);
        let core = lowered.core.unwrap();
        let veln_core::CoreStmtKind::Return { expr } = &core.functions[0].body[0].kind else {
            panic!()
        };
        let veln_core::CoreExprKind::Match { arms, .. } = &expr.kind else {
            panic!()
        };
        assert_eq!(
            arms[0].expr.ty,
            veln_core::CoreType::named("List", vec![veln_core::CoreType::string()])
        );
        assert!(lowered.ir.is_some());
    }
}

#[test]
fn rejected_parent_does_not_publish_nested_pattern_binding_types() {
    let source = SourceFile::new(
        "main.veln",
        concat!(
            "fn consume<T>(size: Int, value: T) -> T\n value\nend\n",
            "fn caller(value: Option<Vec<String>>) -> ()\n",
            " let before = match value\n Some(items) => vec_len(items)\n None => 0\n end\n",
            " let bad = consume<Int>(match value\n Some(items) => vec_len(items)\n None => 0\n end, \"wrong\")\n",
            " let after = match value\n Some(items) => vec_len(items)\n None => 0\n end\n ()\nend\n",
        ),
    );
    let parsed = veln_syntax::parse(&source);
    assert!(parsed.diagnostics.is_empty(), "{:#?}", parsed.diagnostics);
    let module = veln_ast::lower_surface_ast(&parsed.tree);
    let checked = crate::analysis::check_function_body_with_facts(
        module.functions.last().unwrap(),
        &crate::types::TypeEnvironment::from_module(&module),
        &mut Default::default(),
    );
    assert!(checked.diagnostics.iter().any(|d| d.id == "type.mismatch"));
    assert_eq!(checked.checked_call_types.pattern_bindings.len(), 2);
    assert!(
        checked
            .checked_call_types
            .pattern_bindings
            .values()
            .all(|ty| ty.as_type()
                == &crate::semantic_model::Type::vec(crate::semantic_model::Type::string()))
    );
    assert!(crate::lower_checked_surface_module(&module).ir.is_none());
}

#[test]
fn imported_pattern_payloads_require_visible_constructors() {
    for visible in [false, true] {
        let visibility = if visible { "pub " } else { "" };
        let helper = SourceFile::new(
            "helper.veln",
            format!("mod helper\npub type Observation\n {visibility}Known(offset: Int)\nend\n"),
        );
        let source = SourceFile::new(
            "main.veln",
            concat!(
                "mod main\nuse helper\n",
                "fn inspect(value: helper::Observation, expected: Int) -> Bool\n",
                " match value\n helper::Observation::Known(actual) => actual == expected\n _ => false\n end\nend\n",
            ),
        );
        let parsed = veln_syntax::parse(&helper);
        assert!(parsed.diagnostics.is_empty());
        let mut module = veln_ast::lower_surface_ast(&parsed.tree);
        let parsed = veln_syntax::parse(&source);
        assert!(parsed.diagnostics.is_empty());
        let other = veln_ast::lower_surface_ast(&parsed.tree);
        module.functions.extend(other.functions);
        module.uses.extend(other.uses);
        let lowered = crate::lower_checked_surface_module(&module);
        if !visible {
            assert!(!lowered.diagnostics.is_empty());
            assert!(lowered.ir.is_none());
            continue;
        }
        assert!(lowered.diagnostics.is_empty(), "{:#?}", lowered.diagnostics);
        assert!(lowered.ir.is_some());
        let core = lowered.core.unwrap();
        let veln_core::CoreStmtKind::Return { expr } = &core.functions[0].body[0].kind else {
            panic!()
        };
        let veln_core::CoreExprKind::Match { arms, .. } = &expr.kind else {
            panic!()
        };
        let veln_core::CoreExprKind::Binary { left, right, .. } = &arms[0].expr.kind else {
            panic!()
        };
        assert_eq!(left.ty, veln_core::CoreType::int());
        assert_eq!(right.ty, veln_core::CoreType::int());
    }
}

#[test]
fn completed_pattern_and_equality_facts_scale_linearly() {
    let mut measurements = Vec::new();
    for count in [32, 64, 128, 256] {
        let lines = (0..count).map(|index| format!(
            " let size{index} = match value\n Some(items) => vec_len(items)\n None => 0\n end\n let empty{index} = peer == None\n let packet{index} = {{scores: {{\"math\": [Some(\"value\"), None]}}}}\n"
        )).collect::<String>();
        let source = SourceFile::new(
            "main.veln",
            format!(
                "fn caller(value: Option<Vec<String>>, peer: Option<String>) -> ()\n{lines} ()\nend\n"
            ),
        );
        let started = std::time::Instant::now();
        let parsed = veln_syntax::parse(&source);
        assert!(parsed.diagnostics.is_empty());
        let module = veln_ast::lower_surface_ast(&parsed.tree);
        let parse_time = started.elapsed();
        let environment = crate::types::TypeEnvironment::from_module(&module);
        crate::aggregate_type_join::reset_work();
        crate::aggregate_type_join::reset_bounded_frames();
        crate::call_resolution::generic::inference_work::take();
        let started = std::time::Instant::now();
        let (checked, clones) = crate::semantic_model::measure_type_clone_nodes(|| {
            crate::analysis::check_function_body_with_facts(
                &module.functions[0],
                &environment,
                &mut Default::default(),
            )
        });
        let check_time = started.elapsed();
        let counts = crate::call_resolution::generic::inference_work::take();
        let work = clones
            + crate::aggregate_type_join::take_work()
            + crate::aggregate_type_join::take_bounded_frames();
        assert!(checked.diagnostics.is_empty(), "{:#?}", checked.diagnostics);
        assert_eq!(checked.checked_call_types.pattern_bindings.len(), count);
        assert_eq!(checked.checked_call_types.equality_operands.len(), count);
        assert_eq!(
            checked.checked_call_types.completed_expressions.len(),
            count * 7
        );
        assert!(
            checked
                .checked_call_types
                .pattern_bindings
                .values()
                .all(|ty| ty.as_type()
                    == &crate::semantic_model::Type::vec(crate::semantic_model::Type::string()))
        );
        assert!(
            checked
                .checked_call_types
                .equality_operands
                .values()
                .all(|ty| ty.as_type()
                    == &crate::semantic_model::Type::option(crate::semantic_model::Type::string()))
        );
        let started = std::time::Instant::now();
        let lowered = crate::lower_checked_surface_module(&module);
        assert!(lowered.diagnostics.is_empty(), "{:#?}", lowered.diagnostics);
        assert!(lowered.ir.is_some());
        eprintln!(
            "completed facts size={count}: parse+surface={parse_time:?}, check={check_time:?}, check+Core+IR={:?}, work={work}, visits={}, queries={}",
            started.elapsed(),
            counts.checker_visits,
            counts.instance_queries
        );
        measurements.push([work, counts.checker_visits, counts.instance_queries]);
    }
    for pair in measurements.windows(2) {
        for index in 0..3 {
            assert!(pair[1][index] <= pair[0][index] * 3, "{measurements:?}");
        }
    }
}

#[test]
fn completed_aggregate_types_reach_every_empty_member() {
    for values in ["[None, Some(11)]", "[Some(11), None]"] {
        let source = SourceFile::new(
            "main.veln",
            format!(
                "fn main() -> ()\n let packet = {{scores: {{\"math\": {values}}}}}\n ()\nend\n"
            ),
        );
        let parsed = veln_syntax::parse(&source);
        assert!(parsed.diagnostics.is_empty());
        let lowered =
            crate::lower_checked_surface_module(&veln_ast::lower_surface_ast(&parsed.tree));
        assert!(
            lowered.diagnostics.is_empty(),
            "{values}: {:#?}",
            lowered.diagnostics
        );
        assert!(lowered.ir.is_some());
        let core = lowered.core.unwrap();
        let veln_core::CoreStmtKind::Let { expr, .. } = &core.functions[0].body[0].kind else {
            panic!()
        };
        let veln_core::CoreExprKind::Record(fields) = &expr.kind else {
            panic!()
        };
        let veln_core::CoreExprKind::Dict(entries) = &fields[0].expr.kind else {
            panic!()
        };
        let veln_core::CoreExprKind::List(items) = &entries[0].value.kind else {
            panic!()
        };
        assert_eq!(
            entries[0].value.ty,
            veln_core::CoreType::vec(veln_core::CoreType::option(veln_core::CoreType::int()))
        );
        for item in items {
            assert_eq!(
                item.ty,
                veln_core::CoreType::option(veln_core::CoreType::int())
            );
        }
    }
}

#[test]
fn alias_qualified_empty_constructor_retains_checked_arguments() {
    let source = SourceFile::new(
        "main.veln",
        concat!(
            "pub type Box<A>\n pub Empty\n pub Boxed(A)\nend\n",
            "pub type FirstBox = Box\n",
            "fn main() -> Box<Vec<Int>>::Empty\n FirstBox::Empty\nend\n",
        ),
    );
    let parsed = veln_syntax::parse(&source);
    assert!(parsed.diagnostics.is_empty());
    let lowered = crate::lower_checked_surface_module(&veln_ast::lower_surface_ast(&parsed.tree));
    assert!(lowered.diagnostics.is_empty(), "{:#?}", lowered.diagnostics);
    assert!(lowered.ir.is_some());
    let core = lowered.core.unwrap();
    let veln_core::CoreStmtKind::Return { expr } = &core.functions[0].body[0].kind else {
        panic!()
    };
    assert_eq!(
        expr.ty,
        veln_core::CoreType::named(
            "Box",
            vec![veln_core::CoreType::vec(veln_core::CoreType::int())]
        )
    );
}

#[test]
fn rejected_parent_does_not_publish_completed_expressions() {
    let source = SourceFile::new(
        "main.veln",
        concat!(
            "type Box<A>\n Boxed(A)\nend\n",
            "fn consume<A>(value: Box<Vec<String>>, other: A) -> A\n other\nend\n",
            "fn caller(flag: Bool) -> ()\n",
            " let before = if flag\n Boxed([\"before\"])\n else\n Boxed([\"before too\"])\n end\n",
            " let bad = consume<Int>(if flag\n Boxed([\"bad\"])\n else\n Boxed([\"bad too\"])\n end, \"wrong\")\n",
            " let after = if flag\n Boxed([\"after\"])\n else\n Boxed([\"after too\"])\n end\n ()\nend\n",
        ),
    );
    let parsed = veln_syntax::parse(&source);
    assert!(parsed.diagnostics.is_empty());
    let module = veln_ast::lower_surface_ast(&parsed.tree);
    let environment = crate::types::TypeEnvironment::from_module(&module);
    let checked = crate::analysis::check_function_body_with_facts(
        module.functions.last().unwrap(),
        &environment,
        &mut Default::default(),
    );
    assert!(checked.diagnostics.iter().any(|d| d.id == "type.mismatch"));
    assert_eq!(checked.checked_call_types.completed_expressions.len(), 10);
    assert!(
        checked
            .checked_call_types
            .completed_expressions
            .values()
            .all(|ty| !ty.as_type().contains_unknown())
    );
    assert!(crate::lower_checked_surface_module(&module).ir.is_none());
}

#[test]
fn joined_result_branches_retain_their_completed_type_before_propagation() {
    for (empty, full) in [
        ("Ok(None)", "Ok(Some(seed()?))"),
        ("Ok(Some(seed()?))", "Ok(None)"),
    ] {
        for selection in [
            format!("if flag\n {empty}\n else\n {full}\n end"),
            format!("match flag\n true => {empty}\n false => {full}\n end"),
        ] {
            let source = SourceFile::new(
                "main.veln",
                format!(
                    "fn seed() -> Result<Int, String>\n Ok(7)\nend\nfn main(flag: Bool) -> Result<String, String>\n let entry = {selection}?\n if entry == None\n Ok(\"empty\")\n else\n Ok(\"value\")\n end\nend\n"
                ),
            );
            let parsed = veln_syntax::parse(&source);
            assert!(parsed.diagnostics.is_empty(), "{:#?}", parsed.diagnostics);
            let module = veln_ast::lower_surface_ast(&parsed.tree);
            let lowered = crate::lower_checked_surface_module(&module);
            assert!(
                lowered.diagnostics.is_empty(),
                "{selection}: {:#?}",
                lowered.diagnostics
            );
            assert!(lowered.ir.is_some());
            let core = lowered.core.unwrap();
            let main = core
                .functions
                .iter()
                .find(|function| function.name == "main")
                .unwrap();
            let veln_core::CoreStmtKind::Let { expr, .. } = &main.body[0].kind else {
                panic!()
            };
            assert_eq!(
                expr.ty,
                veln_core::CoreType::option(veln_core::CoreType::int())
            );
            let veln_core::CoreExprKind::Try(inner) = &expr.kind else {
                panic!()
            };
            assert_eq!(
                inner.ty,
                veln_core::CoreType::result(
                    veln_core::CoreType::option(veln_core::CoreType::int()),
                    veln_core::CoreType::string()
                )
            );
            veln_core::CompleteProgram::try_from(&core)
                .expect("every branch retains complete types");
        }
    }
}
