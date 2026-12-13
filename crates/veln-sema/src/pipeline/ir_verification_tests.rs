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
