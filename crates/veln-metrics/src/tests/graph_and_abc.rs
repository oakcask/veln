use super::*;

#[test]
fn counts_internal_edges_external_imports_and_self_cycles() {
    let project = Project {
        root: ".".into(),
        manifest: None,
        files: vec![
            SourceFile::new(
                "app.veln",
                "use util\nuse vendor from \"example/pkg\"\nfn main() -> ()\n  ()\nend\n",
            ),
            SourceFile::new(
                "util.veln",
                "use app\nuse util\nfn value() -> ()\n  ()\nend\n",
            ),
        ],
    };

    let graph = DependencyGraph::from_project(&project).expect("graph");
    let selected = ["app.veln".to_string(), "util.veln".to_string()]
        .into_iter()
        .collect();
    let report = graph.report(
        &project,
        ProjectIdentity {
            root: ".".to_string(),
            selected_paths: Vec::new(),
        },
        &selected,
        default_metrics_config(),
        Vec::new(),
        MetricsCompleteness::default(),
    );

    assert_eq!(report.summary.internal_edge_count, 3);
    assert_eq!(report.summary.external_dependency_count, 1);
    assert_eq!(report.summary.cycle_count, 1);
    assert_eq!(report.cycles[0].path.first().unwrap(), "app");
    assert_eq!(report.cycles[0].path.last().unwrap(), "app");
    assert_eq!(report.modules[0].module, "util");
    assert_eq!(report.modules[0].dependency_pressure, 4);
}

#[test]
fn malformed_modules_remain_nodes_without_contributing_dependencies() {
    let project = Project {
        root: ".".into(),
        manifest: None,
        files: vec![
            SourceFile::new(
                "broken.veln",
                "use util\nuse vendor from \"example/pkg\"\nfn broken(\n",
            ),
            SourceFile::new("util.veln", "fn value() -> ()\n  ()\nend\n"),
        ],
    };
    let selected = ["broken.veln".to_string(), "util.veln".to_string()]
        .into_iter()
        .collect();

    let report = DependencyGraph::from_project(&project)
        .expect("graph")
        .report(
            &project,
            ProjectIdentity {
                root: ".".to_string(),
                selected_paths: Vec::new(),
            },
            &selected,
            default_metrics_config(),
            Vec::new(),
            MetricsCompleteness::default(),
        );

    assert_eq!(report.summary.project_module_count, 2);
    assert_eq!(report.summary.internal_edge_count, 0);
    assert_eq!(report.summary.external_dependency_count, 0);
}

#[test]
fn edge_report_projects_modules_paths_and_dependencies() {
    let report = report_from_edges(&[("zeta", "app"), ("app", "util")]);

    assert_eq!(
        report.project.selected_paths,
        ["app.veln", "util.veln", "zeta.veln"].map(str::to_string)
    );
    assert_eq!(
        report
            .modules
            .iter()
            .map(|module| (module.module.as_str(), module.path.as_str()))
            .collect::<Vec<_>>(),
        [
            ("app", "app.veln"),
            ("zeta", "zeta.veln"),
            ("util", "util.veln"),
        ]
    );
    assert_eq!(
        report
            .edges
            .iter()
            .map(|edge| (edge.source.as_str(), edge.target.as_str()))
            .collect::<Vec<_>>(),
        [("app", "util"), ("zeta", "app")]
    );
}

