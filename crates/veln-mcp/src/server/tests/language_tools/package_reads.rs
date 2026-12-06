use super::fixtures::{
    write_dependency, write_documented_workspace,
    write_workspace_with_failed_dependency_documentation,
};
use super::resource_state::{package_doc_exact_reads, package_publication_state};
use super::*;

#[test]
fn package_tool_state_preserves_exact_reads_across_refresh_and_replacement() {
    let workspace = TempWorkspace::new("package-tool-refresh-state");
    write_documented_workspace(&workspace);
    let mut server = initialized_server(&workspace);
    assert_eq!(
        server.check_project_tool(&json!({"project":"."}))["isError"],
        false
    );
    let before = package_publication_state(&mut server, "example/dep", "stable catalog text");

    fs::remove_dir_all(workspace.path("vendor/dep")).unwrap();
    write_dependency(&workspace, "changed catalog text");
    refresh_workspace(&mut server);
    assert_eq!(
        package_publication_state(&mut server, "example/dep", "stable catalog text"),
        before
    );

    let definition = server.definition_tool(&json!({"source":"main.veln","line":5,"column":3}));
    assert_eq!(definition["isError"], false, "{definition:#}");
    assert_eq!(
        search(
            &mut server,
            json!({"query": "stable catalog text", "scope": "package", "limit": 50}),
        )["structuredContent"],
        before["package_search"]
    );
    let after_reads = package_doc_exact_reads(&mut server, "example/dep");
    for read in before["documentation_reads"].as_array().unwrap() {
        assert!(after_reads.iter().any(|after| after == read), "{read:#}");
    }
    let changed = package_publication_state(&mut server, "example/dep", "changed catalog text");
    assert_eq!(
        changed["package_search"]["results"]
            .as_array()
            .unwrap()
            .len(),
        1
    );
    assert!(
        changed["documentation_reads"]
            .as_array()
            .unwrap()
            .iter()
            .any(|read| {
                read["text"]
                    .as_str()
                    .unwrap()
                    .contains("changed catalog text")
            })
    );
}

#[test]
fn read_doc_accepts_exact_package_documentation_reads_and_rejects_boundaries() {
    let workspace = TempWorkspace::new("package-tool-read");
    write_documented_workspace(&workspace);
    let mut server = initialized_server(&workspace);
    assert_eq!(
        server.check_project_tool(&json!({"project":"."}))["isError"],
        false
    );
    let before = package_publication_state(&mut server, "example/dep", "stable catalog text");

    let (index_uri, module_uri, declaration_uri) = accepted_package_doc_uris(&mut server);
    assert_dependency_source_is_not_a_document(&mut server);
    for (case, uri) in package_doc_rejection_cases(&index_uri, &module_uri, &declaration_uri) {
        assert_read_doc_resource_not_found(&mut server, case, &uri);
    }
    assert_eq!(
        package_publication_state(&mut server, "example/dep", "stable catalog text"),
        before
    );
}

fn accepted_package_doc_uris(server: &mut Server) -> (String, String, String) {
    let index_uri = package_search_uri(server, "package", "example/dep");
    let index = assert_doc_tool_equals_resource(server, &index_uri);
    let module_uri = linked_package_doc_uri(index["text"].as_str().unwrap(), "/module/");
    let module = assert_doc_tool_equals_resource(server, &module_uri);
    let declaration_uri = linked_package_doc_uri(module["text"].as_str().unwrap(), "/declaration/");
    assert_doc_tool_equals_resource(server, &declaration_uri);
    (index_uri, module_uri, declaration_uri)
}

fn assert_dependency_source_is_not_a_document(server: &mut Server) {
    let source_uri = listed_dependency_source_uri(server);
    let source_read = read_doc(server, &source_uri);
    assert_eq!(source_read["isError"], true);
    assert_eq!(
        source_read["structuredContent"]["code"],
        "resource_not_found"
    );
}

