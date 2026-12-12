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
    let program = generate_classfiles_with_entry(&ir, "main");
    assert_eq!(
        program,
        generate_classfiles_with_entry(&previous_annotation, "main")
    );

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
