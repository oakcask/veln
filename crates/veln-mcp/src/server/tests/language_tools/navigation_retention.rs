use super::fixtures::write_documented_workspace;
use super::resource_state::read_resource_contents;
use super::*;
use veln_project::{PackageSnapshotSource, capture_embedded_package_snapshot};

#[test]
fn workspace_navigation_is_preserved_across_generic_variance_analysis_failure() {
    let workspace = TempWorkspace::new("workspace-variance-navigation-retention");
    workspace.write("veln.toml", "");
    workspace.write("main.veln", accepted_workspace_source());
    let mut server = initialized_server_with_embedded_resources(&workspace);
    assert_eq!(
        server.check_project_tool(&json!({"project":"."}))["isError"],
        false
    );

    let accepted_definition =
        server.definition_tool(&json!({"source":"main.veln","line":10,"column":3}));
    let accepted_completion =
        server.completion_tool(&json!({"source":"main.veln","line":10,"column":3}));
    let accepted_signature =
        server.signature_help_tool(&json!({"source":"main.veln","line":10,"column":12}));
    let accepted_references = server.references_tool(&json!({
        "source":"main.veln",
        "line":1,
        "column":8,
        "include_declaration":true
    }));
    let accepted_rename = server.rename_tool(&json!({
        "source":"main.veln",
        "line":1,
        "column":8,
        "new_name":"retained"
    }));
    assert_eq!(
        accepted_signature["structuredContent"]["signature"]["label"],
        "fn accepted(value: String) -> String"
    );

    workspace.write("main.veln", short_rejected_workspace_source());
    let rejected = server.check_project_tool(&json!({"project":"."}));
    assert_effect_set_rejection(&rejected);

    assert_eq!(
        server.definition_tool(&json!({"source":"main.veln","line":10,"column":3})),
        accepted_definition
    );
    assert_eq!(
        server.completion_tool(&json!({"source":"main.veln","line":10,"column":3})),
        accepted_completion
    );
    assert_eq!(
        server.signature_help_tool(&json!({"source":"main.veln","line":10,"column":12})),
        accepted_signature
    );
    assert_eq!(
        server.references_tool(&json!({
            "source":"main.veln",
            "line":1,
            "column":8,
            "include_declaration":true
        })),
        accepted_references
    );
    assert_eq!(
        server.rename_tool(&json!({
            "source":"main.veln",
            "line":1,
            "column":8,
            "new_name":"retained"
        })),
        accepted_rename
    );
    assert_rejected_workspace_position_uses_retained_source(&mut server, "main.veln");
}

fn assert_rejected_workspace_position_uses_retained_source(server: &mut Server, source: &str) {
    let outcomes = [
        server.definition_tool(&json!({"source":source,"line":5,"column":3})),
        server.completion_tool(&json!({"source":source,"line":5,"column":3})),
        server.signature_help_tool(&json!({"source":source,"line":5,"column":3})),
        server.references_tool(&json!({"source":source,"line":5,"column":3})),
        server.rename_tool(&json!({
            "source":source,
            "line":5,
            "column":3,
            "new_name":"retained"
        })),
    ];
    for outcome in outcomes {
        assert_eq!(
            outcome["structuredContent"]["code"], "invalid_position",
            "{outcome:#}"
        );
    }
}

#[test]
fn first_single_file_workspace_rejection_does_not_publish_navigation() {
    let workspace = TempWorkspace::new("first-single-file-workspace-rejection");
    workspace.write("loose.veln", rejected_workspace_source());
    let mut server = initialized_server_with_embedded_resources(&workspace);

    let rejected = server.check_project_tool(&json!({"project":".","source":"loose.veln"}));
    assert_effect_set_rejection(&rejected);
    assert_rejected_workspace_symbol_is_unpublished(&mut server, "loose.veln");
}

#[test]
fn evicted_workspace_analysis_does_not_publish_rejected_navigation() {
    let workspace = TempWorkspace::new("evicted-workspace-variance-navigation");
    for (project, source) in [("first", "first.veln"), ("second", "second.veln")] {
        workspace.write(&format!("{project}/veln.toml"), "");
        workspace.write(&format!("{project}/{source}"), accepted_workspace_source());
    }
    let mut server = initialized_server_with_embedded_resources(&workspace);
    server
        .language_resources
        .set_test_analyzed_dependency_scope_capacity(1);
    assert_eq!(
        server.check_project_tool(&json!({"project":"first"}))["isError"],
        false
    );
    assert_eq!(
        server.check_project_tool(&json!({"project":"second"}))["isError"],
        false
    );

    workspace.write("first/first.veln", rejected_workspace_source());
    let rejected = server.check_project_tool(&json!({"project":"first"}));
    assert_effect_set_rejection(&rejected);
    assert_rejected_workspace_symbol_is_unpublished(&mut server, "first/first.veln");
}

