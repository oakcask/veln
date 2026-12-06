use super::fixtures::{
    checked_documented_workspace_server, write_dependency, write_documented_workspace,
    write_workspace_with_failed_dependency_documentation, write_workspace_with_named_dependency,
};
use super::*;
use std::collections::BTreeSet;
use veln_project::PackageSnapshotSource;

#[test]
fn search_docs_scopes_package_candidates_and_orders_all_by_rank_then_uri() {
    let workspace = TempWorkspace::new("package-tool-scopes");
    let mut server = checked_documented_workspace_server(&workspace);
    assert_dependency_search_scope_isolation(&mut server);

    let all = search(
        &mut server,
        json!({"query": "depfixture", "scope": "all", "limit": 50}),
    );
    let all_uris = result_uris(&all);
    let unique = all_uris.iter().collect::<BTreeSet<_>>();
    assert_eq!(unique.len(), all_uris.len());
    assert!(
        unique
            .iter()
            .any(|uri| { uri.starts_with("veln-doc:///package/example%2Fdep/snapshot/") })
    );
    let mut sorted = all_uris.clone();
    sorted.sort_by(|left, right| left.as_bytes().cmp(right.as_bytes()));
    assert_eq!(all_uris, sorted);
}

fn assert_dependency_search_scope_isolation(server: &mut Server) {
    let package = search(
        server,
        json!({"query": "depfixture", "scope": "package", "limit": 20}),
    );
    let package_results = package["structuredContent"]["results"].as_array().unwrap();
    assert_eq!(package["structuredContent"]["scope"], "package");
    assert!(package_results.iter().all(|result| {
        result["uri"]
            .as_str()
            .unwrap()
            .starts_with("veln-doc:///package/example%2Fdep/snapshot/")
    }));
    assert!(package_results.iter().any(|result| {
        result["title"] == "Veln package documentation: example/dep"
            && result["summary"] == "Transport dependency documentation."
    }));

    let stdlib = search(server, json!({"query": "depfixture", "scope": "stdlib"}));
    assert_eq!(stdlib["structuredContent"]["results"], json!([]));

    let language = search(server, json!({"query": "depfixture", "scope": "language"}));
    assert!(
        language["structuredContent"]["results"]
            .as_array()
            .unwrap()
            .iter()
            .all(|result| !result["uri"]
                .as_str()
                .unwrap()
                .starts_with("veln-doc:///package/"))
    );
}

#[test]
fn stdlib_search_uses_package_catalog_fields_and_ranking() {
    let workspace = TempWorkspace::new("stdlib-tool-fields");
    let mut server = initialized_server(&workspace);
    install_test_standard_library_docs(&mut server);

    struct Case {
        query: &'static str,
        title: &'static str,
        excerpt: &'static str,
        uri_segment: &'static str,
        first_result: bool,
    }

    let cases = [
        Case {
            query: "std",
            title: "Veln package documentation: std",
            excerpt: "std",
            uri_segment: "/index",
            first_result: true,
        },
        Case {
            query: "stdlib-keyword-fixture",
            title: "Veln package declaration: function byte_fixture",
            excerpt: "stdlib-keyword-fixture",
            uri_segment: "/declaration/",
            first_result: false,
        },
        Case {
            query: "module-doc-token",
            title: "Veln package module: prelude",
            excerpt: "Fixture module documentation mentions module-doc-token.",
            uri_segment: "/module/",
            first_result: true,
        },
        Case {
            query: "Veln package declaration: function byte_fixture",
            title: "Veln package declaration: function byte_fixture",
            excerpt: "Veln package declaration: function byte_fixture",
            uri_segment: "/declaration/",
            first_result: true,
        },
        Case {
            query: "signatureonly",
            title: "Veln package declaration: function signature_best",
            excerpt: "fn signature_best(signatureonly: Int) -> Int",
            uri_segment: "/declaration/",
            first_result: true,
        },
        Case {
            query: "constructor-doc-token",
            title: "Veln package declaration: type FixtureEnvelope",
            excerpt: "Constructor docs mention constructor-doc-token.",
            uri_segment: "/declaration/",
            first_result: true,
        },
        Case {
            query: "value >= 7",
            title: "Veln package declaration: function contract_best",
            excerpt: "value >= 7",
            uri_segment: "/declaration/",
            first_result: true,
        },
    ];

    for case in cases {
        let limit = if case.first_result { 1 } else { 50 };
        let result = search(
            &mut server,
            json!({"query": case.query, "scope": "stdlib", "limit": limit}),
        );
        let results = result["structuredContent"]["results"].as_array().unwrap();
        assert_eq!(result["structuredContent"]["scope"], "stdlib");
        let matched = if case.first_result {
            &results[0]
        } else {
            results
                .iter()
                .find(|result| result["title"] == case.title)
                .unwrap_or_else(|| panic!("missing stdlib result for {}: {result:#}", case.query))
        };
        assert_eq!(matched["title"], case.title);
        assert_eq!(matched["excerpt"], case.excerpt);
        assert!(
            matched["uri"]
                .as_str()
                .unwrap()
                .starts_with("veln-doc:///package/std/snapshot/")
        );
        assert!(
            matched["uri"].as_str().unwrap().contains(case.uri_segment),
            "{result:#}"
        );
    }
}

