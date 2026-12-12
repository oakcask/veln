#[cfg(test)]
use std::cell::Cell;
use std::collections::{BTreeMap, BTreeSet, HashMap};

use veln_ast::{SurfaceModule, TypeDecl, TypeVariantDecl, UseDecl, Visibility};
use veln_project::companion_access_target;

use crate::builtin_type_syntax::{BUILTIN_TYPE_SYNTAX_DESCRIPTORS, BuiltinTypeSyntaxRegistry};
use crate::name_recovery::use_decl_matches_import_path;
use crate::semantic_model::Type;
use crate::source_less_names::{
    InvalidStandardSymbolCase, InvalidStandardSymbolReason, SourceLessNameClass,
    validate_source_less_lookup_segment,
};
use crate::standard_names::PRELUDE_MODULE;
use crate::type_annotation_parser::parse_type_annotation_with_arity;

use super::descriptors::{
    AdtDescriptor, AdtPayloadField, AdtPayloadType, AdtVariantDescriptor, AdtVariantKind,
    VariantRefinementAvailability,
};

#[cfg(test)]
thread_local! {
    static TYPE_PARAMETER_LOOKUPS: Cell<usize> = const { Cell::new(0) };
    static IMPORT_PATH_COMPARISONS: Cell<usize> = const { Cell::new(0) };
    static QUALIFIED_PATH_WORK: Cell<usize> = const { Cell::new(0) };
}

#[cfg(test)]
pub(crate) fn reset_type_parameter_lookups() {
    TYPE_PARAMETER_LOOKUPS.with(|lookups| lookups.set(0));
}

#[cfg(test)]
pub(crate) fn take_type_parameter_lookups() -> usize {
    TYPE_PARAMETER_LOOKUPS.with(|lookups| lookups.replace(0))
}

#[cfg(test)]
pub(crate) fn reset_import_path_comparisons() {
    IMPORT_PATH_COMPARISONS.set(0);
}

#[cfg(test)]
pub(crate) fn import_path_comparisons() -> usize {
    IMPORT_PATH_COMPARISONS.get()
}

#[cfg(test)]
pub(crate) fn reset_qualified_path_work() {
    QUALIFIED_PATH_WORK.set(0);
}

#[cfg(test)]
pub(crate) fn qualified_path_work() -> usize {
    QUALIFIED_PATH_WORK.get()
}

#[cfg(test)]
pub(super) fn record_qualified_path_work(work: usize) {
    QUALIFIED_PATH_WORK.set(QUALIFIED_PATH_WORK.get() + work);
}

#[cfg(not(test))]
pub(super) fn record_qualified_path_work(_work: usize) {}

#[cfg(test)]
pub(super) fn record_import_path_comparison() {
    IMPORT_PATH_COMPARISONS.set(IMPORT_PATH_COMPARISONS.get() + 1);
}

#[cfg(not(test))]
pub(super) fn record_import_path_comparison() {}

fn type_parameter_index(indices: &HashMap<&str, usize>, name: &str) -> Option<usize> {
    #[cfg(test)]
    TYPE_PARAMETER_LOOKUPS.with(|lookups| lookups.set(lookups.get() + 1));
    indices.get(name).copied()
}

