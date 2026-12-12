use super::*;
use crate::call_resolution::generic;
use crate::types::signatures::FunctionSignature;
use veln_ast::{BodyLine, BodyLineKind, Expr, ExprKind, Function};
use veln_core::{CoreFunction, CoreStmt};
use veln_ir::{IrFunction, IrStmt};

pub(super) fn owned(text: &str, package: &str, name: &str) -> SurfaceModule {
    let source = SourceFile::new(format!("{name}.veln"), text);
    let parsed = parse(&source);
    assert!(parsed.diagnostics.is_empty(), "{:#?}", parsed.diagnostics);
    let mut module = veln_ast::lower_surface_ast_with_package_module_identity(
        &parsed.tree,
        package.into(),
        name.into(),
        source.span(veln_source::TextRange::at(0)),
    );
    // Mirror source loading's package-qualified internal import paths.
    for import in &mut module.uses {
        import.name = format!(
            "{}::{}",
            import.package.as_deref().unwrap_or(package),
            import.written_name
        );
    }
    module
}

fn project(api: &str, app: &str) -> SurfaceModule {
    let mut module = owned(app, "consumer/pkg", "app");
    extend_surface_module(&mut module, owned(api, "dependency/pkg", "api"));
    module
}

const IMPORT: &str = "use api as selected from \"dependency/pkg\"\n";

fn caller(module: &SurfaceModule) -> &Function {
    module
        .functions
        .iter()
        .find(|f| f.name.as_deref() == Some("caller"))
        .unwrap()
}

fn owner<'a>(env: &'a TypeEnvironment, caller: &Function, path: &[&str]) -> &'a FunctionSignature {
    let path = path.iter().map(|part| (*part).into()).collect::<Vec<_>>();
    env.function_path_in_owner(
        &path,
        caller.module_name.as_deref(),
        caller.package_name.as_deref(),
    )
    .unwrap()
}

fn assert_distinct_rigid_owners(
    declaration: &FunctionSignature,
    namesake: &FunctionSignature,
) -> Type {
    assert_ne!(declaration.target_name, namesake.target_name);
    assert_ne!(
        declaration.type_parameters[0].identity,
        namesake.type_parameters[0].identity
    );
    let rigid = declaration.params[0].clone();
    assert!(
        matches!(&rigid, Type::Named { identity, .. } if identity.as_ref() == declaration.type_parameters[0].identity)
    );
    rigid
}

fn lowered_caller_functions<'a>(
    core: &'a veln_core::CheckedProgram,
    ir: &'a veln_ir::TypedProgram,
) -> (&'a CoreFunction, &'a IrFunction) {
    let checked = core
        .functions
        .iter()
        .find(|f| f.name.ends_with("::caller") || f.name == "caller")
        .unwrap();
    let typed = ir
        .functions
        .iter()
        .find(|f| f.name == checked.name)
        .unwrap();
    (checked, typed)
}

fn call_callee(line: &BodyLine) -> &Expr {
    let BodyLineKind::Let { expr, .. } = &line.kind else {
        panic!("{line:?}")
    };
    let ExprKind::Call { callee, .. } = &expr.kind else {
        panic!("{expr:?}")
    };
    callee
}

fn assert_instance_signatures(
    callee: &Expr,
    caller: &Function,
    env: &TypeEnvironment,
    declaration: &FunctionSignature,
    expected: &Type,
) {
    let semantic = generic::type_signature(callee, caller, env).unwrap();
    assert_eq!(semantic.params.as_slice(), std::slice::from_ref(expected));
    assert_eq!(&semantic.return_type, expected);
    assert_eq!(semantic.origin.node_id, declaration.node_id);
    assert_eq!(semantic.origin.span.file, declaration.span.file);
    let checked =
        crate::analysis::check_function_body_with_facts(caller, env, &mut Default::default());
    assert!(checked.diagnostics.is_empty(), "{:#?}", checked.diagnostics);
    let signature = checked
        .checked_call_types
        .generic
        .get(&callee.node_id)
        .unwrap()
        .core_signature();
    let expected_core = crate::type_lowering::core_type(expected);
    assert_eq!(
        signature.target,
        CoreCallTarget::Function(declaration.target_name.clone())
    );
    assert_eq!(
        signature.params.as_slice(),
        std::slice::from_ref(&expected_core)
    );
    assert_eq!(signature.return_type, expected_core);
}