#[test]
fn package_search_ranking_tiers_win_against_lower_tier_candidates() {
    let workspace = TempWorkspace::new("package-tool-tier-ranking");
    write_ranking_workspace(&workspace);
    let mut server = initialized_server(&workspace);
    assert_eq!(
        server.check_project_tool(&json!({"project":"."}))["isError"],
        false
    );

    struct Case {
        query: &'static str,
        winner: &'static str,
        lower_tier_match: &'static str,
    }

    let cases = [
        Case {
            query: "example/ranking",
            winner: "Veln package documentation: example/ranking",
            lower_tier_match: "Veln package declaration: function lower_identity_doc",
        },
        Case {
            query: "Veln package declaration: function prefix",
            winner: "Veln package declaration: function prefix_best",
            lower_tier_match: "Veln package declaration: function lower_pref_doc",
        },
        Case {
            query: "rankthree",
            winner: "Veln package declaration: function rankthree",
            lower_tier_match: "Veln package declaration: function lower_three_doc",
        },
        Case {
            query: "signatureonly",
            winner: "Veln package declaration: function signature_best",
            lower_tier_match: "Veln package declaration: function lower_signature_doc",
        },
    ];

    for case in cases {
        let result = search(
            &mut server,
            json!({"query": case.query, "scope": "package", "limit": 20}),
        );
        let titles = result_titles(&result);
        assert_eq!(titles[0], case.winner, "{}: {result:#}", case.query);
        assert!(
            titles.iter().any(|title| title == case.lower_tier_match),
            "{}: {result:#}",
            case.query
        );
    }

    let rank_five = search(
        &mut server,
        json!({"query": "declaration-doc-only", "scope": "package", "limit": 20}),
    );
    assert_eq!(
        rank_five["structuredContent"]["results"][0]["title"],
        "Veln package declaration: function docs_only"
    );
}

#[test]
fn package_search_covers_all_package_fields_and_exclusion_boundaries() {
    let workspace = TempWorkspace::new("package-tool-field-boundaries");
    write_ranking_workspace(&workspace);
    write_workspace_package_documentation_only(&workspace);
    let mut server = initialized_server(&workspace);
    assert_eq!(
        server.check_project_tool(&json!({"project":"."}))["isError"],
        false
    );

    let module_uri = package_search_uri(&mut server, "package", "rankmodule");
    let module_id = module_uri.rsplit('/').next().unwrap().to_string();
    let declaration_uri = package_search_uri(
        &mut server,
        "package",
        "Veln package declaration: function rankthree",
    );
    let declaration_id = declaration_uri.rsplit('/').next().unwrap().to_string();

    assert_package_search_field_coverage(&mut server, &module_id, &declaration_id);
    assert_package_search_exclusions(&mut server);

    write_workspace_with_failed_dependency_documentation(&workspace);
    refresh_workspace(&mut server);
    assert_eq!(
        server.check_project_tool(&json!({"project":"."}))["isError"],
        false
    );
    let status = search(
        &mut server,
        json!({"query": "unresolved_schema_reference", "scope": "package"}),
    );
    assert_eq!(status["structuredContent"]["results"], json!([]));
    let diagnostic_text = search(
        &mut server,
        json!({"query": "DiagnosticOnlyToken", "scope": "package"}),
    );
    assert_eq!(diagnostic_text["structuredContent"]["results"], json!([]));
}

