use veln_core::CoreType;

use super::source_signatures::source_prelude_callback_signatures_from_text;
use super::{
    core_prelude_signature, prelude_signature, prelude_signature_with_input,
    qualified_core_prelude_builtin_signature, qualified_prelude_builtin_signature_with_input,
    qualified_prelude_builtin_signature_with_input_in_package,
};
use crate::adt::type_operations as adt;
use crate::semantic_model::Type;
use crate::type_lowering::core_type;

#[test]
fn prelude_signature_is_gated_by_standard_symbol_descriptor() {
    let (params, return_type) =
        prelude_signature("vec_len", None).expect("standard helper signature");

    assert_eq!(params, vec![Type::vec(Type::Unknown)]);
    assert_eq!(return_type, Type::int());
    assert!(prelude_signature("unknown_helper", None).is_none());
}

#[test]
fn dictionary_prelude_signatures_are_first_order() {
    let expected_dict = Type::dict(Type::string(), Type::int());
    let expected_option = adt::option_type(Type::int());

    for (name, expected, params, return_type) in [
        (
            "dict_get",
            expected_option,
            vec![expected_dict.clone(), Type::string()],
            adt::option_type(Type::int()),
        ),
        (
            "dict_contains",
            Type::bool(),
            vec![expected_dict.clone(), Type::string()],
            Type::bool(),
        ),
        (
            "dict_insert",
            expected_dict.clone(),
            vec![expected_dict.clone(), Type::string(), Type::int()],
            expected_dict.clone(),
        ),
        (
            "dict_remove",
            expected_dict.clone(),
            vec![expected_dict.clone(), Type::string()],
            expected_dict.clone(),
        ),
    ] {
        let (actual_params, actual_return_type) =
            prelude_signature_with_input(name, Some(&expected), Some(&expected_dict))
                .expect("dictionary helper signature");

        assert_eq!(actual_params, params, "{name}");
        assert_eq!(actual_return_type, return_type, "{name}");
        assert!(
            actual_params
                .iter()
                .all(|param| !matches!(param, Type::Function { .. })),
            "{name} should not be treated as a callback helper"
        );
    }
}

#[test]
fn dictionary_map_signature_preserves_input_and_result_shapes() {
    let input = Type::dict(Type::string(), Type::int());
    let mapped = Type::dict(Type::string(), Type::bool());
    assert_dictionary_callback_signature(
        "dict_map",
        mapped.clone(),
        input.clone(),
        vec![
            input,
            Type::function(vec![Type::string(), Type::int()], Type::bool(), Vec::new()),
        ],
        mapped,
    );
}

#[test]
fn dictionary_filter_with_signature_preserves_context_shape() {
    let input = Type::dict(Type::string(), Type::int());
    assert_dictionary_callback_signature(
        "dict_filter_with",
        input.clone(),
        input.clone(),
        vec![
            Type::Unknown,
            input.clone(),
            Type::function(
                vec![Type::Unknown, Type::string(), Type::int()],
                Type::bool(),
                Vec::new(),
            ),
        ],
        input,
    );
}

#[test]
fn dictionary_fold_signature_preserves_accumulator_shape() {
    let input = Type::dict(Type::string(), Type::int());
    assert_dictionary_callback_signature(
        "dict_fold",
        Type::string(),
        input.clone(),
        vec![
            input,
            Type::string(),
            Type::function(
                vec![Type::string(), Type::string(), Type::int()],
                Type::string(),
                Vec::new(),
            ),
        ],
        Type::string(),
    );
}

#[test]
fn dictionary_try_map_with_signature_preserves_context_and_result_shapes() {
    let input = Type::dict(Type::string(), Type::int());
    let mapped = Type::dict(Type::string(), Type::bool());
    let expected = adt::result_type(mapped, Type::int());
    assert_dictionary_callback_signature(
        "dict_try_map_with",
        expected.clone(),
        input.clone(),
        vec![
            Type::Unknown,
            input,
            Type::function(
                vec![Type::Unknown, Type::string(), Type::int()],
                adt::result_type(Type::bool(), Type::int()),
                Vec::new(),
            ),
        ],
        expected,
    );
}

