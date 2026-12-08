use super::*;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum StandardRuntimeTypeKind {
    Option,
    Result,
    List,
    Vec,
    Dict,
    String,
}

impl StandardRuntimeTypeKind {
    pub(super) fn is_container(self) -> bool {
        self != Self::String
    }
}

pub(crate) fn resolved_standard_runtime_type_kind(
    module: &SurfaceModule,
    current_module: Option<&str>,
    current_package: Option<&str>,
    adts: &AdtRegistry,
    ty: &Type,
) -> Option<StandardRuntimeTypeKind> {
    let Type::Named {
        name,
        identity,
        args,
    } = ty
    else {
        return None;
    };
    let kind = standard_runtime_type_kind(identity, args.len())?;
    if standard_runtime_name_is_shadowed(module, current_module, current_package, name, args.len())
    {
        return None;
    }
    let uses = normal_use_decls(module);
    let canonical_compiler_dict = Type::is_compiler_dict_identity(identity) && name == "Dict";
    let descriptor = if identity != name && !canonical_compiler_dict {
        adts.descriptor_for_type(ty)
    } else {
        adts.descriptor_for_type_path_in_owner(
            name,
            args.len(),
            current_module,
            current_package,
            &uses,
        )
    };
    if let Some(descriptor) = descriptor {
        return standard_core_container_descriptor_kind(descriptor)
            .filter(|descriptor_kind| *descriptor_kind == kind);
    }
    BUILTIN_TYPE_SYNTAX_DESCRIPTORS
        .iter()
        .any(|descriptor| {
            (descriptor.name == identity
                || (Type::is_compiler_covariant_identity(identity) && descriptor.name == name))
                && descriptor.arity == args.len()
        })
        .then_some(kind)
}

fn standard_core_container_descriptor_kind(
    descriptor: &AdtDescriptor,
) -> Option<StandardRuntimeTypeKind> {
    if !descriptor.has_standard_prelude_origin()
        && (descriptor.package_name.is_some() || descriptor.module_name.is_some())
    {
        return None;
    }
    let kinds = descriptor
        .variants
        .iter()
        .map(|variant| variant.kind)
        .collect::<Vec<_>>();
    match (descriptor.type_name.as_str(), kinds.as_slice()) {
        ("Option", [AdtVariantKind::OptionSome, AdtVariantKind::OptionNone]) => {
            Some(StandardRuntimeTypeKind::Option)
        }
        ("Result", [AdtVariantKind::ResultOk, AdtVariantKind::ResultErr]) => {
            Some(StandardRuntimeTypeKind::Result)
        }
        ("List", [AdtVariantKind::ListNil, AdtVariantKind::ListCons]) => {
            Some(StandardRuntimeTypeKind::List)
        }
        _ => None,
    }
}

fn standard_runtime_type_kind(identity: &str, arity: usize) -> Option<StandardRuntimeTypeKind> {
    let kind = match (identity, arity) {
        (Type::COMPILER_OPTION_IDENTITY, 1) => StandardRuntimeTypeKind::Option,
        (Type::COMPILER_RESULT_IDENTITY, 2) => StandardRuntimeTypeKind::Result,
        (Type::COMPILER_LIST_IDENTITY, 1) => StandardRuntimeTypeKind::List,
        (identity, 1) if Type::is_compiler_vec_identity(identity) => StandardRuntimeTypeKind::Vec,
        (identity, 2) if Type::is_compiler_dict_identity(identity) => StandardRuntimeTypeKind::Dict,
        ("String", 0) => StandardRuntimeTypeKind::String,
        _ => return None,
    };
    Some(kind)
}

fn standard_runtime_name_is_shadowed(
    module: &SurfaceModule,
    current_module: Option<&str>,
    current_package: Option<&str>,
    name: &str,
    arity: usize,
) -> bool {
    module.types.iter().any(|declaration| {
        declaration.name.as_deref() == Some(name)
            && declaration.params.len() == arity
            && declaration.module_name.as_deref() == current_module
            && declaration.package_name.as_deref() == current_package
            && !(declaration.package_name.as_deref() == Some(veln_stdlib::PACKAGE_NAME)
                && declaration.module_name.as_deref() == Some("std::prelude"))
    })
}
