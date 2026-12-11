use veln_ast::{SurfaceModule, Visibility};

use crate::semantic_model::Type;
use crate::source_less_names::{InvalidStandardSymbolReason, SourceLessNameClass};
use crate::standard_symbols::{
    StandardSymbolDescriptor, StandardSymbolKind, StandardSymbolStability,
};

use super::descriptors::{AdtDescriptor, AdtVariantDescriptor, AdtVariantKind};
use super::lookup_validation::{source_descriptor, validate_adt_lookup_descriptors};
use super::registry::{
    AdtRegistry, ConstructorLookup, VariantLookup, constructor_lookup_counters,
    descriptor_lookup_counters, type_alias_resolution_counters,
};
use super::runtime_base_variants::runtime_base_variants;
use super::runtime_connection_variants::runtime_connection_variants;
use super::runtime_hpack_variants::runtime_hpack_variants;
use super::runtime_peer_limit_variants::runtime_peer_limit_variants;
use super::runtime_protocol_variants::runtime_protocol_variants;
use super::type_operations::{raw_builtin_descriptors_for_test, validate_builtin_adt_descriptors};

const INVALID_STANDARD_SYMBOLS: &[StandardSymbolDescriptor] = &[StandardSymbolDescriptor {
    module: Some("Std"),
    name: "print",
    name_class: SourceLessNameClass::Function,
    kind: StandardSymbolKind::Runtime,
    effects: &[],
    lowering: Some("runtime.Std.print"),
    signature: None,
    stability: StandardSymbolStability::RequiredForSelfHosting,
}];

fn registry() -> AdtRegistry {
    AdtRegistry::from_parts(
        raw_builtin_descriptors_for_test(),
        std::collections::BTreeMap::new(),
    )
}

fn path(parts: &[&str]) -> Vec<String> {
    parts.iter().map(|part| (*part).to_string()).collect()
}

fn empty_module() -> SurfaceModule {
    SurfaceModule {
        module: None,
        uses: Vec::new(),
        aliases: Vec::new(),
        effects: Vec::new(),
        handlers: Vec::new(),
        types: Vec::new(),
        schemas: Vec::new(),
        module_values: Vec::new(),
        functions: Vec::new(),
        invalid_names: Vec::new(),
    }
}

#[test]
fn source_payload_fields_preserve_type_declaration_spans() {
    let source =
        veln_source::SourceFile::new("main.veln", "type Container\n  Made(Vec<Int>)\nend\n");
    let parsed = veln_syntax::parse(&source);
    assert!(parsed.diagnostics.is_empty(), "{:#?}", parsed.diagnostics);
    let module = veln_ast::lower_surface_ast(&parsed.tree);
    let expected = module.types[0].variants[0].fields[0].ty_span.clone();
    let descriptor = source_descriptor(&module.types[0]).expect("source descriptor");
    let payload = &descriptor.variants[0].payload_fields[0];

    assert_eq!(payload.declaration_span.as_ref(), Some(&expected));
}

#[test]
fn source_less_payload_fields_have_no_declaration_spans() {
    let descriptors = raw_builtin_descriptors_for_test();
    assert!(
        descriptors
            .iter()
            .flat_map(|descriptor| &descriptor.variants)
            .flat_map(|variant| &variant.payload_fields)
            .all(|field| field.declaration_span.is_none())
    );

    let runtime_variants = runtime_base_variants()
        .into_iter()
        .chain(runtime_hpack_variants())
        .chain(runtime_connection_variants())
        .chain(runtime_peer_limit_variants())
        .chain(runtime_protocol_variants());
    assert!(
        runtime_variants
            .flat_map(|variant| variant.payload_fields)
            .all(|field| field.declaration_span.is_none())
    );
}

fn lookup_descriptor(module: &str, arity: usize) -> AdtDescriptor {
    AdtDescriptor {
        type_name: "State".to_string(),
        name_class: SourceLessNameClass::Type,
        package_name: None,
        module_name: Some(module.to_string()),
        nominal_identity: None,
        type_parameters: (0..arity).map(|index| format!("T{index}")).collect(),
        parameter_variances: vec![crate::adt::variance::Variance::Invariant; arity],
        variants: vec![AdtVariantDescriptor {
            name: "Hidden".to_string(),
            name_class: SourceLessNameClass::Constructor,
            kind: AdtVariantKind::Source,
            payload_fields: Vec::new(),
            coverage_case: "Hidden".to_string(),
            visibility: Visibility::Public,
        }],
        diagnostic_name: "state".to_string(),
        refinement_availability: crate::adt::descriptors::VariantRefinementAvailability::Finite,
        propagation: None,
        visibility: Visibility::Public,
    }
}

