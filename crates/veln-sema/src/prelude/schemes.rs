use std::collections::HashMap;
use std::sync::OnceLock;

use super::*;
use crate::types::signatures::FunctionSignature;

pub(super) fn source_module() -> &'static veln_ast::SurfaceModule {
    static SOURCE: OnceLock<veln_ast::SurfaceModule> = OnceLock::new();
    SOURCE.get_or_init(|| {
        let file = veln_stdlib::package_bundle()
            .lowered_files
            .iter()
            .find(|file| file.path == "prelude.veln")
            .expect("standard package contains prelude.veln");
        veln_ast::decode_surface_module(file.module).expect("embedded standard prelude AST decodes")
    })
}

pub(crate) fn source_less_scheme(
    segments: &[String],
    current_package: Option<&str>,
) -> Option<&'static FunctionSignature> {
    let name = match segments {
        [name] => {
            prelude_symbol(name)?;
            name
        }
        [module, name] if module == standard_module() => {
            prelude_symbol(name)?;
            name
        }
        [module, name] if module == prelude_builtin_module() => {
            compiler_adapter_symbol_in_package(name, current_package)?;
            name
        }
        _ => return None,
    };
    static SCHEMES: OnceLock<HashMap<String, FunctionSignature>> = OnceLock::new();
    SCHEMES
        .get_or_init(|| crate::types::source_prelude_scheme_signatures(source_module()))
        .get(name)
}

#[cfg(feature = "typing-oracle")]
pub(crate) fn scheme_effect_binder(signature: &FunctionSignature) -> Option<&'static str> {
    source_module()
        .functions
        .iter()
        .find(|f| f.node_id == signature.node_id)?
        .effect_binder
        .as_ref()
        .map(|binder| binder.name.as_str())
}
