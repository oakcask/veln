use std::collections::BTreeSet;

use crate::source_less_names::{
    InvalidStandardSymbolCase, InvalidStandardSymbolReason, SourceLessNameClass,
    validate_bare_source_less_lookup_segment, validate_source_less_lookup_segment,
};

mod compiler_adapter_support;
mod qualified_descriptors;

#[cfg(test)]
use compiler_adapter_support::COMPILER_ADAPTER_NAMES;
pub(crate) use compiler_adapter_support::{
    COMPILER_ADAPTER_SYMBOLS, HTTP2_JOIN_WITH_NETWORK_CLEANUP, private_compiler_adapter_name,
};
pub(crate) use qualified_descriptors::QUALIFIED_SYMBOLS;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum StandardSymbolKind {
    Runtime,
    Prelude,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct StandardSymbolDescriptor {
    pub(crate) module: Option<&'static str>,
    pub(crate) name: &'static str,
    pub(crate) name_class: SourceLessNameClass,
    pub(crate) kind: StandardSymbolKind,
    pub(crate) effects: &'static [&'static str],
    pub(crate) lowering: Option<&'static str>,
    pub(crate) signature: Option<StandardSignature>,
    pub(crate) stability: StandardSymbolStability,
}

#[derive(Debug)]
pub(crate) struct StandardSymbolRegistry {
    qualified: Vec<&'static StandardSymbolDescriptor>,
    prelude: Vec<&'static StandardSymbolDescriptor>,
    compiler_adapters: Vec<&'static StandardSymbolDescriptor>,
}

impl StandardSymbolRegistry {
    #[cfg(test)]
    pub(crate) fn qualified_symbols(&self) -> &[&'static StandardSymbolDescriptor] {
        &self.qualified
    }

    #[cfg(test)]
    pub(crate) fn prelude_symbols(&self) -> &[&'static StandardSymbolDescriptor] {
        &self.prelude
    }

    #[cfg(test)]
    pub(crate) fn compiler_adapter_symbols(&self) -> &[&'static StandardSymbolDescriptor] {
        &self.compiler_adapters
    }