#[path = "tests/variance.rs"]
mod variance;
#[path = "tests/variant_lookup.rs"]
mod variant_lookup;

fn lookup_uses(source: &str) -> Vec<veln_ast::UseDecl> {
    let parsed = veln_syntax::parse(&veln_source::SourceFile::new("consumer.veln", source));
    assert!(parsed.diagnostics.is_empty(), "{:#?}", parsed.diagnostics);
    veln_ast::lower_surface_ast(&parsed.tree).uses
}

#[test]
fn type_alias_reverse_chain_resolution_work_is_linear() {
    let mut measurements = Vec::new();
    for count in [32usize, 64, 128, 256] {
        let mut source = String::from("mod facade\n\npub type Packet\nend\n\n");
        for index in (0..count).rev() {
            let target = if index == 0 {
                "Packet".to_string()
            } else {
                format!("Alias{}", index - 1)
            };
            source.push_str(&format!("pub type Alias{index} = {target}\n"));
        }
        let parsed = veln_syntax::parse(&veln_source::SourceFile::new("facade.veln", &source));
        assert!(parsed.diagnostics.is_empty(), "{:#?}", parsed.diagnostics);
        let module = veln_ast::lower_surface_ast(&parsed.tree);
        type_alias_resolution_counters::reset();
        let start = std::time::Instant::now();
        let registry = AdtRegistry::from_module_with_base(&module, &registry());
        let elapsed = start.elapsed();
        assert_eq!(
            registry
                .descriptors()
                .iter()
                .filter(|descriptor| {
                    descriptor.module_name.as_deref() == Some("facade")
                        && descriptor.type_name.starts_with("Alias")
                })
                .count(),
            count,
        );
        measurements.push((
            count,
            type_alias_resolution_counters::work(),
            type_alias_resolution_counters::provenance_nodes(),
            elapsed,
        ));
    }
    eprintln!("type alias reverse chain measurements: {measurements:?}");
    for (count, work, provenance_nodes, _) in measurements {
        assert!(work <= count * 3 + 8, "work={work} count={count}");
        assert_eq!(provenance_nodes, count, "count={count}");
    }
}

#[test]
fn type_alias_exposure_registry_drops_deep_reverse_chain_on_bounded_stack() {
    const CHILD_MARKER: &str = "VELN_TEST_DEEP_ALIAS_DROP_CHILD";
    const TEST_NAME: &str =
        "adt::tests::type_alias_exposure_registry_drops_deep_reverse_chain_on_bounded_stack";
    if std::env::var_os(CHILD_MARKER).is_some() {
        run_deep_alias_drop_on_bounded_stack();
        println!("deep-alias-drop-complete");
        return;
    }

    let output = std::process::Command::new(std::env::current_exe().expect("test executable"))
        .args(["--exact", TEST_NAME, "--nocapture"])
        .env(CHILD_MARKER, "1")
        .output()
        .expect("run deep alias drop child");
    assert!(
        output.status.success(),
        "deep alias drop child failed: status={} stdout={} stderr={}",
        output.status,
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr),
    );
    assert!(
        String::from_utf8_lossy(&output.stdout).contains("deep-alias-drop-complete"),
        "deep alias drop child did not execute the test: stdout={} stderr={}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr),
    );
}