fn assert_lowered_call(checked: &CoreStmt, typed: &IrStmt, expected: &CoreType, owner: &str) {
    let CoreStmtKind::Let { expr, .. } = &checked.kind else {
        panic!("{checked:?}")
    };
    assert_eq!(&expr.ty, expected);
    assert!(
        matches!(&expr.kind, CoreExprKind::Call { target: CoreCallTarget::Function(name), .. } if name == owner)
    );
    let veln_ir::IrStmtKind::Let { value, .. } = &typed.kind else {
        panic!("{typed:?}")
    };
    assert_eq!(&value.ty, expected);
    assert!(
        matches!(&value.kind, veln_ir::IrExprKind::Call { target: veln_ir::IrCallTarget::Function(name), .. } if name == owner)
    );
}

#[test]
fn generic_cross_package_instances_keep_binders_and_selected_targets_in_both_orders() {
    for (calls, types) in [
        (
            " let a = selected::identity<Int>(42)\n let b = api::identity<String>(\"ok\")\n",
            [Type::int(), Type::string()],
        ),
        (
            " let a = api::identity<String>(\"ok\")\n let b = selected::identity<Int>(42)\n",
            [Type::string(), Type::int()],
        ),
    ] {
        let module = project(
            &format!("pub {IDENTITY}"),
            &format!("{IMPORT}{IDENTITY}fn caller() -> ()\n{calls} ()\nend\n"),
        );
        let env = TypeEnvironment::from_module(&module);
        let caller = caller(&module);
        let declaration = owner(&env, caller, &["selected", "identity"]);
        let namesake = owner(&env, caller, &["identity"]);
        let rigid = assert_distinct_rigid_owners(declaration, namesake);
        let lowered = lower_checked_surface_module(&module);
        assert!(lowered.diagnostics.is_empty(), "{:#?}", lowered.diagnostics);
        let core = lowered.core.unwrap();
        let ir = lowered.ir.unwrap();
        let (checked, typed) = lowered_caller_functions(&core, &ir);
        for (index, expected) in types.iter().enumerate() {
            let callee = call_callee(&caller.body[index]);
            assert_instance_signatures(callee, caller, &env, declaration, expected);
            assert_lowered_call(
                &checked.body[index],
                &typed.body[index],
                &crate::type_lowering::core_type(expected),
                &declaration.target_name,
            );
        }
        assert_eq!(declaration.params[0], rigid);
        assert_eq!(declaration.return_type, rigid);
    }
}

const NOMINAL_API: &str = concat!(
    "pub type Item\n pub Item\nend\n",
    "type Hidden\n Hidden\nend\n",
    "pub type Boxed<T>\n pub Boxed(value: T)\nend\n",
    "pub fn nested<T>(value: Boxed<Option<Vec<T>>>) -> Boxed<Option<Vec<T>>>\n value\nend\n",
    "pub fn concrete<T>(owned: Item, value: T) -> {owned: Item, item: T}\n {owned: owned, item: value}\nend\n",
    "pub fn identity<T>(value: T) -> T\n value\nend\n",
    "fn hidden<T>(value: T) -> T\n value\nend\n",
);

