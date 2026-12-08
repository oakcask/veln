use super::*;

#[test]
fn qualified_function_visibility_preserves_call_value_and_owner_boundaries() {
    // The same selected import feeds checked lookup and private signature probes.
    // Only direct calls receive exact-companion private access.
    for (
        path,
        owner_module,
        owner_package,
        target_module,
        target_package,
        import,
        public,
        call,
        value,
    ) in [
        (
            "math.test.veln",
            "math__test_companion",
            "app",
            "math",
            "app",
            "use math",
            false,
            true,
            false,
        ),
        (
            "other.test.veln",
            "other__test_companion",
            "app",
            "math",
            "app",
            "use math",
            false,
            false,
            false,
        ),
        (
            "math_test.veln",
            "math_test",
            "app",
            "math",
            "app",
            "use math",
            false,
            false,
            false,
        ),
        (
            "math.test.veln",
            "math__test_companion",
            "app",
            "math",
            "dep",
            "use math from \"dep\"",
            false,
            false,
            false,
        ),
        (
            "main.veln",
            "main",
            "app",
            "math",
            "dep",
            "use math from \"dep\"",
            true,
            true,
            true,
        ),
        (
            "main.veln",
            "main",
            "app",
            "std::math",
            "std",
            "use std::math from \"std\"",
            false,
            false,
            false,
        ),
        (
            "caller.veln",
            "std::caller",
            "std",
            "std::math",
            "std",
            "use std::math",
            false,
            true,
            true,
        ),
    ] {
        let mut module = source_module(
            path,
            &format!("{import}\nfn caller() -> ()\n  ()\nend\n"),
            Some(owner_package),
            owner_module,
        );
        set_declaration_module_name(&mut module, owner_module);
        let mut target = source_module(
            "provider.veln",
            &format!(
                "{}fn answer() -> Int\n  42\nend\n",
                if public { "pub " } else { "" }
            ),
            Some(target_package),
            target_module,
        );
        set_declaration_module_name(&mut target, target_module);
        // A public namesake must not satisfy a private or missing target in the
        // selected package, even when it appears first in declaration order.
        let mut namesake = source_module(
            "namesake.veln",
            "pub fn answer() -> Bool\n  false\nend\n",
            Some("unrelated"),
            target_module,
        );
        set_declaration_module_name(&mut namesake, target_module);
        extend(&mut module, namesake);
        extend(&mut module, target);
        let environment = TypeEnvironment::from_module(&module);
        let signatures = module
            .functions
            .iter()
            .map(|source| {
                environment
                    .function_for(source)
                    .expect("complete fixture signature")
                    .clone()
            })
            .collect::<Vec<_>>();
        let access = crate::types::companion_access_targets(&module);
        let segments = vec!["math".to_string(), "answer".to_string()];
        let owner = Some(owner_module);
        let package = Some(owner_package);
        let context = format!("{path}: {owner_package}: {import}: public={public}");
        for (query, found) in [
            environment.function_path_in_owner(&segments, owner, package),
            environment.function_path(&segments, owner),
            crate::types::private_inference::function_signature_path(
                &segments,
                &module.uses,
                &signatures,
                owner,
                package,
                &access,
            ),
        ]
        .into_iter()
        .enumerate()
        {
            assert_eq!(
                found.is_some(),
                call,
                "call query {query}: {context}; access={access:?}"
            );
            if let Some(found) = found {
                assert_eq!(
                    found.package_name.as_deref(),
                    Some(target_package),
                    "{context}"
                );
                assert_eq!(
                    found.module_name.as_deref(),
                    Some(target_module),
                    "{context}"
                );
            }
        }
        for found in [
            environment.function_path_for_value_in_owner(&segments, owner, package),
            environment.function_path_for_value(&segments, owner),
        ] {
            assert_eq!(found.is_some(), value, "value: {context}");
        }
        assert!(
            crate::types::private_inference::function_signature_path(
                &segments,
                &module.uses,
                &signatures,
                owner,
                Some("unrelated"),
                &access,
            )
            .is_none(),
            "foreign importing owner: {context}"
        );
    }
}
