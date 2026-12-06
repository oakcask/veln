use super::*;
use crate::lowering::lower_surface_module_to_core;
use crate::types::environment::TypeEnvironment;
use std::collections::HashMap;
use veln_core::{CheckedProgram, CoreExpr};

fn schema_source_module(text: &str) -> SurfaceModule {
    let source = SourceFile::new("main.veln", text);
    let parsed = parse(&source);
    assert!(parsed.diagnostics.is_empty(), "{:#?}", parsed.diagnostics);
    lower_surface_ast(&parsed.tree)
}

fn lower_schema_module(module: &SurfaceModule) -> CheckedProgram {
    let environment = TypeEnvironment::from_module(module);
    let lowered = lower_surface_module_to_core(module, &environment, &HashMap::new());
    assert!(lowered.diagnostics.is_empty(), "{:#?}", lowered.diagnostics);
    lowered.program
}

fn returned_expr<'a>(program: &'a CheckedProgram, name: &str) -> &'a CoreExpr {
    let function = program.functions.iter().find(|f| f.name == name).unwrap();
    let CoreStmtKind::Return { expr } = &function.body[0].kind else {
        panic!("expected a returned expression");
    };
    expr
}

#[test]
fn schema_operations_keep_signature_context_and_distinct_core_targets() {
    // Exercise the core boundary directly: holes expose each operand's context
    // without requiring source typechecking to accept an unfinished program.
    let module = schema_source_module(concat!(
        "schema Wire\n  format binary\n  tag: UInt8\nend\n",
        "schema Data\n  values: Vec<Int>\nend\n",
        "schema Plain\n  value: Int where value > 0\nend\n",
        "fn decode_wire() -> ()\n  decode Wire from _ at _\nend\n",
        "fn encode_wire() -> ()\n  encode Wire from _\nend\n",
        "fn encode_data() -> ()\n  encode Data from {values: []}\nend\n",
        "fn validate_plain() -> ()\n  validate Plain from {value: _} at _\nend\n",
    ));
    let program = lower_schema_module(&module);
    for (name, expected_target, expected_args, expected_result) in schema_operation_expectations() {
        let expr = returned_expr(&program, name);
        let CoreExprKind::Call { target, args } = &expr.kind else {
            panic!("expected a schema call: {expr:?}");
        };
        assert_eq!(*target, expected_target, "{name}");
        assert_eq!(
            args.iter().map(|arg| arg.ty.clone()).collect::<Vec<_>>(),
            expected_args,
            "{name}"
        );
        assert_eq!(expr.ty, expected_result, "{name}");
        assert_eq!(expr.span.file.as_str(), "main.veln");
        if name == "encode_data" {
            let CoreExprKind::Record(fields) = &args[0].kind else {
                panic!("expected record argument")
            };
            assert_eq!(fields[0].expr.ty, CoreType::vec(CoreType::int()), "{name}");
        }
    }
}

#[test]
fn missing_schema_signatures_keep_operand_blockers_before_outer_blocker() {
    for (expression, reason, hole_count) in [
        ("decode Missing from _ at _", "schema_decode_expression", 2),
        ("encode Missing from _", "schema_encode_expression", 1),
        (
            "validate Missing from _ at _",
            "schema_validate_expression",
            2,
        ),
    ] {
        let module = schema_source_module(&format!("fn main() -> ()\n  {expression}\nend\n"));
        let veln_ast::BodyLineKind::Expr { expr: source_expr } = &module.functions[0].body[0].kind
        else {
            panic!("expected a source expression")
        };
        let mut holes = Vec::new();
        source_expr
            .for_each_child(&mut |child| holes.push((child.span.start.offset, child.node_id)));
        holes.sort_by_key(|(offset, _)| *offset);
        assert_eq!(holes.len(), hole_count);
        let mut expected = holes
            .into_iter()
            .map(|(_, node_id)| CoreBlocker::Hole { node_id })
            .collect::<Vec<_>>();
        expected.push(CoreBlocker::UnsupportedExpression {
            node_id: source_expr.node_id,
            reason: reason.to_string(),
        });
        let program = lower_schema_module(&module);
        let expr = returned_expr(&program, "main");
        assert_eq!(expr.ty, CoreType::Unknown);
        assert!(matches!(expr.kind, CoreExprKind::Missing));
        assert_eq!(expr.node_id, source_expr.node_id);
        assert_eq!(expr.span, source_expr.span);
        assert_eq!(
            program.readiness,
            CoreReadiness::Blocked(expected),
            "{expression}"
        );
    }
}