fn run_deep_alias_drop_on_bounded_stack() {
    const DEPTH: usize = 12_000;
    let mut source = String::from("mod facade\n\npub type Packet\nend\n\n");
    for index in (0..DEPTH).rev() {
        let target = if index == 0 {
            "Packet".to_string()
        } else {
            format!("Alias{:05}", index - 1)
        };
        source.push_str(&format!("pub type Alias{index:05} = {target}\n"));
    }
    let parsed = veln_syntax::parse(&veln_source::SourceFile::new("facade.veln", source));
    assert!(parsed.diagnostics.is_empty(), "{:#?}", parsed.diagnostics);
    let module = veln_ast::lower_surface_ast(&parsed.tree);

    std::thread::Builder::new()
        .name("deep-alias-drop".to_string())
        .stack_size(256 * 1024)
        .spawn(move || {
            let registry = AdtRegistry::from_module_with_base(&module, &registry());
            let outer_name = format!("Alias{:05}", DEPTH - 1);
            let outer = registry
                .descriptors()
                .iter()
                .find(|descriptor| descriptor.type_name == outer_name)
                .expect("outer alias descriptor");
            let path = registry
                .type_alias_exposure_path(outer)
                .expect("outer alias exposure path");
            let declarations = path.declarations().collect::<Vec<_>>();
            assert_eq!(declarations.len(), DEPTH);
            assert!(declarations[0].identity.ends_with(&outer_name));
            assert!(declarations[DEPTH - 1].identity.ends_with("Alias00000"));
            assert_eq!(
                registry
                    .terminal_descriptor_for_alias(outer)
                    .expect("terminal descriptor")
                    .type_name,
                "Packet"
            );
            drop(registry);
        })
        .expect("spawn bounded-stack alias registry thread")
        .join()
        .expect("bounded-stack alias registry thread");
}

#[test]
fn type_alias_shared_suffix_cycle_and_unresolved_work_stays_bounded() {
    for count in [64usize, 128, 256] {
        let source = shared_suffix_alias_source(count);
        let parsed = veln_syntax::parse(&veln_source::SourceFile::new("facade.veln", &source));
        assert!(parsed.diagnostics.is_empty(), "{:#?}", parsed.diagnostics);
        let module = veln_ast::lower_surface_ast(&parsed.tree);
        type_alias_resolution_counters::reset();
        let registry = AdtRegistry::from_module_with_base(&module, &registry());
        assert_shared_suffix_aliases(&registry, count);
        let work = type_alias_resolution_counters::work();
        assert!(work <= count * 9 + 16, "work={work} count={count}");
        assert_eq!(
            type_alias_resolution_counters::provenance_nodes(),
            count * 3,
            "count={count}"
        );
    }
}

fn shared_suffix_alias_source(count: usize) -> String {
    let mut source = String::from("mod facade\n\npub type Packet\nend\n\n");
    for index in (0..count).rev() {
        let target = if index == 0 {
            "Packet".to_string()
        } else {
            format!("Shared{}", index - 1)
        };
        source.push_str(&format!("pub type Shared{index} = {target}\n"));
    }
    for index in 0..count {
        source.push_str(&format!("pub type Left{index} = Shared{}\n", count - 1));
        source.push_str(&format!("pub type Right{index} = Shared{}\n", count - 1));
    }
    source.push_str("pub type CycleA = CycleB\npub type CycleB = CycleA\n");
    source.push_str("pub type Unresolved = Missing\n");
    source
}

fn assert_shared_suffix_aliases(registry: &AdtRegistry, count: usize) {
    let descriptors = registry.descriptors();
    let packet = descriptors
        .iter()
        .find(|descriptor| {
            descriptor.module_name.as_deref() == Some("facade") && descriptor.type_name == "Packet"
        })
        .expect("source Packet descriptor");
    let resolved = descriptors
        .iter()
        .filter(|descriptor| {
            descriptor.module_name.as_deref() == Some("facade")
                && (descriptor.type_name.starts_with("Shared")
                    || descriptor.type_name.starts_with("Left")
                    || descriptor.type_name.starts_with("Right"))
        })
        .collect::<Vec<_>>();
    assert_eq!(resolved.len(), count * 3);
    assert!(
        resolved
            .iter()
            .all(|descriptor| descriptor.identity() == packet.identity())
    );
    assert!(!descriptors.iter().any(|descriptor| {
        descriptor.module_name.as_deref() == Some("facade")
            && matches!(
                descriptor.type_name.as_str(),
                "CycleA" | "CycleB" | "Unresolved"
            )
    }));
}

