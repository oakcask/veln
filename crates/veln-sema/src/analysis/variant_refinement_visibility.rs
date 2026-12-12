use std::{collections::HashSet, sync::Arc};

use veln_ast::{
    Function, ModuleValueDecl, Param, PublicAlias, RecordFieldPath, TypeDecl, TypePathSegments,
    TypeVariantDecl, TypeVariantField, VariantRefinementType, Visibility,
};
use veln_diagnostics::{Diagnostic, DiagnosticKind, JsonValue, Severity};
use veln_source::SourceSpan;

use crate::adt::descriptors::{AdtDescriptor, AdtVariantDescriptor};
use crate::adt::registry::TypeAliasExposurePath;
use crate::diagnostics::span_json;
use crate::semantic_model::Type;
use crate::type_syntax::{parse_type_annotation, parse_type_annotation_structure};
use crate::types::TypeEnvironment;

use crate::variant_refinement_rendering::{render_refinement_alternative, render_type_argument};

mod candidates;
mod diagnostics;
mod work;

use candidates::{
    RecordFieldPathRef, RefinementExposureCandidate, StructuralExposurePathRef,
    StructuralExposureSegment, root_exposure_candidates,
};
use diagnostics::{PrivateExposure, PublicBoundary};
use work::*;
#[cfg(test)]
pub(crate) use work::{
    reset_visibility_work, take_visibility_candidate_work, take_visibility_work,
};

pub(crate) fn check_public_variant_refinement_visibility(
    function: &Function,
    environment: &TypeEnvironment,
) -> Vec<Diagnostic> {
    check_function_refinement_publication(function, None, environment)
}

pub(crate) fn check_function_alias_refinement_publication(
    function: &Function,
    alias: &PublicAlias,
    environment: &TypeEnvironment,
) -> Vec<Diagnostic> {
    check_function_refinement_publication(function, Some(alias), environment)
}

fn check_function_refinement_publication(
    function: &Function,
    alias: Option<&PublicAlias>,
    environment: &TypeEnvironment,
) -> Vec<Diagnostic> {
    let mut diagnostics = Vec::new();
    for param in &function.params {
        collect_root_exposures(
            RootAnnotation::new(
                param.ty_span.as_ref(),
                param.ty.as_deref(),
                &param.ty_refinements,
                &param.ty_paths,
            ),
            PublicBoundary::Parameter {
                function,
                param,
                alias,
            },
            function.module_name.as_deref(),
            function.package_name.as_deref(),
            environment,
            &mut diagnostics,
        );
    }
    collect_root_exposures(
        RootAnnotation::new(
            function.return_type_span.as_ref(),
            function.return_type.as_deref(),
            &function.return_type_refinements,
            &function.return_type_paths,
        ),
        PublicBoundary::Result {
            function,
            alias,
            span: function.return_type_span.as_ref(),
        },
        function.module_name.as_deref(),
        function.package_name.as_deref(),
        environment,
        &mut diagnostics,
    );
    diagnostics
}

pub(crate) fn check_public_module_value_refinement_visibility(
    declaration: &ModuleValueDecl,
    environment: &TypeEnvironment,
) -> Vec<Diagnostic> {
    if declaration.visibility != Visibility::Public {
        return Vec::new();
    }
    let mut diagnostics = Vec::new();
    collect_root_exposures(
        RootAnnotation::new(
            Some(&declaration.annotation_span),
            Some(&declaration.annotation),
            &declaration.annotation_refinements,
            &declaration.annotation_paths,
        ),
        PublicBoundary::ModuleValue { declaration },
        declaration.module_name.as_deref(),
        declaration.package_name.as_deref(),
        environment,
        &mut diagnostics,
    );
    diagnostics
}

