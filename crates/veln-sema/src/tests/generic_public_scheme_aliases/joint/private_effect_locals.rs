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

#[test]
fn constant_comparison_orbits_complete_locals_only_from_accepted_instances() {
    for omitted_results in [false, true] {
        let source = "fn consume<T, effect E>(x: T) -> Int effects [net]\n 1\nend\n\
            pub fn sink = consume\n\
            fn a() -> Int\n c()\n b()\n sink<fn() -> Int effects [fs, db]>(a)\nend\n\
            fn b() -> Int\n c()\n let xs = []\n\
             sink<fn() -> Int effects [fs, db]>(begin\n\
              evaluate()\n identity<Vec<Int>>(xs)\n a\n end)\n\
             kept<String>(text, xs)\n let fixed: Vec<String> = xs\n 1\nend\n\
            fn c() -> Int\n b()\nend\n\
            fn evaluate() -> () effects [fs]\n ()\nend\n\
            fn identity<T>(x: T) -> T\n x\nend\n\
            fn text(x: String) -> String effects [db]\n x\nend\n\
            fn keep<T, effect R>(f: fn(T) -> T effects [...R], xs: Vec<T>) -> Vec<T> effects [...R]\n xs\nend\n\
            pub fn kept = keep\n";
        let source = if omitted_results {
            source
                .replace("fn a() -> Int", "fn a()")
                .replace("fn b() -> Int", "fn b()")
                .replace("fn c() -> Int", "fn c()")
        } else {
            source.to_owned()
        };
        let parsed = veln_syntax::parse(&SourceFile::new("main.veln", &source));
        assert!(parsed.diagnostics.is_empty());
        let module = veln_ast::lower_surface_ast(&parsed.tree);
        let environment = TypeEnvironment::from_module(&module);
        let function = module
            .functions
            .iter()
            .find(|f| f.name.as_deref() == Some("b"))
            .unwrap();
        let mut interner = VariantDiagnosticInterner::default();
        let mut checker =
            FunctionChecker::for_source_declaration(function, &environment, &mut interner);
        checker.check_body();
        for name in ["xs", "fixed"] {
            let local = checker.bindings.iter().find(|b| b.name == name).unwrap();
            assert_eq!(local.ty, Type::vec(Type::string()), "{source}");
        }
    }
}