#[test]
fn counts_abc_constructs_from_function_bodies() {
    let cases = [
        (
            "let binding",
            "fn subject() -> Int\n  let value = 1\n  value\nend\n",
            AbcVector {
                assignments: 1,
                branches: 0,
                conditionals: 0,
            },
        ),
        (
            "call",
            "fn subject() -> Int\n  add(1, 2)\nend\n",
            AbcVector {
                assignments: 0,
                branches: 1,
                conditionals: 0,
            },
        ),
        (
            "perform",
            "fn subject() -> Int effects [Console]\n  perform Console::read()\nend\n",
            AbcVector {
                assignments: 0,
                branches: 1,
                conditionals: 0,
            },
        ),
        (
            "handler application",
            "fn subject() -> Int effects [Ask]\n  handle perform Ask::value() with ask(1)\nend\n\neffect Ask\n  value() -> Int\nend\n\nhandler ask(context: Int) for Ask\n  value() => provide(context)\nend\n",
            AbcVector {
                assignments: 0,
                branches: 2,
                conditionals: 0,
            },
        ),
        (
            "terminated expression handler applications",
            "fn subject() -> Int\n  handle body_call() with\n    outer(argument_call()),\n    inner()\n  end\nend\n",
            AbcVector {
                assignments: 0,
                branches: 4,
                conditionals: 0,
            },
        ),
        (
            "terminated block handler applications",
            "fn subject() -> Int\n  handle\n    let value = body_call()\n    value\n  with\n    outer(first_argument()),\n    middle(),\n    inner(second_argument())\n  end\nend\n",
            AbcVector {
                assignments: 1,
                branches: 6,
                conditionals: 0,
            },
        ),
        (
            "schema decode and try",
            "fn subject() -> DecodeStep<{value: Int}>\n  decode Packet from view()? at offset()?\nend\n",
            AbcVector {
                assignments: 0,
                branches: 3,
                conditionals: 2,
            },
        ),
        (
            "schema encode",
            "fn subject() -> ByteChunk\n  encode Packet from {value: make_value()}\nend\n",
            AbcVector {
                assignments: 0,
                branches: 2,
                conditionals: 0,
            },
        ),
        (
            "unit if without fallback",
            "fn subject() -> ()\n if ready()\n  work()\n else if fallback()\n  cleanup()\n end\nend\n",
            AbcVector {
                assignments: 0,
                branches: 4,
                conditionals: 2,
            },
        ),
        (
            "if else-if and short circuit",
            "fn subject() -> Int\n  if left() and right()\n    1\n  else if fallback() or other()\n    2\n  else\n    3\n  end\nend\n",
            AbcVector {
                assignments: 0,
                branches: 4,
                conditionals: 4,
            },
        ),
        (
            "match arms",
            "fn subject() -> Int\n  match value()\n    0 => one()\n    _ => two()\n  end\nend\n",
            AbcVector {
                assignments: 0,
                branches: 3,
                conditionals: 3,
            },
        ),
        (
            "nested expressions",
            "fn subject() -> Int\n  let value = outer(if ready()\n    inner(1)\n  else\n    inner(2)\n  end)\n  value?\nend\n",
            AbcVector {
                assignments: 1,
                branches: 4,
                conditionals: 2,
            },
        ),
        (
            "structural expression traversal",
            "fn subject() -> Int\n  let result = begin\n    let nested = outer<Int>([inner()], {\"key\": value()})\n    defer\n      cleanup(nested)\n    end\n    -nested.field?\n  end\n  result\nend\n",
            AbcVector {
                assignments: 2,
                branches: 4,
                conditionals: 1,
            },
        ),
    ];

    for (name, source, expected) in cases {
        assert_eq!(first_function_vector(source), expected, "{name}");
    }
}

#[test]
fn excludes_annotations_contracts_and_preserves_subject_kind_identity() {
    let project = Project {
        root: ".".into(),
        manifest: None,
        files: vec![SourceFile::new(
            "app.veln",
            "fn same(value: Int) -> Result<Int, String>\n  ensure value >= 0\n  value\nend\n\ntest same() -> Result<Int, String>\n  require perform Console::read() == 1\n  let value: Int = compute()?\n  value\nend\n",
        )],
    };
    let selected = ["app.veln".to_string()].into_iter().collect();
    let metrics = collect_source_metrics(&project, &selected, DEFAULT_SIMILARITY_MIN_TOKENS);
    let subjects = metrics.abc_subjects;

    assert_eq!(subjects.len(), 2);
    assert_eq!(subjects[0].kind, AbcSubjectKind::Test);
    assert_eq!(
        subjects[0].vector,
        AbcVector {
            assignments: 1,
            branches: 1,
            conditionals: 1,
        }
    );
    assert!(!subjects[0].contracts_included);
    assert_eq!(subjects[1].kind, AbcSubjectKind::Function);
    assert_eq!(subjects[1].vector, AbcVector::default());
    assert_eq!(subjects[0].identity, "app.veln::same");
    assert_eq!(subjects[1].identity, "app.veln::same");
    assert_eq!(metrics.abc_contract_subject_count, 2);
}

#[test]
fn excludes_generated_and_doctest_derived_abc_subjects() {
    let project = Project {
        root: ".".into(),
        manifest: None,
        files: vec![
            SourceFile::new("app.veln", "fn source() -> Int\n  call()\nend\n"),
            SourceFile::new(
                "target/generated.veln",
                "fn generated() -> Int\n  call()\nend\n",
            ),
            SourceFile::new(
                "app.veln#doctest-1_test.veln",
                "test doctest_1() -> Int\n  call()\nend\n",
            ),
        ],
    };
    let selected = [
        "app.veln".to_string(),
        "target/generated.veln".to_string(),
        "app.veln#doctest-1_test.veln".to_string(),
    ]
    .into_iter()
    .collect();
    let subjects =
        collect_source_metrics(&project, &selected, DEFAULT_SIMILARITY_MIN_TOKENS).abc_subjects;

    assert_eq!(subjects.len(), 1);
    assert_eq!(subjects[0].identity, "app.veln::source");
}