#[test]
fn generic_cross_package_nominals_resolve_in_their_own_scopes_through_typed_lowering() {
    let module = project(
        NOMINAL_API,
        &format!(
            "{IMPORT}type Item\n Item\nend\nfn caller() -> ()\n\
         let n: selected::Boxed<Option<Vec<Item>>> = selected::nested<Item>(selected::Boxed(Some([Item])))\n\
         let r: {{owned: selected::Item, item: Item}} = selected::concrete<Item>(selected::Item, Item)\n ()\nend\n"
        ),
    );
    let env = TypeEnvironment::from_module(&module);
    let caller = caller(&module);
    let lowered = lower_checked_surface_module(&module);
    assert!(lowered.diagnostics.is_empty(), "{:#?}", lowered.diagnostics);
    let core = lowered.core.unwrap();
    let ir = lowered.ir.unwrap();
    let (checked, typed) = lowered_caller_functions(&core, &ir);
    for (index, expected) in [
        "selected::Boxed<Option<Vec<Item>>>",
        "{owned: selected::Item, item: Item}",
    ]
    .iter()
    .enumerate()
    {
        let expected = env.canonicalize_type_annotation_in_owner(
            crate::type_syntax::parse_type_annotation(expected).unwrap(),
            caller.module_name.as_deref(),
            caller.package_name.as_deref(),
        );
        let callee = call_callee(&caller.body[index]);
        let signature = generic::type_signature(callee, caller, &env).unwrap();
        assert_eq!(signature.return_type, expected);
        let expected_core = crate::type_lowering::core_type(&expected);
        let CoreStmtKind::Let { expr, .. } = &checked.body[index].kind else {
            panic!()
        };
        assert_eq!(expr.ty, expected_core);
        let veln_ir::IrStmtKind::Let { value, .. } = &typed.body[index].kind else {
            panic!()
        };
        assert_eq!(value.ty, expected_core);
    }
}

#[test]
fn generic_cross_package_failures_preserve_pending_locals_and_independent_diagnostics() {
    for rejected in [
        "selected::first<Vec<Int>>(xs, [\"bad\"])",
        "selected::first<Vec<Int>>(xs)",
        "selected::first<Vec<Int>, String>(xs, [\"bad\"])",
        "selected::first<Missing>(xs, missing_value)",
    ] {
        let module = project(
            "pub fn first<T>(first: T, second: T) -> T\n first\nend\n",
            &format!(
                "{IMPORT}fn caller() -> ()\n let xs = []\n let bad = {rejected}\n let good = selected::first<Vec<String>>(xs, [\"good\"])\n let fixed: Vec<String> = xs\n ()\nend\n"
            ),
        );
        let lowered = lower_checked_surface_module(&module);
        assert!(!lowered.diagnostics.is_empty(), "{rejected}");
        assert!(
            lowered
                .diagnostics
                .iter()
                .all(|d| d.span.as_ref().unwrap().start.line == 4),
            "{:#?}",
            lowered.diagnostics
        );
        if rejected.contains("Missing") {
            assert!(
                lowered
                    .diagnostics
                    .iter()
                    .any(|d| d.message.contains("missing_value")),
                "{:#?}",
                lowered.diagnostics
            );
        } else {
            assert!(
                lowered
                    .diagnostics
                    .iter()
                    .any(|d| d.related.iter().any(|r| r.to_json().contains("api.veln"))),
                "{:#?}",
                lowered.diagnostics
            );
        }
        let env = TypeEnvironment::from_module(&module);
        let caller = caller(&module);
        let signature = env
            .function_path_in_owner(
                &["selected".into(), "first".into()],
                caller.module_name.as_deref(),
                caller.package_name.as_deref(),
            )
            .unwrap();
        assert_eq!(signature.params[0], signature.return_type);
        assert!(
            matches!(&signature.return_type, Type::Named { identity, .. } if identity.as_ref() == signature.type_parameters[0].identity)
        );
    }
    let module = project(
        &format!("pub {IDENTITY}"),
        &format!(
            "{IMPORT}fn caller() -> ()\n let xs = []\n let bad: String = selected::identity<Vec<Int>>(xs)\n let good = selected::identity<Vec<String>>(xs)\n let fixed: Vec<String> = xs\n ()\nend\n"
        ),
    );
    let diagnostics = lower_checked_surface_module(&module).diagnostics;
    assert_eq!(diagnostics.len(), 1, "{diagnostics:#?}");
    assert_eq!(diagnostics[0].span.as_ref().unwrap().start.line, 4);
}