fn assert_package_search_field_coverage(
    server: &mut Server,
    module_id: &str,
    declaration_id: &str,
) {
    let cases = [
        (
            "example/ranking",
            "Veln package documentation: example/ranking",
        ),
        ("rankmodule", "Veln package module: rankmodule"),
        (module_id, "Veln package module: rankmodule"),
        ("rankthree", "Veln package declaration: function rankthree"),
        (
            declaration_id,
            "Veln package declaration: function rankthree",
        ),
        (
            "pkg-keyword-token",
            "Veln package declaration: function prefix_best",
        ),
        (
            "ranking package description token",
            "Veln package documentation: example/ranking",
        ),
        (
            "signatureonly",
            "Veln package declaration: function signature_best",
        ),
        ("module-doc-token", "Veln package module: rankmodule"),
        (
            "declaration-doc-only",
            "Veln package declaration: function docs_only",
        ),
        (
            "constructor-doc-token",
            "Veln package declaration: type FixtureEnvelope",
        ),
        (
            "value >= 7",
            "Veln package declaration: function contract_best",
        ),
    ];
    for (query, title) in cases {
        let result = search(
            server,
            json!({"query": query, "scope": "package", "limit": 20}),
        );
        assert_eq!(
            result["structuredContent"]["results"][0]["title"], title,
            "{result:#}"
        );
    }
}

fn assert_package_search_exclusions(server: &mut Server) {
    for excluded in [
        "source-only-token",
        "doctest_only_token",
        "output-only-token",
        "workspace-package-doc-token",
    ] {
        let result = search(
            server,
            json!({"query": excluded, "scope": "all", "limit": 50}),
        );
        assert_eq!(
            result["structuredContent"]["results"],
            json!([]),
            "{excluded}: {result:#}"
        );
    }
}

#[test]
fn search_docs_all_orders_equal_rank_language_stdlib_and_package_candidates_by_uri() {
    let workspace = TempWorkspace::new("package-tool-cross-scope-order");
    workspace.write(
        "veln.toml",
        "[dependencies.\"example/overlap\"]\npath = \"vendor/dep\"\n",
    );
    workspace.write(
        "main.veln",
        "use prelude from \"example/overlap\"\n\nfn main() -> Int\n  prelude::answer()\nend\n",
    );
    write_workspace_with_named_dependency(
        &workspace,
        "example/overlap",
        "Aaa package documentation.",
        "sharedterm",
        "prelude",
        "Shared package docs.",
    );
    let mut server = initialized_server_with_embedded_resources(&workspace);
    server.language_resources.replace_test_language_resources(
        vec![veln_repo_language_reference::RenderedResource {
            uri: "veln-doc:///language/snapshot/test/index".to_string(),
            name: "language-index".to_string(),
            title: "Veln Language Reference".to_string(),
            description: None,
            mime_type: veln_repo_language_reference::LANGUAGE_REFERENCE_MARKDOWN_MEDIA_TYPE,
            text: "# Veln Language Reference\n".to_string(),
        }],
        vec![LanguageTopic {
            uri: "veln-doc:///language/snapshot/test/topic/package-module-prelude".to_string(),
            id: "package-module-prelude".to_string(),
            title: "Veln package module: prelude".to_string(),
            summary: "Language overlap fixture.".to_string(),
            keywords: Vec::new(),
            body: String::new(),
        }],
    );
    assert_eq!(
        server.check_project_tool(&json!({"project":"."}))["isError"],
        false
    );

    for scope in ["language", "stdlib", "package"] {
        let result = search(
            &mut server,
            json!({"query": "Veln package module: prelude", "scope": scope, "limit": 20}),
        );
        assert!(
            !result["structuredContent"]["results"]
                .as_array()
                .unwrap()
                .is_empty(),
            "{scope} should have candidates"
        );
    }

    let all = search(
        &mut server,
        json!({"query": "Veln package module: prelude", "scope": "all", "limit": 20}),
    );
    let all_uris = result_uris(&all);
    let unique = all_uris.iter().collect::<BTreeSet<_>>();
    assert_eq!(unique.len(), all_uris.len());
    assert!(
        all_uris
            .iter()
            .any(|uri| uri.starts_with("veln-doc:///language/snapshot/test/topic/"))
    );
    assert!(
        all_uris
            .iter()
            .any(|uri| uri.starts_with("veln-doc:///package/std/snapshot/"))
    );
    assert!(
        all_uris
            .iter()
            .any(|uri| uri.starts_with("veln-doc:///package/example%2Foverlap/snapshot/"))
    );
    let mut sorted = all_uris.clone();
    sorted.sort_by(|left, right| left.as_bytes().cmp(right.as_bytes()));
    assert_eq!(all_uris, sorted);
}