pub(crate) fn check_public_adt_variant_refinement_visibility(
    declaration: &TypeDecl,
    environment: &TypeEnvironment,
) -> Vec<Diagnostic> {
    if declaration.visibility != Visibility::Public {
        return Vec::new();
    }
    let mut diagnostics = Vec::new();
    for variant in declaration
        .variants
        .iter()
        .filter(|variant| variant.visibility == Visibility::Public)
    {
        for field in &variant.fields {
            collect_root_exposures(
                RootAnnotation::new(
                    Some(&field.ty_span),
                    Some(&field.ty),
                    &field.ty_refinements,
                    &field.ty_paths,
                ),
                PublicBoundary::AdtPayload {
                    declaration,
                    variant,
                    field,
                },
                declaration.module_name.as_deref(),
                declaration.package_name.as_deref(),
                environment,
                &mut diagnostics,
            );
        }
    }
    diagnostics
}

pub(crate) fn adt_has_private_variant_refinement_exposure(
    declaration: &TypeDecl,
    environment: &TypeEnvironment,
) -> bool {
    declaration.visibility == Visibility::Public
        && declaration
            .variants
            .iter()
            .filter(|variant| variant.visibility == Visibility::Public)
            .flat_map(|variant| &variant.fields)
            .any(|field| {
                root_exposures(
                    RootAnnotation::new(
                        Some(&field.ty_span),
                        Some(&field.ty),
                        &field.ty_refinements,
                        &field.ty_paths,
                    ),
                    declaration.module_name.as_deref(),
                    declaration.package_name.as_deref(),
                    environment,
                )
                .next()
                .is_some()
            })
}

pub(crate) fn adt_publication_dependency_identities(
    declaration: &TypeDecl,
    environment: &TypeEnvironment,
) -> HashSet<String> {
    if declaration.visibility != Visibility::Public {
        return HashSet::new();
    }
    let mut dependencies = declaration
        .variants
        .iter()
        .filter(|variant| variant.visibility == Visibility::Public)
        .flat_map(|variant| &variant.fields)
        .flat_map(|field| {
            root_exposure_candidates(
                &field.ty_span,
                Some(&field.ty),
                &field.ty_refinements,
                &field.ty_paths,
            )
        })
        .filter_map(|candidate| {
            let written_descriptor = environment.variant_refinement_descriptor_identity_in_owner(
                &candidate.written_base,
                candidate.type_argument_count,
                declaration.module_name.as_deref(),
                declaration.package_name.as_deref(),
            )?;
            let descriptor = environment
                .adts
                .terminal_descriptor_for_alias(written_descriptor)
                .unwrap_or_else(|| {
                    environment
                        .adts
                        .canonical_descriptor_for(written_descriptor)
                });
            environment
                .variant_refinement_variant_identity(descriptor, &candidate.written_variant)?;
            Some(descriptor.identity())
        })
        .collect::<HashSet<_>>();
    for path in declaration
        .variants
        .iter()
        .filter(|variant| variant.visibility == Visibility::Public)
        .flat_map(|variant| &variant.fields)
        .flat_map(|field| &field.ty_paths)
    {
        if let Some(identity) = named_type_dependency_identity(
            path,
            declaration.module_name.as_deref(),
            declaration.package_name.as_deref(),
            environment,
        ) {
            dependencies.insert(identity);
        }
    }
    dependencies
}

fn named_type_dependency_identity(
    path: &TypePathSegments,
    current_module: Option<&str>,
    current_package: Option<&str>,
    environment: &TypeEnvironment,
) -> Option<String> {
    let name = path.segments.join("::");
    let written = environment.annotation_type_descriptor_in_owner(
        &name,
        path.type_argument_count,
        current_module,
        current_package,
    )?;
    let terminal = environment
        .adts
        .terminal_descriptor_for_alias(written)
        .unwrap_or_else(|| environment.adts.canonical_descriptor_for(written));
    Some(terminal.identity())
}

pub(crate) fn function_depends_on_quarantined_adt(
    function: &Function,
    environment: &TypeEnvironment,
) -> bool {
    function.visibility == Visibility::Public
        && function_signature_depends_on_quarantined_adt(function, environment)
}