#[test]
fn runtime_diagnostic_variants_share_source_metadata() {
    let variants = runtime_base_variants()
        .into_iter()
        .chain(runtime_hpack_variants())
        .chain(runtime_connection_variants())
        .chain(runtime_peer_limit_variants())
        .chain(runtime_protocol_variants());

    for variant in variants {
        assert_eq!(variant.name_class, SourceLessNameClass::Constructor);
        assert_eq!(variant.kind, AdtVariantKind::Source);
        assert_eq!(variant.coverage_case, format!("{}(_)", variant.name));
        assert_eq!(variant.visibility, Visibility::Public);
    }
}

#[test]
fn constructors_match_qualified_and_unqualified_builtin_names() {
    let registry = registry();
    validate_builtin_adt_descriptors().expect("built-in ADT descriptors are valid");

    let ConstructorLookup::Found(some) = registry.constructor(&path(&["Some"]), None, &[]) else {
        panic!("Some should resolve");
    };
    assert_eq!(some.descriptor.type_name, "Option");
    assert_eq!(some.variant.name, "Some");
    assert_eq!(some.variant.coverage_case, "Some(_)");
    assert_eq!(some.variant.payload_fields[0].name, "value");

    let ConstructorLookup::Found(nil) =
        registry.nullary_constructor(&path(&["List", "Nil"]), None, &[])
    else {
        panic!("List::Nil should resolve");
    };
    assert_eq!(nil.descriptor.type_name, "List");
    assert_eq!(nil.variant.name, "Nil");
    assert_eq!(nil.variant.coverage_case, "Nil");
    assert!(nil.variant.payload_fields.is_empty());
}

#[test]
fn production_adt_registry_uses_published_source_less_builtin_adts() {
    let mut builtin_adts = raw_builtin_descriptors_for_test();
    let mut sentinel = builtin_adts[0].clone();
    sentinel.type_name = "RegistrySentinel".to_string();
    sentinel.nominal_identity = None;
    sentinel.variants[0].name = "RegistrySentinel".to_string();
    sentinel.variants[0].coverage_case = "RegistrySentinel".to_string();
    builtin_adts.push(sentinel);
    let provider_set = crate::source_less_lookup::SourceLessLookupProviderSet {
        qualified: &[],
        compatibility_prelude: &[],
        self_hosting_prelude: &[],
        compiler_adapters: &[],
        standard_module: crate::standard_names::PRELUDE_MODULE,
        prelude_builtin_module: crate::source_less_lookup::PRELUDE_BUILTIN_MODULE,
        builtin_type_syntax: crate::builtin_type_syntax::BUILTIN_TYPE_SYNTAX_DESCRIPTORS,
        builtin_adts,
    };

    crate::source_less_lookup::with_source_less_lookup_provider_set_for_test(provider_set, || {
        let registry = AdtRegistry::from_module(&empty_module());
        let sentinel = Type::named("RegistrySentinel", vec![Type::Unknown]);

        assert!(
            registry.descriptor_for_type(&sentinel).is_some(),
            "production ADT lookup should consume injected published built-in descriptors"
        );
        assert!(matches!(
            registry.constructor(&path(&["RegistrySentinel", "RegistrySentinel"]), None, &[]),
            ConstructorLookup::Found(_)
        ));
    });
}

#[test]
fn production_adt_registry_fails_when_standard_symbol_publication_fails() {
    let provider_set = crate::source_less_lookup::SourceLessLookupProviderSet {
        qualified: INVALID_STANDARD_SYMBOLS,
        compatibility_prelude: &[],
        self_hosting_prelude: &[],
        compiler_adapters: &[],
        standard_module: crate::standard_names::PRELUDE_MODULE,
        prelude_builtin_module: crate::source_less_lookup::PRELUDE_BUILTIN_MODULE,
        builtin_type_syntax: crate::builtin_type_syntax::BUILTIN_TYPE_SYNTAX_DESCRIPTORS,
        builtin_adts: raw_builtin_descriptors_for_test(),
    };

    crate::source_less_lookup::with_source_less_lookup_provider_set_for_test(provider_set, || {
        let result =
            std::panic::catch_unwind(
                || crate::types::TypeEnvironment::from_module(&empty_module()),
            );

        assert!(
            result.is_err(),
            "environment ADT lookup must be unavailable when standard-symbol validation fails"
        );
    });
}