type ExpectedSchemaCall = (&'static str, CoreCallTarget, Vec<CoreType>, CoreType);

fn schema_operation_expectations() -> [ExpectedSchemaCall; 4] {
    let wire_value = CoreType::Record(vec![("tag".to_string(), CoreType::int())]);
    let plain_value = CoreType::Record(vec![("value".to_string(), CoreType::int())]);
    let offset = CoreType::named("ByteOffset", vec![]);
    let data_value = CoreType::Record(vec![("values".to_string(), CoreType::vec(CoreType::int()))]);
    [
        (
            "decode_wire",
            CoreCallTarget::SchemaDecodeStep("Wire".to_string()),
            vec![CoreType::named("ByteView", vec![]), offset.clone()],
            CoreType::named("DecodeStep", vec![wire_value.clone()]),
        ),
        (
            "encode_wire",
            CoreCallTarget::SchemaEncode("Wire".to_string()),
            vec![wire_value],
            CoreType::result(
                CoreType::named("ByteChunk", vec![]),
                CoreType::named("EncodeError", vec![]),
            ),
        ),
        (
            "encode_data",
            CoreCallTarget::SchemaNeutralEncode("Data".to_string()),
            vec![data_value.clone()],
            CoreType::result(data_value, CoreType::string()),
        ),
        (
            "validate_plain",
            CoreCallTarget::SchemaRefinementValidate("Plain".to_string()),
            vec![plain_value.clone(), offset],
            CoreType::result(plain_value, CoreType::named("DecodeError", vec![])),
        ),
    ]
}

#[test]
fn unresolved_schema_operations_keep_distinct_recovery_contexts() {
    for (expression, expected_types) in [
        (
            "decode Missing from _ at _",
            vec![Some("ByteView"), Some("ByteOffset")],
        ),
        ("encode Missing from _", vec![None]),
        (
            "validate Missing from _ at _",
            vec![None, Some("ByteOffset")],
        ),
    ] {
        let mut module = schema_source_module(&format!("fn main() -> ()\n  {expression}\nend\n"));
        let veln_ast::BodyLineKind::Expr { expr } = &mut module.functions[0].body[0].kind else {
            unreachable!()
        };
        missing_schema_operands(expr);
        let environment = TypeEnvironment::from_module(&module);
        let lowered = lower_surface_module_to_core(&module, &environment, &HashMap::new());
        let actual = lowered
            .diagnostics
            .iter()
            .map(|diagnostic| {
                assert_eq!(diagnostic.id, "core.missing_expression");
                let veln_diagnostics::JsonValue::Object(details) = &diagnostic.details else {
                    panic!("expected diagnostic details")
                };
                details
                    .iter()
                    .find_map(|(key, value)| (key == "expected_type").then_some(value.clone()))
            })
            .collect::<Vec<_>>();
        let expected = expected_types
            .into_iter()
            .map(|ty| ty.map(veln_diagnostics::JsonValue::string))
            .collect::<Vec<_>>();
        assert_eq!(actual, expected, "{expression}");
    }
}

fn missing_schema_operands(expr: &mut veln_ast::Expr) {
    use veln_ast::ExprKind;
    match &mut expr.kind {
        ExprKind::SchemaDecode { input, base, .. } => {
            input.kind = ExprKind::Missing;
            base.kind = ExprKind::Missing;
        }
        ExprKind::SchemaEncode { value, .. } => value.kind = ExprKind::Missing,
        ExprKind::SchemaValidate { value, base, .. } => {
            value.kind = ExprKind::Missing;
            base.kind = ExprKind::Missing;
        }
        _ => panic!("expected schema operation"),
    }
}