pub(crate) fn function_signature_depends_on_quarantined_adt(
    function: &Function,
    environment: &TypeEnvironment,
) -> bool {
    environment.adts.has_quarantined_types()
        && function
            .params
            .iter()
            .flat_map(|param| &param.ty_paths)
            .chain(function.return_type_paths.iter())
            .filter_map(|path| {
                let name = path.segments.join("::");
                environment.annotation_type_descriptor_in_owner(
                    &name,
                    path.type_argument_count,
                    function.module_name.as_deref(),
                    function.package_name.as_deref(),
                )
            })
            .any(|descriptor| environment.adts.descriptor_is_quarantined(descriptor))
}

pub(crate) fn function_publication_dependency_identities(
    function: &Function,
    environment: &TypeEnvironment,
) -> HashSet<String> {
    function
        .params
        .iter()
        .flat_map(|param| &param.ty_paths)
        .chain(function.return_type_paths.iter())
        .filter_map(|path| {
            named_type_dependency_identity(
                path,
                function.module_name.as_deref(),
                function.package_name.as_deref(),
                environment,
            )
        })
        .collect()
}

pub(crate) fn function_has_private_variant_refinement_exposure(
    function: &Function,
    environment: &TypeEnvironment,
) -> bool {
    function.visibility == Visibility::Public
        && function_signature_has_private_variant_refinement_exposure(function, environment)
}

pub(crate) fn function_signature_has_private_variant_refinement_exposure(
    function: &Function,
    environment: &TypeEnvironment,
) -> bool {
    function.params.iter().any(|param| {
        root_exposures(
            RootAnnotation::new(
                param.ty_span.as_ref(),
                param.ty.as_deref(),
                &param.ty_refinements,
                &param.ty_paths,
            ),
            function.module_name.as_deref(),
            function.package_name.as_deref(),
            environment,
        )
        .next()
        .is_some()
    }) || root_exposures(
        RootAnnotation::new(
            function.return_type_span.as_ref(),
            function.return_type.as_deref(),
            &function.return_type_refinements,
            &function.return_type_paths,
        ),
        function.module_name.as_deref(),
        function.package_name.as_deref(),
        environment,
    )
    .next()
    .is_some()
}

fn collect_root_exposures(
    annotation: RootAnnotation<'_>,
    boundary: PublicBoundary<'_>,
    current_module: Option<&str>,
    current_package: Option<&str>,
    environment: &TypeEnvironment,
    diagnostics: &mut Vec<Diagnostic>,
) {
    for exposure in root_exposures(annotation, current_module, current_package, environment) {
        diagnostics.push(exposure.diagnostic(boundary));
    }
}

fn root_exposures<'a>(
    annotation: RootAnnotation<'a>,
    current_module: Option<&'a str>,
    current_package: Option<&'a str>,
    environment: &'a TypeEnvironment,
) -> std::vec::IntoIter<PrivateExposure<'a>> {
    let Some(annotation_span) = annotation.span else {
        return Vec::new().into_iter();
    };
    let mut exposures = root_exposure_candidates(
        annotation_span,
        annotation.text,
        annotation.refinements,
        annotation.paths,
    )
    .into_iter()
    .filter_map(|candidate| {
        private_exposure(candidate, current_module, current_package, environment)
    })
    .collect::<Vec<_>>();
    let mut seen = HashSet::new();
    exposures.retain(|exposure| {
        record_visibility_work(1);
        let mut structural_path = exposure.structural_path.clone();
        if matches!(
            structural_path.last(),
            Some(StructuralExposureSegment::UnionAlternative(_))
        ) {
            structural_path.pop();
        }
        seen.insert((
            exposure
                .record_path
                .as_ref()
                .map(RecordFieldPathRef::node_identity),
            structural_path,
            exposure.descriptor.identity(),
            exposure.variant.name.clone(),
            exposure.alternative_identity.clone(),
            exposure
                .alias_declarations
                .as_ref()
                .map(TypeAliasExposurePath::outer_identity)
                .map(str::to_string),
        ))
    });
    exposures.into_iter()
}