fn package_doc_rejection_cases(
    index_uri: &str,
    module_uri: &str,
    declaration_uri: &str,
) -> Vec<(&'static str, String)> {
    let (snapshot_digest, doc_digest) = package_documentation_uri_digests(index_uri);
    let selected_doc_digest = index_uri
        .split("/documentation/")
        .nth(1)
        .unwrap()
        .split('/')
        .next()
        .unwrap();
    vec![
        (
            "unknown",
            format!(
                "veln-doc:///package/missing%2Fdep/snapshot/{snapshot_digest}/documentation/{doc_digest}/index"
            ),
        ),
        (
            "noncanonical-scheme",
            index_uri.replacen("veln-doc", "VELN-doc", 1),
        ),
        ("noncanonical-path", index_uri.replace("/index", "/Index")),
        (
            "wrong-snapshot",
            index_uri.replace(snapshot_digest, WRONG_DIGEST),
        ),
        (
            "wrong-documentation-digest",
            index_uri.replace(selected_doc_digest, WRONG_DIGEST),
        ),
        (
            "missing-module",
            format!(
                "veln-doc:///package/example%2Fdep/snapshot/{snapshot_digest}/documentation/{doc_digest}/module/missing"
            ),
        ),
        (
            "missing-declaration",
            format!(
                "veln-doc:///package/example%2Fdep/snapshot/{snapshot_digest}/documentation/{doc_digest}/declaration/missing"
            ),
        ),
        ("unpublished-status", index_uri.replace("/index", "/status")),
        (
            "unpublished-module",
            module_uri.replace("/module/", "/module/missing-"),
        ),
        (
            "unpublished-declaration",
            declaration_uri.replace("/declaration/", "/declaration/missing-"),
        ),
        ("query-bearing", format!("{index_uri}?x=1")),
    ]
}

#[test]
fn status_only_package_documentation_is_readable_but_not_searchable() {
    let workspace = TempWorkspace::new("package-tool-status");
    write_workspace_with_failed_dependency_documentation(&workspace);
    let mut server = initialized_server(&workspace);
    assert_eq!(
        server.check_project_tool(&json!({"project":"."}))["isError"],
        false
    );

    let status_uri = listed_package_documentation_status_uri(&mut server);
    let status = assert_doc_tool_equals_resource(&mut server, &status_uri);
    assert!(
        status["text"]
            .as_str()
            .unwrap()
            .contains("package_doc.unresolved_schema_reference")
    );

    let search_result = search(
        &mut server,
        json!({"query": "unresolved_schema_reference", "scope": "package"}),
    );
    assert_eq!(search_result["structuredContent"]["results"], json!([]));
    let unpublished_index = status_uri.replace("/status", "/index");
    let unpublished = read_doc(&mut server, &unpublished_index);
    assert_eq!(unpublished["isError"], true);
    assert_eq!(
        unpublished["structuredContent"]["code"],
        "resource_not_found"
    );
    assert_read_doc_resource_not_found(&mut server, "unpublished-index", &unpublished_index);
    assert_read_doc_resource_not_found(
        &mut server,
        "unpublished-module",
        &status_uri.replace("/status", "/module/missing"),
    );
    assert_read_doc_resource_not_found(
        &mut server,
        "unpublished-declaration",
        &status_uri.replace("/status", "/declaration/missing"),
    );
}

const WRONG_DIGEST: &str = "0000000000000000000000000000000000000000000000000000000000000000";

fn package_documentation_uri_digests(index_uri: &str) -> (&str, &str) {
    let rest = index_uri
        .strip_prefix("veln-doc:///package/example%2Fdep/snapshot/")
        .unwrap();
    let mut parts = rest.split('/');
    let snapshot_digest = parts.next().unwrap();
    assert_eq!(parts.next(), Some("documentation"));
    let documentation_digest = parts.next().unwrap();
    (snapshot_digest, documentation_digest)
}

fn linked_package_doc_uri(text: &str, segment: &str) -> String {
    let mut rest = text;
    while let Some(start) = rest.find("veln-doc:///package/") {
        let after_start = &rest[start..];
        let end = after_start
            .find(|character: char| character == ')' || character.is_whitespace())
            .unwrap_or(after_start.len());
        let uri = &after_start[..end];
        if uri.contains(segment) {
            return uri.to_string();
        }
        rest = &after_start[end..];
    }
    panic!("missing package documentation URI containing {segment}");
}

fn listed_dependency_source_uri(server: &mut Server) -> String {
    server
        .handle_request(json!({"jsonrpc":"2.0","id":"listed-source","method":"resources/list"}))
        .unwrap()["result"]["resources"]
        .as_array()
        .unwrap()
        .iter()
        .find_map(|resource| {
            let uri = resource["uri"].as_str().unwrap();
            uri.starts_with("veln-pkg:///example%2Fdep/snapshot/")
                .then(|| uri.to_string())
        })
        .unwrap()
}

fn listed_package_documentation_status_uri(server: &mut Server) -> String {
    server
        .handle_request(json!({"jsonrpc":"2.0","id":"listed-status","method":"resources/list"}))
        .unwrap()["result"]["resources"]
        .as_array()
        .unwrap()
        .iter()
        .find_map(|resource| {
            let uri = resource["uri"].as_str().unwrap();
            uri.starts_with("veln-doc:///package/example%2Fdep/snapshot/")
                .then(|| uri.to_string())
        })
        .unwrap()
}
