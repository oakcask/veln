use super::*;

#[test]
fn joint_public_nested_dependency_adt_instances_lower_to_core_and_ir() {
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../examples/specification/run/generic-joint-public-explicit-aliases");
    let analysis = analyze_project(
        Project::discover(root, &[".".into()]).unwrap(),
        DoctestMode::Exclude,
    );
    assert!(
        analysis.checked_diagnostics().is_empty(),
        "{:#?}",
        analysis.checked_diagnostics()
    );
    let lowered = analysis
        .lower_reachable_entry("main", FunctionKind::Function)
        .lowered;
    assert!(lowered.diagnostics.is_empty(), "{:#?}", lowered.diagnostics);
    let core = lowered
        .core
        .expect("accepted nested ADT calls need checked core");
    assert_eq!(core.readiness, veln_core::CoreReadiness::Complete);
    let ir = veln_ir::lower_checked_core(
        &veln_core::CompleteProgram::try_from(&core).expect("complete core"),
    )
    .expect("accepted dependency-owned nested ADT instances must lower to typed IR");
    assert!(
        lowered.ir.is_some(),
        "pipeline must retain executable typed IR"
    );
    let program = generate_classfiles_with_entry(&ir, "main");
    let methods = class_methods(program.class("VelnProgram.class").unwrap());
    let owner = ir
        .functions
        .iter()
        .find(|f| f.name.ends_with("::api::bounded"))
        .unwrap();
    assert_shared_object_method(&methods, owner, 2);
}

#[test]
fn joint_public_nested_dependency_adt_let_instances_keep_owner_types_and_callback_row() {
    // Match-free reproductions distinguish instance lowering from pattern
    // lowering. Exercise both a dependency re-export and a local public alias
    // whose ordinary argument is still owned by the dependency.
    for (payload, value, payload_type) in [
        (
            "Vec<Int>",
            "[1, 2]",
            veln_core::CoreType::vec(veln_core::CoreType::int()),
        ),
        (
            "Option<Vec<Int>>",
            "Some([1, 2])",
            veln_core::CoreType::option(veln_core::CoreType::vec(veln_core::CoreType::int())),
        ),
        (
            "fn(Int, Int) -> Int",
            "plus",
            veln_core::CoreType::Function {
                params: vec![veln_core::CoreType::int(), veln_core::CoreType::int()],
                variadic: None,
                return_type: Box::new(veln_core::CoreType::int()),
                effects: vec![],
            },
        ),
        (
            "{a: Int, b: Int}",
            "{a: 12, b: 34}",
            veln_core::CoreType::Record(vec![
                ("a".into(), veln_core::CoreType::int()),
                ("b".into(), veln_core::CoreType::int()),
            ]),
        ),
    ] {
        for alias in ["channel::exported", "local"] {
            let project = nested_let_project(payload, value, alias);
            let core = checked_nested_let(project, payload, alias);
            let nested = veln_core::CoreType::named("Item", vec![payload_type.clone()]);
            let callback = nested_callback_type(&nested);
            let owner = nested_let_owner(&core, alias);
            assert_nested_let_core(&core, &nested, &callback, &owner);
            let ir = veln_ir::lower_checked_core(
                &veln_core::CompleteProgram::try_from(&core).expect("complete core"),
            )
            .expect("accepted let initializer must lower");
            assert_nested_let_ir(&ir, &nested, &callback, &owner);
            assert_nested_let_shared_body(&ir, &owner);
        }
    }
}

fn nested_let_project(payload: &str, value: &str, alias: &str) -> Project {
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../examples/specification/run/generic-joint-public-explicit-aliases");
    let mut project = Project::discover(root, &[".".into()]).unwrap();
    let main = project
        .files
        .iter_mut()
        .find(|file| file.path().as_str() == "main.veln")
        .unwrap();
    *main = SourceFile::new(
        "main.veln",
        format!(
            "use facade as channel from \"example/library\"\n\
                 fn apply<T, U, effect E>(f: fn(T) -> U effects [...E], x: T) -> U effects [...E]\n f(x)\nend\n\
                 pub fn local = apply\n\
                 fn plus(a: Int, b: Int) -> Int\n a + b\nend\n\
                 fn keep(x: channel::Item<{payload}>) -> channel::Item<{payload}> effects [stdio]\n stdio::println(\"callback\")\n x\nend\n\
                 pub fn main() -> () effects [stdio]\n\
                  let result: channel::Item<{payload}> = {alias}<channel::Item<{payload}>, channel::Item<{payload}>>(keep, channel::Item({value}))\n ()\nend\n"
        ),
    );
    project
}

