use super::*;
use crate::semantic_model::Type;

#[test]
fn recv_uses_receiver_payload_before_incomplete_result_context() {
    let segments = vec!["channel".into(), "recv".into()];
    let payload = Type::list(Type::int());
    let receiver = Type::named("Receiver", vec![payload.clone()]);
    for expected in [
        None,
        Some(Type::option(Type::Unknown)),
        Some(Type::option(Type::list(Type::Unknown))),
    ] {
        let (params, result) = crate::effects::concurrency_signature(
            &segments,
            expected.as_ref(),
            Some(&receiver),
            None,
            None,
        )
        .unwrap();
        assert_eq!(params.as_slice(), std::slice::from_ref(&receiver));
        assert_eq!(result, Type::option(payload.clone()));
        let (params, result) = crate::effects::core_concurrency_signature(
            &segments,
            expected
                .as_ref()
                .map(crate::type_lowering::core_type)
                .as_ref(),
            Some(&crate::type_lowering::core_type(&receiver)),
            None,
            None,
        )
        .unwrap();
        assert_eq!(
            params,
            [CoreType::named(
                "Receiver",
                vec![CoreType::named("List", vec![CoreType::int()])]
            )]
        );
        assert_eq!(
            result,
            CoreType::option(CoreType::named("List", vec![CoreType::int()]))
        );
    }
}

#[test]
fn recv_uses_result_context_only_without_known_receiver_item() {
    let segments = vec!["channel".into(), "recv".into()];
    let partial = Type::option(Type::list(Type::Unknown));
    assert_eq!(
        crate::effects::concurrency_signature(&segments, Some(&partial), None, None, None)
            .unwrap()
            .1,
        partial
    );
    let expected = Type::option(Type::string());
    let receiver = Type::named("Receiver", vec![Type::int()]);
    assert_eq!(
        crate::effects::concurrency_signature(
            &segments,
            Some(&expected),
            Some(&receiver),
            None,
            None
        )
        .unwrap()
        .1,
        Type::option(Type::int())
    );
}

#[test]
fn recv_payload_completes_generic_call_under_partial_list_context() {
    let source = SourceFile::new(
        "main.veln",
        concat!(
            "fn choose<T>(value: Option<T>, fallback: T) -> T\n match value\n Some(x) => x\n None => fallback\nend\nend\n",
            "pub fn main(rx: Receiver<List<Int>>) -> Bool effects [concurrency]\n list_is_empty(choose(channel::recv(rx), Nil))\nend\n",
        ),
    );
    let parsed = parse(&source);
    assert!(parsed.diagnostics.is_empty(), "{:#?}", parsed.diagnostics);
    let lowered = lower_checked_surface_module(&lower_surface_ast(&parsed.tree));
    assert!(lowered.diagnostics.is_empty(), "{:#?}", lowered.diagnostics);
    assert!(lowered.ir.is_some());
    let core = lowered.core.unwrap();
    let main = core.functions.iter().find(|f| f.name == "main").unwrap();
    let CoreStmtKind::Return { expr } = &main.body[0].kind else {
        panic!()
    };
    let CoreExprKind::Call { args, .. } = &expr.kind else {
        panic!()
    };
    assert_eq!(args[0].ty, CoreType::named("List", vec![CoreType::int()]));
    let CoreExprKind::Call { args, .. } = &args[0].kind else {
        panic!()
    };
    assert_eq!(
        args[0].ty,
        CoreType::option(CoreType::named("List", vec![CoreType::int()]))
    );
}

#[test]
fn channel_receiver_context_conflicts_match_inferred_generic_calls() {
    for (label, arguments, result, builtin) in [
        ("recv", "rx", "Option<String>", "channel::recv"),
        (
            "pair",
            "rx, rx",
            "Option<{index: Int, value: String}>",
            "channel::select",
        ),
    ] {
        let (signature, body) = if label == "recv" {
            ("rx: Receiver<T>", "channel::recv(rx)")
        } else {
            (
                "rx: Receiver<T>, other: Receiver<T>",
                "channel::select(rx, other)",
            )
        };
        let generic_result = result.replace("String", "T");
        let mut outputs = Vec::new();
        for call in [builtin, "generic"] {
            let input = format!(
                "fn generic<T>({signature}) -> {generic_result} effects [concurrency]\n  {body}\nend\nfn sample(rx: Receiver<Int>) -> () effects [concurrency]\n  let item: {result} = {call}({arguments})\n  ()\nend\n"
            );
            let parsed = parse(&SourceFile::new("main.veln", input));
            assert!(
                parsed.diagnostics.is_empty(),
                "{label}: {:#?}",
                parsed.diagnostics
            );
            let output = lower_checked_surface_module(&lower_surface_ast(&parsed.tree));
            let diagnostic = output.diagnostics.first().expect(label);
            assert_eq!(
                diagnostic.id, "type.mismatch",
                "{label}: {:#?}",
                output.diagnostics
            );
            let start =
                "  let item: ".len() + result.len() + " = ".len() + call.len() + "(".len() + 1;
            assert_diagnostic_span(diagnostic, 5, start, 5, start + 2);
            let note = diagnostic
                .related
                .iter()
                .find(|note| {
                    note.as_object()
                        .and_then(|fields| fields.iter().find(|(key, _)| key == "kind"))
                        .and_then(|(_, value)| value.as_text())
                        == Some("generic_result_context")
                })
                .expect(label);
            fn field<'a>(
                value: &'a veln_diagnostics::JsonValue,
                name: &str,
            ) -> &'a veln_diagnostics::JsonValue {
                &value
                    .as_object()
                    .unwrap()
                    .iter()
                    .find(|(key, _)| key == name)
                    .unwrap()
                    .1
            }
            let span = field(note, "span");
            let start = field(span, "start");
            let end = field(span, "end");
            assert_eq!(field(start, "line").to_json(), "5");
            assert_eq!(field(start, "column").to_json(), "3");
            assert_eq!(field(end, "line").to_json(), "6");
            assert_eq!(field(end, "column").to_json(), "1");
            outputs.push((
                diagnostic.message.to_string(),
                field(note, "message").to_json(),
            ));
        }
        assert_eq!(outputs[0], outputs[1], "{label}");
    }
}