    pub(crate) fn qualified_symbol(
        &self,
        segments: &[String],
    ) -> Option<&'static StandardSymbolDescriptor> {
        let [module, name] = segments else {
            return None;
        };
        self.qualified
            .iter()
            .copied()
            .find(|symbol| symbol.module == Some(module.as_str()) && symbol.name == name)
    }

    pub(crate) fn prelude_symbol(&self, name: &str) -> Option<&'static StandardSymbolDescriptor> {
        self.prelude
            .iter()
            .copied()
            .find(|symbol| symbol.name == name)
    }

    pub(crate) fn compiler_adapter_symbol(
        &self,
        name: &str,
    ) -> Option<&'static StandardSymbolDescriptor> {
        self.compiler_adapters
            .iter()
            .copied()
            .find(|symbol| symbol.name == name)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct StandardSignature {
    pub(crate) params: &'static [StandardType],
    pub(crate) return_type: StandardType,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum StandardType {
    Bool,
    Int,
    String,
    Unit,
    Named(&'static str),
    Vec(&'static StandardType),
    Option(&'static StandardType),
    Result(&'static StandardType, &'static StandardType),
    Record(&'static [(&'static str, StandardType)]),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum StandardSymbolStability {
    RequiredForSelfHosting,
    CompatibilityOnly,
}

const STDIO_EFFECTS: &[&str] = &["stdio"];
const CONCURRENCY_EFFECTS: &[&str] = &["concurrency"];
const TIME_CONCURRENCY_EFFECTS: &[&str] = &["time", "concurrency"];
const FS_EFFECTS: &[&str] = &["fs"];
const PROCESS_EFFECTS: &[&str] = &["process"];
const TIME_EFFECTS: &[&str] = &["time"];
const PURE_EFFECTS: &[&str] = &[];
const STRING_TYPE: StandardType = StandardType::String;
const UNIT_TYPE: StandardType = StandardType::Unit;
const BOOL_TYPE: StandardType = StandardType::Bool;
const PATH_TYPE: StandardType = StandardType::Named("Path");
const FS_ERROR_TYPE: StandardType = StandardType::Named("FsError");
const PROCESS_ERROR_TYPE: StandardType = StandardType::Named("ProcessError");
const WALL_TIME_TYPE: StandardType = StandardType::Record(&[
    ("unix_seconds", StandardType::Int),
    ("nanosecond", StandardType::Int),
]);
const RESULT_STRING_FS_ERROR_TYPE: StandardType =
    StandardType::Result(&STRING_TYPE, &FS_ERROR_TYPE);
const RESULT_UNIT_FS_ERROR_TYPE: StandardType = StandardType::Result(&UNIT_TYPE, &FS_ERROR_TYPE);
const RESULT_BOOL_FS_ERROR_TYPE: StandardType = StandardType::Result(&BOOL_TYPE, &FS_ERROR_TYPE);
const VEC_PATH_TYPE: StandardType = StandardType::Vec(&PATH_TYPE);
const RESULT_VEC_PATH_FS_ERROR_TYPE: StandardType =
    StandardType::Result(&VEC_PATH_TYPE, &FS_ERROR_TYPE);
const VEC_STRING_TYPE: StandardType = StandardType::Vec(&STRING_TYPE);
const OPTION_STRING_TYPE: StandardType = StandardType::Option(&STRING_TYPE);
const RESULT_PATH_PROCESS_ERROR_TYPE: StandardType =
    StandardType::Result(&PATH_TYPE, &PROCESS_ERROR_TYPE);
const PARAM_PATH: &[StandardType] = &[StandardType::Named("Path")];
const PARAM_PATH_STRING: &[StandardType] = &[StandardType::Named("Path"), StandardType::String];
const PARAM_STRING: &[StandardType] = &[StandardType::String];
const PARAM_INT: &[StandardType] = &[StandardType::Int];
const PARAM_DEADLINE: &[StandardType] = &[StandardType::Named("Deadline")];
const PARAM_CANCEL_OWNER: &[StandardType] = &[StandardType::Named("CancelOwner")];
const PARAM_CANCEL_TOKEN: &[StandardType] = &[StandardType::Named("CancelToken")];
const PARAM_DEADLINE_CANCEL_TOKEN: &[StandardType] = &[
    StandardType::Named("Deadline"),
    StandardType::Named("CancelToken"),
];
#[cfg(test)]
pub(crate) const DEFAULT_PRELUDE_BUILTIN_MODULE: &str = "prelude_builtin";
#[cfg(test)]
const STANDARD_PACKAGE_PRIVATE_HELPERS: &[&str] = &[
    "vec_map_step",
    "vec_try_map_step",
    "vec_try_map_with_step",
    "list_reverse_step",
    "list_map_step",
    "list_filter_step",
    "list_try_map_step",
    "dict_map_with_step",
    "dict_filter_with_step",
    "dict_fold_with_step",
    "dict_try_map_with_step",
];

pub(crate) const FLOAT_COMPATIBILITY_PRELUDE_SYMBOLS: &[StandardSymbolDescriptor] = &[
    prelude_symbol_descriptor("float_negate"),
    prelude_symbol_descriptor("float_add"),
    prelude_symbol_descriptor("float_subtract"),
    prelude_symbol_descriptor("float_multiply"),
    prelude_symbol_descriptor("float_divide"),
    prelude_symbol_descriptor("float_less"),
    prelude_symbol_descriptor("float_less_equal"),
    prelude_symbol_descriptor("float_greater"),
    prelude_symbol_descriptor("float_greater_equal"),
];

pub(crate) const SELF_HOSTING_CANDIDATE_PRELUDE_SYMBOLS: &[StandardSymbolDescriptor] = &[];

const fn runtime_symbol(
    module: &'static str,
    name: &'static str,
    effects: &'static [&'static str],
    lowering: &'static str,
) -> StandardSymbolDescriptor {
    StandardSymbolDescriptor {
        module: Some(module),
        name,
        name_class: SourceLessNameClass::Function,
        kind: StandardSymbolKind::Runtime,
        effects,
        lowering: Some(lowering),
        signature: None,
        stability: StandardSymbolStability::RequiredForSelfHosting,
    }
}

const fn runtime_symbol_with_signature(
    module: &'static str,
    name: &'static str,
    effects: &'static [&'static str],
    lowering: &'static str,
    signature: StandardSignature,
) -> StandardSymbolDescriptor {
    StandardSymbolDescriptor {
        module: Some(module),
        name,
        name_class: SourceLessNameClass::Function,
        kind: StandardSymbolKind::Runtime,
        effects,
        lowering: Some(lowering),
        signature: Some(signature),
        stability: StandardSymbolStability::RequiredForSelfHosting,
    }
}

const fn prelude_symbol_descriptor(name: &'static str) -> StandardSymbolDescriptor {
    StandardSymbolDescriptor {
        module: None,
        name,
        name_class: SourceLessNameClass::Function,
        kind: StandardSymbolKind::Prelude,
        effects: PURE_EFFECTS,
        lowering: None,
        signature: None,
        stability: StandardSymbolStability::CompatibilityOnly,
    }
}

#[cfg(test)]
fn prelude_symbols() -> impl Iterator<Item = &'static StandardSymbolDescriptor> {
    build_standard_symbol_registry(
        QUALIFIED_SYMBOLS,
        FLOAT_COMPATIBILITY_PRELUDE_SYMBOLS,
        SELF_HOSTING_CANDIDATE_PRELUDE_SYMBOLS,
        COMPILER_ADAPTER_SYMBOLS,
    )
    .expect("standard symbol registry")
    .prelude
    .into_iter()
}