#[test]
fn source_less_provider_inventory_names_builtin_adt_lookup_routes() {
    let registry = registry();
    let option = Type::option(Type::Unknown);

    let descriptor = registry
        .descriptor_for_type(&option)
        .expect("built-in ADT type route");
    assert_eq!(descriptor.type_name, "Option");
    assert_eq!(descriptor.module_name, None);

    let ConstructorLookup::Found(constructor) =
        registry.constructor(&path(&["Option", "Some"]), None, &[])
    else {
        panic!("built-in ADT constructor route should resolve");
    };
    assert_eq!(constructor.descriptor.type_name, "Option");
    assert_eq!(constructor.variant.name, "Some");
}

#[test]
fn standard_prelude_declaration_identity_requires_standard_package_provenance() {
    let application = lookup_descriptor("std::prelude", 0);
    assert_eq!(
        application.declaration_identity(),
        "workspace::std::prelude::State"
    );

    let mut standard = application;
    standard.package_name = Some(veln_stdlib::PACKAGE_NAME.to_string());
    assert_eq!(standard.declaration_identity(), "State");
}

#[test]
fn validated_registry_indexes_descriptor_and_constructor_owners() {
    let descriptor = AdtDescriptor {
        type_name: "Owned".to_string(),
        name_class: SourceLessNameClass::Type,
        package_name: None,
        module_name: Some("example".to_string()),
        nominal_identity: None,
        type_parameters: Vec::new(),
        parameter_variances: Vec::new(),
        variants: vec![AdtVariantDescriptor {
            name: "OwnedValue".to_string(),
            name_class: SourceLessNameClass::Constructor,
            kind: AdtVariantKind::Source,
            payload_fields: Vec::new(),
            coverage_case: "OwnedValue".to_string(),
            visibility: Visibility::Public,
        }],
        diagnostic_name: "owned".to_string(),
        refinement_availability: crate::adt::descriptors::VariantRefinementAvailability::Finite,
        propagation: None,
        visibility: Visibility::Public,
    };
    let registry = AdtRegistry::from_validated_parts_for_test(
        vec![descriptor],
        std::collections::BTreeMap::new(),
    )
    .expect("descriptor should publish");

    assert_eq!(registry.descriptors()[0].type_name, "Owned");
    assert!(matches!(
        registry.constructor(&path(&["OwnedValue"]), Some("example"), &[]),
        ConstructorLookup::Found(_)
    ));
}

#[test]
fn invalid_builtin_adt_type_name_reports_descriptor_details() {
    let mut descriptors = raw_builtin_descriptors_for_test();
    descriptors[0].type_name = "option".to_string();

    let failure =
        validate_adt_lookup_descriptors("adt", &descriptors).expect_err("invalid ADT type name");
    let diagnostic = failure.diagnostic();

    assert_eq!(failure.code(), "toolchain.invalid_symbol_case");
    assert_eq!(failure.provider, "adt");
    assert_eq!(failure.name, "option");
    assert_eq!(failure.name_class, SourceLessNameClass::Type);
    assert_eq!(failure.required_initial(), "ascii_uppercase");
    assert_eq!(failure.reason, InvalidStandardSymbolReason::InvalidCase);
    assert_eq!(diagnostic.span, None);
    assert_eq!(
        diagnostic.details.to_json(),
        "{\"provider\":\"adt\",\"name\":\"option\",\"name_class\":\"type\",\"required_initial\":\"ascii_uppercase\"}"
    );
}

#[test]
fn invalid_builtin_adt_constructor_name_prevents_registry_publication() {
    let mut descriptors = raw_builtin_descriptors_for_test();
    descriptors[0].variants[0].name = "some".to_string();

    let failure = validate_adt_lookup_descriptors("adt", &descriptors)
        .expect_err("invalid ADT constructor name");

    assert_eq!(failure.code(), "toolchain.invalid_symbol_case");
    assert_eq!(failure.provider, "adt");
    assert_eq!(failure.name, "some");
    assert_eq!(failure.name_class, SourceLessNameClass::Constructor);
    assert_eq!(failure.required_initial(), "ascii_uppercase");
    assert_eq!(failure.reason, InvalidStandardSymbolReason::InvalidCase);
}