pub(crate) fn validate_adt_lookup_descriptors(
    provider: &'static str,
    descriptors: &[AdtDescriptor],
) -> Result<(), InvalidStandardSymbolCase> {
    let mut type_names = BTreeSet::new();
    let mut constructor_names = BTreeSet::new();
    for descriptor in descriptors {
        if let Some(module_name) = &descriptor.module_name {
            for segment in module_name.split("::") {
                validate_source_less_lookup_segment(
                    provider,
                    segment,
                    SourceLessNameClass::Module,
                )?;
            }
        }
        if descriptor.name_class != SourceLessNameClass::Type {
            return Err(InvalidStandardSymbolCase {
                provider,
                name: descriptor.type_name.clone(),
                name_class: SourceLessNameClass::Type,
                reason: InvalidStandardSymbolReason::InvalidLookupClass,
            });
        }
        validate_source_less_lookup_segment(
            provider,
            &descriptor.type_name,
            descriptor.name_class,
        )?;
        if !type_names.insert((
            descriptor.module_name.as_deref(),
            descriptor.type_name.as_str(),
        )) {
            return Err(InvalidStandardSymbolCase {
                provider,
                name: adt_type_lookup_key(descriptor),
                name_class: SourceLessNameClass::Type,
                reason: InvalidStandardSymbolReason::DuplicateLookupKey,
            });
        }
        for variant in &descriptor.variants {
            if variant.name_class != SourceLessNameClass::Constructor {
                return Err(InvalidStandardSymbolCase {
                    provider,
                    name: variant.name.clone(),
                    name_class: SourceLessNameClass::Constructor,
                    reason: InvalidStandardSymbolReason::InvalidLookupClass,
                });
            }
            validate_source_less_lookup_segment(provider, &variant.name, variant.name_class)?;
            if !constructor_names.insert((
                descriptor.module_name.as_deref(),
                descriptor.type_name.as_str(),
                variant.name.as_str(),
            )) {
                return Err(InvalidStandardSymbolCase {
                    provider,
                    name: adt_constructor_lookup_key(descriptor, variant),
                    name_class: SourceLessNameClass::Constructor,
                    reason: InvalidStandardSymbolReason::DuplicateLookupKey,
                });
            }
        }
    }
    Ok(())
}

pub(super) fn adt_type_lookup_key(descriptor: &AdtDescriptor) -> String {
    match descriptor.module_name.as_deref() {
        Some(module_name) => format!("{module_name}::{}", descriptor.type_name),
        None => descriptor.type_name.clone(),
    }
}

pub(super) fn adt_constructor_lookup_key(
    descriptor: &AdtDescriptor,
    variant: &AdtVariantDescriptor,
) -> String {
    match descriptor.module_name.as_deref() {
        Some(module_name) => {
            format!("{module_name}::{}::{}", descriptor.type_name, variant.name)
        }
        None => format!("{}::{}", descriptor.type_name, variant.name),
    }
}

pub(super) fn source_descriptor(decl: &TypeDecl) -> Option<AdtDescriptor> {
    let name = decl.name.clone()?;
    if !name.as_bytes().first().is_some_and(u8::is_ascii_uppercase) {
        return None;
    }
    if decl.package_name.as_deref() == Some(veln_stdlib::PACKAGE_NAME)
        && decl.module_name.as_deref() == Some("std::prelude")
        && matches!(name.as_str(), "Option" | "Result" | "List")
    {
        return None;
    }
    let type_parameter_indices = decl
        .params
        .iter()
        .enumerate()
        .map(|(index, parameter)| (parameter.as_str(), index))
        .collect::<HashMap<_, _>>();
    let variants = decl
        .variants
        .iter()
        .filter_map(|variant| source_variant_descriptor(variant, decl, &type_parameter_indices))
        .collect::<Vec<_>>();
    let refinement_availability = if variants.is_empty() {
        VariantRefinementAvailability::Unavailable
    } else {
        VariantRefinementAvailability::Finite
    };
    Some(AdtDescriptor {
        type_name: name.clone(),
        name_class: SourceLessNameClass::Type,
        package_name: decl.package_name.clone(),
        module_name: decl.module_name.clone(),
        nominal_identity: None,
        type_parameters: decl.params.clone(),
        parameter_variances: vec![crate::adt::variance::Variance::Irrelevant; decl.params.len()],
        variants,
        diagnostic_name: name.to_lowercase(),
        refinement_availability,
        propagation: None,
        visibility: decl.visibility,
    })
}

