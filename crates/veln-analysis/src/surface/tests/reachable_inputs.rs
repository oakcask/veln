use super::*;

#[test]
fn uniquely_corrected_duplicate_targets_supply_no_reachable_functions_in_both_orders() {
    for imports in [
        "use Http as bad\nuse http as good\n",
        "use http as good\nuse Http as bad\n",
    ] {
        let project = Project {
            root: ".".into(),
            files: vec![
                SourceFile::new(
                    "app.veln",
                    format!(
                        "{imports}fn main() -> Int\n  bad::entry()\n  good::entry()\n  http::entry()\nend\n"
                    ),
                ),
                SourceFile::new(
                    "http.veln",
                    "pub fn entry() -> Int\n  private_dependency()\nend\nfn private_dependency() -> Int\n  1\nend\n",
                ),
            ],
            manifest: None,
        };
        let (module, diagnostics) = load_surface_module(&project);
        assert!(diagnostics.is_empty(), "{diagnostics:#?}");
        let reachable = reachable_entry_module(&module, "main", FunctionKind::Function);
        assert_eq!(
            reachable_function_names(&reachable),
            [("app", "main")],
            "{imports:?}"
        );
        let diagnostics = veln_sema::analyze_surface_module(&reachable);
        assert_eq!(
            diagnostics
                .iter()
                .filter(|diagnostic| diagnostic.id == "name.duplicate")
                .count(),
            1,
            "{diagnostics:#?}"
        );
        assert!(
            diagnostics
                .iter()
                .any(|diagnostic| diagnostic.id == "name.invalid_case"),
            "{diagnostics:#?}"
        );
    }
}

#[test]
fn qualified_import_selection_scales_linearly() {
    fn selection_work(import_count: usize) -> usize {
        let mut source = String::from("mod main\n");
        for index in 0..import_count {
            source.push_str(&format!("use dep_{index} as alias_{index}\n"));
        }
        source.push_str("\npub fn main() -> Int\n");
        for index in 0..import_count {
            source.push_str(&format!("  alias_{index}::value()\n"));
        }
        source.push_str("  0\nend\n");
        for index in 0..import_count {
            source.push_str(&format!(
                "\npub fn imported_{index}() -> Int\n  {index}\nend\n"
            ));
        }
        let mut module = lower(&source);
        for function in &mut module.functions {
            let Some(name) = function.name.as_deref() else {
                continue;
            };
            let Some(index) = name.strip_prefix("imported_").map(str::to_string) else {
                continue;
            };
            function.name = Some("value".to_string());
            function.module_name = Some(format!("dep_{index}"));
        }

        reachability_counters::reset();
        assert_eq!(
            reachable_function_count(&module, "main", FunctionKind::Function),
            import_count + 1
        );
        let (_, target_scans, _, _) = reachability_counters::snapshot();
        let membership_work = reachability_counters::callee_membership_work();
        assert!(
            membership_work >= import_count,
            "every discovered callee must record its membership work"
        );
        let work = reachability_counters::import_selection_work() + target_scans + membership_work;
        eprintln!(
            "imports={import_count}, selection_work={work}, membership_work={membership_work}"
        );
        work
    }

    let small = selection_work(64);
    let large = selection_work(128);

    assert!(
        large <= small * 2 + 16,
        "doubling imports and qualified calls must keep aggregate selection work linear: small={small:?} large={large:?}"
    );
}

#[test]
fn reachable_resolution_skips_unrelated_annotated_functions() {
    fn resolution_scans(unrelated_count: usize) -> (usize, usize, usize, usize) {
        let mut source =
            String::from("pub fn main() -> Int\n  helper()\nend\n\nfn helper() -> Int\n  1\nend\n");
        for index in 0..unrelated_count {
            source.push_str(&format!(
                "\nfn unrelated_{index}(value: Int) -> Int\n  value\nend\n"
            ));
        }
        let module = lower(&source);
        reachability_counters::reset();
        let reachable = reachable_entry_module(&module, "main", FunctionKind::Function);
        assert_eq!(reachable.functions.len(), 2);
        reachability_counters::snapshot()
    }

    let base = resolution_scans(0);
    let expanded = resolution_scans(128);

    assert_eq!(
        expanded, base,
        "unrelated annotated functions must not add repeated resolution scans"
    );
}