#[test]
fn package_search_uses_catalog_field_tiers_and_retains_distinct_snapshots() {
    let workspace = TempWorkspace::new("package-tool-ranking");
    write_documented_workspace(&workspace);
    let mut server = initialized_server(&workspace);
    assert_eq!(
        server.check_project_tool(&json!({"project":"."}))["isError"],
        false
    );

    assert_catalog_field_searches(&mut server);

    let before = result_uris(&search(
        &mut server,
        json!({"query": "stable catalog text", "scope": "package", "limit": 20}),
    ));
    assert_eq!(before.len(), 1);
    assert_eq!(
        server.check_project_tool(&json!({"project":"."}))["isError"],
        false
    );
    assert_eq!(
        result_uris(&search(
            &mut server,
            json!({"query": "stable catalog text", "scope": "package", "limit": 20}),
        )),
        before
    );

    fs::remove_dir_all(workspace.path("vendor/dep")).unwrap();
    write_dependency(&workspace, "changed catalog text");
    refresh_workspace(&mut server);
    assert_eq!(
        server.definition_tool(&json!({"source":"main.veln","line":5,"column":3}))["isError"],
        false
    );
    let after = result_uris(&search(
        &mut server,
        json!({"query": "catalog text", "scope": "package", "limit": 20}),
    ));
    assert_eq!(after.len(), 2);
    assert!(before.iter().all(|uri| after.contains(uri)));
}

fn install_test_standard_library_docs(server: &mut Server) {
    server.language_resources.replace_test_standard_library(
        concat!(
            "[package]\n",
            "name = \"std\"\n",
            "description = \"Synthetic stdlib fixture description.\"\n",
            "keywords = \"stdlib-keyword-fixture\"\n",
            "[lib]\n",
            "exports = [\"prelude.veln\"]\n",
        ),
        [PackageSnapshotSource::new(
            "prelude.veln",
            concat!(
                "## Fixture module documentation mentions module-doc-token.\n",
                "mod prelude\n",
                "\n",
                "## Type docs.\n",
                "pub type FixtureEnvelope\n",
                "\t## Constructor docs mention constructor-doc-token.\n",
                "\tpub Wrap(value: Int)\n",
                "end\n",
                "\n",
                "pub fn byte_fixture(value: Int) -> Int\n",
                "\tvalue\n",
                "end\n",
                "\n",
                "pub fn signature_best(signatureonly: Int) -> Int\n",
                "\tsignatureonly\n",
                "end\n",
                "\n",
                "pub fn contract_best(value: Int) -> output: Int\n",
                "\trequire value >= 7\n",
                "\tvalue\n",
                "end\n",
            )
            .as_bytes(),
        )],
    );
}

