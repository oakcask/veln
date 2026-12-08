use super::*;

#[test]
fn markdown_renderer_produces_deterministic_index_and_topic() {
    let rendered = render_language_reference(&mini_catalog("value"), "abc123").unwrap();
    assert_eq!(
        rendered
            .resources
            .iter()
            .map(|resource| resource.uri.as_str())
            .collect::<Vec<_>>(),
        [
            "veln-doc:///language/snapshot/abc123/index",
            "veln-doc:///language/snapshot/abc123/topic/alpha-topic"
        ]
    );
    assert_eq!(
        rendered.resources[0].text,
        "# Veln Language Reference\n\n- [Alpha Topic](veln-doc:///language/snapshot/abc123/topic/alpha-topic) - Alpha summary.\n"
    );
    assert_eq!(
        rendered.resources[1].text,
        concat!(
            "# Alpha Topic\n\n",
            "Alpha summary.\n\n",
            "First paragraph.\n\n",
            "## Grammar\n\n",
            "### Expr\n\n",
            "```ebnf\n",
            "Expr ::= Name\n",
            "```\n\n",
            "## Examples\n\n",
            "### Alpha example\n\n",
            "#### main.veln\n\n",
            "```veln\n",
            "value\n",
            "```\n\n",
            "## Keywords\n\n",
            "- alpha\n\n",
            "## Related Topics\n\n",
        )
    );
}

#[test]
fn markdown_renderer_preserves_entries_within_each_topic_section() {
    let catalog = json!({
        "topics": [{
            "body": ["First paragraph.", "Second paragraph."],
            "examples": [{
                "display_name": "Multiple files",
                "files": [
                    {"path": "main.veln", "source": "main source"},
                    {"path": "support.veln", "source": "support source"}
                ]
            }],
            "grammar": [
                {"name": "Expr", "text": "Expr ::= Name"},
                {"name": "Name", "text": "Name ::= Identifier"}
            ],
            "id": "alpha-topic",
            "keywords": ["alpha", "beta"],
            "related": ["beta-topic", "gamma-topic"],
            "summary": "Alpha summary.",
            "title": "Alpha Topic"
        }]
    })
    .to_string();

    let rendered = render_language_reference(&catalog, "abc123").unwrap();

    assert_eq!(
        rendered.resources[1].text,
        concat!(
            "# Alpha Topic\n\n",
            "Alpha summary.\n\n",
            "First paragraph.\n\n",
            "Second paragraph.\n\n",
            "## Grammar\n\n",
            "### Expr\n\n```ebnf\nExpr ::= Name\n```\n\n",
            "### Name\n\n```ebnf\nName ::= Identifier\n```\n\n",
            "## Examples\n\n",
            "### Multiple files\n\n",
            "#### main.veln\n\n```veln\nmain source\n```\n\n",
            "#### support.veln\n\n```veln\nsupport source\n```\n\n",
            "## Keywords\n\n",
            "- alpha\n",
            "- beta\n\n",
            "## Related Topics\n\n",
            "- [beta-topic](veln-doc:///language/snapshot/abc123/topic/beta-topic)\n",
            "- [gamma-topic](veln-doc:///language/snapshot/abc123/topic/gamma-topic)\n",
        )
    );
}

#[test]
fn markdown_renderer_enforces_resource_byte_limit() {
    let empty = render_language_reference(&mini_catalog(""), "abc123").unwrap();
    let fixed_topic_len = empty.resources[1].text.len();
    let at_limit_source = "a".repeat(LANGUAGE_REFERENCE_RESOURCE_BYTE_LIMIT - fixed_topic_len);
    let at_limit = render_language_reference(&mini_catalog(&at_limit_source), "abc123").unwrap();
    assert_eq!(
        at_limit.resources[1].text.len(),
        LANGUAGE_REFERENCE_RESOURCE_BYTE_LIMIT
    );

    let too_large_source = "a".repeat(LANGUAGE_REFERENCE_RESOURCE_BYTE_LIMIT - fixed_topic_len + 1);
    assert!(render_language_reference(&mini_catalog(&too_large_source), "abc123").is_err());
}

#[test]
fn generated_bundle_excludes_development_provenance() {
    let bytes = checked_catalog_bytes();
    let rendered = render_checked_language_reference().unwrap();
    let contract: Value = serde_json::from_str(SPEC_CONTRACT).unwrap();
    for forbidden in contract["forbidden_fragments"].as_array().unwrap() {
        let forbidden = forbidden.as_str().unwrap();
        assert_no_forbidden_fragment("checked catalog", bytes, forbidden);
        for resource in &rendered.resources {
            assert_no_forbidden_fragment("resource uri", &resource.uri, forbidden);
            assert_no_forbidden_fragment("resource name", &resource.name, forbidden);
            assert_no_forbidden_fragment("resource title", &resource.title, forbidden);
            if let Some(description) = &resource.description {
                assert_no_forbidden_fragment("resource description", description, forbidden);
            }
            assert_no_forbidden_fragment("resource MIME type", resource.mime_type, forbidden);
            assert_no_forbidden_fragment("resource text", &resource.text, forbidden);
        }
    }
}

