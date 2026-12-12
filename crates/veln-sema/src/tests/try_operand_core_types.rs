use super::*;

#[test]
fn try_locals_keep_the_operand_success_type_instead_of_the_function_result_type() {
    for (declarations, expression) in [
        (
            "fn payload() -> Result<{value: Int}, String>\n Ok({value: 7})\nend\n",
            "payload()?",
        ),
        (
            "fn payload<T>(value: T) -> Result<{value: T}, String>\n Ok({value: value})\nend\n",
            "payload(7)?",
        ),
    ] {
        for annotation in ["", ": {value: Int}"] {
            let source = SourceFile::new(
                "main.veln",
                format!(
                    "{declarations}pub fn main() -> Result<(), String>\n let record{annotation} = {expression}\n let _ = record.value\n Ok(())\nend\n"
                ),
            );
            let parsed = parse(&source);
            assert!(parsed.diagnostics.is_empty(), "{:?}", parsed.diagnostics);
            let lowered = lower_checked_surface_module(&lower_surface_ast(&parsed.tree));
            assert!(lowered.diagnostics.is_empty(), "{:?}", lowered.diagnostics);
            let core = lowered.core.unwrap();
            let main = core
                .functions
                .iter()
                .find(|function| function.name == "main")
                .unwrap();
            let expected = CoreType::Record(vec![("value".into(), CoreType::int())]);
            let CoreStmtKind::Let { ty, expr, .. } = &main.body[0].kind else {
                panic!()
            };
            assert_eq!(ty, &expected);
            assert_eq!(expr.ty, expected);
            let CoreExprKind::Try(inner) = &expr.kind else {
                panic!()
            };
            assert_eq!(
                inner.ty,
                CoreType::result(expected.clone(), CoreType::string())
            );
            let CoreStmtKind::Expr { expr } = &main.body[1].kind else {
                panic!()
            };
            assert_eq!(expr.ty, CoreType::int());
            let ir = lowered.ir.unwrap();
            let main = ir
                .functions
                .iter()
                .find(|function| function.name == "main")
                .unwrap();
            let IrStmtKind::Let { ty, value, .. } = &main.body[0].kind else {
                panic!()
            };
            assert_eq!(ty, &expected);
            assert_eq!(value.ty, expected);
            let IrStmtKind::Expr { value } = &main.body[1].kind else {
                panic!()
            };
            assert_eq!(value.ty, CoreType::int());
        }
    }
}