fn write_ranking_workspace(workspace: &TempWorkspace) {
    workspace.write(
        "veln.toml",
        "[dependencies.\"example/ranking\"]\npath = \"vendor/ranking\"\n",
    );
    workspace.write(
        "main.veln",
        "use rankmodule from \"example/ranking\"\n\nfn main() -> Int\n  rankmodule::rankthree()\nend\n",
    );
    workspace.write(
        "vendor/ranking/veln.toml",
        concat!(
            "[package]\n",
            "name = \"example/ranking\"\n",
            "description = \"ranking package description token\"\n",
            "keywords = \"pkg-keyword-token\"\n",
            "[lib]\n",
            "exports = [\"rankmodule.veln\"]\n",
        ),
    );
    workspace.write(
        "vendor/ranking/rankmodule.veln",
        concat!(
            "## Module docs mention module-doc-token.\n",
            "mod rankmodule\n",
            "\n",
            "# source-only-token\n",
            "\n",
            "## Type docs.\n",
            "pub type FixtureEnvelope\n",
            "\t## Constructor docs mention constructor-doc-token.\n",
            "\tpub Wrap(value: Int)\n",
            "end\n",
            "\n",
            "pub fn rankthree() -> Int\n",
            "\t1\n",
            "end\n",
            "\n",
            "## Documentation mentions example/ranking.\n",
            "pub fn lower_identity_doc() -> Int\n",
            "\t1\n",
            "end\n",
            "\n",
            "pub fn prefix_best() -> Int\n",
            "\t1\n",
            "end\n",
            "\n",
            "## Documentation mentions Veln package declaration: function prefix.\n",
            "pub fn lower_pref_doc() -> Int\n",
            "\t1\n",
            "end\n",
            "\n",
            "## Documentation mentions rankthree.\n",
            "pub fn lower_three_doc() -> Int\n",
            "\t1\n",
            "end\n",
            "\n",
            "pub fn signature_best(signatureonly: Int) -> Int\n",
            "\tsignatureonly\n",
            "end\n",
            "\n",
            "## Documentation mentions signatureonly.\n",
            "pub fn lower_signature_doc() -> Int\n",
            "\t1\n",
            "end\n",
            "\n",
            "## Documentation mentions declaration-doc-only.\n",
            "## ```veln\n",
            "## fn doctest_only_token() -> Int\n",
            "## \t1\n",
            "## end\n",
            "## ```\n",
            "## ```veln-output stream=stdout\n",
            "## output-only-token\n",
            "## ```\n",
            "pub fn docs_only() -> Int\n",
            "\t1\n",
            "end\n",
            "\n",
            "pub fn contract_best(value: Int) -> output: Int\n",
            "\trequire value >= 7\n",
            "\tvalue\n",
            "end\n",
        ),
    );
}

fn write_workspace_package_documentation_only(workspace: &TempWorkspace) {
    workspace.write(
        "package_only.veln",
        "## Workspace docs mention workspace-package-doc-token.\npub fn local_doc() -> Int\n  1\nend\n",
    );
}

fn assert_catalog_field_searches(server: &mut Server) {
    let title = search(
        server,
        json!({"query": "Veln package declaration: function answer", "scope": "package"}),
    );
    assert_eq!(
        title["structuredContent"]["results"][0]["title"],
        "Veln package declaration: function answer"
    );

    let keyword = search(
        server,
        json!({"query": "protocol", "scope": "package", "limit": 10}),
    );
    assert!(
        result_titles(&keyword)
            .iter()
            .any(|title| title.contains("api"))
    );

    let signature = search(
        server,
        json!({"query": "answer Int", "scope": "package", "limit": 10}),
    );
    assert_eq!(
        signature["structuredContent"]["results"][0]["title"],
        "Veln package declaration: function answer"
    );
    assert_eq!(
        signature["structuredContent"]["results"][0]["excerpt"],
        "fn answer() -> Int"
    );

    let documentation = search(
        server,
        json!({"query": "stable catalog text", "scope": "package"}),
    );
    assert_eq!(
        documentation["structuredContent"]["results"][0]["title"],
        "Veln package declaration: function answer"
    );
}
