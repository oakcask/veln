use super::nominal_annotations::{DECLARATIONS, assert_nominal_invocation};
use super::*;

// Neither the private result nor its caller local has an expected type.
#[test]
fn joint_nominal_annotations_infer_private_results_without_expected_types() {
    for callee in ["consume", "sink", "local"] {
        for annotated in [false, true] {
            for explicit_return in [false, true] {
                let annotation = if annotated {
                    ": fn() -> Int effects [Ask]"
                } else {
                    ""
                };
                let result = if explicit_return { " -> Int" } else { "" };
                let source = format!(
                    "{DECLARATIONS}fn wrapper(){result}\n let local = ((sink))\n {callee}<Int>(begin\n let cb{annotation} = ask\n cb()\n end)\nend\npub fn caller() -> () effects [Ask, stdio]\n let value = wrapper()\n ()\nend\n",
                );
                let module = merged_modules_with_identities(vec![(
                    "main",
                    SourceFile::new("main.veln", &source),
                )]);
                assert_nominal_invocation(&module, "consume", "main::Ask", true, &source);
                assert_inferred_private_result(&module, &source);
            }
        }
    }
}

pub(super) fn assert_inferred_private_result(module: &SurfaceModule, source: &str) {
    let env = TypeEnvironment::from_module(module);
    assert_eq!(
        env.function("wrapper").unwrap().return_type,
        Type::int(),
        "{source}"
    );
    let lowered = lower_checked_surface_module(module);
    assert!(
        lowered.diagnostics.is_empty(),
        "{source}\n{:#?}",
        lowered.diagnostics
    );
    let core = lowered.core.unwrap();
    let ir = lowered.ir.unwrap();
    let caller_ast = module
        .functions
        .iter()
        .find(|f| f.name.as_deref() == Some("caller"))
        .unwrap();
    let caller_name = &env.function_for(caller_ast).unwrap().target_name;
    let caller = core
        .functions
        .iter()
        .find(|f| &f.name == caller_name)
        .unwrap();
    let typed = ir
        .functions
        .iter()
        .find(|f| &f.name == caller_name)
        .unwrap();
    let CoreStmtKind::Let { name, ty, expr } = &caller.body[0].kind else {
        panic!()
    };
    let veln_ir::IrStmtKind::Let { value, .. } = &typed.body[0].kind else {
        panic!()
    };
    assert_eq!(name, "value");
    assert_eq!(ty, &crate::type_lowering::core_type(&Type::int()));
    assert_eq!(&expr.ty, ty);
    assert_eq!(value.ty, expr.ty);
}

#[test]
fn joint_nominal_annotations_infer_imported_private_results() {
    for dependency in [false, true] {
        for callee in ["selected::sink", "local"] {
            let package = if dependency {
                "dependency/pkg"
            } else {
                "consumer/pkg"
            };
            let source = format!(
                "use api as selected{}\neffect Ask\n value() -> String\nend\nfn wrapper()\n let local = ((selected::sink))\n {callee}<Int>(begin\n let cb: fn() -> Int effects [selected::Ask] = selected::ask\n cb()\n end)\nend\npub fn caller() -> () effects [selected::Ask, stdio]\n let value = wrapper()\n ()\nend\n",
                if dependency {
                    " from \"dependency/pkg\""
                } else {
                    ""
                },
            );
            let mut module = package_owned_module(&source, "consumer/pkg", "app");
            extend_surface_module(
                &mut module,
                package_owned_module(DECLARATIONS, package, "api"),
            );
            assert_nominal_invocation(
                &module,
                &format!("{package}::api::consume"),
                &format!("{package}::api::Ask"),
                true,
                &source,
            );
            assert_inferred_private_result(&module, &source);
        }
    }
}

#[test]
fn joint_nominal_annotations_reach_private_call_site_inference() {
    for callee in ["consume", "sink", "local"] {
        let source = format!(
            "{DECLARATIONS}fn relay(value)\n value\nend\nfn invoke(cb) -> Int effects [Ask]\n cb()\nend\nfn select_callback(value)\n value\nend\nfn declared_callback() -> fn() -> Int effects [Ask]\n select_callback(ask)\nend\npub fn caller() -> () effects [Ask, stdio]\n let local = ((sink))\n let cb: fn() -> Int effects [Ask] = ask\n let callback_value = invoke(cb)\n let selected = declared_callback()\n let selected_value = selected()\n let value = relay({callee}<Int>(begin\n let nested: fn() -> Int effects [Ask] = ask\n nested()\n end))\n ()\nend\n",
        );
        let module =
            merged_modules_with_identities(vec![("main", SourceFile::new("main.veln", &source))]);
        let diagnostics = analyze_surface_module(&module);
        assert!(diagnostics.is_empty(), "{source}\n{diagnostics:#?}");
        let env = TypeEnvironment::from_module(&module);
        let relay = env.function("relay").unwrap();
        assert_eq!(relay.params.as_slice(), &[Type::int()]);
        assert_eq!(relay.return_type, Type::int());
        let invoke = env.function("invoke").unwrap();
        let Type::Function { effects, .. } = &invoke.params[0] else {
            panic!()
        };
        assert_eq!(effects, &["main::Ask".to_owned()]);
        let selected = env.function("select_callback").unwrap();
        assert_eq!(selected.params.as_slice(), &[invoke.params[0].clone()]);
        assert_eq!(selected.return_type, invoke.params[0]);
        let lowered = lower_checked_surface_module(&module);
        assert!(
            lowered.diagnostics.is_empty(),
            "{source}\n{:#?}",
            lowered.diagnostics
        );
        assert!(lowered.core.is_some() && lowered.ir.is_some());
    }
}