#[cfg(test)]
fn compatibility_prelude_symbols() -> impl Iterator<Item = &'static StandardSymbolDescriptor> {
    FLOAT_COMPATIBILITY_PRELUDE_SYMBOLS
        .iter()
        .chain(SELF_HOSTING_CANDIDATE_PRELUDE_SYMBOLS.iter())
}

#[cfg(test)]
pub(crate) fn build_standard_symbol_registry(
    qualified: &'static [StandardSymbolDescriptor],
    compatibility_prelude: &'static [StandardSymbolDescriptor],
    self_hosting_prelude: &'static [StandardSymbolDescriptor],
    compiler_adapters: &'static [StandardSymbolDescriptor],
) -> Result<StandardSymbolRegistry, InvalidStandardSymbolCase> {
    build_standard_symbol_registry_with_modules(
        DEFAULT_PRELUDE_BUILTIN_MODULE,
        qualified,
        compatibility_prelude,
        self_hosting_prelude,
        compiler_adapters,
    )
}

pub(crate) fn build_standard_symbol_registry_with_modules(
    prelude_builtin_module: &'static str,
    qualified: &'static [StandardSymbolDescriptor],
    compatibility_prelude: &'static [StandardSymbolDescriptor],
    self_hosting_prelude: &'static [StandardSymbolDescriptor],
    compiler_adapters: &'static [StandardSymbolDescriptor],
) -> Result<StandardSymbolRegistry, InvalidStandardSymbolCase> {
    let mut registry = StandardSymbolRegistry {
        qualified: Vec::new(),
        prelude: Vec::new(),
        compiler_adapters: Vec::new(),
    };
    let mut qualified_keys = BTreeSet::new();
    let mut prelude_keys = BTreeSet::new();
    let mut compiler_adapter_keys = BTreeSet::new();

    for descriptor in qualified {
        validate_source_lookup_descriptor("runtime", descriptor)?;
        validate_qualified_lookup_key("runtime", descriptor, &mut qualified_keys)?;
        registry.qualified.push(descriptor);
    }
    for descriptor in compatibility_prelude
        .iter()
        .chain(self_hosting_prelude.iter())
    {
        validate_source_lookup_descriptor("prelude", descriptor)?;
        validate_prelude_lookup_key("prelude", descriptor, &mut prelude_keys)?;
        registry.prelude.push(descriptor);
    }
    for descriptor in compiler_adapters {
        validate_source_lookup_descriptor("compiler_adapter", descriptor)?;
        validate_prelude_builtin_lookup_key(
            prelude_builtin_module,
            "compiler_adapter",
            descriptor,
            &mut compiler_adapter_keys,
        )?;
        registry.compiler_adapters.push(descriptor);
        if !private_compiler_adapter_name(descriptor.name) {
            validate_prelude_lookup_key("compiler_adapter", descriptor, &mut prelude_keys)?;
            registry.prelude.push(descriptor);
        }
    }

    Ok(registry)
}

fn validate_qualified_lookup_key(
    provider: &'static str,
    descriptor: &StandardSymbolDescriptor,
    keys: &mut BTreeSet<(&'static str, &'static str)>,
) -> Result<(), InvalidStandardSymbolCase> {
    let Some(module) = descriptor.module else {
        return Err(InvalidStandardSymbolCase {
            provider,
            name: descriptor.name.to_string(),
            name_class: SourceLessNameClass::Module,
            reason: InvalidStandardSymbolReason::InvalidLookupKey,
        });
    };
    if module.contains("::") {
        return Err(InvalidStandardSymbolCase {
            provider,
            name: format!("{module}::{}", descriptor.name),
            name_class: descriptor.name_class,
            reason: InvalidStandardSymbolReason::InvalidLookupKey,
        });
    }
    if keys.insert((module, descriptor.name)) {
        Ok(())
    } else {
        Err(InvalidStandardSymbolCase {
            provider,
            name: format!("{module}::{}", descriptor.name),
            name_class: descriptor.name_class,
            reason: InvalidStandardSymbolReason::DuplicateLookupKey,
        })
    }
}