#[derive(Clone, Copy)]
struct RootAnnotation<'a> {
    span: Option<&'a SourceSpan>,
    text: Option<&'a str>,
    refinements: &'a [VariantRefinementType],
    paths: &'a [TypePathSegments],
}

impl<'a> RootAnnotation<'a> {
    fn new(
        span: Option<&'a SourceSpan>,
        text: Option<&'a str>,
        refinements: &'a [VariantRefinementType],
        paths: &'a [TypePathSegments],
    ) -> Self {
        Self {
            span,
            text,
            refinements,
            paths,
        }
    }
}

fn private_exposure<'a>(
    candidate: RefinementExposureCandidate,
    current_module: Option<&'a str>,
    current_package: Option<&'a str>,
    environment: &'a TypeEnvironment,
) -> Option<PrivateExposure<'a>> {
    record_visibility_work(1);
    let written_descriptor = environment.variant_refinement_descriptor_identity_in_owner(
        &candidate.written_base,
        candidate.type_argument_count,
        current_module,
        current_package,
    )?;
    let descriptor = environment
        .adts
        .terminal_descriptor_for_alias(written_descriptor)
        .unwrap_or_else(|| {
            environment
                .adts
                .canonical_descriptor_for(written_descriptor)
        });
    record_visibility_work(1);
    let variant =
        environment.variant_refinement_variant_identity(descriptor, &candidate.written_variant)?;
    let private_base = written_descriptor.visibility == Visibility::Private
        || descriptor.visibility == Visibility::Private;
    if !private_base && variant.visibility == Visibility::Public {
        return None;
    }
    let alias_declarations = environment
        .adts
        .type_alias_exposure_path(written_descriptor);
    record_visibility_work(1);
    let alternative_identity = refinement_alternative_identity(
        &candidate,
        &variant.name,
        current_module,
        current_package,
        environment,
    );
    Some(PrivateExposure {
        written_type: candidate.written_type,
        base_span: candidate.base_span,
        variant_span: candidate.variant_span,
        descriptor,
        variant,
        declaration_span: private_declaration_span(environment, descriptor, variant, private_base),
        private_base,
        alternative_identity,
        alias_declarations,
        record_path: candidate.record_path,
        structural_span: candidate.structural_span,
        structural_path: candidate
            .structural_path
            .as_ref()
            .map(materialize_structural_path)
            .unwrap_or_default(),
    })
}

fn materialize_structural_path(path: &StructuralExposurePathRef) -> Vec<StructuralExposureSegment> {
    let mut segments = Vec::new();
    let mut node = Some(path.tail);
    while let Some(index) = node {
        let current = &path.arena[index];
        segments.push(current.segment.clone());
        node = current.parent;
    }
    segments.reverse();
    record_visibility_structural_path_materialization(segments.len());
    segments
}

fn materialize_record_field_path(path: &RecordFieldPathRef) -> Vec<String> {
    let mut fields = Vec::new();
    let mut node = Some(path.tail);
    while let Some(index) = node {
        let current = &path.arena[index];
        fields.push(current.field.clone());
        node = current.parent;
    }
    fields.reverse();
    fields
}

