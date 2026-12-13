use super::*;

#[test]
fn protocol_result_failure_diagnostic_projects_duplicate_request_pseudo_header() {
    let protocol_diagnostic = JsonValue::object([
        ("kind", JsonValue::string("protocol_diagnostic")),
        (
            "id",
            JsonValue::string("http2.protocol.invalid_request_header_list"),
        ),
        (
            "byte_offset",
            JsonValue::object([
                ("kind", JsonValue::string("ByteOffset")),
                ("value", JsonValue::Number(12)),
            ]),
        ),
        ("frame_kind", JsonValue::Number(1)),
        ("stream_id", JsonValue::Number(1)),
        ("stream_ref", JsonValue::string("stream")),
        (
            "failed_header_fact",
            JsonValue::string("duplicate_pseudo_header"),
        ),
        ("header_name", JsonValue::string(":method")),
        (
            "decoded_header_names",
            JsonValue::string(":method,:method,:scheme,:path"),
        ),
        ("active_state", JsonValue::string("request-headers")),
        (
            "rule_provenance",
            JsonValue::string("rfc9113_request_pseudo_headers"),
        ),
    ]);
    let failure = TestFailure::result_with_details(
        "HTTP/2 request header list contains duplicate :method at byte offset 12".to_string(),
        None,
        None,
        Some(protocol_diagnostic),
    );

    let diagnostic =
        protocol_result_failure_diagnostic(&failure).expect("protocol diagnostic should project");

    assert_eq!(
        diagnostic.message,
        "request header list contains duplicate :method at byte offset 12"
    );
    assert!(
        diagnostic.related[0]
            .to_json()
            .contains(":method,:method,:scheme,:path")
    );
}

#[test]
fn protocol_result_failure_diagnostic_projects_request_pseudo_header_order() {
    let protocol_diagnostic = JsonValue::object([
        ("kind", JsonValue::string("protocol_diagnostic")),
        (
            "id",
            JsonValue::string("http2.protocol.invalid_request_header_list"),
        ),
        (
            "byte_offset",
            JsonValue::object([
                ("kind", JsonValue::string("ByteOffset")),
                ("value", JsonValue::Number(12)),
            ]),
        ),
        ("frame_kind", JsonValue::Number(1)),
        ("stream_id", JsonValue::Number(1)),
        ("stream_ref", JsonValue::string("stream")),
        (
            "failed_header_fact",
            JsonValue::string("pseudo_header_after_regular_header"),
        ),
        ("header_name", JsonValue::string(":method")),
        (
            "decoded_header_names",
            JsonValue::string("host,:method,:scheme,:path"),
        ),
        ("active_state", JsonValue::string("request-headers")),
        (
            "rule_provenance",
            JsonValue::string("rfc9113_request_pseudo_headers"),
        ),
    ]);
    let failure = TestFailure::result_with_details(
        "HTTP/2 request header list places :method after a regular header at byte offset 12"
            .to_string(),
        None,
        None,
        Some(protocol_diagnostic),
    );

    let diagnostic =
        protocol_result_failure_diagnostic(&failure).expect("protocol diagnostic should project");

    assert_eq!(
        diagnostic.message,
        "request header list places :method after a regular header at byte offset 12"
    );
    assert!(
        diagnostic.related[0]
            .to_json()
            .contains("host,:method,:scheme,:path")
    );
}

#[test]
fn request_header_failures_project_message_decoded_names_and_rule() {
    let cases = [
        (
            "protocol_result_failure_diagnostic_projects_uppercase_request_header_name",
            "ordinary_header_name_not_lowercase",
            "Host",
            ":method,:scheme,:path,Host",
            "rfc9113_field_name_lowercase",
            "request header list contains uppercase ordinary header Host at byte offset 12",
        ),
        (
            "protocol_result_failure_diagnostic_projects_request_connection_specific_header",
            "connection_specific_header",
            "connection",
            ":method,:scheme,:path,connection",
            "rfc9113_connection_specific_header_fields",
            "request header list contains connection-specific header connection at byte offset 12",
        ),
        (
            "protocol_result_failure_diagnostic_projects_request_te_header_value",
            "te_header_value_not_trailers",
            "te",
            ":method,:scheme,:path,te",
            "rfc9113_te_trailers_only",
            "request header list contains te value other than trailers at byte offset 12",
        ),
        (
            "protocol_result_failure_diagnostic_projects_request_scheme_value",
            "scheme_value_not_http_or_https",
            ":scheme",
            ":method,:scheme,:path",
            "rfc9113_request_scheme",
            "request header list contains :scheme value other than http or https at byte offset 12",
        ),
        (
            "protocol_result_failure_diagnostic_projects_empty_request_path_value",
            "path_value_empty",
            ":path",
            ":method,:scheme,:path",
            "rfc9113_request_pseudo_headers",
            "request header list contains empty :path at byte offset 12",
        ),
        (
            "protocol_result_failure_diagnostic_projects_empty_request_method_value",
            "method_value_empty",
            ":method",
            ":method,:scheme,:path",
            "rfc9113_request_pseudo_headers",
            "request header list contains empty :method at byte offset 12",
        ),
        (
            "protocol_result_failure_diagnostic_projects_request_authority_value",
            "authority_value_invalid",
            ":authority",
            ":method,:scheme,:path,:authority",
            "rfc9113_request_authority",
            "request header list contains invalid :authority at byte offset 12",
        ),
    ];
    let mut failures = Vec::new();
    for (name, fact, header, decoded, rule, message) in cases {
        let result = std::panic::catch_unwind(|| {
            let protocol_diagnostic = JsonValue::object([
                ("kind", JsonValue::string("protocol_diagnostic")),
                (
                    "id",
                    JsonValue::string("http2.protocol.invalid_request_header_list"),
                ),
                (
                    "byte_offset",
                    JsonValue::object([
                        ("kind", JsonValue::string("ByteOffset")),
                        ("value", JsonValue::Number(12)),
                    ]),
                ),
                ("frame_kind", JsonValue::Number(1)),
                ("stream_id", JsonValue::Number(1)),
                ("stream_ref", JsonValue::string("stream")),
                ("failed_header_fact", JsonValue::string(fact)),
                ("header_name", JsonValue::string(header)),
                ("decoded_header_names", JsonValue::string(decoded)),
                ("active_state", JsonValue::string("request-headers")),
                ("rule_provenance", JsonValue::string(rule)),
            ]);
            let failure = TestFailure::result_with_details(
                format!("HTTP/2 {message}"),
                None,
                None,
                Some(protocol_diagnostic),
            );

            let diagnostic = protocol_result_failure_diagnostic(&failure)
                .expect("protocol diagnostic should project");

            assert_eq!(diagnostic.message, message);
            assert!(
                diagnostic.related[0].to_json().contains(decoded),
                "missing {decoded} in {:?}",
                diagnostic.related
            );
            assert!(
                diagnostic.related[2].to_json().contains(rule),
                "missing {rule} in {:?}",
                diagnostic.related
            );
        });
        if let Err(error) = result {
            let reason = error
                .downcast_ref::<String>()
                .map(String::as_str)
                .or_else(|| error.downcast_ref::<&str>().copied())
                .unwrap_or("unexpected panic");
            failures.push(format!(
                "{name}: {fact}, {header}, {decoded}, {rule}\nexpected: {message}\n{reason}"
            ));
        }
    }
    assert!(failures.is_empty(), "{}", failures.join("\n\n"));
}
