use super::*;
use std::collections::BTreeSet;

pub(super) fn package_publication_state(server: &mut Server, identity: &str, query: &str) -> Value {
    let source_resources = dependency_source_resource_state(server, identity);
    let package_search = search(
        server,
        json!({"query": query, "scope": "package", "limit": 50}),
    )["structuredContent"]
        .clone();
    let documentation_reads = package_doc_exact_reads(server, identity);
    json!({
        "source_resources": source_resources,
        "package_search": package_search,
        "documentation_reads": documentation_reads,
    })
}

fn dependency_source_resource_state(server: &mut Server, identity: &str) -> Vec<Value> {
    let prefix = format!("veln-pkg:///{}/snapshot/", identity.replace('/', "%2F"));
    let resources = server
        .handle_request(
            json!({"jsonrpc":"2.0","id":"package-source-state-list","method":"resources/list"}),
        )
        .unwrap()["result"]["resources"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|resource| resource["uri"].as_str().unwrap().starts_with(&prefix))
        .cloned()
        .collect::<Vec<_>>();
    resources
        .into_iter()
        .map(|metadata| {
            let read = read_resource_contents(server, metadata["uri"].as_str().unwrap());
            json!({"metadata": metadata, "read": read})
        })
        .collect()
}

pub(super) fn read_resource_contents(server: &mut Server, uri: &str) -> Value {
    server
        .handle_request(
            json!({"jsonrpc":"2.0","id":"package-source-state-read","method":"resources/read","params":{"uri":uri}}),
        )
        .unwrap()["result"]["contents"][0]
        .clone()
}

pub(super) fn package_doc_exact_reads(server: &mut Server, identity: &str) -> Vec<Value> {
    let mut uris = listed_package_doc_uris(server, identity);
    let index_linked = linked_package_doc_uris(server, uris.iter(), |uri| {
        uri.contains("/module/") || uri.contains("/declaration/")
    });
    uris.extend(index_linked);
    let module_linked = linked_package_doc_uris(
        server,
        uris.iter().filter(|uri| uri.contains("/module/")),
        |uri| uri.contains("/declaration/"),
    );
    uris.extend(module_linked);
    uris.into_iter()
        .map(|uri| assert_doc_tool_equals_resource(server, &uri))
        .collect()
}

fn listed_package_doc_uris(server: &mut Server, identity: &str) -> BTreeSet<String> {
    let prefix = format!(
        "veln-doc:///package/{}/snapshot/",
        identity.replace('/', "%2F")
    );
    server
        .handle_request(
            json!({"jsonrpc":"2.0","id":"package-doc-state-list","method":"resources/list"}),
        )
        .unwrap()["result"]["resources"]
        .as_array()
        .unwrap()
        .iter()
        .filter_map(|resource| {
            let uri = resource["uri"].as_str().unwrap();
            uri.starts_with(&prefix).then(|| uri.to_string())
        })
        .collect()
}

fn linked_package_doc_uris<'a>(
    server: &mut Server,
    source_uris: impl Iterator<Item = &'a String>,
    include: impl Fn(&str) -> bool,
) -> Vec<String> {
    let mut linked = Vec::new();
    for uri in source_uris {
        let read = assert_doc_tool_equals_resource(server, uri);
        linked.extend(
            extract_package_doc_uris(read["text"].as_str().unwrap())
                .into_iter()
                .filter(|uri| include(uri)),
        );
    }
    linked
}

fn extract_package_doc_uris(text: &str) -> BTreeSet<String> {
    let mut uris = BTreeSet::new();
    let mut rest = text;
    while let Some(start) = rest.find("veln-doc:///package/") {
        let after_start = &rest[start..];
        let end = after_start
            .find(|character: char| character == ')' || character.is_whitespace())
            .unwrap_or(after_start.len());
        uris.insert(after_start[..end].to_string());
        rest = &after_start[end..];
    }
    uris
}