fn refinement_alternative_identity(
    candidate: &RefinementExposureCandidate,
    resolved_variant: &str,
    current_module: Option<&str>,
    current_package: Option<&str>,
    environment: &TypeEnvironment,
) -> RefinementAlternativeIdentity {
    let parsed_arguments = candidate.type_arguments.as_ref().and_then(|arguments| {
        arguments
            .iter()
            .map(|argument| parse_type_annotation(argument).ok())
            .collect::<Option<Vec<_>>>()
    });
    let parsed_arguments = parsed_arguments.or_else(|| {
        parse_type_annotation(&candidate.written_type)
            .ok()
            .and_then(|ty| match ty {
                Type::VariantRefinement { args, .. } => Some(args.into_vec()),
                _ => None,
            })
    });
    if let Some(args) = parsed_arguments {
        let args = args
            .into_iter()
            .map(|argument| {
                canonical_type_identity(environment.canonicalize_type_annotation_in_owner(
                    argument,
                    current_module,
                    current_package,
                ))
            })
            .collect::<Option<Vec<_>>>();
        if let Some(args) = args {
            return RefinementAlternativeIdentity::Resolved {
                args,
                variants: vec![resolved_variant.to_string()],
            };
        }
    }
    RefinementAlternativeIdentity::Written(candidate.written_type.clone())
}

fn canonical_type_identity(ty: Type) -> Option<Type> {
    match ty {
        Type::InferenceSlot(_) | Type::RecoverySlot(_) => None,
        Type::Named { identity, args, .. } => {
            canonical_named_identity(identity.into_owned(), args.into_vec())
        }
        Type::VariantRefinement {
            identity,
            args,
            variants,
            unresolved_alternatives,
            ..
        } if unresolved_alternatives.is_empty() => {
            canonical_refinement_identity(identity.into_owned(), args.into_vec(), variants)
        }
        Type::VariantRefinement { .. } => None,
        Type::Record(fields) => canonical_record_identity(fields),
        Type::Function {
            params,
            variadic,
            return_type,
            effects,
        } => canonical_function_identity(params.into_vec(), variadic, *return_type, effects),
        Type::Unknown => None,
    }
}

fn canonical_named_identity(identity: String, args: Vec<Type>) -> Option<Type> {
    Some(Type::resolved_named(
        identity.clone(),
        identity,
        canonical_type_identities(args)?,
    ))
}

fn canonical_refinement_identity(
    identity: String,
    args: Vec<Type>,
    variants: Arc<[String]>,
) -> Option<Type> {
    Some(Type::VariantRefinement {
        name: identity.clone().into(),
        identity: identity.into(),
        args: canonical_type_identities(args)?.into(),
        variants,
        unresolved_alternatives: Vec::new(),
    })
}

fn canonical_record_identity(fields: Vec<(String, Type)>) -> Option<Type> {
    Some(Type::Record(
        fields
            .into_iter()
            .map(|(name, ty)| Some((name, canonical_type_identity(ty)?)))
            .collect::<Option<Vec<_>>>()?,
    ))
}

fn canonical_function_identity(
    params: Vec<Type>,
    variadic: Option<Box<Type>>,
    return_type: Type,
    effects: Vec<String>,
) -> Option<Type> {
    Some(Type::Function {
        params: canonical_type_identities(params)?.into(),
        variadic: canonical_optional_type(variadic)?,
        return_type: Box::new(canonical_type_identity(return_type)?),
        effects,
    })
}

fn canonical_type_identities(types: Vec<Type>) -> Option<Vec<Type>> {
    types.into_iter().map(canonical_type_identity).collect()
}

fn canonical_optional_type(ty: Option<Box<Type>>) -> Option<Option<Box<Type>>> {
    match ty {
        Some(ty) => Some(Some(Box::new(canonical_type_identity(*ty)?))),
        None => Some(None),
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
enum RefinementAlternativeIdentity {
    Resolved {
        args: Vec<Type>,
        variants: Vec<String>,
    },
    Written(String),
}

fn private_declaration_span(
    environment: &TypeEnvironment,
    descriptor: &AdtDescriptor,
    variant: &AdtVariantDescriptor,
    private_base: bool,
) -> Option<SourceSpan> {
    if private_base {
        return environment.adts.declaration_span(descriptor).cloned();
    }
    environment
        .adts
        .variant_declaration_span(descriptor, variant)
        .cloned()
}