#[test]
fn reachable_resolution_prepares_shared_callee_inputs_once() {
    let mut source = String::from("pub fn main() -> Int\n  helper_0()\nend\n");
    for index in 0..128 {
        let next = index + 1;
        source.push_str(&format!(
            "\nfn helper_{index}() -> Int\n  helper_{next}()\nend\n"
        ));
    }
    source.push_str("\nfn helper_128() -> Int\n  1\nend\n");
    let module = lower(&source);

    reachability_counters::reset();
    let reachable = reachable_entry_module(&module, "main", FunctionKind::Function);

    assert_eq!(reachable.functions.len(), 130);
    assert_eq!(
        reachability_counters::callee_context_preparations(),
        1,
        "callee collection must not rescan shared declarations for every reachable function"
    );
}

#[test]
fn reachability_cache_keeps_entry_results_independent() {
    let module = lower(concat!(
        "mod app\n",
        "pub fn main() -> Int\n",
        "  main_helper()\n",
        "end\n",
        "fn main_helper() -> Int\n",
        "  1\n",
        "end\n",
        "pub fn alternate() -> Int\n",
        "  alternate_helper()\n",
        "end\n",
        "fn alternate_helper() -> Int\n",
        "  2\n",
        "end\n",
    ));
    let cache = ReachabilityCache::default();

    let main = reachable_entry_module_with_cache(&module, "main", FunctionKind::Function, &cache);
    let alternate =
        reachable_entry_module_with_cache(&module, "alternate", FunctionKind::Function, &cache);

    assert_eq!(
        reachable_function_names(&main),
        [("app", "main"), ("app", "main_helper")]
    );
    assert_eq!(
        reachable_function_names(&alternate),
        [("app", "alternate"), ("app", "alternate_helper")]
    );
}

#[test]
fn reachable_entry_keeps_invalid_import_segments_with_alias_proof_only() {
    let project = Project {
        root: ".".into(),
        files: vec![
            SourceFile::new(
                "app.veln",
                concat!(
                    "use HTTP\n",
                    "\n",
                    "fn main() -> Int\n",
                    "  HTTP::entry()\n",
                    "end\n",
                ),
            ),
            SourceFile::new(
                "HTTP.veln",
                concat!("pub fn entry() -> Bool\n", "  1\n", "end\n"),
            ),
        ],
        manifest: None,
    };
    let (module, diagnostics) = load_surface_module(&project);
    assert!(
        diagnostics
            .iter()
            .any(|diagnostic| diagnostic.id == "name.invalid_case"),
        "{diagnostics:#?}"
    );
    assert!(
        diagnostics.iter().any(|diagnostic| {
            diagnostic.id == "module.unresolved_import"
                && diagnostic.message == "local import `HTTP` has no matching selected source file"
        }),
        "{diagnostics:#?}"
    );

    let reachable = reachable_entry_module(&module, "main", FunctionKind::Function);

    assert_eq!(reachable_function_names(&reachable), vec![("app", "main")]);
    assert!(
        reachable.invalid_names.iter().any(|invalid| {
            invalid.name == "HTTP"
                && invalid.class == veln_ast::NameClass::Module
                && invalid.occurrence == veln_ast::NameOccurrence::PathSegment
        }),
        "{:#?}",
        reachable.invalid_names
    );
}

#[test]
fn reachable_entry_skips_invalid_import_in_unselected_module() {
    let project = Project {
        root: ".".into(),
        files: vec![
            SourceFile::new("main.veln", "fn main() -> Int\n  1\nend\n"),
            SourceFile::new(
                "unused.veln",
                concat!(
                    "use HTTP\n",
                    "\n",
                    "fn dead() -> Int\n",
                    "  HTTP::entry()\n",
                    "end\n",
                ),
            ),
            SourceFile::new("HTTP.veln", "pub fn entry() -> Int\n  1\nend\n"),
        ],
        manifest: None,
    };
    let (module, diagnostics) = load_surface_module(&project);
    assert!(
        diagnostics
            .iter()
            .any(|diagnostic| diagnostic.id == "name.invalid_case"),
        "{diagnostics:#?}"
    );
    assert!(
        diagnostics.iter().any(|diagnostic| {
            diagnostic.id == "module.unresolved_import"
                && diagnostic.message == "local import `HTTP` has no matching selected source file"
        }),
        "{diagnostics:#?}"
    );

    let reachable = reachable_entry_module(&module, "main", FunctionKind::Function);

    assert_eq!(reachable_function_names(&reachable), vec![("main", "main")]);
    assert!(
        reachable.invalid_names.iter().all(|invalid| {
            !(invalid.name == "HTTP"
                && invalid.class == veln_ast::NameClass::Module
                && invalid.occurrence == veln_ast::NameOccurrence::PathSegment)
        }),
        "{:#?}",
        reachable.invalid_names
    );
}