#[test]
fn source_metrics_share_selection_and_parse_boundaries() {
    let included_source =
        "fn included() -> Int\n  ensure 1 == 1\n  let value = call()\n  value\nend\n";
    let companion_source =
        "test companion() -> Int\n  ensure 1 == 1\n  let value = call()\n  value\nend\n";
    let source_project = Project {
        root: ".".into(),
        manifest: None,
        files: vec![
            SourceFile::new("app.veln", included_source),
            SourceFile::new("app.test.veln", companion_source),
            SourceFile::new("ignored.veln", included_source),
            SourceFile::new("target/generated.veln", included_source),
            SourceFile::new("app.veln#doctest-1_test.veln", companion_source),
            SourceFile::new("broken.veln", "fn broken(\n"),
        ],
    };
    let graph_project = Project {
        root: ".".into(),
        manifest: None,
        files: source_project.files[..2].to_vec(),
    };
    let selected = [
        "app.veln",
        "app.test.veln",
        "target/generated.veln",
        "app.veln#doctest-1_test.veln",
        "broken.veln",
    ]
    .into_iter()
    .map(str::to_string)
    .collect::<BTreeSet<_>>();
    let report = DependencyGraph::from_project(&graph_project)
        .expect("graph")
        .report(
            &source_project,
            ProjectIdentity {
                root: ".".to_string(),
                selected_paths: selected.iter().cloned().collect(),
            },
            &selected,
            MetricsConfig {
                similarity_min_tokens: 1,
                ..default_metrics_config()
            },
            Vec::new(),
            MetricsCompleteness::default(),
        );

    assert_eq!(
        report
            .abc_subjects
            .iter()
            .map(|subject| subject.identity.as_str())
            .collect::<Vec<_>>(),
        ["app.test.veln::companion", "app.veln::included"]
    );
    assert_eq!(report.summary.abc_contract_subject_count, 2);
    assert_eq!(report.summary.similarity_fingerprint_count, 2);
    assert_eq!(report.similarities.len(), 1);
    assert_eq!(
        report.similarities[0]
            .declarations
            .iter()
            .map(|declaration| declaration.identity.as_str())
            .collect::<Vec<_>>(),
        ["app.test.veln::companion", "app.veln::included"]
    );
}

#[test]
fn render_human_reports_abc_summary_counts() {
    let project = Project {
        root: ".".into(),
        manifest: None,
        files: vec![SourceFile::new(
            "app.veln",
            "fn plain() -> Int\n  call()\nend\n\nfn guarded(value: Int) -> Int\n  ensure value >= 0\n  value\nend\n",
        )],
    };
    let selected = ["app.veln".to_string()].into_iter().collect();
    let graph = DependencyGraph::from_project(&project).expect("graph");
    let report = graph.report(
        &project,
        ProjectIdentity {
            root: ".".to_string(),
            selected_paths: vec!["app.veln".to_string()],
        },
        &selected,
        default_metrics_config(),
        Vec::new(),
        MetricsCompleteness::default(),
    );
    let human = render_human(&report);

    assert!(human.contains("ABC subjects: 2, ABC contract subjects: 1"));
}

#[test]
fn render_human_keeps_empty_section_messages_in_report_order() {
    let human = render_human(&report_from_edges(&[]));

    assert!(human.contains("Cycles\n  none\n"));
    assert!(human.contains("Modules\n  no project modules selected\n"));
    assert!(human.contains("ABC size\n  no function or test subjects selected\n"));
    assert!(human.contains("Whole-body similarity (experimental)\n"));
    assert!(human.ends_with("  none\n"));
    assert_before(&human, "Cycles\n", "\nModules\n");
    assert_before(&human, "\nModules\n", "\nABC size\n");
    assert_before(
        &human,
        "\nABC size\n",
        "\nWhole-body similarity (experimental)\n",
    );
}

#[test]
fn direct_conditional_body_lines_count_assignments_calls_and_deferred_work_once() {
    let vector = first_function_vector(
        "fn subject(flag: Bool)\nif flag\nlet value = acquire()\ndefer release(value)\ndefer\nlet saved = copy(value)\nfinish(saved)\nend\nuse_value(value)\nelse if flag\nlet other = fallback()\nother\nelse\n()\nend\nend\n",
    );
    assert_eq!(
        vector,
        AbcVector {
            assignments: 3,
            branches: 6,
            conditionals: 2
        }
    );
}