#[test]
fn checked_types_topic_renders_the_variant_refinement_contract_and_examples() {
    let rendered = render_checked_language_reference().unwrap();
    let topic = rendered
        .resources
        .iter()
        .find(|resource| resource.name == "types-inference-constructors")
        .unwrap();

    for expected in [
        "identifies the singleton set",
        "whose variant set is a superset",
        "Control-flow result inference applies the same join",
        "Same-constructor contributions to the compiler-owned immutable",
        "does not constrain a still-unknown argument of an omitted local or its direct local alias",
        "residual catch-all",
        "erased at runtime",
        "A public type-alias chain whose resolved target is an ADT can qualify a refinement",
        "conflicting alias preferences make the result use the target name",
        "complete refinement union collapses to the base ADT",
        "must expose a visible base ADT and visible selected variants",
        "Publication quarantine propagates through public ADT payload dependencies",
        "ADT variant-refinement call typing",
        "ADT variant-refinement control-flow result joins",
        "Compiler-owned covariant inference",
        "#### main.veln",
        "#### marker.veln",
        "pub type Marker",
        "Compiler-owned covariant inference diagnostics",
        "ADT variant-refinement alias identity and presentation",
        "ADT variant-refinement structural visibility",
        "ADT variant-refinement publication quarantine",
    ] {
        assert!(
            topic.text.contains(expected),
            "rendered types topic must contain `{expected}`"
        );
    }
    assert!(
        !topic
            .text
            .contains("not implemented semantic type behavior")
    );
}

#[test]
fn checked_artifact_has_closed_schema_v1_topics() {
    let value: Value = serde_json::from_str(CHECKED_ARTIFACT).unwrap();
    let contract: Value = serde_json::from_str(SPEC_CONTRACT).unwrap();
    assert_eq!(value["schema_version"], contract["schema_version"]);
    assert_eq!(
        value["generator_contract_version"],
        contract["generator_contract_version"]
    );
    let ids = value["topics"]
        .as_array()
        .unwrap()
        .iter()
        .map(|topic| topic["id"].as_str().unwrap())
        .collect::<Vec<_>>();
    let expected = contract["topic_ids"]
        .as_array()
        .unwrap()
        .iter()
        .map(|topic| topic.as_str().unwrap())
        .collect::<Vec<_>>();
    assert_eq!(ids, expected);
    assert_catalog_contract_shape(&value, &contract);
}

fn assert_catalog_contract_shape(value: &Value, contract: &Value) {
    for key in contract["required_top_level_keys"].as_array().unwrap() {
        assert!(value.get(key.as_str().unwrap()).is_some());
    }
    for topic in value["topics"].as_array().unwrap() {
        assert_topic_contract_shape(topic, contract);
    }
    assert_public_token_contract_shape(value);
    let expected = catalog_digest(CHECKED_ARTIFACT.as_bytes());
    assert_eq!(expected, checked_catalog_digest());
}

fn assert_topic_contract_shape(topic: &Value, contract: &Value) {
    for key in contract["required_topic_keys"].as_array().unwrap() {
        assert!(topic.get(key.as_str().unwrap()).is_some());
    }
    for related in topic["related"].as_array().unwrap() {
        let related = related.as_str().unwrap();
        assert!(
            contract["topic_ids"]
                .as_array()
                .unwrap()
                .iter()
                .any(|id| id.as_str() == Some(related))
        );
    }
    for grammar in topic["grammar"].as_array().unwrap() {
        assert!(
            grammar["name"]
                .as_str()
                .is_some_and(|name| !name.is_empty())
        );
        assert!(
            grammar["text"]
                .as_str()
                .is_some_and(|text| !text.is_empty())
        );
    }
    for example in topic["examples"].as_array().unwrap() {
        assert!(
            example["case"]
                .as_str()
                .is_some_and(|case| !case.is_empty())
        );
        assert!(
            example["display_name"]
                .as_str()
                .is_some_and(|name| !name.is_empty())
        );
        assert!(
            example["files"]
                .as_array()
                .is_some_and(|files| !files.is_empty())
        );
    }
}

fn assert_public_token_contract_shape(value: &Value) {
    for section in ["keywords", "punctuation"] {
        for token in value["public_tokens"][section].as_array().unwrap() {
            assert!(token["kind"].as_str().is_some_and(|kind| !kind.is_empty()));
            assert!(
                token["spelling"]
                    .as_str()
                    .is_some_and(|spelling| !spelling.is_empty())
            );
        }
    }
}

fn assert_no_forbidden_fragment(label: &str, text: &str, forbidden: &str) {
    assert!(
        !text.contains(forbidden),
        "{label} leaked forbidden text {forbidden}"
    );
}

fn mini_catalog(source: &str) -> String {
    json!({
        "generator_contract_version": 1,
        "grammar": {"complete": "Expr ::= Name\n"},
        "public_tokens": {"keywords": [], "punctuation": []},
        "schema_version": 1,
        "topics": [{
            "body": ["First paragraph."],
            "examples": [{
                "case": "check/alpha",
                "display_name": "Alpha example",
                "files": [{"path": "main.veln", "source": source}]
            }],
            "grammar": [{"name": "Expr", "text": "Expr ::= Name"}],
            "id": "alpha-topic",
            "keywords": ["alpha"],
            "related": [],
            "summary": "Alpha summary.",
            "title": "Alpha Topic"
        }]
    })
    .to_string()
}

#[test]
fn lexical_resource_includes_transitive_conditions_and_native_recognition_rules() {
    let resources = render_checked_language_reference().unwrap();
    let lexical = resources
        .resources
        .iter()
        .find(|resource| resource.name == "lexical-structure")
        .unwrap();
    assert!(lexical.text.contains("## Complete Grammar"));
    assert!(
        lexical
            .text
            .contains("predicate_classify_structural_tokens_3 ::=")
    );
    assert!(
        lexical
            .text
            .contains("predicate_collect_type_until_stop_6 ::=")
    );
    assert!(lexical.text.contains("native{branch_line_end"));
    let catalog: Value = serde_json::from_str(checked_catalog_bytes()).unwrap();
    assert!(
        lexical
            .text
            .contains(catalog["grammar"]["complete"].as_str().unwrap())
    );
}
