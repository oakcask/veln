use super::*;

#[test]
fn try_operand_type_drives_numeric_lowering_after_an_unannotated_local() {
    // Dynamic runtime dispatch can hide stale annotations. Check the typed
    // values handed to the backend as well as the executable result.
    let ir = lower_to_ir(concat!(
        "fn operand() -> Result<Float, String>\n Ok(1.5)\nend\n",
        "pub fn main() -> Result<(), String>\n",
        " let value = operand()?\n",
        " let sum = value + 1.0\n",
        " if sum == 2.5\n Ok(())\n",
        " else\n Err(\"incorrect numeric lowering after try\")\n end\nend\n",
    ));
    let main = ir
        .functions
        .iter()
        .find(|function| function.name == "main")
        .unwrap();
    let IrStmtKind::Let { ty, value, .. } = &main.body[1].kind else {
        panic!()
    };
    assert_eq!(ty, &veln_ir::CoreType::float());
    assert_eq!(value.ty, veln_ir::CoreType::float());
    assert!(
        matches!(&value.kind, IrExprKind::Call { target: IrCallTarget::PreludeBuiltin(name), .. } if name == "float_add")
    );
    let program = generate_classfiles_with_entry(&ir, "main");
    let Some(output) = run_jvm_program_when_java_is_available("try-operand-type", &program, &[])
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