#[test]
fn reachable_entry_skips_unused_invalid_import_in_entry_module() {
    let project = Project {
        root: ".".into(),
        files: vec![
            SourceFile::new("app.veln", "use HTTP\n\nfn main() -> Int\n  1\nend\n"),
            SourceFile::new("HTTP.veln", "pub fn entry() -> Int\n  1\nend\n"),
        ],
        manifest: None,
    };
    let (module, diagnostics) = load_surface_module(&project);
    assert!(
        diagnostics
            .iter()
            .any(|diagnostic| diagnostic.id == "name.invalid_case"),
        "{diagnostics:#?}"
    );
    assert!(
        diagnostics.iter().any(|diagnostic| {
            diagnostic.id == "module.unresolved_import"
                && diagnostic.message == "local import `HTTP` has no matching selected source file"
        }),
        "{diagnostics:#?}"
    );

    let reachable = reachable_entry_module(&module, "main", FunctionKind::Function);

    assert_eq!(reachable_function_names(&reachable), vec![("app", "main")]);
    assert!(
        reachable.invalid_names.iter().all(|invalid| {
            !(invalid.name == "HTTP"
                && invalid.class == veln_ast::NameClass::Module
                && invalid.occurrence == veln_ast::NameOccurrence::PathSegment)
        }),
        "{:#?}",
        reachable.invalid_names
    );
}

#[test]
fn reachable_entry_keeps_valid_import_alias_target_reachable() {
    let project = Project {
        root: ".".into(),
        files: vec![
            SourceFile::new(
                "app.veln",
                concat!(
                    "use helper\n",
                    "\n",
                    "fn main() -> Int\n",
                    "  helper::entry()\n",
                    "end\n",
                ),
            ),
            SourceFile::new(
                "helper.veln",
                concat!("pub fn entry() -> Int\n", "  1\n", "end\n"),
            ),
        ],
        manifest: None,
    };
    let (module, diagnostics) = load_surface_module(&project);
    assert!(diagnostics.is_empty(), "{diagnostics:#?}");

    let reachable = reachable_entry_module(&module, "main", FunctionKind::Function);

    assert_eq!(
        reachable_function_names(&reachable),
        vec![("app", "main"), ("helper", "entry")]
    );
}

#[test]
fn reachable_recovery_selection_skips_unrelated_invalid_declarations() {
    fn recovery_candidate_scans(unrelated_count: usize) -> usize {
        let mut source = String::from(concat!(
            "pub fn main() -> Int\n",
            "  Value\n",
            "end\n",
            "\n",
            "type item\n",
            "  Value\n",
            "end\n",
        ));
        for index in 0..unrelated_count {
            source.push_str(&format!("\ntype unrelated_{index}\n  Other_{index}\nend\n"));
        }
        let module = lower(&source);
        reachability_counters::reset();
        let reachable = reachable_entry_module(&module, "main", FunctionKind::Function);
        assert_eq!(
            reachable.invalid_names.len(),
            1,
            "{:#?}",
            reachable.invalid_names
        );
        reachability_counters::snapshot().3
    }

    assert_eq!(
        recovery_candidate_scans(128),
        recovery_candidate_scans(0),
        "unrelated invalid declarations must not add repeated recovery selector scans"
    );
}

#[test]
fn reachable_import_filter_skips_unrelated_invalid_names() {
    fn invalid_import_candidate_scans(unrelated_count: usize) -> usize {
        let mut source = String::from(concat!(
            "use HTTP\n",
            "\n",
            "pub fn main() -> Int\n",
            "  1\n",
            "end\n",
        ));
        for index in 0..unrelated_count {
            source.push_str(&format!("\ntype unrelated_{index}\n  Other_{index}\nend\n"));
        }
        let module = lower(&source);
        reachability_counters::reset();
        let reachable = reachable_entry_module(&module, "main", FunctionKind::Function);
        assert_eq!(reachable.functions.len(), 1);
        reachability_counters::invalid_import_candidate_scans()
    }

    let base = invalid_import_candidate_scans(0);
    let expanded = invalid_import_candidate_scans(128);
    assert!(
        base > 0,
        "the invalid import must exercise candidate matching"
    );
    assert_eq!(
        expanded, base,
        "unrelated invalid names must not add import-filter candidate scans"
    );
}

#[test]
fn reachable_materialization_skips_unrelated_annotated_function_bodies() {
    fn materialized_body_count(unrelated_count: usize) -> usize {
        let mut source =
            String::from("pub fn main() -> Int\n  helper()\nend\n\nfn helper() -> Int\n  1\nend\n");
        for index in 0..unrelated_count {
            source.push_str(&format!(
                "\nfn unrelated_{index}(value: Int) -> Int\n  value\nend\n"
            ));
        }
        let module = lower(&source);
        reachability_counters::reset();
        let reachable = reachable_entry_module(&module, "main", FunctionKind::Function);
        assert_eq!(reachable.functions.len(), 2);
        reachability_counters::snapshot().2
    }

    assert_eq!(
        materialized_body_count(128),
        materialized_body_count(0),
        "unreachable annotated functions must not be materialized for lowering"
    );
}

