use super::*;
use crate::semantic_model::{GenericCallInstance, RowCallInstance, Type};
use crate::types::TypeEnvironment;

fn module(text: &str) -> SurfaceModule {
    let parsed = parse(&SourceFile::new("main.veln", text));
    assert!(parsed.diagnostics.is_empty(), "{:#?}", parsed.diagnostics);
    lower_surface_ast(&parsed.tree)
}

#[test]
fn accepted_calls_retain_ordinary_arguments_for_all_publication_paths() {
    let module = module(concat!(
        "fn identity<T>(value: T) -> T\n value\nend\n",
        "fn make<A, B>(value: A) -> Option<B>\n None\nend\n",
        "fn caller() -> ()\n",
        " let direct = identity<Int>(1)\n",
        " let scheme = identity\n",
        " let alias = scheme<Float>(1.5)\n",
        " let selected: fn(String) -> String = identity\n",
        " let builtin = option_unwrap_or(None, true)\n",
        " let pending = make(1)\n",
        " let fixed: Option<Float> = pending\n ()\nend\n",
    ));
    let environment = TypeEnvironment::from_module(&module);
    let caller = module.functions.last().unwrap();
    let checked = crate::analysis::check_function_body_with_facts(
        caller,
        &environment,
        &mut Default::default(),
    );
    assert!(checked.diagnostics.is_empty(), "{:#?}", checked.diagnostics);
    let facts = checked.checked_call_types;
    assert_eq!(facts.generic.len(), 4);
    for (line, arguments, result) in [
        (0, vec![Type::int()], Type::int()),
        (2, vec![Type::float()], Type::float()),
        (4, vec![Type::bool()], Type::bool()),
        (
            5,
            vec![Type::int(), Type::float()],
            Type::option(Type::float()),
        ),
    ] {
        let veln_ast::BodyLineKind::Let { expr, .. } = &caller.body[line].kind else {
            panic!()
        };
        let veln_ast::ExprKind::Call { callee, .. } = &expr.kind else {
            panic!()
        };
        let instance = facts.generic.get(&callee.node_id).unwrap();
        assert_eq!(instance.ordinary_arguments.as_types(), arguments);
        assert_eq!(instance.result.as_type(), &result);
        assert!(
            instance
                .params
                .iter()
                .all(crate::semantic_model::type_is_ground)
        );
    }
    let selected = facts.generic_values.values().next().unwrap();
    assert_eq!(selected.ordinary_arguments.as_types(), &[Type::string()]);
    assert_eq!(
        selected.ty.as_type(),
        &Type::function(vec![Type::string()], Type::string(), vec![])
    );
    let lowered = lower_checked_surface_module(&module);
    assert!(lowered.diagnostics.is_empty(), "{:#?}", lowered.diagnostics);
    assert!(lowered.ir.is_some());
}

#[test]
fn accepted_fact_constructors_reject_recovery_slots_in_every_field() {
    let module = module("fn identity<T>(value: T) -> T\n value\nend\n");
    let environment = TypeEnvironment::from_module(&module);
    let function = environment.function("identity").unwrap();
    let admission =
        crate::types::admission::admit(true, true, std::iter::empty(), &vec![], &environment.adts)
            .unwrap();
    for incomplete in [
        Type::Unknown,
        Type::recovery_slot(3),
        Type::InferenceSlot(3),
    ] {
        let nested = Type::option(incomplete);
        assert!(
            GenericCallInstance::try_new(
                &admission,
                function,
                vec![nested.clone()],
                vec![Type::int()].into(),
                Type::int()
            )
            .is_err()
        );
        assert!(
            GenericCallInstance::try_new(
                &admission,
                function,
                vec![Type::int()],
                vec![nested.clone()].into(),
                Type::int()
            )
            .is_err()
        );
        assert!(
            GenericCallInstance::try_new(
                &admission,
                function,
                vec![Type::int()],
                vec![Type::int()].into(),
                nested.clone()
            )
            .is_err()
        );
        assert!(
            RowCallInstance::try_new(&admission, vec![nested.clone()].into(), None, Type::int())
                .is_err()
        );
        assert!(
            RowCallInstance::try_new(
                &admission,
                vec![Type::int()].into(),
                Some(nested.clone()),
                Type::int()
            )
            .is_err()
        );
        assert!(
            RowCallInstance::try_new(&admission, vec![Type::int()].into(), None, nested).is_err()
        );
    }
}

#[test]
fn rejected_calls_publish_no_instance_but_preserve_independent_facts() {
    let module = module(concat!(
        "fn identity<T>(value: T) -> T\n value\nend\n",
        "fn caller() -> ()\n let before = identity(1)\n",
        " let bad = identity<Int>(\"wrong\")\n",
        " let after = identity(\"ok\")\n ()\nend\n",
    ));
    let environment = TypeEnvironment::from_module(&module);
    let checked = crate::analysis::check_function_body_with_facts(
        module.functions.last().unwrap(),
        &environment,
        &mut Default::default(),
    );
    assert!(checked.diagnostics.iter().any(|d| d.id == "type.mismatch"));
    assert_eq!(checked.checked_call_types.generic.len(), 2);
    let mut arguments = checked
        .checked_call_types
        .generic
        .values()
        .map(|fact| fact.ordinary_arguments[0].render())
        .collect::<Vec<_>>();
    arguments.sort();
    assert_eq!(arguments, ["Int", "String"]);
    assert!(lower_checked_surface_module(&module).ir.is_none());
}
