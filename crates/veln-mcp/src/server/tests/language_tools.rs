use super::*;
use crate::language_resources::LanguageTopic;

mod fixtures;
mod navigation_retention;
mod package_reads;
mod package_search;
mod publication_failures;
mod resource_state;

#[test]
fn list_language_topics_returns_the_complete_checked_snapshot_in_uri_order() {
    let workspace = TempWorkspace::new("list-language-topics");
    let mut server = initialized_server_with_embedded_resources(&workspace);

    let listed = list_language_topics(&mut server);
    let topics = listed["structuredContent"]["topics"].as_array().unwrap();
    assert!(!topics.is_empty());
    let uris = topics
        .iter()
        .map(|topic| topic["uri"].as_str().unwrap())
        .collect::<Vec<_>>();
    let mut sorted = uris.clone();
    sorted.sort_by(|left, right| left.as_bytes().cmp(right.as_bytes()));
    assert_eq!(uris, sorted);
    assert!(topics.iter().all(|topic| {
        topic["uri"]
            .as_str()
            .is_some_and(|uri| uri.contains("/language/snapshot/") && uri.contains("/topic/"))
            && topic["title"]
                .as_str()
                .is_some_and(|title| !title.is_empty())
            && topic["summary"]
                .as_str()
                .is_some_and(|summary| !summary.is_empty())
    }));

    for topic in topics {
        let document = assert_doc_tool_equals_resource(&mut server, topic["uri"].as_str().unwrap());
        assert_eq!(document["title"], topic["title"]);
        assert!(
            document["text"]
                .as_str()
                .is_some_and(|text| !text.is_empty())
        );
    }

    refresh_workspace(&mut server);
    assert_eq!(list_language_topics(&mut server), listed);
}

#[test]
fn search_docs_ranks_exact_prefix_and_ties_by_uri_bytes() {
    let workspace = TempWorkspace::new("search-rank");
    let mut server = initialized_server_with_embedded_resources(&workspace);

    let exact = search(&mut server, json!({"query": "schemas", "limit": 3}));
    let exact_results = exact["structuredContent"]["results"].as_array().unwrap();
    assert_eq!(exact_results[0]["title"], "Schemas");
    assert_eq!(exact_results[0]["excerpt"], "schemas");

    let prefix = search(
        &mut server,
        json!({"query": "Types, Inference", "limit": 2}),
    );
    assert_eq!(
        prefix["structuredContent"]["results"][0]["title"],
        "Types, Inference, And Constructors"
    );

    let tied = search(&mut server, json!({"query": "source", "limit": 50}));
    let tied_results = tied["structuredContent"]["results"].as_array().unwrap();
    let uris = tied_results
        .iter()
        .map(|result| result["uri"].as_str().unwrap())
        .collect::<Vec<_>>();
    let mut sorted = uris.clone();
    sorted.sort_by(|left, right| left.as_bytes().cmp(right.as_bytes()));
    assert_eq!(uris, sorted);
}

#[test]
fn search_docs_discovers_cleanup_region_forms() {
    let workspace = TempWorkspace::new("search-cleanup-regions");
    let mut server = initialized_server_with_embedded_resources(&workspace);

    for query in ["begin", "defer"] {
        let result = search(&mut server, json!({"query": query, "limit": 1}));
        let first = &result["structuredContent"]["results"][0];
        assert_eq!(first["title"], "Expressions, Operators, And Patterns");
        assert_eq!(first["excerpt"], query);

        let document = read_doc(&mut server, first["uri"].as_str().unwrap());
        let text = document["structuredContent"]["text"].as_str().unwrap();
        assert!(text.contains("begin_expr"));
        assert!(text.contains("defer_statement"));
        assert!(text.contains("branch_body"));
        assert!(text.contains("Locals do not escape to siblings"));
        assert!(text.contains("inner"));
        assert!(text.contains("static, tooling, and executable surface"));
        assert!(text.contains("remains primary"));
        assert!(text.contains("cleanup failures attach to it in execution order"));
    }
}