#[test]
fn duplicate_builtin_adt_type_key_reports_lookup_key_failure() {
    let mut descriptors = raw_builtin_descriptors_for_test();
    let duplicate = descriptors[0].clone();
    descriptors.push(duplicate);

    let failure =
        validate_adt_lookup_descriptors("adt", &descriptors).expect_err("duplicate ADT type key");
    let diagnostic = failure.diagnostic();

    assert_eq!(failure.code(), "toolchain.invalid_symbol_case");
    assert_eq!(failure.provider, "adt");
    assert_eq!(failure.name, "Option");
    assert_eq!(failure.name_class, SourceLessNameClass::Type);
    assert_eq!(failure.required_initial(), "ascii_uppercase");
    assert_eq!(
        failure.reason,
        InvalidStandardSymbolReason::DuplicateLookupKey
    );
    assert_eq!(
        diagnostic.message,
        "compiler-provided type lookup key `Option` from `adt` is duplicated"
    );
    assert_eq!(
        diagnostic.details.to_json(),
        "{\"provider\":\"adt\",\"name\":\"Option\",\"name_class\":\"type\",\"required_initial\":\"ascii_uppercase\"}"
    );
}

#[test]
fn duplicate_builtin_adt_constructor_key_reports_lookup_key_failure() {
    let mut descriptors = raw_builtin_descriptors_for_test();
    let duplicate = descriptors[0].variants[0].clone();
    descriptors[0].variants.push(duplicate);

    let failure = validate_adt_lookup_descriptors("adt", &descriptors)
        .expect_err("duplicate ADT constructor key");
    let diagnostic = failure.diagnostic();

    assert_eq!(failure.code(), "toolchain.invalid_symbol_case");
    assert_eq!(failure.provider, "adt");
    assert_eq!(failure.name, "Option::Some");
    assert_eq!(failure.name_class, SourceLessNameClass::Constructor);
    assert_eq!(failure.required_initial(), "ascii_uppercase");
    assert_eq!(
        failure.reason,
        InvalidStandardSymbolReason::DuplicateLookupKey
    );
    assert_eq!(
        diagnostic.message,
        "compiler-provided constructor lookup key `Option::Some` from `adt` is duplicated"
    );
    assert_eq!(
        diagnostic.details.to_json(),
        "{\"provider\":\"adt\",\"name\":\"Option::Some\",\"name_class\":\"constructor\",\"required_initial\":\"ascii_uppercase\"}"
    );
}

#[test]
fn invalid_injected_adt_descriptor_does_not_publish_lookup_registry() {
    let mut descriptors = raw_builtin_descriptors_for_test();
    descriptors[0].variants[0].name = "some".to_string();

    let failure =
        AdtRegistry::from_validated_parts_for_test(descriptors, std::collections::BTreeMap::new())
            .expect_err("invalid injected ADT descriptor");

    assert_eq!(failure.code(), "toolchain.invalid_symbol_case");
    assert_eq!(failure.provider, "adt");
    assert_eq!(failure.name, "some");
    assert_eq!(failure.name_class, SourceLessNameClass::Constructor);
    assert_eq!(failure.reason, InvalidStandardSymbolReason::InvalidCase);
}

#[test]
fn duplicate_injected_adt_constructor_does_not_publish_lookup_registry() {
    let mut descriptors = raw_builtin_descriptors_for_test();
    let duplicate = descriptors[0].variants[0].clone();
    descriptors[0].variants.push(duplicate);

    let failure =
        AdtRegistry::from_validated_parts_for_test(descriptors, std::collections::BTreeMap::new())
            .expect_err("duplicate injected ADT constructor");

    assert_eq!(failure.code(), "toolchain.invalid_symbol_case");
    assert_eq!(failure.provider, "adt");
    assert_eq!(failure.name, "Option::Some");
    assert_eq!(failure.name_class, SourceLessNameClass::Constructor);
    assert_eq!(
        failure.reason,
        InvalidStandardSymbolReason::DuplicateLookupKey
    );
}

