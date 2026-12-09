// Compile at the checker boundary to observe the actual local type, rather
// than treating an incomplete-inference diagnostic as the state itself.
use super::*;
use veln_source::SourceFile;

#[test]
fn rejected_joint_private_results_leave_caller_locals_unresolved() {
    for inferred in [false, true] {
        for accepted in [false, true] {
            let source = format!(
                "pub effect Ask\n value() -> Int\nend\npub effect Other\n value() -> Int\nend\n\
                 fn ask() -> Int{}\n perform Ask::value()\nend\n\
                 fn consume<T, effect E>(x: T) -> T effects [net]\n x\nend\npub fn sink = consume\n\
                 fn wrapper()\n sink<Int>(begin\n let cb: fn() -> Int effects [{}] = ask\n cb()\n end)\nend\n\
                 pub fn caller() -> () effects [Ask, Other{}]\n let value = wrapper()\n ()\nend\n",
                if inferred { "" } else { " effects [Ask]" },
                if accepted { "Ask" } else { "Other" },
                if accepted { ", net" } else { "" },
            );
            let parsed = veln_syntax::parse(&SourceFile::new("main.veln", &source));
            assert!(parsed.diagnostics.is_empty());
            let module = veln_ast::lower_surface_ast(&parsed.tree);
            let environment = TypeEnvironment::from_module(&module);
            let caller = module
                .functions
                .iter()
                .find(|f| f.name.as_deref() == Some("caller"))
                .unwrap();
            let mut interner = VariantDiagnosticInterner::default();
            let mut checker =
                FunctionChecker::for_source_declaration(caller, &environment, &mut interner);
            checker.check_body();
            let value = checker.bindings.iter().find(|b| b.name == "value").unwrap();
            assert_eq!(
                value.ty,
                if accepted { Type::int() } else { Type::Unknown },
                "{source}"
            );
        }
    }
}