#[test]
fn search_docs_discovers_the_published_variant_refinement_contract() {
    let workspace = TempWorkspace::new("search-variant-refinements");
    let mut server = initialized_server_with_embedded_resources(&workspace);

    for query in [
        "function inputs contravariant",
        "control-flow result",
        "runtime erasure",
    ] {
        let result = search(&mut server, json!({"query": query, "limit": 1}));
        let first = &result["structuredContent"]["results"][0];
        assert_eq!(first["title"], "Types, Inference, And Constructors");

        let document = read_doc(&mut server, first["uri"].as_str().unwrap());
        let text = document["structuredContent"]["text"].as_str().unwrap();
        assert!(text.contains("whose variant set is a superset"));
        assert!(text.contains(
            "same comparison recurses through covariant record fields and function results"
        ));
        assert!(text.contains(
            "Named generic arguments use the resolved constructor's selected parameter classifications"
        ));
        assert!(text.contains(
            "Source ADTs use their checked covariant, contravariant, invariant, or irrelevant classifications"
        ));
        assert!(text.contains(
            "compiler-owned immutable `Option<T>`, `Result<T, E>`, `List<T>`, `Vec<T>`, and `Dict<K, V>`"
        ));
        assert!(text.contains("Control-flow result inference applies the same join"));
        assert!(text.contains("Refinements are erased at runtime"));
        assert!(!text.contains("not implemented semantic type behavior"));
    }
}

