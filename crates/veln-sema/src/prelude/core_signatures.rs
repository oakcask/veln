use veln_core::{CoreCallTarget, CoreType};

use super::byte_signatures::core_byte_prelude_signature;
use super::core_collection_signatures::core_collection_signature;
use super::core_network_signatures::core_net_system_signature;
use super::core_observation_signatures::{
    core_observation_export_signature, core_production_metric_index_signature,
};
use super::filesystem_signatures::core_filesystem_signature;
use super::source_signatures::compiler_adapter_callback_signature;
use super::surface_signatures::numeric_conversion_signature;
use crate::adt::type_operations as adt;
use crate::source_less_lookup::{
    compiler_adapter_symbol_in_package, prelude_builtin_module, prelude_symbol, standard_module,
};
use crate::standard_symbols::StandardSymbolDescriptor;
use crate::type_lowering::core_type;

pub(crate) fn core_prelude_signature(
    name: &str,
    expected: Option<&CoreType>,
    first: Option<&CoreType>,
) -> Option<(CoreCallTarget, Vec<CoreType>, CoreType)> {
    let descriptor = prelude_symbol(name)?;
    core_compiler_adapter_signature(descriptor, expected, first)
}

fn core_compiler_adapter_signature(
    descriptor: &StandardSymbolDescriptor,
    expected: Option<&CoreType>,
    first: Option<&CoreType>,
) -> Option<(CoreCallTarget, Vec<CoreType>, CoreType)> {
    // Probe platform signatures without cloning a collection expectation.
    let context = expected.unwrap_or(&CoreType::Unknown);
    let signature = core_platform_signature(descriptor.name, context)
        .or_else(|| core_scalar_signature(descriptor.name))
        .or_else(|| core_collection_signature(descriptor.name, expected, first))
        .or_else(|| compiler_adapter_core_callback_signature(descriptor))?;
    Some((
        CoreCallTarget::PreludeBuiltin(descriptor.name.to_string()),
        signature.0,
        signature.1,
    ))
}

fn core_platform_signature(name: &str, expected: &CoreType) -> Option<(Vec<CoreType>, CoreType)> {
    core_http2_join_signature(name, expected)
        .or_else(|| core_observation_export_signature(name, expected))
        .or_else(|| core_production_metric_index_signature(name))
        .or_else(|| core_net_system_signature(name, expected))
        .or_else(|| core_filesystem_signature(name, expected))
}

fn core_http2_join_signature(name: &str, expected: &CoreType) -> Option<(Vec<CoreType>, CoreType)> {
    if name != "http2_join_with_network_cleanup" {
        return None;
    }
    let value =
        adt::core_result_parts(expected).map_or(CoreType::Unknown, |(value, _)| value.clone());
    Some((
        vec![
            CoreType::named("Task", vec![value]),
            CoreType::named("NetStream", vec![]),
            adt::core_option_type(CoreType::named("NetListener", vec![])),
        ],
        expected.clone(),
    ))
}

fn core_scalar_signature(name: &str) -> Option<(Vec<CoreType>, CoreType)> {
    core_prelude_float_signature(name)
        .or_else(|| {
            let (params, result) = numeric_conversion_signature(name)?;
            Some((params.iter().map(core_type).collect(), core_type(&result)))
        })
        .or_else(|| core_byte_prelude_signature(name))
        .or_else(|| core_prelude_string_signature(name))
}

fn compiler_adapter_core_callback_signature(
    descriptor: &StandardSymbolDescriptor,
) -> Option<(Vec<CoreType>, CoreType)> {
    let (params, return_type) = compiler_adapter_callback_signature(descriptor)?;
    Some((
        params.iter().map(core_type).collect(),
        core_type(&return_type),
    ))
}

pub(crate) fn qualified_core_prelude_builtin_signature(
    segments: &[String],
    expected: Option<&CoreType>,
    current_package: Option<&str>,
    first: Option<&CoreType>,
) -> Option<(CoreCallTarget, Vec<CoreType>, CoreType)> {
    let [module, name] = segments else {
        return None;
    };
    if module != prelude_builtin_module() {
        return None;
    }
    core_compiler_adapter_signature(
        compiler_adapter_symbol_in_package(name, current_package)?,
        expected,
        first,
    )
}

pub(crate) fn qualified_core_prelude_signature(
    segments: &[String],
    expected: Option<&CoreType>,
    first: Option<&CoreType>,
) -> Option<(CoreCallTarget, Vec<CoreType>, CoreType)> {
    let [module, name] = segments else {
        return None;
    };
    if module != standard_module() {
        return None;
    }
    core_prelude_signature(name, expected, first)
}

fn core_prelude_float_signature(name: &str) -> Option<(Vec<CoreType>, CoreType)> {
    match name {
        "float_negate" => Some((vec![CoreType::float()], CoreType::float())),
        "float_add" | "float_subtract" | "float_multiply" | "float_divide" => Some((
            vec![CoreType::float(), CoreType::float()],
            CoreType::float(),
        )),
        "float_less" | "float_less_equal" | "float_greater" | "float_greater_equal" => {
            Some((vec![CoreType::float(), CoreType::float()], CoreType::bool()))
        }
        _ => None,
    }
}

fn core_prelude_string_signature(name: &str) -> Option<(Vec<CoreType>, CoreType)> {
    match name {
        "string_contains_nul" => Some((vec![CoreType::string()], CoreType::bool())),
        "string_nul" => Some((vec![], CoreType::string())),
        "string_split_all" => Some((
            vec![CoreType::string(), CoreType::string()],
            adt::core_list_type(CoreType::string()),
        )),
        "string_split_last" => Some((
            vec![CoreType::string(), CoreType::string()],
            adt::core_option_type(CoreType::Record(vec![
                ("left".to_string(), CoreType::string()),
                ("right".to_string(), CoreType::string()),
            ])),
        )),
        "string_split_once" => Some((
            vec![CoreType::string(), CoreType::string()],
            adt::core_option_type(CoreType::Record(vec![
                ("left".to_string(), CoreType::string()),
                ("right".to_string(), CoreType::string()),
            ])),
        )),
        "string_parse_int" => Some((
            vec![CoreType::string()],
            adt::core_result_type(CoreType::int(), CoreType::string()),
        )),
        "int_to_string" => Some((vec![CoreType::int()], CoreType::string())),
        _ => None,
    }
}
