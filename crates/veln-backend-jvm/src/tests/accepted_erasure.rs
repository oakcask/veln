use super::*;
use veln_ir::CoreType;

#[test]
fn accepted_erasure_preserves_classfiles_and_discarded_value_execution() {
    // The compiler/backend contract is that an accepted, discarded empty
    // aggregate remains executable; this is not a vector API behavior test.
    let ir = lower_to_ir("pub fn main() -> ()\n let _ = []\n ()\nend\n");
    let IrStmtKind::Expr { value } = &ir.functions[0].body[0].kind else {
        panic!()
    };
    assert_eq!(value.ty, CoreType::vec(CoreType::Erased));

    let mut previous_annotation = ir.clone();
    let IrStmtKind::Expr { value } = &mut previous_annotation.functions[0].body[0].kind else {
        panic!()
    };
    value.ty = CoreType::vec(CoreType::Unknown);
    assert!(matches!(
        veln_ir::verify(&previous_annotation)
            .unwrap_err()
            .as_slice(),
        [veln_ir::IrViolation {
            kind: veln_ir::IrViolationKind::UnknownType,
            ..
        }]
    ));
    let program = generate_classfiles_with_entry(&ir, "main");

    let Some(output) = run_jvm_program_when_java_is_available("accepted-erasure", &program, &[])
    else {
        return;
    };
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    assert!(output.stdout.is_empty());
    assert!(output.stderr.is_empty());
}

#[test]
#[should_panic(expected = "internal compiler error: invalid typed IR")]
fn backend_entry_rejects_corrupt_ir_before_classfile_emission() {
    let mut ir = lower_to_ir("pub fn main() -> ()\n ()\nend\n");
    ir.functions[0].return_type = CoreType::Unknown;
    generate_classfiles_with_entry(&ir, "main");
}