fn source_variant_descriptor(
    variant: &TypeVariantDecl,
    decl: &TypeDecl,
    type_parameter_indices: &HashMap<&str, usize>,
) -> Option<AdtVariantDescriptor> {
    let name = variant.name.clone()?;
    if !name.as_bytes().first().is_some_and(u8::is_ascii_uppercase) {
        return None;
    }
    let payload_fields = variant
        .fields
        .iter()
        .map(|field| AdtPayloadField {
            name: field.name.clone(),
            ty: payload_descriptor_type_with_indices(&field.ty, decl, type_parameter_indices),
            declaration_span: Some(field.ty_span.clone()),
        })
        .collect::<Vec<_>>();
    let coverage_case = if payload_fields.is_empty() {
        name.clone()
    } else {
        format!("{name}(_)")
    };
    Some(AdtVariantDescriptor {
        name,
        name_class: SourceLessNameClass::Constructor,
        kind: AdtVariantKind::Source,
        payload_fields,
        coverage_case,
        visibility: source_variant_visibility(variant, decl),
    })
}

fn source_variant_visibility(variant: &TypeVariantDecl, decl: &TypeDecl) -> Visibility {
    if decl.module_name.as_deref() == Some("std::prelude") && decl.visibility == Visibility::Public
    {
        Visibility::Public
    } else {
        variant.visibility
    }
}

fn payload_descriptor_type_with_indices(
    text: &str,
    decl: &TypeDecl,
    type_parameter_indices: &HashMap<&str, usize>,
) -> AdtPayloadType {
    if let Some(index) = type_parameter_index(type_parameter_indices, text) {
        return AdtPayloadType::TypeParameter(index);
    }
    let ty = parse_adt_payload_type_or_unknown(text);
    if is_self_type(&ty, decl) {
        AdtPayloadType::SelfType
    } else {
        AdtPayloadType::Concrete(type_parameters_to_placeholders_with_indices(
            ty,
            type_parameter_indices,
        ))
    }
}

pub(super) fn parse_adt_payload_type_or_unknown(text: &str) -> Type {
    parse_type_annotation_with_arity(text, &adt_builtin_type_arity).unwrap_or(Type::Unknown)
}

pub(super) fn adt_builtin_type_arity(name: &str) -> Result<Option<usize>, String> {
    BuiltinTypeSyntaxRegistry::from_validated_source_less_descriptors(
        BUILTIN_TYPE_SYNTAX_DESCRIPTORS,
    )
    .map(|registry| registry.arity(name))
    .map_err(|failure| failure.diagnostic().message.to_owned_string())
}

pub(super) fn is_self_type(ty: &Type, decl: &TypeDecl) -> bool {
    let Some(name) = &decl.name else {
        return false;
    };
    let Type::Named {
        name: ty_name,
        args,
        ..
    } = ty
    else {
        return false;
    };
    ty_name == name
        && args.len() == decl.params.len()
        && args.iter().zip(&decl.params).all(|(arg, param)| {
            matches!(arg, Type::Named { name, args, .. } if name == param && args.is_empty())
        })
}

fn type_parameters_to_placeholders_with_indices(
    ty: Type,
    type_parameter_indices: &HashMap<&str, usize>,
) -> Type {
    match ty {
        ty @ (Type::InferenceSlot(_) | Type::RecoverySlot(_)) => ty,
        Type::Named {
            name,
            identity,
            args,
        } if args.is_empty() => type_parameter_index(type_parameter_indices, &name).map_or(
            Type::Named {
                name,
                identity,
                args,
            },
            |index| Type::named(format!("$param{index}"), Vec::new()),
        ),
        Type::Named {
            name,
            identity,
            args,
        } => Type::Named {
            name,
            identity,
            args: args
                .into_iter()
                .map(|arg| {
                    type_parameters_to_placeholders_with_indices(arg, type_parameter_indices)
                })
                .collect(),
        },
        Type::VariantRefinement {
            name,
            identity,
            args,
            variants,
            unresolved_alternatives,
        } => Type::VariantRefinement {
            name,
            identity,
            args: args
                .into_iter()
                .map(|arg| {
                    type_parameters_to_placeholders_with_indices(arg, type_parameter_indices)
                })
                .collect(),
            variants,
            unresolved_alternatives,
        },
        Type::Record(fields) => Type::Record(
            fields
                .into_iter()
                .map(|(name, ty)| {
                    (
                        name,
                        type_parameters_to_placeholders_with_indices(ty, type_parameter_indices),
                    )
                })
                .collect(),
        ),
        Type::Function {
            params: fn_params,
            variadic,
            return_type,
            effects,
        } => Type::Function {
            params: fn_params
                .into_iter()
                .map(|ty| type_parameters_to_placeholders_with_indices(ty, type_parameter_indices))
                .collect(),
            variadic: variadic.map(|ty| {
                Box::new(type_parameters_to_placeholders_with_indices(
                    *ty,
                    type_parameter_indices,
                ))
            }),
            return_type: Box::new(type_parameters_to_placeholders_with_indices(
                *return_type,
                type_parameter_indices,
            )),
            effects,
        },
        Type::Unknown => Type::Unknown,
    }
}

