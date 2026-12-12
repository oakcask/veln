use super::*;

#[test]
fn discarded_dict_updates_keep_the_input_key_and_value_types() {
    for (prefix, standard_package) in [
        ("", false),
        ("prelude::", false),
        ("prelude_builtin::", true),
    ] {
        for operation in [
            format!("{prefix}dict_insert(table, \"key\", 1)"),
            format!("{prefix}dict_remove(table, \"key\")"),
        ] {
            for expression in [
                operation.clone(),
                format!("if true\n {operation}\n else\n table\n end"),
            ] {
                let source = SourceFile::new(
                    "main.veln",
                    format!(
                        "pub fn main(table: Dict<String, Int>) -> ()\n let _ = {expression}\nend\n"
                    ),
                );
                let parsed = parse(&source);
                assert!(parsed.diagnostics.is_empty(), "{:?}", parsed.diagnostics);
                let module = if standard_package {
                    lower_standard_package_callables(&source)
                } else {
                    lower_surface_ast(&parsed.tree)
                };
                let lowered = lower_checked_surface_module(&module);
                assert!(lowered.diagnostics.is_empty(), "{:?}", lowered.diagnostics);
                let core = lowered.core.unwrap();
                let main = core
                    .functions
                    .first()
                    .expect("the fixture contains one function");
                let CoreStmtKind::Expr { expr } = &main.body[0].kind else {
                    panic!()
                };
                assert_eq!(expr.ty, CoreType::dict(CoreType::string(), CoreType::int()));
                let ir = lowered.ir.unwrap();
                let main = ir
                    .functions
                    .first()
                    .expect("the fixture contains one function");
                let IrStmtKind::Expr { value } = &main.body[0].kind else {
                    panic!()
                };
                assert_eq!(
                    value.ty,
                    CoreType::dict(CoreType::string(), CoreType::int())
                );
            }
        }
    }
}
