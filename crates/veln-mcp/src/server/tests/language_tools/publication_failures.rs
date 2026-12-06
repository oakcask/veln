use super::fixtures::{write_dependency, write_documented_workspace};
use super::resource_state::{package_publication_state, read_resource_contents};
use super::*;
use veln_analysis::CapturedDependencyProject;
use veln_project::{Project, parse_manifest_text};
use veln_source::SourceFile;

#[test]
fn package_tool_state_is_preserved_across_capacity_and_capture_failures() {
    assert_package_tool_state_preserved_across_capacity_failure();
    assert_package_tool_state_preserved_across_capture_failure();
}

#[test]
fn package_surfaces_are_preserved_across_generic_variance_analysis_failure() {
    assert_package_tool_state_preserved_across_analysis_failure();
}

fn assert_package_tool_state_preserved_across_capacity_failure() {
    let workspace = TempWorkspace::new("package-tool-failure-state");
    write_documented_workspace(&workspace);
    let mut server = initialized_server_with_embedded_resources(&workspace);
    let before_capacity = package_publication_state(&mut server, "std", "std");

    server
        .language_resources
        .set_test_remaining_package_capacity(2);
    let boundary = (0..2)
        .map(|index| synthetic_dependency_project(&format!("example/full{index}"), "body"))
        .collect::<Vec<_>>();
    server
        .language_resources
        .admit_dependencies(&boundary)
        .unwrap();
    let after_boundary = package_publication_state(&mut server, "std", "std");
    assert_eq!(after_boundary, before_capacity);

    let capacity = server
        .language_resources
        .admit_dependencies(&[synthetic_dependency_project(
            "example/overflow",
            "overflow rejected text",
        )]);
    assert_eq!(
        capacity.unwrap_err(),
        crate::language_resources::ResourceCapacityError
    );
    assert_eq!(
        package_publication_state(&mut server, "std", "std"),
        before_capacity
    );
    let rejected = search(
        &mut server,
        json!({"query": "overflow rejected text", "scope": "package", "limit": 50}),
    );
    assert_eq!(rejected["structuredContent"]["results"], json!([]));
}

fn assert_package_tool_state_preserved_across_capture_failure() {
    let capture_workspace = TempWorkspace::new("package-tool-capture-failure-state");
    write_documented_workspace(&capture_workspace);
    capture_workspace.write(
        "vendor/dep/api.veln",
        concat!(
            "## stable catalog text\n",
            "pub type State\n",
            "  pub Ready\n",
            "  pub Closed\n",
            "end\n",
            "pub type Producer<T>\n",
            "  pub Produced(value: T)\n",
            "end\n",
            "pub fn widen(value: Producer<State::Ready>) -> Producer<State>\n",
            "  value\n",
            "end\n",
            "pub fn answer() -> Int\n",
            "  1\n",
            "end\n",
        ),
    );
    let mut capture_server = initialized_server_with_embedded_resources(&capture_workspace);
    assert_eq!(
        capture_server.check_project_tool(&json!({"project":"."}))["isError"],
        false
    );
    let before_capture =
        package_publication_state(&mut capture_server, "example/dep", "stable catalog text");
    fs::remove_dir_all(capture_workspace.path("vendor/dep")).unwrap();
    write_dependency(&capture_workspace, "capture rejected text");
    refresh_workspace(&mut capture_server);
    let changed_path = capture_workspace.path("vendor/dep/api.veln");
    let mut capture_change = 0;
    let _hook = crate::check_project::set_after_first_stable_capture_hook(move || {
        capture_change += 1;
        fs::write(
            &changed_path,
            format!(
                concat!(
                    "## Changed during capture mentions capture rejected text.\n",
                    "pub type State\n",
                    "  pub Ready\n",
                    "  pub Closed\n",
                    "end\n",
                    "pub type Producer<T>\n",
                    "  pub Produced(value: T)\n",
                    "end\n",
                    "pub fn widen(value: Producer<State::Ready>) -> Producer<State>\n",
                    "  value\n",
                    "end\n",
                    "pub fn answer() -> Int\n",
                    "\t{}\n",
                    "end\n",
                ),
                capture_change + 2
            ),
        )
        .unwrap();
    });
    let capture = capture_server.check_project_tool(&json!({"project":"."}));
    assert_eq!(capture["isError"], true, "{capture:#}");
    assert_eq!(capture["structuredContent"]["code"], "snapshot_changed");
    assert_eq!(
        package_publication_state(&mut capture_server, "example/dep", "stable catalog text"),
        before_capture
    );
    let rejected = search(
        &mut capture_server,
        json!({"query": "capture rejected text", "scope": "package", "limit": 50}),
    );
    assert_eq!(rejected["structuredContent"]["results"], json!([]));
}