#[test]
fn separated_reachable_materialization_skips_unrelated_annotated_function_bodies() {
    fn materialized_body_count(unrelated_count: usize) -> usize {
        let standard = lower(concat!(
            "mod std::prelude\n",
            "pub fn standard_value() -> Int\n",
            "  1\n",
            "end\n",
        ));
        let mut source = String::from(concat!(
            "mod app\n",
            "use std::prelude\n",
            "\n",
            "pub fn main() -> Int\n",
            "  helper() + standard_value()\n",
            "end\n",
            "\n",
            "fn helper() -> Int\n",
            "  1\n",
            "end\n",
        ));
        for index in 0..unrelated_count {
            source.push_str(&format!(
                "\nfn unrelated_{index}(value: Int) -> Int\n  value\nend\n"
            ));
        }
        let application = lower(&source);
        reachability_counters::reset();
        let reachable = reachable_entry_module_with_standard_cache(
            &standard,
            &application,
            "main",
            FunctionKind::Function,
            &ReachabilityCache::default(),
        );
        assert_eq!(reachable.functions.len(), 3);
        reachability_counters::snapshot().2
    }

    assert_eq!(
        materialized_body_count(128),
        materialized_body_count(0),
        "separated reachable inputs must not materialize unreachable annotated functions"
    );
}

#[test]
fn separated_reachable_inputs_keep_used_public_function_aliases_with_targets() {
    let standard = lower(concat!(
        "mod std::prelude\n",
        "pub fn byte_chunk_count(chunk: ByteChunk) -> ByteCount\n",
        "  prelude_builtin::byte_chunk_count(chunk)\n",
        "end\n",
        "pub fn byte_chunk_len = byte_chunk_count\n",
        "pub fn byte_view_count(view: ByteView) -> ByteCount\n",
        "  prelude_builtin::byte_view_count(view)\n",
        "end\n",
        "pub fn byte_view_len = byte_view_count\n",
    ));
    let application = lower(concat!(
        "mod app\n",
        "use std::prelude\n",
        "pub fn main(chunk: ByteChunk, view: ByteView) -> ByteCount\n",
        "  let chunk_len: fn(ByteChunk) -> ByteCount = byte_chunk_len\n",
        "  let view_len: fn(ByteView) -> ByteCount = prelude::byte_view_len\n",
        "  byte_count(byte_count_to_int(chunk_len(chunk)) + byte_count_to_int(view_len(view)))?\n",
        "end\n",
    ));

    let reachable = reachable_entry_module_with_standard_cache(
        &standard,
        &application,
        "main",
        FunctionKind::Function,
        &ReachabilityCache::default(),
    );
    let aliases = reachable
        .aliases
        .iter()
        .map(|alias| (alias.module_name.as_deref(), alias.name.as_deref()))
        .collect::<Vec<_>>();

    assert_eq!(
        reachable_function_names(&reachable),
        vec![
            ("app", "main"),
            ("std::prelude", "byte_chunk_count"),
            ("std::prelude", "byte_view_count"),
        ]
    );
    assert_eq!(
        aliases,
        vec![
            (Some("std::prelude"), Some("byte_chunk_len")),
            (Some("std::prelude"), Some("byte_view_len")),
        ]
    );
}

#[test]
fn separated_reachable_inputs_skip_unused_public_function_alias_with_missing_target() {
    let standard = lower(concat!(
        "mod std::prelude\n",
        "pub fn used() -> Int\n",
        "  1\n",
        "end\n",
        "pub fn unused_alias = missing_target\n",
    ));
    let application = lower(concat!(
        "mod app\n",
        "use std::prelude\n",
        "pub fn main() -> Int\n",
        "  used()\n",
        "end\n",
    ));

    let reachable = reachable_entry_module_with_standard_cache(
        &standard,
        &application,
        "main",
        FunctionKind::Function,
        &ReachabilityCache::default(),
    );

    assert_eq!(
        reachable_function_names(&reachable),
        vec![("app", "main"), ("std::prelude", "used")]
    );
    assert!(reachable.aliases.is_empty(), "{:#?}", reachable.aliases);
}

