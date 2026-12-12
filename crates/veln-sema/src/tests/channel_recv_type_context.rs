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
fn recv_retains_partial_context_without_a_receiver_and_concrete_context_wins() {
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
        expected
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
