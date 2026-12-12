use super::*;
use crate::semantic_model::Type;
use crate::types::TypeEnvironment;
use veln_ast::lower_surface_ast;
use veln_source::SourceFile;

fn signature() -> FunctionSignature {
    let parsed = veln_syntax::parse(&SourceFile::new(
        "publication.veln",
        "pub fn identity<A>(value: A) -> A\n value\nend\n",
    ));
    assert!(parsed.diagnostics.is_empty());
    TypeEnvironment::from_module(&lower_surface_ast(&parsed.tree))
        .function("identity")
        .unwrap()
        .clone()
}

#[test]
fn public_signatures_distinguish_ground_rigid_parameters_and_recovery() {
    let original = signature();
    assert!(PublishedFunctionSignature::try_from(&original).is_ok());
    for recovery in [Type::Unknown, Type::InferenceSlot(1), Type::RecoverySlot(2)] {
        for ty in [
            recovery.clone(),
            Type::option(recovery.clone()),
            Type::Record(vec![("field".into(), recovery.clone())]),
            Type::function(vec![Type::int()], recovery.clone(), vec![]),
            Type::VariantRefinement {
                name: "State".into(),
                identity: "State".into(),
                args: vec![Type::int()].into(),
                variants: vec!["Ready".into()].into(),
                unresolved_alternatives: vec![("Other".into(), vec![recovery], "Done".into())],
            },
        ] {
            for position in 0..3 {
                let mut incomplete = original.clone();
                match position {
                    0 => incomplete.params = vec![ty.clone()].into(),
                    1 => incomplete.variadic = Some(ty.clone()),
                    _ => incomplete.return_type = ty.clone(),
                }
                let facts = FunctionSignatureFacts::from(vec![original.clone(), incomplete]);
                let mut publications = facts.publications();
                let FunctionPublication::Accepted(accepted) = publications.next().unwrap() else {
                    panic!("rigid declaration parameter was rejected")
                };
                assert!(std::ptr::eq(accepted.as_signature(), &facts[0]));
                assert!(matches!(
                    publications.next(),
                    Some(FunctionPublication::Recovery(_))
                ));
            }
        }
    }
}

#[test]
fn sealed_signature_table_revalidates_appended_and_rebuilt_declarations() {
    let original = signature();
    let mut facts = FunctionSignatureFacts::from(vec![original.clone()]);
    let mut recovery = original.clone();
    recovery.return_type = Type::Unknown;
    facts.extend([recovery]);
    let mut raw = facts.clone().into_declarations();
    raw[0].params.fill(Type::RecoverySlot(0));
    let rebuilt = FunctionSignatureFacts::from(raw);
    assert!(matches!(
        facts.publications().next(),
        Some(FunctionPublication::Accepted(_))
    ));
    assert!(
        rebuilt
            .publications()
            .all(|p| matches!(p, FunctionPublication::Recovery(_)))
    );
    assert_eq!(facts[0].params, original.params);
}

#[test]
fn module_value_publication_tracks_canonicalization_without_rechecking_lookups() {
    let parsed = veln_syntax::parse(&SourceFile::new("value.veln", "pub let value: Int = 7\n"));
    assert!(parsed.diagnostics.is_empty());
    let declaration = lower_surface_ast(&parsed.tree).module_values.remove(0);
    let mut value = super::super::super::ModuleValueSignature::new(declaration, Type::int());
    assert!(PublishedModuleValueSignature::try_from(&value).is_ok());
    for ty in [
        Type::Unknown,
        Type::option(Type::RecoverySlot(2)),
        Type::InferenceSlot(1),
    ] {
        value.set_type(ty.clone());
        assert!(PublishedModuleValueSignature::try_from(&value).is_err());
        assert_eq!(value.recovery_type(), &ty);
    }
    value.set_type(Type::option(Type::int()));
    let published = PublishedModuleValueSignature::try_from(&value).unwrap_or_else(|_| panic!());
    assert_eq!(published.ty.as_type(), &Type::option(Type::int()));
    assert!(std::ptr::eq(published.ty, value.ground_type().unwrap()));
}

#[test]
fn signature_publication_validates_shared_dags_linearly_and_borrows_cached_facts() {
    let depth = 32;
    let mut ty = Type::int();
    for _ in 0..depth {
        ty = Type::named("Pair", vec![ty.clone(), ty]);
    }
    let mut declaration = signature();
    declaration.params = vec![ty.clone(), ty].into();
    let mut previous = None;
    for count in [32, 64, 128, 256] {
        crate::semantic_model::take_ground_validation_work();
        let started = std::time::Instant::now();
        let facts = FunctionSignatureFacts::from(vec![declaration.clone(); count]);
        let work = crate::semantic_model::take_ground_validation_work();
        assert!(
            work <= count * (2 * depth + 4),
            "size={count}, visits={work}"
        );
        if let Some(previous) = previous {
            assert!(work <= 2 * previous, "size={count}, visits={work}");
        }
        previous = Some(work);
        for _ in 0..16 {
            assert_eq!(
                facts
                    .publications()
                    .filter(|p| matches!(p, FunctionPublication::Accepted(_)))
                    .count(),
                count
            );
        }
        assert_eq!(crate::semantic_model::take_ground_validation_work(), 0);
        eprintln!(
            "signature publication size={count}: visits={work}, cached_walks=16, elapsed={:?}",
            started.elapsed()
        );
    }
}