pub(super) fn constructor_matches_visible_path(
    descriptor: &AdtDescriptor,
    variant: &AdtVariantDescriptor,
    segments: &[String],
    uses: &[UseDecl],
    current_module: Option<&str>,
) -> bool {
    match segments {
        [name] => name == &variant.name,
        [qualifier, name] if name == &variant.name => {
            qualifier == &descriptor.type_name
                || standard_prelude_alias_matches(descriptor, qualifier)
                || import_alias_matches(descriptor, qualifier, uses, current_module)
        }
        [alias, type_name, name] => {
            name == &variant.name
                && type_name == &descriptor.type_name
                && (standard_prelude_alias_matches(descriptor, alias)
                    || import_alias_matches(descriptor, alias, uses, current_module))
        }
        [_, _, .., type_name, name] => {
            name == &variant.name
                && type_name == &descriptor.type_name
                && imported_module_path_matches(
                    descriptor,
                    &segments[..segments.len() - 2],
                    uses,
                    current_module,
                )
        }
        _ => false,
    }
}

pub(super) fn imported_module_path_matches(
    descriptor: &AdtDescriptor,
    module_segments: &[String],
    uses: &[UseDecl],
    current_module: Option<&str>,
) -> bool {
    let Some(module_name) = descriptor.module_name.as_deref() else {
        return false;
    };
    let module_path = module_segments.join("::");
    uses.iter().any(|use_decl| {
        record_import_path_comparison();
        let target = use_decl.resolved_target();
        use_decl_matches_import_path(use_decl, &module_path, current_module)
            && target.module == module_name
            && descriptor.package_name == target.package
    })
}

pub(super) fn companion_access_targets(module: &SurfaceModule) -> BTreeMap<String, String> {
    module
        .functions
        .iter()
        .filter_map(|function| {
            companion_access_target(function.span.file.as_str(), function.module_name.as_deref())
        })
        .collect()
}

pub(super) fn standard_prelude_alias_matches(descriptor: &AdtDescriptor, alias: &str) -> bool {
    descriptor.module_name.is_none()
        && matches!(
            descriptor.type_name.as_str(),
            "StreamInput"
                | "StreamAdapterAction"
                | "DecodeError"
                | "DecodeReadiness"
                | "DecodeStep"
                | "SchemaDispatchPayload"
                | "EncodeError"
                | "RuntimeDiagnostic"
                | "RuntimeDiagnosticDetail"
                | "Http2DiagnosticDetail"
                | "HpackDiagnosticDetail"
                | "RuntimeDiagnosticFieldPathSegment"
                | "RuntimeByteDiagnosticFacts"
                | "RuntimeBytePreview"
                | "EncodeStep"
        )
        && descriptor.visibility == Visibility::Public
        && alias == PRELUDE_MODULE
}

pub(super) fn import_alias_matches(
    descriptor: &AdtDescriptor,
    alias: &str,
    uses: &[UseDecl],
    current_module: Option<&str>,
) -> bool {
    let Some(module_name) = descriptor.module_name.as_deref() else {
        return false;
    };
    crate::name_recovery::select_use_decl_for_path(uses.iter(), alias, current_module).is_some_and(
        |use_decl| {
            let target = use_decl.resolved_target();
            target.module == module_name && descriptor.package_name == target.package
        },
    )
}

pub(super) fn same_descriptor(left: &AdtDescriptor, right: &AdtDescriptor) -> bool {
    left.identity() == right.identity() && left.type_parameters.len() == right.type_parameters.len()
}