#[test]
fn inconsistent_builtin_adt_type_class_prevents_registry_publication() {
    let mut descriptors = raw_builtin_descriptors_for_test();
    descriptors[0].name_class = SourceLessNameClass::Constructor;

    let failure = validate_adt_lookup_descriptors("adt", &descriptors)
        .expect_err("ADT type descriptor must declare type class");
    let diagnostic = failure.diagnostic();

    assert_eq!(failure.code(), "toolchain.invalid_symbol_case");
    assert_eq!(failure.provider, "adt");
    assert_eq!(failure.name, "Option");
    assert_eq!(failure.name_class, SourceLessNameClass::Type);
    assert_eq!(failure.required_initial(), "ascii_uppercase");
    assert_eq!(
        failure.reason,
        InvalidStandardSymbolReason::InvalidLookupClass
    );
    assert_eq!(
        diagnostic.message,
        "compiler-provided type lookup descriptor `Option` from `adt` declares a non-type name class"
    );
}

#[test]
fn inconsistent_builtin_adt_constructor_class_prevents_registry_publication() {
    let mut descriptors = raw_builtin_descriptors_for_test();
    descriptors[0].variants[0].name_class = SourceLessNameClass::Type;

    let failure = validate_adt_lookup_descriptors("adt", &descriptors)
        .expect_err("ADT constructor descriptor must declare constructor class");
    let diagnostic = failure.diagnostic();

    assert_eq!(failure.code(), "toolchain.invalid_symbol_case");
    assert_eq!(failure.provider, "adt");
    assert_eq!(failure.name, "Some");
    assert_eq!(failure.name_class, SourceLessNameClass::Constructor);
    assert_eq!(failure.required_initial(), "ascii_uppercase");
    assert_eq!(
        failure.reason,
        InvalidStandardSymbolReason::InvalidLookupClass
    );
    assert_eq!(
        diagnostic.message,
        "compiler-provided constructor lookup descriptor `Some` from `adt` declares a non-constructor name class"
    );
}

#[test]
fn constructor_lookup_skips_unrelated_adt_variants() {
    fn candidate_scans(unrelated_count: usize) -> usize {
        let mut descriptors = raw_builtin_descriptors_for_test();
        let template = descriptors[0].clone();
        for index in 0..unrelated_count {
            let mut descriptor = template.clone();
            descriptor.type_name = format!("Unrelated{index}");
            for (variant_index, variant) in descriptor.variants.iter_mut().enumerate() {
                variant.name = format!("Unrelated{index}Variant{variant_index}");
            }
            descriptors.push(descriptor);
        }
        let registry = AdtRegistry::from_parts(descriptors, std::collections::BTreeMap::new());
        constructor_lookup_counters::reset();
        assert!(matches!(
            registry.constructor(&path(&["Some"]), None, &[]),
            ConstructorLookup::Found(_)
        ));
        constructor_lookup_counters::candidate_scans()
    }

    let base = candidate_scans(0);
    let expanded = candidate_scans(128);
    assert_eq!(
        expanded, base,
        "unrelated ADTs must not add constructor resolution scans"
    );
}

#[test]
fn unscoped_type_paths_do_not_scan_unrelated_descriptors() {
    let scans = [0, 64, 128].map(|size| {
        let mut descriptors = raw_builtin_descriptors_for_test();
        let template = descriptors[0].clone();
        for index in 0..size {
            let mut descriptor = template.clone();
            descriptor.type_name = format!("Unrelated{index}");
            descriptors.push(descriptor);
        }
        let registry = AdtRegistry::from_parts(descriptors, Default::default());
        descriptor_lookup_counters::reset();
        assert!(
            registry
                .descriptor_for_type_path("Option", 1, None, &[])
                .is_some()
        );
        assert!(
            registry
                .descriptor_for_type_path("Missing", 0, None, &[])
                .is_none()
        );
        descriptor_lookup_counters::candidate_scans()
    });
    assert!(scans.iter().all(|count| *count == scans[0]), "{scans:?}");
}