fn validate_prelude_lookup_key(
    provider: &'static str,
    descriptor: &StandardSymbolDescriptor,
    keys: &mut BTreeSet<&'static str>,
) -> Result<(), InvalidStandardSymbolCase> {
    if descriptor.module.is_some() {
        return Err(InvalidStandardSymbolCase {
            provider,
            name: descriptor.name.to_string(),
            name_class: descriptor.name_class,
            reason: InvalidStandardSymbolReason::InvalidLookupKey,
        });
    }
    validate_bare_source_less_lookup_segment(provider, descriptor.name, descriptor.name_class)?;
    if !keys.insert(descriptor.name) {
        return Err(InvalidStandardSymbolCase {
            provider,
            name: descriptor.name.to_string(),
            name_class: descriptor.name_class,
            reason: InvalidStandardSymbolReason::DuplicateLookupKey,
        });
    }
    Ok(())
}

fn validate_prelude_builtin_lookup_key(
    prelude_builtin_module: &'static str,
    provider: &'static str,
    descriptor: &StandardSymbolDescriptor,
    keys: &mut BTreeSet<(&'static str, &'static str)>,
) -> Result<(), InvalidStandardSymbolCase> {
    validate_source_less_lookup_segment(
        provider,
        prelude_builtin_module,
        SourceLessNameClass::Module,
    )?;
    if descriptor.module.is_some() {
        return Err(InvalidStandardSymbolCase {
            provider,
            name: format!("{prelude_builtin_module}::{}", descriptor.name),
            name_class: descriptor.name_class,
            reason: InvalidStandardSymbolReason::InvalidLookupKey,
        });
    }
    if !keys.insert((prelude_builtin_module, descriptor.name)) {
        return Err(InvalidStandardSymbolCase {
            provider,
            name: format!("{prelude_builtin_module}::{}", descriptor.name),
            name_class: descriptor.name_class,
            reason: InvalidStandardSymbolReason::DuplicateLookupKey,
        });
    }
    Ok(())
}

fn validate_source_lookup_descriptor(
    provider: &'static str,
    descriptor: &StandardSymbolDescriptor,
) -> Result<(), InvalidStandardSymbolCase> {
    if descriptor.name_class != SourceLessNameClass::Function {
        return Err(InvalidStandardSymbolCase {
            provider,
            name: descriptor.name.to_string(),
            name_class: SourceLessNameClass::Function,
            reason: InvalidStandardSymbolReason::InvalidLookupClass,
        });
    }
    if let Some(module) = descriptor.module {
        for segment in module.split("::") {
            validate_source_less_lookup_segment(provider, segment, SourceLessNameClass::Module)?;
        }
    }
    validate_source_less_lookup_segment(provider, descriptor.name, descriptor.name_class)
}

#[cfg(test)]
pub(crate) fn compiler_adapter_symbols() -> &'static [StandardSymbolDescriptor] {
    COMPILER_ADAPTER_SYMBOLS
}

#[cfg(test)]
pub(crate) fn compiler_adapter_names() -> impl Iterator<Item = &'static str> {
    compiler_adapter_symbols().iter().map(|symbol| symbol.name)
}

pub(crate) fn effect_strings(symbol: &StandardSymbolDescriptor) -> Vec<String> {
    symbol
        .effects
        .iter()
        .map(|effect| (*effect).to_string())
        .collect()
}

pub(crate) fn standard_function_link_name(
    module: Option<&str>,
    package: Option<&str>,
    name: &str,
) -> String {
    if package != Some(veln_stdlib::PACKAGE_NAME) {
        return name.to_string();
    }
    let Some(module) = module.and_then(|module| module.strip_prefix("std::")) else {
        return name.to_string();
    };
    let module = module.replace("::", "$");
    format!("__veln_std${module}${name}")
}

pub(crate) fn function_link_name(
    module: Option<&str>,
    package: Option<&str>,
    name: &str,
    qualify_application: bool,
) -> String {
    let standard = standard_function_link_name(module, package, name);
    if standard != name {
        return standard;
    }
    if let Some(package) = package {
        return match module {
            Some(module) if module == package || module.starts_with(&format!("{package}::")) => {
                format!("{module}::{name}")
            }
            Some(module) => format!("{package}::{module}::{name}"),
            None => format!("{package}::{name}"),
        };
    }
    if !qualify_application {
        return name.to_string();
    }
    match module {
        Some(module) if module.starts_with("std::") => format!("workspace::{module}::{name}"),
        Some(module) => format!("{module}::{name}"),
        None => name.to_string(),
    }
}

#[cfg(test)]
#[path = "standard_symbols/tests.rs"]
mod tests;