fn assert_dictionary_callback_signature(
    name: &str,
    expected: Type,
    input: Type,
    expected_params: Vec<Type>,
    expected_return_type: Type,
) {
    let (params, return_type) = prelude_signature_with_input(name, Some(&expected), Some(&input))
        .expect("dictionary callback signature");

    assert_eq!(params, expected_params, "{name}");
    assert_eq!(return_type, expected_return_type, "{name}");
}

#[test]
fn core_dictionary_callback_signatures_preserve_context_and_result_shapes() {
    let mapped = CoreType::dict(CoreType::string(), CoreType::bool());
    let expected = CoreType::result(mapped.clone(), CoreType::int());
    let (_, params, return_type) =
        core_prelude_signature("dict_try_map_with", Some(&expected), None)
            .expect("core dictionary callback signature");

    assert_eq!(
        params,
        vec![
            CoreType::Unknown,
            CoreType::dict(CoreType::string(), CoreType::Unknown),
            CoreType::Function {
                params: vec![CoreType::Unknown, CoreType::string(), CoreType::Unknown],
                variadic: None,
                return_type: Box::new(CoreType::result(CoreType::bool(), CoreType::int())),
                effects: Vec::new(),
            },
        ]
    );
    assert_eq!(return_type, expected);
}

#[test]
fn compiler_adapter_fallback_uses_concrete_callback_parameter() {
    let signatures = source_prelude_callback_signatures_from_text(
        "prelude.veln",
        concat!(
            "pub fn future_apply(value: Int, callback: fn(Int, String) -> Bool) -> Bool\n",
            "  callback(value, \"ok\")\n",
            "end\n",
        ),
    );

    let signature = signatures
        .iter()
        .find(|signature| signature.name == "future_apply")
        .expect("future source-backed callback helper should have a fallback signature");

    assert_eq!(
        signature.params,
        vec![
            Type::int(),
            Type::function(vec![Type::int(), Type::string()], Type::bool(), Vec::new())
        ]
    );
    assert_eq!(signature.return_type, Type::bool());
}

#[test]
fn compiler_adapter_fallback_rejects_non_concrete_callback_parameter() {
    let signatures = source_prelude_callback_signatures_from_text(
        "prelude.veln",
        concat!(
            "pub fn future_generic(value: A, callback: fn(A, Int) -> Bool) -> Bool\n",
            "  callback(value, 1)\n",
            "end\n",
        ),
    );

    assert!(
        signatures
            .iter()
            .all(|signature| signature.name != "future_generic"),
        "generic callback parameter should stay outside the fallback"
    );
}

#[test]
fn compiler_adapter_fallback_filters_nested_callback_holes_without_rejecting_other_parameters() {
    let signatures = source_prelude_callback_signatures_from_text(
        "prelude.veln",
        concat!(
            "pub fn named(callback: fn(Option<A>) -> Bool) -> ()\n ()\nend\n",
            "pub fn record(callback: fn({item: A}) -> Bool) -> ()\n ()\nend\n",
            "pub fn nested(callback: fn(fn(Int) -> A) -> Bool) -> ()\n ()\nend\n",
            "pub fn variadic(callback: fn(Int, ...A) -> Bool) -> ()\n ()\nend\n",
            "pub fn result(callback: fn(Int) -> Option<A>) -> ()\n ()\nend\n",
            "pub fn concrete(callback: fn({item: Option<Int>}, ...String) -> Bool) -> ()\n ()\nend\n",
            "pub fn mixed(value: A, pending: fn(A) -> Bool, callback: fn(Int) -> Bool) -> ()\n ()\nend\n",
        ),
    );

    assert_eq!(
        signatures
            .iter()
            .map(|signature| signature.name.as_str())
            .collect::<Vec<_>>(),
        ["concrete", "mixed"],
        "one concrete callback admits a fallback, but a nested hole alone must not"
    );
    assert_eq!(signatures[1].params[0], Type::Unknown);
    assert_eq!(
        signatures[0].params[0],
        Type::Function {
            params: vec![Type::Record(vec![(
                "item".into(),
                Type::option(Type::int())
            )])]
            .into(),
            variadic: Some(Box::new(Type::string())),
            return_type: Box::new(Type::bool()),
            effects: Vec::new(),
        }
    );
}