fn assert_package_tool_state_preserved_across_analysis_failure() {
    let workspace = TempWorkspace::new("package-tool-analysis-failure-state");
    write_documented_workspace(&workspace);
    workspace.write(
        "main.veln",
        concat!(
            "use api from \"example/dep\"\n\n",
            "fn main() -> Int\n",
            "  api::answer(\"stable\")\n",
            "end\n",
        ),
    );
    workspace.write(
        "vendor/dep/api.veln",
        concat!(
            "## Module api handles packet transport.\n\n",
            "## stable catalog text\n",
            "pub fn answer(value: String) -> Int\n",
            "  1\n",
            "end\n",
        ),
    );
    let mut server = initialized_server_with_embedded_resources(&workspace);
    let accepted = accepted_package_tool_state(&mut server);
    let rejected_source = concat!(
        "pub type Producer<T>\n",
        "  Produced(T)\n",
        "end\n",
        "fn effectful() -> () effects [stdio]\n",
        "  stdio::println(\"blocked\")\n",
        "end\n",
        "## analysis rejected text\n",
        "pub fn rejected(value: Producer<String>) -> Producer<Int>\n",
        "  let pure: fn() -> () = effectful\n",
        "  value\n",
        "end\n",
        "pub fn answer(value: Int) -> Int\n",
        "  1\n",
        "end\n",
    );
    workspace.write("vendor/dep/api.veln", rejected_source);
    refresh_workspace(&mut server);
    assert_rejected_package_tool_state(&mut server, &accepted, rejected_source);

    workspace.write(
        "main.veln",
        concat!(
            "use api from \"example/dep\"\n\n",
            "fn main() -> Int\n",
            "  api::answer(true)\n",
            "end\n",
        ),
    );
    workspace.write(
        "vendor/dep/api.veln",
        concat!(
            "## Module api handles packet transport.\n\n",
            "## recovered catalog text\n",
            "pub fn answer(value: Bool) -> Int\n",
            "  1\n",
            "end\n",
        ),
    );
    refresh_workspace(&mut server);
    assert_recovered_package_tool_state(&mut server);
}

struct AcceptedPackageToolState {
    definition: Value,
    completion: Value,
    signature: Value,
    references: Value,
    rename: Value,
    publication: Value,
    source_uri: String,
    source_text: String,
}

fn accepted_package_tool_state(server: &mut Server) -> AcceptedPackageToolState {
    let accepted_definition =
        server.definition_tool(&json!({"source":"main.veln","line":4,"column":9}));
    assert_eq!(
        accepted_definition["isError"], false,
        "{accepted_definition:#}"
    );
    let accepted_completion =
        server.completion_tool(&json!({"source":"main.veln","line":4,"column":9}));
    assert_eq!(
        accepted_completion["isError"], false,
        "{accepted_completion:#}"
    );
    let accepted_signature =
        server.signature_help_tool(&json!({"source":"main.veln","line":4,"column":22}));
    assert_eq!(
        accepted_signature["structuredContent"]["signature"]["label"],
        "fn answer(value: String) -> Int",
        "{accepted_signature:#}"
    );
    let accepted_references = server.references_tool(&json!({
        "source":"main.veln",
        "line":3,
        "column":4,
        "include_declaration":true
    }));
    assert_eq!(
        accepted_references["isError"], false,
        "{accepted_references:#}"
    );
    let accepted_rename = server.rename_tool(&json!({
        "source":"main.veln",
        "line":3,
        "column":4,
        "new_name":"retained_main"
    }));
    assert_eq!(accepted_rename["isError"], false, "{accepted_rename:#}");
    let before = package_publication_state(server, "example/dep", "stable catalog text");
    let before_sources = before["source_resources"].as_array().unwrap();
    assert_eq!(before_sources.len(), 1, "{before:#}");
    let accepted_source_uri = before_sources[0]["metadata"]["uri"]
        .as_str()
        .unwrap()
        .to_string();
    let accepted_source = before_sources[0]["read"]["text"]
        .as_str()
        .unwrap()
        .to_string();
    AcceptedPackageToolState {
        definition: accepted_definition,
        completion: accepted_completion,
        signature: accepted_signature,
        references: accepted_references,
        rename: accepted_rename,
        publication: before,
        source_uri: accepted_source_uri,
        source_text: accepted_source,
    }
}

