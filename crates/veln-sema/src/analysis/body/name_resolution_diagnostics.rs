use super::*;

impl<'a> FunctionChecker<'a> {
    pub(in crate::analysis) fn push_unresolved_name(
        &mut self,
        node_id: NodeId,
        span: SourceSpan,
        symbol: &str,
        namespace: &'static str,
    ) {
        if self.push_missing_callsite_modifier(node_id, &span, symbol, namespace) {
            return;
        }
        if self.push_schema_primitive_position(node_id, &span, symbol, namespace) {
            return;
        }
        let mut diagnostic = Diagnostic::new(
            "name.unresolved",
            Severity::Error,
            DiagnosticKind::Name,
            format!("unresolved {namespace} `{symbol}`"),
            Some(span),
            JsonValue::object([
                ("phase", JsonValue::string("name")),
                ("node_id", JsonValue::string(node_id.display("name"))),
                ("symbol", JsonValue::string(symbol)),
                ("namespace", JsonValue::string(namespace)),
                ("resolution_status", JsonValue::string("unresolved")),
                ("candidates", JsonValue::array([])),
            ]),
        );
        self.add_legacy_network_migration_notes(&mut diagnostic, symbol, namespace);
        self.diagnostics.push(diagnostic);
    }

    fn push_missing_callsite_modifier(
        &mut self,
        node_id: NodeId,
        span: &SourceSpan,
        symbol: &str,
        namespace: &'static str,
    ) -> bool {
        if !matches!(namespace, "value" | "contract_predicate")
            || symbol != "callsite"
            || self.function.callsite.is_some()
            || !self.supports_callsite_modifier
        {
            return false;
        }
        let mut diagnostic = Diagnostic::new(
            "name.callsite_requires_modifier",
            Severity::Error,
            DiagnosticKind::Name,
            "unresolved `callsite`; the function is missing the `callsite` modifier",
            Some(span.clone()),
            JsonValue::object([
                ("phase", JsonValue::string("name")),
                ("node_id", JsonValue::string(node_id.display("name"))),
                ("symbol", JsonValue::string(symbol)),
                ("namespace", JsonValue::string(namespace)),
                ("resolution_status", JsonValue::string("missing_modifier")),
            ]),
        );
        diagnostic.related.push(JsonValue::object([
            ("kind", JsonValue::string("repair_hint")),
            (
                "message",
                JsonValue::string("Add `callsite` after the function's optional effects clause."),
            ),
            ("span", span_json(&self.function.span)),
        ]));
        self.diagnostics.push(diagnostic);
        true
    }

    fn push_schema_primitive_position(
        &mut self,
        node_id: NodeId,
        span: &SourceSpan,
        symbol: &str,
        namespace: &str,
    ) -> bool {
        if namespace != "value" {
            return false;
        }
        if let Some(primitive) = exact_width_binary_primitive_name(symbol) {
            self.diagnostics
                .push(exact_width_schema_primitive_diagnostic(
                    primitive,
                    None,
                    None,
                    node_id.display("name"),
                    span.clone(),
                    "value_position",
                ));
            return true;
        }
        if lowercase_schema_primitive(symbol).is_none() {
            return false;
        }
        self.diagnostics
            .push(lowercase_schema_primitive_position_diagnostic(
                symbol,
                None,
                None,
                node_id.display("name"),
                span.clone(),
                "value_position",
            ));
        true
    }

    fn add_legacy_network_migration_notes(
        &self,
        diagnostic: &mut Diagnostic,
        symbol: &str,
        namespace: &str,
    ) {
        if namespace != "call_target" || !removed_legacy_network_call(symbol) {
            return;
        }
        if self.environment.uses.iter().any(|use_decl| {
            use_decl.module_name.as_deref() == self.function.module_name.as_deref()
                && use_decl.alias == "net"
        }) {
            return;
        }
        for (kind, message) in [
            (
                "network_import_migration",
                "Import the exported network module with `use net from \"std\"`.",
            ),
            (
                "network_effect_migration",
                "Declare the nominal `net::IO` effect for functions that use network operations.",
            ),
            (
                "network_handler_migration",
                "At the application boundary, handle `net::IO` with `net::system()`.",
            ),
        ] {
            diagnostic.related.push(JsonValue::object([
                ("kind", JsonValue::string(kind)),
                ("message", JsonValue::string(message)),
            ]));
        }
    }