#[test]
fn surface_and_core_signature_routes_agree_for_each_builtin_family() {
    for (name, expected) in [
        ("float_add", Type::float()),
        (
            "string_parse_int",
            adt::result_type(Type::int(), Type::string()),
        ),
        ("vec_map", Type::vec(Type::string())),
        ("list_map", adt::list_type(Type::string())),
        ("dict_map", Type::dict(Type::string(), Type::bool())),
        ("option_and_then", adt::option_type(Type::string())),
        ("result_map", adt::result_type(Type::string(), Type::int())),
    ] {
        let (surface_params, surface_return) = prelude_signature(name, Some(&expected))
            .unwrap_or_else(|| panic!("surface signature for {name}"));
        let core_expected = core_type(&expected);
        let (_, core_params, core_return) =
            core_prelude_signature(name, Some(&core_expected), None)
                .unwrap_or_else(|| panic!("core signature for {name}"));

        assert_eq!(
            surface_params.iter().map(core_type).collect::<Vec<_>>(),
            core_params,
            "parameters for {name}"
        );
        assert_eq!(core_type(&surface_return), core_return, "return for {name}");
    }
}

#[test]
fn http2_diagnostic_signatures_preserve_preview_representation_across_routes() {
    for (name, preview_type) in [
        (
            "http2_protocol_invalid_payload_length",
            Type::named("ByteView", Vec::new()),
        ),
        (
            "http2_protocol_invalid_payload_length_chunk",
            Type::named("ByteChunk", Vec::new()),
        ),
    ] {
        let segments = vec!["prelude_builtin".to_string(), name.to_string()];
        let (_, surface_params, surface_return) =
            qualified_prelude_builtin_signature_with_input_in_package(
                &segments,
                None,
                None,
                Some(veln_stdlib::PACKAGE_NAME),
            )
            .unwrap_or_else(|| panic!("surface signature for {name}"));
        let (_, core_params, core_return) = qualified_core_prelude_builtin_signature(
            &segments,
            None,
            Some(veln_stdlib::PACKAGE_NAME),
            None,
        )
        .unwrap_or_else(|| panic!("core signature for {name}"));

        assert_eq!(surface_params.last(), Some(&preview_type), "{name}");
        assert_eq!(
            surface_params.iter().map(core_type).collect::<Vec<_>>(),
            core_params,
            "parameters for {name}"
        );
        assert_eq!(core_type(&surface_return), core_return, "return for {name}");
    }
}

#[test]
fn private_filesystem_adapters_require_standard_package_provenance() {
    let segments = vec![
        "prelude_builtin".to_string(),
        "io_provider_scope_owner".to_string(),
    ];

    assert!(qualified_prelude_builtin_signature_with_input(&segments, None, None).is_none());
    assert!(qualified_core_prelude_builtin_signature(&segments, None, None, None).is_none());

    let (_, params, return_type) = qualified_prelude_builtin_signature_with_input_in_package(
        &segments,
        None,
        None,
        Some(veln_stdlib::PACKAGE_NAME),
    )
    .expect("standard package should reach private filesystem adapter");
    assert!(params.is_empty());
    assert_eq!(return_type, Type::named("IoOwner", Vec::new()));

    let (_, core_params, core_return_type) = qualified_core_prelude_builtin_signature(
        &segments,
        None,
        Some(veln_stdlib::PACKAGE_NAME),
        None,
    )
    .expect("standard package core call should reach private filesystem adapter");
    assert!(core_params.is_empty());
    assert_eq!(core_return_type, CoreType::named("IoOwner", Vec::new()));
}