fn accepted_workspace_source() -> &'static str {
    concat!(
        "pub fn accepted(value: String) -> String\n",
        "  value\n",
        "end\n",
        "\n",
        "\n",
        "\n",
        "\n",
        "\n",
        "fn main() -> String\n",
        "  accepted(\"stable\")\n",
        "end\n",
    )
}

fn short_rejected_workspace_source() -> &'static str {
    concat!(
        "fn effectful() -> () effects [stdio]\n",
        "  stdio::println(\"blocked\")\n",
        "end\n",
        "fn rejected() -> ()\n",
        "  let pure: fn() -> () = effectful\n",
        "end\n",
    )
}

fn rejected_workspace_source() -> &'static str {
    concat!(
        "pub fn accepted(value: String) -> String\n",
        "  value\n",
        "end\n",
        "\n",
        "fn main() -> String\n",
        "  accepted(\"stable\")\n",
        "end\n",
        "\n",
        "fn effectful() -> () effects [stdio]\n",
        "  stdio::println(\"blocked\")\n",
        "end\n",
        "\n",
        "pub fn leaked(value: Bool) -> Bool\n",
        "  value\n",
        "end\n",
        "\n",
        "fn rejected() -> Bool\n",
        "  let pure: fn() -> () = effectful\n",
        "  leaked(true)\n",
        "end\n",
    )
}

fn assert_rejected_workspace_symbol_is_unpublished(server: &mut Server, source: &str) {
    let definition = server.definition_tool(&json!({"source":source,"line":19,"column":3}));
    assert!(
        definition["structuredContent"]["definition"].is_null(),
        "{definition:#}"
    );
    let completion = server.completion_tool(&json!({"source":source,"line":19,"column":3}));
    assert!(
        completion["structuredContent"]["items"]
            .as_array()
            .unwrap()
            .iter()
            .all(|item| item["label"] != "leaked"),
        "{completion:#}"
    );
    let signature = server.signature_help_tool(&json!({"source":source,"line":19,"column":10}));
    assert!(
        signature["structuredContent"]["signature"].is_null(),
        "{signature:#}"
    );
}

#[test]
fn first_rejected_dependency_revision_cannot_escape_cached_navigation() {
    for tool in ["definition", "references"] {
        let workspace = TempWorkspace::new(&format!("first-rejected-dependency-navigation-{tool}"));
        write_rejected_effect_dependency_workspace(&workspace, "vendor/dep", "rejected first text");
        let mut server = initialized_server_with_embedded_resources(&workspace);

        let before_check = match tool {
            "definition" => {
                server.definition_tool(&json!({"source":"main.veln","line":4,"column":9}))
            }
            "references" => {
                server.references_tool(&json!({"source":"main.veln","line":4,"column":9}))
            }
            _ => unreachable!(),
        };
        assert_eq!(before_check["isError"], false, "{tool}: {before_check:#}");
        assert_rejected_dependency_text_is_unpublished(&mut server, "rejected first text");
        assert_rejected_dependency_source_is_unreadable(&mut server, "rejected first text", tool);

        let rejected = server.check_project_tool(&json!({"project":"."}));
        assert_effect_set_rejection(&rejected);

        let definition = server.definition_tool(&json!({"source":"main.veln","line":4,"column":9}));
        assert!(definition["structuredContent"]["definition"].is_null());
        let signature =
            server.signature_help_tool(&json!({"source":"main.veln","line":4,"column":15}));
        assert!(signature["structuredContent"]["signature"].is_null());
        assert_rejected_dependency_text_is_unpublished(&mut server, "rejected first text");
    }
}