#[test]
fn search_docs_normalizes_case_unicode_whitespace_tokens_and_limits() {
    let workspace = TempWorkspace::new("search-normalization");
    let mut server = initialized_server_with_embedded_resources(&workspace);

    let folded = search(
        &mut server,
        json!({"query": "SCHEMAS\u{2003}BINARY", "limit": 1}),
    );
    let results = folded["structuredContent"]["results"].as_array().unwrap();
    assert_eq!(results.len(), 1);
    assert_eq!(results[0]["title"], "Schemas");

    assert_eq!(
        veln_project::portable_normalized_case_fold("Straße ﬃ ᾷ").trim(),
        "strasse ffi ᾶι"
    );

    let empty = search(&mut server, json!({"query": "does-not-exist"}));
    assert_eq!(empty["structuredContent"]["results"], json!([]));

    let limited = search(&mut server, json!({"query": "and", "limit": 2.0}));
    assert_eq!(
        limited["structuredContent"]["results"]
            .as_array()
            .unwrap()
            .len(),
        2
    );
    let exponent_limit = search(
        &mut server,
        serde_json::from_str(r#"{"query":"and","limit":1e0}"#).unwrap(),
    );
    assert_eq!(
        exponent_limit["structuredContent"]["results"]
            .as_array()
            .unwrap()
            .len(),
        1
    );

    install_unicode_search_topic(&mut server);
    let normalized = search(
        &mut server,
        json!({"query": "Cafe\u{301}\u{2003}e\u{fb03}cient"}),
    );
    let results = normalized["structuredContent"]["results"]
        .as_array()
        .unwrap();
    assert_eq!(results.len(), 1);
    assert_eq!(results[0]["title"], "Unicode Boundary");
    assert_eq!(
        results[0]["excerpt"],
        "Café efficient handlers preserve matching behavior."
    );
}

#[test]
fn search_docs_uses_field_tiers_token_intersection_and_bounded_excerpts() {
    let workspace = TempWorkspace::new("search-fields");
    let mut server = initialized_server_with_embedded_resources(&workspace);

    let title_or_keyword = search(&mut server, json!({"query": "effect rows"}));
    assert_eq!(
        title_or_keyword["structuredContent"]["results"][0]["title"],
        "Effects And Handlers"
    );
    assert_eq!(
        title_or_keyword["structuredContent"]["results"][0]["excerpt"],
        "Effects And Handlers"
    );

    let summary = search(&mut server, json!({"query": "format-neutral fields"}));
    assert_eq!(
        summary["structuredContent"]["results"][0]["title"],
        "Schemas"
    );
    assert!(
        summary["structuredContent"]["results"][0]["excerpt"]
            .as_str()
            .unwrap()
            .contains("format-neutral")
    );

    let body = search(&mut server, json!({"query": "does not duplicate"}));
    let result = &body["structuredContent"]["results"][0];
    assert_eq!(result["title"], "Expressions, Operators, And Patterns");
    assert!(result["excerpt"].as_str().unwrap().chars().count() <= 160);
    assert_eq!(result["prefix_truncated"], true);
    assert_eq!(result["suffix_truncated"], true);
}

#[test]
fn read_doc_matches_resource_reads_and_rejects_unknown_uris_as_tool_errors() {
    let workspace = TempWorkspace::new("read-doc");
    let mut server = initialized_server_with_embedded_resources(&workspace);
    let list = server
        .handle_request(json!({"jsonrpc":"2.0","id":1,"method":"resources/list"}))
        .unwrap();
    let resources = list["result"]["resources"].as_array().unwrap();
    let index = resources[0].clone();
    let topic = resources
        .iter()
        .find(|resource| resource["name"] == "lexical-structure")
        .unwrap()
        .clone();
    for resource in [index, topic] {
        assert_listed_doc_tool_equals_resource(&mut server, &resource);
    }

    let digest = veln_language_reference::checked_catalog_digest();
    let wrong_digest = "0000000000000000000000000000000000000000000000000000000000000000";
    let rejection_cases = [
        (
            "unknown",
            "veln-doc:///language/snapshot/missing/index".to_string(),
        ),
        (
            "noncanonical",
            format!("veln-doc:///language/snapshot/{digest}/topic/Lexical-Structure"),
        ),
        (
            "wrong-digest",
            format!("veln-doc:///language/snapshot/{wrong_digest}/topic/lexical-structure"),
        ),
        (
            "non-language",
            format!("veln-doc:///package/snapshot/{digest}/index"),
        ),
        (
            "unknown-topic",
            format!("veln-doc:///language/snapshot/{digest}/topic/missing"),
        ),
    ];
    for (case, uri) in rejection_cases {
        assert_read_doc_resource_not_found(&mut server, case, &uri);
    }
}

#[test]
fn language_doc_tools_preserve_state_across_refresh_and_analysis() {
    let workspace = TempWorkspace::new("language-tool-state");
    workspace.write("veln.toml", "");
    workspace.write("main.veln", "pub fn main() -> Int\n\t1\nend\n");
    let mut server = initialized_server_with_embedded_resources(&workspace);

    let before_search =
        search(&mut server, json!({"query": "schema"}))["structuredContent"].clone();
    let uri = before_search["results"][0]["uri"]
        .as_str()
        .unwrap()
        .to_string();
    let before_read = read_doc(&mut server, &uri)["structuredContent"].clone();

    server
        .handle_request(json!({"jsonrpc":"2.0","id":5,"method":"tools/call","params":{"name":"refresh_workspace","arguments":{}}}))
        .unwrap();
    server
        .handle_request(json!({"jsonrpc":"2.0","id":6,"method":"tools/call","params":{"name":"check_project","arguments":{"project":"."}}}))
        .unwrap();

    let after_search = search(&mut server, json!({"query": "schema"}))["structuredContent"].clone();
    let after_read = read_doc(&mut server, &uri)["structuredContent"].clone();
    assert_eq!(after_search, before_search);
    assert_eq!(after_read, before_read);
}

#[test]
fn language_doc_tool_inputs_use_checked_schema_rejection() {
    let workspace = TempWorkspace::new("language-tool-invalid-input");
    let mut server = initialized_server(&workspace);
    for arguments in [
        json!({}),
        json!({"query": ""}),
        json!({"query": " \n\t"}),
        json!({"query": "x".repeat(257)}),
        json!({"query": "schema", "limit": 0}),
        json!({"query": "schema", "limit": 51}),
        json!({"query": "schema", "scope": "other"}),
        json!({"query": "schema", "unknown": true}),
        Value::Null,
    ] {
        let response = server
            .handle_request(json!({"jsonrpc":"2.0","id":1,"method":"tools/call","params":{"name":"search_docs","arguments":arguments}}))
            .unwrap();
        assert_eq!(response["error"]["code"], -32602);
        assert!(response.get("result").is_none());
    }
    for arguments in [
        json!({}),
        json!({"uri": null}),
        json!({"uri": "veln-doc:///language/snapshot/missing/index", "unknown": true}),
        Value::Null,
    ] {
        let response = server
            .handle_request(json!({"jsonrpc":"2.0","id":2,"method":"tools/call","params":{"name":"read_doc","arguments":arguments}}))
            .unwrap();
        assert_eq!(response["error"]["code"], -32602);
        assert!(response.get("result").is_none());
    }
}

fn list_language_topics(server: &mut Server) -> Value {
    server
        .handle_request(json!({"jsonrpc":"2.0","id":"list","method":"tools/call","params":{"name":"list_language_topics","arguments":{}}}))
        .unwrap()["result"]
        .clone()
}

fn search(server: &mut Server, arguments: Value) -> Value {
    server
        .handle_request(json!({"jsonrpc":"2.0","id":"search","method":"tools/call","params":{"name":"search_docs","arguments":arguments}}))
        .unwrap()["result"]
        .clone()
}

fn read_doc(server: &mut Server, uri: &str) -> Value {
    server
        .handle_request(json!({"jsonrpc":"2.0","id":"read","method":"tools/call","params":{"name":"read_doc","arguments":{"uri":uri}}}))
        .unwrap()["result"]
        .clone()
}

fn refresh_workspace(server: &mut Server) {
    server
        .handle_request(json!({"jsonrpc":"2.0","id":"refresh","method":"tools/call","params":{"name":"refresh_workspace","arguments":{}}}))
        .unwrap();
}

fn result_uris(response: &Value) -> Vec<String> {
    response["structuredContent"]["results"]
        .as_array()
        .unwrap()
        .iter()
        .map(|result| result["uri"].as_str().unwrap().to_string())
        .collect()
}

fn result_titles(response: &Value) -> Vec<String> {
    response["structuredContent"]["results"]
        .as_array()
        .unwrap()
        .iter()
        .map(|result| result["title"].as_str().unwrap().to_string())
        .collect()
}

fn package_search_uri(server: &mut Server, scope: &str, query: &str) -> String {
    search(server, json!({"query": query, "scope": scope, "limit": 1}))["structuredContent"]
        ["results"][0]["uri"]
        .as_str()
        .unwrap()
        .to_string()
}

fn assert_doc_tool_equals_resource(server: &mut Server, uri: &str) -> Value {
    let resource = server
        .handle_request(
            json!({"jsonrpc":"2.0","id":"resource-read","method":"resources/read","params":{"uri":uri}}),
        )
        .unwrap();
    let doc = read_doc(server, uri);
    assert_eq!(doc["isError"], false, "{doc:#}");
    let structured = &doc["structuredContent"];
    assert_eq!(structured["uri"], uri);
    assert_eq!(
        structured["mimeType"],
        resource["result"]["contents"][0]["mimeType"]
    );
    assert_eq!(
        structured["text"],
        resource["result"]["contents"][0]["text"]
    );
    structured.clone()
}

fn assert_listed_doc_tool_equals_resource(server: &mut Server, resource: &Value) {
    let uri = resource["uri"].as_str().unwrap();
    let structured = assert_doc_tool_equals_resource(server, uri);
    assert_eq!(structured["name"], resource["name"]);
    assert_eq!(structured["title"], resource["title"]);
    assert_eq!(structured.get("description"), resource.get("description"));
    assert_eq!(structured["mimeType"], resource["mimeType"]);
}

fn assert_read_doc_resource_not_found(server: &mut Server, case: &str, uri: &str) {
    let missing = read_doc(server, uri);
    assert_eq!(missing["isError"], true, "{case}: {missing:#}");
    assert_eq!(
        missing["structuredContent"]["code"], "resource_not_found",
        "{case}: {missing:#}"
    );
    assert_eq!(
        missing["structuredContent"]["details"]["uri"], uri,
        "{case}: {missing:#}"
    );
    assert!(
        missing["structuredContent"].get("text").is_none(),
        "{case}: {missing:#}"
    );
}

fn install_unicode_search_topic(server: &mut Server) {
    server.language_resources = LanguageResources::for_test(
        vec![veln_language_reference::RenderedResource {
            uri: "veln-doc:///language/snapshot/test/index".to_string(),
            name: "language-index".to_string(),
            title: "Veln Language Reference".to_string(),
            description: None,
            mime_type: veln_language_reference::LANGUAGE_REFERENCE_MARKDOWN_MEDIA_TYPE,
            text: "# Veln Language Reference\n".to_string(),
        }],
        vec![LanguageTopic {
            uri: "veln-doc:///language/snapshot/test/topic/unicode-boundary".to_string(),
            id: "unicode-boundary".to_string(),
            title: "Unicode Boundary".to_string(),
            summary: "Search normalization fixture.".to_string(),
            keywords: vec!["normalization".to_string()],
            body: "Café efficient handlers preserve matching behavior.".to_string(),
        }],
    );
}