#[test]
fn generic_cross_package_nominal_mismatches_and_private_types_are_rejected() {
    let module = project(
        NOMINAL_API,
        &format!(
            "{IMPORT}type Item\n Item\nend\nfn caller(value: Item) -> ()\n\
         let wrong_argument = selected::identity<selected::Item>(value)\n\
         let wrong_owner = selected::concrete<Int>(value, 1)\n\
         let wrong_result: Item = selected::identity<selected::Item>(selected::Item)\n\
         let hidden_type = selected::identity<selected::Hidden>(value)\n\
         let missing_type = selected::identity<Missing>(value)\n\
         let hidden_function = selected::hidden<Int>(1)\n ()\nend\n"
        ),
    );
    let diagnostics = analyze_surface_module(&module);
    for line in [6, 7, 8] {
        assert!(
            diagnostics
                .iter()
                .any(|d| d.id == "type.mismatch" && d.span.as_ref().unwrap().start.line == line),
            "{diagnostics:#?}"
        );
    }
    for name in ["Hidden", "Missing", "hidden"] {
        assert!(
            diagnostics
                .iter()
                .any(|d| d.id == "name.unresolved" && d.message.contains(name)),
            "{diagnostics:#?}"
        );
    }
}

#[test]
fn generic_cross_package_effects_and_private_inference_keep_the_selected_signature() {
    for (clause, failures) in [("", 1), (" effects [stdio]", 0)] {
        let module = project(
            "pub fn emit<T>(value: T) -> T effects [stdio]\n stdio::println(\"body\")\n value\nend\n",
            &format!(
                "{IMPORT}fn wrapper()\n selected::emit<Int>(42)\nend\npub fn main() -> Int{clause}\n wrapper()\nend\n"
            ),
        );
        let diagnostics = analyze_surface_module(&module);
        assert_eq!(diagnostics.len(), failures, "{diagnostics:#?}");
        assert!(diagnostics.iter().all(|d| d.id == "effect.missing_public"));
        let env = TypeEnvironment::from_module(&module);
        assert_eq!(env.function("wrapper").unwrap().return_type, Type::int());
    }
}

#[test]
fn generic_cross_package_definitions_are_rigid_and_recursive_groups_keep_owner_identity() {
    let module = project(
        "pub fn invalid<T>(value: T) -> T\n let bad = value + 1\n value\nend\n",
        &format!(
            "{IMPORT}fn caller() -> ()\n let a = selected::invalid<Int>(1)\n let b = selected::invalid<String>(\"ok\")\n ()\nend\n"
        ),
    );
    let diagnostics = analyze_surface_module(&module);
    assert_eq!(diagnostics.len(), 1, "{diagnostics:#?}");
    assert_eq!(
        diagnostics[0].span.as_ref().unwrap().file.as_str(),
        "api.veln"
    );
    assert_eq!(diagnostics[0].span.as_ref().unwrap().start.line, 2);
    for (argument, value, failures) in [("T", "value", 0), ("Vec<T>", "[value]", 1)] {
        let module = project(
            &format!(
                "use app from \"consumer/pkg\"\npub fn left<T>(value: T) -> ()\n app::right<{argument}>({value})\nend\n"
            ),
            &format!("{IMPORT}pub fn right<U>(value: U) -> ()\n selected::left<U>(value)\nend\n"),
        );
        let diagnostics = analyze_surface_module(&module);
        assert_eq!(diagnostics.len(), failures, "{diagnostics:#?}");
        assert!(
            diagnostics
                .iter()
                .all(|d| d.id == "type.polymorphic_recursion" && !d.related.is_empty())
        );
    }
}