#[test]
fn rejected_dependency_with_changed_source_identity_retains_accepted_navigation() {
    crate::language_resources::reset_workspace_navigation_builds();
    let workspace = TempWorkspace::new("changed-rejected-dependency-identity");
    write_documented_workspace(&workspace);
    let mut server = initialized_server_with_embedded_resources(&workspace);
    assert_eq!(
        server.check_project_tool(&json!({"project":"."}))["isError"],
        false
    );
    let accepted_definition =
        server.definition_tool(&json!({"source":"main.veln","line":4,"column":9}));
    let accepted_signature =
        server.signature_help_tool(&json!({"source":"main.veln","line":4,"column":15}));

    assert_eq!(crate::language_resources::workspace_navigation_builds(), 1);

    write_rejected_effect_dependency_workspace(
        &workspace,
        "vendor/replacement",
        "rejected replacement text",
    );
    refresh_workspace(&mut server);
    let rejected = server.check_project_tool(&json!({"project":"."}));
    assert_effect_set_rejection(&rejected);

    assert_eq!(
        server.definition_tool(&json!({"source":"main.veln","line":4,"column":9})),
        accepted_definition
    );
    assert_eq!(
        server.signature_help_tool(&json!({"source":"main.veln","line":4,"column":15})),
        accepted_signature
    );
    assert_eq!(crate::language_resources::workspace_navigation_builds(), 1);
    assert_rejected_dependency_text_is_unpublished(&mut server, "rejected replacement text");
}

fn assert_effect_set_rejection(result: &Value) {
    assert_eq!(result["isError"], false, "{result:#}");
    assert!(
        result["structuredContent"]["diagnostics"]
            .as_array()
            .unwrap()
            .iter()
            .any(|diagnostic| {
                diagnostic["details"]["nested_incompatibility"]["path"]
                    .as_array()
                    .is_some_and(|path| path.iter().any(|part| part["kind"] == "effect_set"))
            }),
        "{result:#}"
    );
}

fn assert_rejected_dependency_text_is_unpublished(server: &mut Server, rejected_text: &str) {
    assert_eq!(
        search(
            server,
            json!({"query": rejected_text, "scope": "package", "limit": 50}),
        )["structuredContent"]["results"],
        json!([])
    );
    let listed = server
        .handle_request(json!({"jsonrpc":"2.0","id":"rejected-list","method":"resources/list"}))
        .unwrap();
    let dependency_uris = listed["result"]["resources"]
        .as_array()
        .unwrap()
        .iter()
        .filter_map(|resource| resource["uri"].as_str())
        .filter(|uri| uri.contains("example%2Fdep"))
        .map(str::to_string)
        .collect::<Vec<_>>();
    for uri in dependency_uris {
        let read = read_resource_contents(server, &uri);
        assert!(
            !read["text"]
                .as_str()
                .is_some_and(|text| text.contains(rejected_text)),
            "rejected text escaped through {uri}: {read:#}"
        );
    }
}

fn assert_rejected_dependency_source_is_unreadable(
    server: &mut Server,
    rejected_text: &str,
    request_id: &str,
) {
    let manifest = "[package]\nname = \"example/dep\"\n\n[lib]\nexports = [\"api.veln\"]\n";
    let source = rejected_effect_dependency_source(rejected_text);
    let snapshot = capture_embedded_package_snapshot(
        manifest.as_bytes(),
        [PackageSnapshotSource::new("api.veln", source.as_bytes())],
    )
    .unwrap();
    let uri = format!(
        "veln-pkg:///example%2Fdep/snapshot/{}/api.veln",
        snapshot.digest()
    );
    let response = server
        .handle_request(json!({
            "jsonrpc":"2.0",
            "id":request_id,
            "method":"resources/read",
            "params":{"uri":uri}
        }))
        .unwrap();
    assert_eq!(response["error"]["data"]["code"], "resource_not_found");
}

fn write_rejected_effect_dependency_workspace(
    workspace: &TempWorkspace,
    dependency_root: &str,
    rejected_text: &str,
) {
    workspace.write(
        "veln.toml",
        &format!("[dependencies.\"example/dep\"]\npath = \"{dependency_root}\"\n"),
    );
    workspace.write(
        "main.veln",
        "use api from \"example/dep\"\n\nfn main() -> Int\n  api::answer()\nend\n",
    );
    workspace.write(
        &format!("{dependency_root}/veln.toml"),
        "[package]\nname = \"example/dep\"\n\n[lib]\nexports = [\"api.veln\"]\n",
    );
    workspace.write(
        &format!("{dependency_root}/api.veln"),
        &rejected_effect_dependency_source(rejected_text),
    );
}

fn rejected_effect_dependency_source(rejected_text: &str) -> String {
    format!(
        concat!(
            "fn effectful() -> () effects [stdio]\n",
            "  stdio::println(\"blocked\")\n",
            "end\n",
            "fn rejected() -> ()\n",
            "  let pure: fn() -> () = effectful\n",
            "end\n",
            "## {}\n",
            "pub fn answer(value: Int) -> Int\n",
            "  value\n",
            "end\n",
        ),
        rejected_text
    )
}
