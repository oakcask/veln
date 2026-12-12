use super::*;

fn declaration_snapshots(text: &str) -> (SurfaceModule, DeclarationFacts, TypeEnvironment) {
    let source = veln_source::SourceFile::new("main.veln", text);
    let parsed = veln_syntax::parse(&source);
    assert!(parsed.diagnostics.is_empty(), "{:?}", parsed.diagnostics);
    let module = veln_ast::lower_surface_ast(&parsed.tree);
    let declarations = declaration_facts(&module, None);
    let validation = path_classification_environment(&module, None, declarations.clone());
    (module, declarations, validation)
}

#[test]
fn valid_declaration_validation_keeps_the_registry_snapshot_shared() {
    let (module, mut declarations, validation) =
        declaration_snapshots("pub type State\n  pub Ready\nend\n");
    let original = declarations.adts.clone();
    quarantine_invalid_variant_refinement_declaration_types(
        &module,
        &validation,
        &mut declarations.effects,
        &mut declarations.adts,
    );
    assert!(Arc::ptr_eq(&original, &declarations.adts));
    assert!(
        declarations
            .adts
            .quarantined_type_identities()
            .next()
            .is_none()
    );
}

#[test]
fn invalid_declaration_quarantine_does_not_mutate_the_validation_snapshot() {
    let (module, mut declarations, validation) = declaration_snapshots(concat!(
        "pub type State\n  Hidden\nend\n",
        "pub type Broken\n  pub Wrapped(value: State::Hidden)\nend\n",
        "pub type BrokenAlias = Broken\n",
    ));
    let original = declarations.adts.clone();
    assert!(original.quarantined_type_identities().next().is_none());
    quarantine_invalid_variant_refinement_declaration_types(
        &module,
        &validation,
        &mut declarations.effects,
        &mut declarations.adts,
    );
    assert!(!Arc::ptr_eq(&original, &declarations.adts));
    assert!(
        declarations
            .adts
            .quarantined_type_identities()
            .next()
            .is_some()
    );
    assert!(original.quarantined_type_identities().next().is_none());
    assert!(
        validation
            .adts
            .quarantined_type_identities()
            .next()
            .is_none()
    );
}

#[test]
fn quarantine_matches_owned_declarations_after_signature_and_operation_permutations() {
    let (module, declarations, validation) = declaration_snapshots(concat!(
        "type State\n Ready\nend\n",
        "fn good(value: State::Ready) -> Int\n 1\nend\n",
        "fn bad(value: State::Missing) -> Int\n 1\nend\n",
        "effect Adjust\n good(value: State::Ready) -> Int\n bad(value: State::Missing) -> Int\nend\n",
        "handler good_handler(value: State::Ready) for Adjust\n good(value) => 1\n bad(value) => 1\nend\n",
        "handler bad_handler(value: State::Missing) for Adjust\n good(value) => 1\n bad(value) => 1\nend\n",
    ));
    for reverse in [false, true] {
        let mut callables = declared_callable_facts(
            &module,
            None,
            &declarations,
            FunctionSignaturePurpose::TypeChecking,
        );
        let mut functions = std::mem::take(&mut callables.functions);
        let mut effects = declarations.effects.clone();
        let mut handlers = std::mem::take(&mut callables.handlers);
        for function in &mut functions {
            function.params.fill(Type::int());
            function.return_type = Type::int();
        }
        for effect in &mut effects {
            for operation in &mut effect.operations {
                operation.params.fill(Type::int());
                operation.return_type = Type::int();
            }
        }
        for handler in &mut handlers {
            handler.params.fill(Type::int());
        }
        for owner in ["other_package", "other_module"] {
            let mut function = functions.iter().find(|f| f.name == "bad").unwrap().clone();
            let mut effect = effects[0].clone();
            let mut handler = handlers
                .iter()
                .find(|h| h.name == "bad_handler")
                .unwrap()
                .clone();
            if owner == "other_package" {
                function.package_name = Some(owner.into());
                effect.package_name = Some(owner.into());
                handler.package_name = Some(owner.into());
            } else {
                function.module_name = Some(owner.into());
                effect.module_name = Some(owner.into());
                handler.module_name = Some(owner.into());
            }
            functions.push(function);
            effects.push(effect);
            handlers.push(handler);
        }
        if reverse {
            functions.reverse();
            effects.reverse();
            handlers.reverse();
        }
        for effect in &mut effects {
            effect.operations.reverse();
        }
        quarantine_invalid_variant_refinement_function_types(&module, &validation, &mut functions);
        quarantine_invalid_variant_refinement_effect_types(&module, &validation, &mut effects);
        quarantine_invalid_variant_refinement_handler_types(&module, &validation, &mut handlers);
        for function in &functions {
            let expected = if function.package_name.is_none()
                && function.module_name.is_none()
                && function.name == "bad"
            {
                Type::Unknown
            } else {
                Type::int()
            };
            assert_eq!(
                function.params.as_slice(),
                std::slice::from_ref(&expected),
                "function {}: reverse={reverse}",
                function.name
            );
            assert_eq!(function.return_type, expected);
        }
        for effect in &effects {
            for operation in &effect.operations {
                let expected = if effect.package_name.is_none()
                    && effect.module_name.is_none()
                    && operation.name == "bad"
                {
                    Type::Unknown
                } else {
                    Type::int()
                };
                assert_eq!(
                    operation.params,
                    vec![expected.clone()],
                    "operation {}: reverse={reverse}",
                    operation.name
                );
                assert_eq!(operation.return_type, expected);
            }
        }
        for handler in &handlers {
            let expected = if handler.package_name.is_none()
                && handler.module_name.is_none()
                && handler.name == "bad_handler"
            {
                Type::Unknown
            } else {
                Type::int()
            };
            assert_eq!(
                handler.params,
                vec![expected],
                "handler {}: reverse={reverse}",
                handler.name
            );
        }
    }
}