#[test]
fn numeric_conversion_adapters_are_available_only_to_standard_package_source() {
    for (name, param, result) in [
        ("numeric_int_to_float", Type::int(), Type::float()),
        (
            "numeric_float_to_int",
            Type::float(),
            adt::option_type(Type::int()),
        ),
    ] {
        let segments = ["prelude_builtin".to_string(), name.to_string()];
        assert!(prelude_signature(name, None).is_none(), "{name}");
        assert!(core_prelude_signature(name, None, None).is_none(), "{name}");
        for package in [None, Some("app"), Some(veln_stdlib::PACKAGE_NAME)] {
            let allowed = package == Some(veln_stdlib::PACKAGE_NAME);
            let surface = qualified_prelude_builtin_signature_with_input_in_package(
                &segments, None, None, package,
            );
            assert_eq!(
                surface,
                allowed.then(|| (name.to_string(), vec![param.clone()], result.clone())),
                "surface: {name} in {package:?}"
            );
            let core = qualified_core_prelude_builtin_signature(&segments, None, package, None);
            assert_eq!(
                core,
                allowed.then(|| (
                    veln_core::CoreCallTarget::PreludeBuiltin(name.to_string()),
                    vec![core_type(&param)],
                    core_type(&result),
                )),
                "Core: {name} in {package:?}"
            );
        }
    }
}

#[test]
fn filesystem_adapter_contract_does_not_follow_the_callers_expected_type() {
    let segments = vec![
        "prelude_builtin".to_string(),
        "io_provider_scope_owner".to_string(),
    ];
    let expected_writer = Type::named("IoWriter", Vec::new());
    let (_, params, return_type) = qualified_prelude_builtin_signature_with_input_in_package(
        &segments,
        Some(&expected_writer),
        None,
        Some(veln_stdlib::PACKAGE_NAME),
    )
    .expect("standard package should resolve adapter");

    assert!(params.is_empty());
    assert_eq!(return_type, Type::named("IoOwner", Vec::new()));
}

#[test]
fn dict_updates_use_ground_input_context_without_overriding_concrete_expectations() {
    let input = CoreType::dict(CoreType::string(), CoreType::int());
    let concrete = CoreType::dict(CoreType::string(), CoreType::float());
    let partial = CoreType::dict(CoreType::string(), CoreType::Unknown);
    for name in ["dict_insert", "dict_remove"] {
        for expected in [None, Some(&CoreType::Unknown), Some(&partial)] {
            let (_, params, result) = core_prelude_signature(name, expected, Some(&input)).unwrap();
            assert_eq!(result, input);
            assert_eq!(params[0], input);
        }
        let (_, _, result) = core_prelude_signature(name, Some(&concrete), Some(&input)).unwrap();
        assert_eq!(result, concrete);
        let (_, _, result) = core_prelude_signature(name, None, Some(&partial)).unwrap();
        assert!(
            result.contains_unknown(),
            "recovery inputs are not evidence"
        );
    }
    let (_, _, result) = core_prelude_signature("dict_map", None, Some(&input)).unwrap();
    assert!(
        result.contains_unknown(),
        "only type-preserving updates use this context"
    );
}

#[test]
fn dict_lookup_uses_known_input_payload_without_overriding_expected_option() {
    let input = CoreType::dict(CoreType::string(), CoreType::int());
    let partial = CoreType::dict(CoreType::string(), CoreType::Unknown);
    for expected in [
        None,
        Some(&CoreType::Unknown),
        Some(&CoreType::option(CoreType::Unknown)),
    ] {
        let (_, params, result) =
            core_prelude_signature("dict_get", expected, Some(&input)).unwrap();
        assert_eq!(result, CoreType::option(CoreType::int()));
        assert_eq!(params, vec![input.clone(), CoreType::string()]);
    }
    let concrete = CoreType::option(CoreType::float());
    let (_, _, result) = core_prelude_signature("dict_get", Some(&concrete), Some(&input)).unwrap();
    assert_eq!(result, concrete);
    let (_, _, result) = core_prelude_signature("dict_get", None, Some(&partial)).unwrap();
    assert!(
        result.contains_unknown(),
        "lookup cannot manufacture payload evidence"
    );
}