#[test]
fn descriptor_lookup_work_grows_with_lookups_not_unrelated_descriptors() {
    fn candidate_scans(size: usize) -> usize {
        let mut descriptors = raw_builtin_descriptors_for_test();
        let template = descriptors[0].clone();
        for index in 0..size {
            let mut descriptor = template.clone();
            descriptor.type_name = format!("Unrelated{index}");
            descriptors.push(descriptor);
        }
        let registry = AdtRegistry::from_parts(descriptors, std::collections::BTreeMap::new());
        let target = Type::option(Type::Unknown);
        descriptor_lookup_counters::reset();
        for _ in 0..size {
            assert!(registry.descriptor_for_type(&target).is_some());
        }
        descriptor_lookup_counters::candidate_scans()
    }

    let smaller = candidate_scans(64);
    let larger = candidate_scans(128);
    assert_eq!(
        larger,
        smaller * 2,
        "descriptor lookup work must grow linearly across adjacent input sizes"
    );
}

#[test]
fn exact_qualified_descriptor_lookup_binds_the_written_source_identity() {
    let imported = lookup_descriptor("imported", 1);
    let local = lookup_descriptor("consumer", 1);
    let uses = lookup_uses("mod consumer\nuse imported\n");

    for descriptors in [
        vec![imported.clone(), local.clone()],
        vec![local.clone(), imported.clone()],
    ] {
        let registry = AdtRegistry::from_parts(descriptors, std::collections::BTreeMap::new());

        let imported_match = registry
            .unique_descriptor_for_type_path("imported::State", 1, Some("consumer"), &uses)
            .expect("import alias must select the imported descriptor");
        assert_eq!(imported_match.module_name.as_deref(), Some("imported"));

        let recovered_import_match = registry
            .unique_descriptor_for_type_path("Imported::State", 1, Some("consumer"), &uses)
            .expect("initial-only casing recovery must keep the imported descriptor identity");
        assert_eq!(
            recovered_import_match.module_name.as_deref(),
            Some("imported")
        );

        let local_match = registry
            .unique_descriptor_for_type_path("consumer::State", 1, Some("consumer"), &uses)
            .expect("the exact current-module qualifier must select the local descriptor");
        assert_eq!(local_match.module_name.as_deref(), Some("consumer"));

        assert!(
            registry
                .descriptor_for_type_path("missing::State", 1, Some("consumer"), &uses)
                .is_none(),
            "an unrelated local descriptor must not satisfy a written qualifier"
        );
        assert!(
            registry
                .descriptor_for_type_path("imported::State", 0, Some("consumer"), &uses)
                .is_none(),
            "an imported arity mismatch must not fall through to a local namesake"
        );
        assert!(
            registry
                .descriptor_for_type_path("Imported::State", 0, Some("consumer"), &uses)
                .is_none(),
            "a recovered import arity mismatch must not fall through to a local namesake"
        );
    }
}

#[test]
fn exact_qualified_descriptor_lookup_preserves_duplicate_identity_ambiguity() {
    let imported = lookup_descriptor("imported", 0);
    let local = lookup_descriptor("consumer", 0);
    let uses = lookup_uses("mod consumer\nuse imported\n");
    let registry = AdtRegistry::from_parts(
        vec![imported.clone(), local, imported],
        std::collections::BTreeMap::new(),
    );

    assert!(
        registry
            .unique_descriptor_for_type_path("imported::State", 0, Some("consumer"), &uses)
            .is_none(),
        "duplicate descriptors for the selected source identity must remain ambiguous"
    );
}

#[test]
fn exact_qualified_descriptor_lookup_skips_unrelated_type_name_buckets() {
    fn candidate_scans(unrelated_count: usize) -> usize {
        let target = lookup_descriptor("imported", 0);
        let mut descriptors = vec![target];
        for index in 0..unrelated_count {
            let mut descriptor = lookup_descriptor("unrelated", 0);
            descriptor.type_name = format!("Unrelated{index}");
            descriptors.push(descriptor);
        }
        let uses = lookup_uses("mod consumer\nuse imported\n");
        let registry = AdtRegistry::from_parts(descriptors, std::collections::BTreeMap::new());
        descriptor_lookup_counters::reset();
        assert!(
            registry
                .unique_descriptor_for_type_path("imported::State", 0, Some("consumer"), &uses)
                .is_some()
        );
        descriptor_lookup_counters::candidate_scans()
    }

    assert_eq!(
        candidate_scans(0),
        candidate_scans(128),
        "qualified exact lookup must stay bounded by the type-name candidate index"
    );
}
