use super::*;
use veln_ast::lower_surface_ast;
use veln_source::SourceFile;

#[test]
#[should_panic(expected = "internal compiler error: invalid typed IR")]
fn invalid_lowered_ir_is_an_internal_failure_not_a_source_diagnostic() {
    let source = SourceFile::new("main.veln", "fn main() -> Int\n  1\nend\n");
    let module = lower_surface_ast(&veln_syntax::parse(&source).tree);
    let lowered = lower_checked_surface_module(&module);
    assert!(lowered.diagnostics.is_empty());
    let mut ir = lowered.ir.unwrap();
    ir.functions[0].return_type = veln_core::CoreType::Unknown;
    verify_ir(&ir, &TypeEnvironment::from_module(&module));
}

#[test]
fn flattened_handler_operation_parameters_can_shadow_context_parameters() {
    let source = SourceFile::new(
        "main.veln",
        concat!(
            "effect Adjust\n  reset(value: Int) -> Int\nend\n",
            "handler adjust(callback: fn(Int) -> Int) for Adjust\n",
            "  reset(callback) => callback\nend\n"
        ),
    );
    let module = lower_surface_ast(&veln_syntax::parse(&source).tree);
    let lowered = lower_checked_surface_module(&module);
    assert!(lowered.diagnostics.is_empty(), "{:?}", lowered.diagnostics);
    let ir = lowered.ir.unwrap();
    let provider = ir
        .functions
        .iter()
        .find(|function| function.name.contains("reset"))
        .unwrap();
    assert_eq!(
        provider
            .params
            .iter()
            .map(|param| param.name.as_str())
            .collect::<Vec<_>>(),
        ["callback", "callback"]
    );
    veln_ir::verify(&ir).unwrap();
}

#[test]
fn external_arity_uses_packed_variadics_and_retained_callsite_operands() {
    let source = SourceFile::new(
        "main.veln",
        concat!(
            "fn packed(values: ...Int) -> () callsite\n ()\nend\n",
            "fn main() -> ()\n packed(1, 2)\nend\n"
        ),
    );
    let module = lower_surface_ast(&veln_syntax::parse(&source).tree);
    let lowered = lower_checked_surface_module(&module);
    assert!(lowered.diagnostics.is_empty(), "{:?}", lowered.diagnostics);
    let mut ir = lowered.ir.unwrap();
    ir.functions.retain(|function| function.name == "main");
    let symbols = TypeEnvironment::from_module(&module).ir_known_symbols();
    veln_ir::verify_with_symbols(&ir, &symbols).unwrap();
    let (veln_ir::IrStmtKind::Expr { value } | veln_ir::IrStmtKind::Return { value }) =
        &mut ir.functions[0].body.statements[0].kind
    else {
        panic!()
    };
    let veln_ir::IrExprKind::Call { args, .. } = &mut value.kind else {
        panic!()
    };
    assert_eq!(args.len(), 2); // One packed list and one implicit callsite.
    args.pop();
    assert!(matches!(
        veln_ir::verify_with_symbols(&ir, &symbols)
            .unwrap_err()
            .as_slice(),
        [veln_ir::IrViolation {
            kind: veln_ir::IrViolationKind::Arity {
                expected: 2,
                actual: 1,
                ..
            },
            ..
        }]
    ));
}