#[test]
fn separated_reachable_inputs_match_combined_resolution_results() {
    let standard = lower(concat!(
        "mod std::prelude\n",
        "pub type StandardValue\n",
        "  Present\n",
        "end\n",
        "pub schema Packet\n",
        "  value: Int\n",
        "end\n",
        "pub fn standard_value() -> Int\n",
        "  1\n",
        "end\n",
    ));
    let application = lower(concat!(
        "mod app\n",
        "use std::prelude\n",
        "\n",
        "effect Ask\n",
        "  value() -> Int\n",
        "end\n",
        "\n",
        "fn answer() -> Int effects [Ask]\n",
        "  perform Ask::value()\n",
        "end\n",
        "\n",
        "handler ask(seed: Int) for Ask\n",
        "  value() => seed\n",
        "end\n",
        "\n",
        "type ApplicationValue\n",
        "  Present\n",
        "end\n",
        "\n",
        "schema Packet\n",
        "  value: Int\n",
        "end\n",
        "\n",
        "pub fn exposed = answer\n",
        "\n",
        "pub fn main() -> Int\n",
        "  let handled = handle exposed() with ask(2)\n",
        "  handled + standard_value()\n",
        "end\n",
    ));
    let mut combined = standard.clone();
    combined.uses.extend(application.uses.clone());
    combined.aliases.extend(application.aliases.clone());
    combined.effects.extend(application.effects.clone());
    combined.handlers.extend(application.handlers.clone());
    combined.types.extend(application.types.clone());
    combined.schemas.extend(application.schemas.clone());
    combined.functions.extend(application.functions.clone());
    combined
        .invalid_names
        .extend(application.invalid_names.clone());
    combined.module = application.module.clone();

    let combined_reachable = reachable_entry_module(&combined, "main", FunctionKind::Function);
    let separated_reachable = reachable_entry_module_with_standard_cache(
        &standard,
        &application,
        "main",
        FunctionKind::Function,
        &ReachabilityCache::default(),
    );

    let combined_functions = reachable_function_names(&combined_reachable);
    let separated_functions = reachable_function_names(&separated_reachable);
    assert_eq!(separated_functions, combined_functions);
    assert_eq!(
        separated_functions,
        vec![
            ("app", "answer"),
            ("app", "main"),
            ("std::prelude", "standard_value"),
        ]
    );
    assert_eq!(
        separated_reachable
            .module
            .as_ref()
            .map(|module| module.name.as_str()),
        Some("app")
    );
    assert_eq!(
        separated_reachable.uses.len(),
        combined_reachable.uses.len()
    );
    assert_eq!(
        separated_reachable.aliases.len(),
        combined_reachable.aliases.len()
    );
    assert_eq!(
        separated_reachable.effects.len(),
        combined_reachable.effects.len()
    );
    assert_eq!(
        separated_reachable.handlers.len(),
        combined_reachable.handlers.len()
    );
    assert_eq!(
        separated_reachable.types.len(),
        combined_reachable.types.len()
    );
    assert_eq!(
        separated_reachable.schemas.len(),
        combined_reachable.schemas.len()
    );
}

#[test]
fn public_generic_alias_chains_retain_only_reached_edges_and_terminal_body() {
    for reverse in [false, true] {
        for count in [32, 64, 128] {
            let mut aliases = (0..count)
                .map(|index| {
                    let target = if index + 1 == count {
                        "identity".into()
                    } else {
                        format!("alias{}", index + 1)
                    };
                    format!("pub fn alias{index} = {target}\n")
                })
                .collect::<Vec<_>>();
            if reverse {
                aliases.reverse();
            }
            let source = format!(
                "mod app\n{}fn identity<T>(value: T) -> T\n value\nend\npub fn unused = missing\npub fn cycle = cycle\npub fn main() -> Int\n alias0<Int>(1)\nend\n",
                aliases.concat()
            );
            let start = std::time::Instant::now();
            let module = lower(&source);
            let parse_lower_time = start.elapsed();
            let start = std::time::Instant::now();
            reachability_counters::reset();
            let reachable = reachable_entry_module(&module, "main", FunctionKind::Function);
            eprintln!(
                "reachable public aliases reverse={reverse} n={count}: parse/lower={parse_lower_time:?} reachable={:?}",
                start.elapsed()
            );
            assert_eq!(
                reachable_function_names(&reachable),
                [("app", "identity"), ("app", "main")]
            );
            assert_eq!(reachable.aliases.len(), count);
            assert!(
                reachable.aliases.iter().all(|alias| alias
                    .name
                    .as_deref()
                    .unwrap()
                    .starts_with("alias"))
            );
            assert_eq!(reachability_counters::snapshot().2, 2);
        }
    }
}
