use super::cross_package::owned;
use super::*;
use veln_ast::{BodyLineKind, Expr, ExprKind, Function};

const IMPORT: &str = "use main as selected from \"review/dep\"\n";

fn project(dependency: &str, app: &str, shifted: bool, reversed: bool) -> SurfaceModule {
    // Source loading preserves package-relative paths. Align the first calls as
    // well, so only their owners distinguish the two explicit instances.
    let padding = format!(
        "#{}\n{}",
        " ".repeat(IMPORT.len() - 2),
        if shifted { "\n" } else { "" }
    );
    let app = owned(&format!("{IMPORT}{app}"), "review/app", "main");
    let dependency = owned(&format!("{padding}{dependency}"), "review/dep", "main");
    let (mut first, second) = if reversed {
        (dependency, app)
    } else {
        (app, dependency)
    };
    extend_surface_module(&mut first, second);
    first
}

fn wrapper<'a>(module: &'a SurfaceModule, package: &str) -> &'a Function {
    module
        .functions
        .iter()
        .find(|function| {
            function.name.as_deref() == Some("wrapper")
                && function.package_name.as_deref() == Some(package)
        })
        .unwrap()
}

fn callee(function: &Function) -> &Expr {
    let BodyLineKind::Expr { expr } = &function.body[0].kind else {
        panic!()
    };
    let ExprKind::Call { callee, .. } = &expr.kind else {
        panic!()
    };
    callee
}

fn assert_locations(module: &SurfaceModule, shifted: bool) {
    let app = callee(wrapper(module, "review/app"));
    let dependency = callee(wrapper(module, "review/dep"));
    assert_eq!(app.span.file, dependency.span.file);
    assert_eq!(app.span.start.offset, 53);
    assert_eq!(dependency.span.start.offset, 53 + usize::from(shifted));
}

#[test]
fn generic_cross_package_same_source_positions_keep_private_instance_types_in_both_orders() {
    for shifted in [false, true] {
        for reversed in [false, true] {
            let module = project(
                &format!("fn wrapper()\n identity<String>(\"ok\")\nend\npub {IDENTITY}"),
                "fn wrapper()\n selected::identity<Int>(42)\nend\npub fn main() -> Int\n wrapper()\nend\n",
                shifted,
                reversed,
            );
            assert_locations(&module, shifted);
            let diagnostics = analyze_surface_module(&module);
            assert!(diagnostics.is_empty(), "{diagnostics:#?}");
            let env = TypeEnvironment::from_module(&module);
            for (package, expected) in [("review/app", Type::int()), ("review/dep", Type::string())]
            {
                let caller = wrapper(&module, package);
                assert_eq!(env.function_for(caller).unwrap().return_type, expected);
                let instance =
                    crate::call_resolution::generic::type_signature(callee(caller), caller, &env)
                        .unwrap();
                assert_eq!(instance.return_type, expected);
            }
            let lowered = lower_checked_surface_module(&module);
            assert!(lowered.diagnostics.is_empty(), "{:#?}", lowered.diagnostics);
            assert!(lowered.core.is_some());
            assert!(lowered.ir.is_some());
        }
    }
}

#[test]
fn generic_cross_package_same_source_positions_keep_private_effects_in_both_orders() {
    let dependency = format!(
        "fn wrapper()\n identity<Int>(42)\nend\npub {IDENTITY}pub fn emit<T>(value: T) -> T effects [stdio]\n stdio::println(\"body\")\n value\nend\n"
    );
    for shifted in [false, true] {
        for reversed in [false, true] {
            for clause in ["", " effects [stdio]"] {
                let module = project(
                    &dependency,
                    &format!(
                        "fn wrapper()\n selected::emit<Int>(42)\nend\npub fn main() -> Int{clause}\n wrapper()\nend\n"
                    ),
                    shifted,
                    reversed,
                );
                assert_locations(&module, shifted);
                let env = TypeEnvironment::from_module(&module);
                let app = env.function_for(wrapper(&module, "review/app")).unwrap();
                assert_eq!(app.return_type, Type::int());
                assert_eq!(app.effects, ["stdio"]);
                let dependency = env.function_for(wrapper(&module, "review/dep")).unwrap();
                assert_eq!(dependency.return_type, Type::int());
                assert!(dependency.effects.is_empty());
                let diagnostics = analyze_surface_module(&module);
                assert_eq!(
                    diagnostics.len(),
                    usize::from(clause.is_empty()),
                    "{diagnostics:#?}"
                );
                for diagnostic in diagnostics {
                    assert_eq!(diagnostic.id, "effect.missing_public");
                    assert!(diagnostic.message.contains("stdio"));
                    assert_eq!(diagnostic.span.unwrap().start.line, 5);
                }
            }
        }
    }
}

#[test]
fn generic_cross_package_handler_clause_instances_keep_owner_effects() {
    let handler = "effect Read\n get() -> Int\nend\nhandler read() for Read\n get() => ";
    let emit =
        "pub fn emit<T>(value: T) -> T effects [stdio]\n stdio::println(\"body\")\n value\nend\n";
    let dependency = format!("{handler}identity<Int>(42)\nend\npub {IDENTITY}{emit}");
    for reversed in [false, true] {
        let module = project(
            &dependency,
            &format!(
                "{handler}selected::emit<Int>(42)\nend\nfn wrapper()\n handle perform Read::get() with read()\nend\npub fn main() -> Int\n wrapper()\nend\npub fn emit<T>(value: T) -> T effects [stdio]\n stdio::println(\"body\")\n value\nend\n"
            ),
            false,
            reversed,
        );
        let calls = module
            .handlers
            .iter()
            .map(|handler| {
                let ExprKind::Call { callee, .. } = &handler.operation_clauses[0].body.kind else {
                    panic!()
                };
                callee
            })
            .collect::<Vec<_>>();
        assert_eq!(calls[0].span.file, calls[1].span.file);
        assert_eq!(calls[0].span.start.offset, calls[1].span.start.offset);
        let env = TypeEnvironment::from_module(&module);
        let signature = env.function_for(wrapper(&module, "review/app")).unwrap();
        assert_eq!(signature.return_type, Type::int());
        assert_eq!(signature.effects, ["stdio"]);
        let diagnostics = analyze_surface_module(&module);
        assert_eq!(diagnostics.len(), 1, "{diagnostics:#?}");
        assert_eq!(diagnostics[0].id, "effect.missing_public");
    }
}