    pub(super) fn push_ambiguous_name(
        &mut self,
        node_id: NodeId,
        span: SourceSpan,
        symbol: &str,
        namespace: &'static str,
    ) {
        self.diagnostics.push(Diagnostic::new(
            "name.ambiguous",
            Severity::Error,
            DiagnosticKind::Name,
            format!("ambiguous {namespace} `{symbol}`"),
            Some(span),
            JsonValue::object([
                ("phase", JsonValue::string("name")),
                ("node_id", JsonValue::string(node_id.display("name"))),
                ("symbol", JsonValue::string(symbol)),
                ("namespace", JsonValue::string(namespace)),
                ("resolution_status", JsonValue::string("ambiguous")),
            ]),
        ));
    }

    pub(super) fn push_ambiguous_constructor_type(
        &mut self,
        node_id: NodeId,
        span: SourceSpan,
        symbol: &str,
        ty: &Type,
    ) {
        self.diagnostics.push(Diagnostic::new(
            "type.inference_ambiguous",
            Severity::Error,
            DiagnosticKind::Type,
            format!("constructor `{symbol}` needs type context"),
            Some(span),
            JsonValue::object([
                ("phase", JsonValue::string("type")),
                ("node_id", JsonValue::string(node_id.display("expr"))),
                ("slot_kind", JsonValue::string("constructor_type")),
                ("constructor", JsonValue::string(symbol)),
                ("inferred_type", JsonValue::string(ty.render())),
                ("constraint", JsonValue::string("constructor_type_context")),
            ]),
        ));
    }

    pub(super) fn push_ambiguous_match_scrutinee_type(
        &mut self,
        node_id: NodeId,
        span: SourceSpan,
        candidates: Vec<String>,
    ) {
        self.diagnostics.push(Diagnostic::new(
            "type.inference_ambiguous",
            Severity::Error,
            DiagnosticKind::Type,
            "match scrutinee type is ambiguous",
            Some(span),
            JsonValue::object([
                ("phase", JsonValue::string("type")),
                ("node_id", JsonValue::string(node_id.display("expr"))),
                ("slot_kind", JsonValue::string("match_scrutinee")),
                (
                    "candidates",
                    JsonValue::array(candidates.into_iter().map(JsonValue::string)),
                ),
                (
                    "constraint",
                    JsonValue::string("match_constructor_pattern_domain"),
                ),
            ]),
        ));
    }

    pub(super) fn push_ambiguous_empty_collection_type(
        &mut self,
        node_id: NodeId,
        span: SourceSpan,
        collection: &str,
        ty: &Type,
    ) {
        self.diagnostics.push(Diagnostic::new(
            "type.inference_ambiguous",
            Severity::Error,
            DiagnosticKind::Type,
            format!("empty {collection} literal needs concrete type context"),
            Some(span),
            JsonValue::object([
                ("phase", JsonValue::string("type")),
                ("node_id", JsonValue::string(node_id.display("expr"))),
                ("slot_kind", JsonValue::string("empty_collection")),
                ("collection", JsonValue::string(collection)),
                ("inferred_type", JsonValue::string(ty.render())),
                (
                    "constraint",
                    JsonValue::string("empty_collection_type_context"),
                ),
            ]),
        ));
    }
}

fn removed_legacy_network_call(symbol: &str) -> bool {
    let Some(name) = symbol.strip_prefix("net::") else {
        return false;
    };
    matches!(
        name,
        "receive_chunk"
            | "send_chunk"
            | "listen"
            | "connect"
            | "accept"
            | "accept_or_end"
            | "accept_until"
            | "accept_until_cancellable"
            | "listener_local_addr"
            | "read_chunk"
            | "stream_local_addr"
            | "stream_peer_addr"
            | "stream_can_read"
            | "stream_can_write"
            | "stream_is_closed"
            | "read_chunk_until"
            | "read_chunk_until_cancellable"
            | "read_chunk_or_end"
            | "write_chunk"
            | "write_chunk_until"
            | "write_chunk_until_cancellable"
            | "write_chunks"
            | "write_chunks_until"
            | "write_chunks_until_cancellable"
            | "shutdown_write"
            | "shutdown_read"
            | "close_stream"
            | "close_listener"
    )
}