fn nested_callback_type(nested: &veln_core::CoreType) -> veln_core::CoreType {
    veln_core::CoreType::Function {
        params: vec![nested.clone()],
        variadic: None,
        return_type: Box::new(nested.clone()),
        effects: vec!["stdio".into()],
    }
}

fn nested_let_owner(core: &veln_core::CheckedProgram, alias: &str) -> String {
    if alias == "local" {
        // The full application also declares support::apply. Pruning
        // its body must not rename the retained main-module declaration.
        "main::apply".to_string()
    } else {
        let owner = core
            .functions
            .iter()
            .find(|f| f.name.ends_with("::api::bounded"))
            .unwrap()
            .name
            .clone();
        assert!(owner.contains("example/library"), "{owner}");
        owner
    }
}

fn assert_nested_let_core(
    core: &veln_core::CheckedProgram,
    nested: &veln_core::CoreType,
    callback: &veln_core::CoreType,
    owner: &str,
) {
    let main = core.functions.iter().find(|f| f.name == "main").unwrap();
    let veln_core::CoreStmtKind::Let { expr, .. } = &main.body[0].kind else {
        panic!("expected result initializer")
    };
    assert_eq!(&expr.ty, nested);
    let veln_core::CoreExprKind::Call { target, args } = &expr.kind else {
        panic!("expected call")
    };
    assert!(
        matches!(target, veln_core::CoreCallTarget::CallbackBoundary { target: veln_core::CoreCallbackTarget::Function(name), .. } if name == owner),
        "expected callback owner {owner}"
    );
    assert_eq!(args.len(), 2);
    assert_eq!(&args[0].ty, callback);
    assert_eq!(&args[1].ty, nested);
}

fn assert_nested_let_ir(
    ir: &veln_ir::TypedProgram,
    nested: &veln_core::CoreType,
    callback: &veln_core::CoreType,
    owner: &str,
) {
    let main = ir.functions.iter().find(|f| f.name == "main").unwrap();
    let veln_ir::IrStmtKind::Let { value, .. } = &main.body[0].kind else {
        panic!("expected IR result initializer")
    };
    assert_eq!(&value.ty, nested);
    let veln_ir::IrExprKind::Call { target, args } = &value.kind else {
        panic!("expected IR call")
    };
    assert!(
        matches!(target, veln_ir::IrCallTarget::CallbackBoundary { target: veln_ir::IrCallbackTarget::Function(name), .. } if name == owner)
    );
    assert_eq!(args.len(), 2);
    assert_eq!(&args[0].ty, callback);
    assert_eq!(&args[1].ty, nested);
}

fn checked_nested_let(project: Project, payload: &str, alias: &str) -> veln_core::CheckedProgram {
    let analysis = analyze_project(project, DoctestMode::Exclude);
    assert!(
        analysis.checked_diagnostics().is_empty(),
        "{payload} {alias}: {:#?}",
        analysis.checked_diagnostics()
    );
    let lowered = analysis
        .lower_reachable_entry("main", FunctionKind::Function)
        .lowered;
    assert!(lowered.diagnostics.is_empty(), "{:#?}", lowered.diagnostics);
    let core = lowered.core.unwrap();
    assert_eq!(core.readiness, veln_core::CoreReadiness::Complete);
    core
}

fn assert_nested_let_shared_body(ir: &veln_ir::TypedProgram, owner: &str) {
    let program = generate_classfiles_with_entry(ir, "main");
    let methods = class_methods(program.class("VelnProgram.class").unwrap());
    let owner = ir.functions.iter().find(|f| f.name == owner).unwrap();
    assert_shared_object_method(&methods, owner, 2);
}