fn assert_rejected_package_tool_state(
    server: &mut Server,
    accepted: &AcceptedPackageToolState,
    rejected_source: &str,
) {
    let retained_definition =
        server.definition_tool(&json!({"source":"main.veln","line":4,"column":9}));
    assert_eq!(retained_definition, accepted.definition);
    let after = package_publication_state(server, "example/dep", "stable catalog text");
    assert_eq!(after, accepted.publication);
    let after_sources = after["source_resources"].as_array().unwrap();
    assert!(after_sources.iter().any(|source| {
        source["metadata"]["uri"] == accepted.source_uri
            && source["read"]["text"] == accepted.source_text
    }));
    assert!(
        after_sources
            .iter()
            .all(|source| source["read"]["text"] != rejected_source)
    );
    let accepted_read = read_resource_contents(server, &accepted.source_uri);
    assert_eq!(accepted_read["text"], accepted.source_text);
    assert_eq!(
        search(
            server,
            json!({"query": "analysis rejected text", "scope": "package", "limit": 50}),
        )["structuredContent"]["results"],
        json!([])
    );
    assert_eq!(
        search(
            server,
            json!({"query": "fn answer(value: Int) -> Int", "scope": "package", "limit": 50}),
        )["structuredContent"]["results"],
        json!([])
    );

    let retained_completion =
        server.completion_tool(&json!({"source":"main.veln","line":4,"column":9}));
    assert_eq!(retained_completion, accepted.completion);
    let retained_signature =
        server.signature_help_tool(&json!({"source":"main.veln","line":4,"column":22}));
    assert_eq!(retained_signature, accepted.signature);
    let retained_references = server.references_tool(&json!({
        "source":"main.veln",
        "line":3,
        "column":4,
        "include_declaration":true
    }));
    assert_eq!(
        retained_references["structuredContent"]["references"],
        accepted.references["structuredContent"]["references"]
    );
    let retained_rename = server.rename_tool(&json!({
        "source":"main.veln",
        "line":3,
        "column":4,
        "new_name":"retained_main"
    }));
    assert_eq!(retained_rename, accepted.rename);
    assert_eq!(
        package_publication_state(server, "example/dep", "stable catalog text"),
        accepted.publication
    );
}

fn assert_recovered_package_tool_state(server: &mut Server) {
    let recovered_signature =
        server.signature_help_tool(&json!({"source":"main.veln","line":4,"column":19}));
    assert_eq!(
        recovered_signature["structuredContent"]["signature"]["label"],
        "fn answer(value: Bool) -> Int",
        "{recovered_signature:#}"
    );
    assert_eq!(
        package_publication_state(server, "example/dep", "recovered catalog text")
            ["package_search"]["results"]
            .as_array()
            .unwrap()
            .len(),
        1
    );
}

fn synthetic_dependency_project(identity: &str, body: &str) -> CapturedDependencyProject {
    CapturedDependencyProject {
        package: identity.to_string(),
        source: format!("vendor/{identity}"),
        project: Some(Project {
            root: PathBuf::new(),
            files: vec![SourceFile::new(
                "dep.veln",
                synthetic_dependency_source(body),
            )],
            manifest: Some(parse_manifest_text(
                "veln.toml",
                &synthetic_dependency_manifest(identity),
            )),
        }),
    }
}

fn synthetic_dependency_manifest(identity: &str) -> String {
    format!("[package]\nname = \"{identity}\"\n[lib]\nexports = [\"dep.veln\"]\n")
}

fn synthetic_dependency_source(body: &str) -> String {
    format!("pub fn value() -> Int\n\t# {body}\n\t1\nend\n")
}
