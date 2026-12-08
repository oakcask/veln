use super::*;

const SCHEMAS: &str = concat!(
    "schema Packet\n format binary\n length: UInt8\nend\n",
    "type State\n Connected\n Closed\nend\n",
    "schema Narrow\n state: State::Connected\nend\n",
);

#[derive(Clone, Copy, Debug)]
enum SchemaArgument {
    Encode,
    Decode,
    Validate,
}

impl SchemaArgument {
    fn expression(self) -> &'static str {
        match self {
            Self::Encode => "encode Packet from {length: 1}",
            Self::Decode => "decode Packet from view at base",
            Self::Validate => "validate Narrow from {state: state} at base",
        }
    }

    fn result_source(self) -> &'static str {
        match self {
            Self::Encode => "Result<ByteChunk, EncodeError>",
            Self::Decode => "DecodeStep<{length: Int}>",
            Self::Validate => "Result<{state: State::Connected}, DecodeError>",
        }
    }

    fn declared_result(self, env: &TypeEnvironment) -> Type {
        let signature = match self {
            Self::Encode => env.schema_encode_signature_in_owner(&["Packet".into()], None, None),
            Self::Decode => {
                env.schema_decode_step_signature_in_owner(&["Packet".into()], None, None)
            }
            Self::Validate => {
                env.schema_runtime_validation_signature_in_owner(&["Narrow".into()], None, None)
            }
        };
        signature.unwrap().return_type.clone()
    }
}

// Compiler contract: the accepted body instance and the effect query must agree
// across the shared-completion switch, not just on schema API result values.
#[test]
fn generic_local_scheme_aliases_keep_schema_argument_effects() {
    for schema in [
        SchemaArgument::Encode,
        SchemaArgument::Decode,
        SchemaArgument::Validate,
    ] {
        for (binders, callee) in [
            ("<T>", "noisy"),
            ("<T>", "f"),
            ("<T>", "noisy<RESULT>"),
            ("<T>", "f<RESULT>"),
            ("", "noisy"),
            ("", "f"),
        ] {
            let callee = callee.replace("RESULT", schema.result_source());
            for annotation in ["", ": Vec<Int>"] {
                for declared in ["", " effects [stdio]"] {
                    let value = if binders.is_empty() {
                        schema.result_source()
                    } else {
                        "T"
                    };
                    let source = format!(
                        "{SCHEMAS}fn noisy{binders}(xs: Vec<Int>, n: {value}) -> {value} effects [stdio]\n n\nend\nfn wrapper(state: State, view: ByteView, base: ByteOffset) -> ()\n let f = noisy\n let xs{annotation} = []\n let n = {callee}(xs, {})\n ()\nend\npub fn entry(state: State, view: ByteView, base: ByteOffset) -> (){declared}\n wrapper(state, view, base)\nend\n",
                        schema.expression()
                    );
                    let (module, diagnostics) = analyze(&source);
                    assert_eq!(
                        wrapper_effects(&module),
                        ["stdio"],
                        "{source}\n{diagnostics:#?}"
                    );
                    if declared.is_empty() {
                        assert_eq!(diagnostics.len(), 1, "{source}\n{diagnostics:#?}");
                        assert_eq!(diagnostics[0].id, "effect.missing_public");
                        assert!(!diagnostics[0].related.is_empty());
                    } else {
                        assert!(diagnostics.is_empty(), "{source}\n{diagnostics:#?}");
                    }
                    assert_schema_call_types(&module, schema, binders.is_empty(), &callee, &source);
                }
            }
        }
    }
}

// Semantic acceptance is checked separately from the public effect diagnostic:
// inferred instances, explicit declarations, and monotypes use different facts.
fn assert_schema_call_types(
    module: &SurfaceModule,
    schema: SchemaArgument,
    monomorphic: bool,
    callee: &str,
    source: &str,
) {
    let env = TypeEnvironment::from_module(module);
    let result = schema.declared_result(&env);
    let owner = env.function("noisy").unwrap();
    let checked = facts(module, "wrapper");
    if !monomorphic && !callee.starts_with("noisy<") {
        assert_eq!(checked.generic.len(), 1, "{source}");
        let instance = checked.generic.values().next().unwrap();
        assert_eq!(instance.target_name, owner.target_name);
        assert_eq!(instance.params, [Type::vec(Type::int()), result.clone()]);
        assert_eq!(instance.result, result);
    } else {
        assert!(checked.generic.is_empty(), "{source}");
        let (node_id, params, return_type) = if monomorphic {
            (
                owner.node_id,
                owner.params.clone(),
                owner.return_type.clone(),
            )
        } else {
            let signature = explicit_schema_call_signature(module, &env);
            (
                signature.origin.node_id,
                signature.params,
                signature.return_type,
            )
        };
        assert_eq!(node_id, owner.node_id);
        assert_eq!(params, [Type::vec(Type::int()), result.clone()]);
        assert_eq!(return_type, result);
    }
}

fn explicit_schema_call_signature(
    module: &SurfaceModule,
    env: &TypeEnvironment,
) -> crate::call_resolution::TypeCallSignature {
    let caller = module
        .functions
        .iter()
        .find(|f| f.name.as_deref() == Some("wrapper"))
        .unwrap();
    let veln_ast::BodyLineKind::Let { expr, .. } = &caller.body[2].kind else {
        panic!()
    };
    let veln_ast::ExprKind::Call { callee, .. } = &expr.kind else {
        panic!()
    };
    crate::call_resolution::generic::type_signature(callee, caller, env).unwrap()
}

#[test]
fn generic_local_scheme_aliases_resolve_schema_inside_argument_regions() {
    for schema in [
        SchemaArgument::Encode,
        SchemaArgument::Decode,
        SchemaArgument::Validate,
    ] {
        for (shape, expression) in [
            ("T", format!("begin\n {}\n end", schema.expression())),
            ("Vec<T>", format!("[{}]", schema.expression())),
            ("{value: T}", format!("{{value: {}}}", schema.expression())),
        ] {
            let source = format!(
                "{SCHEMAS}fn noisy<T>(xs: Vec<Int>, n: {shape}) -> {shape} effects [stdio]\n n\nend\nfn wrapper(state: State, view: ByteView, base: ByteOffset) -> ()\n let f = noisy\n let xs = []\n let n = f(xs, {expression})\n ()\nend\npub fn entry(state: State, view: ByteView, base: ByteOffset) -> () effects [stdio]\n wrapper(state, view, base)\nend\n"
            );
            let (module, diagnostics) = analyze(&source);
            assert!(diagnostics.is_empty(), "{source}\n{diagnostics:#?}");
            assert_eq!(wrapper_effects(&module), ["stdio"], "{source}");
            let env = TypeEnvironment::from_module(&module);
            let result = schema.declared_result(&env);
            let result = match shape {
                "Vec<T>" => Type::vec(result),
                "{value: T}" => Type::Record(vec![("value".into(), result)]),
                _ => result,
            };
            let checked = facts(&module, "wrapper");
            assert_eq!(checked.generic.len(), 1);
            let instance = checked.generic.values().next().unwrap();
            assert_eq!(instance.target_name, "noisy");
            assert_eq!(instance.params, [Type::vec(Type::int()), result.clone()]);
            assert_eq!(instance.result, result);
        }
    }
}

#[test]
fn generic_local_scheme_aliases_reject_schema_arguments_without_committing_completion() {
    for (schema, invalid, evaluated) in [
        (
            SchemaArgument::Encode,
            "encode Packet from {length: begin\n observed()\n true\n end}",
            "encode Packet from {length: observed()}",
        ),
        (
            SchemaArgument::Decode,
            "decode Packet from begin\n observed()\n true\n end at base",
            "decode Packet from begin\n observed()\n view\n end at base",
        ),
        (
            SchemaArgument::Validate,
            "validate Narrow from {state: begin\n observed()\n 1\n end} at base",
            "validate Narrow from {state: begin\n observed()\n state\n end} at base",
        ),
    ] {
        for (expression, flag) in [(invalid, "true"), (evaluated, "1")] {
            for callee in ["f".into(), format!("f<{}>", schema.result_source())] {
                let source = format!(
                    "{SCHEMAS}{IDENTITY}fn observed() -> Int effects [random]\n 1\nend\nfn noisy<T>(xs: Vec<Int>, n: T, flag: Bool) -> T effects [time]\n n\nend\nfn wrapper(state: State, view: ByteView, base: ByteOffset) -> ()\n let f = noisy\n let id = identity\n let xs = []\n let ys = xs\n let bad = {callee}(xs, {expression}, {flag})\n let fixed: Vec<String> = ys\n let good = id(xs)\n let other = id(42)\n ()\nend\npub fn entry(state: State, view: ByteView, base: ByteOffset) -> () effects [random]\n wrapper(state, view, base)\nend\n"
                );
                let (module, diagnostics) = analyze(&source);
                assert_eq!(diagnostics.len(), 1, "{source}\n{diagnostics:#?}");
                assert_eq!(diagnostics[0].id, "type.mismatch", "{source}");
                assert_eq!(wrapper_effects(&module), ["random"], "{source}");
                let checked = facts(&module, "wrapper");
                assert_eq!(checked.generic.len(), 2, "{source}");
                let mut results = checked
                    .generic
                    .values()
                    .map(|instance| {
                        assert_eq!(instance.target_name, "identity");
                        instance.result.render()
                    })
                    .collect::<Vec<_>>();
                results.sort();
                assert_eq!(results, ["Int", "Vec<String>"], "{source}");
            }
        }
    }
}

#[test]
fn generic_local_scheme_aliases_resolve_schema_owners_and_access() {
    for (visibility, path, accepted) in [
        ("pub ", "app.veln", true),
        ("", "app.veln", false),
        ("", "api.test.veln", true),
        ("", "other.test.veln", false),
    ] {
        for (expression, result) in [
            (
                "encode selected::Packet from {length: 1}",
                "Result<ByteChunk, EncodeError>",
            ),
            (
                "decode selected::Packet from view at base",
                "DecodeStep<{length: Int}>",
            ),
            (
                "validate selected::Narrow from {state: state} at base",
                "Result<{state: selected::State::Connected}, DecodeError>",
            ),
        ] {
            // The local Packet has a different payload. Lookup must use the
            // imported owner, not the local name or private-signature fallback.
            let module = merged_modules_with_identities(vec![
                (
                    "api",
                    SourceFile::new(
                        "api.veln",
                        format!(
                            "{visibility}schema Packet\n format binary\n length: UInt8\nend\npub type State\n pub Connected\n pub Closed\nend\n{visibility}schema Narrow\n state: State::Connected\nend\n"
                        ),
                    ),
                ),
                (
                    "app",
                    SourceFile::new(
                        path,
                        format!(
                            "use api as selected\nschema Packet\n format binary\n other: UInt8\nend\nfn noisy<T>(xs: Vec<Int>, n: T) -> T effects [stdio]\n n\nend\nfn wrapper(state: selected::State, view: ByteView, base: ByteOffset) -> ()\n let f = noisy\n let xs = []\n let n = f(xs, {expression})\n ()\nend\n"
                        ),
                    ),
                ),
            ]);
            let diagnostics = analyze_surface_module(&module);
            let env = TypeEnvironment::from_module(&module);
            let effects = &env
                .function_path_in_owner(&["wrapper".into()], Some("app"), None)
                .unwrap()
                .effects;
            let checked = facts(&module, "wrapper");
            if accepted {
                assert!(
                    diagnostics.is_empty(),
                    "{path}: {expression}\n{diagnostics:#?}"
                );
                assert_eq!(effects, &["stdio"], "{path}: {expression}");
                assert_eq!(checked.generic.len(), 1);
                let instance = checked.generic.values().next().unwrap();
                assert_eq!(
                    instance.target_name,
                    env.function_path_in_owner(&["noisy".into()], Some("app"), None)
                        .unwrap()
                        .target_name
                );
                let expected = env.canonicalize_type_annotation_in_owner(
                    crate::type_syntax::parse_type_or_unknown(Some(result)),
                    Some("app"),
                    None,
                );
                assert_eq!(instance.result, expected, "{path}: {expression}");
                assert_eq!(instance.params, [Type::vec(Type::int()), expected]);
            } else {
                assert!(!diagnostics.is_empty(), "{path}: {expression}");
                assert!(!effects.iter().any(|effect| effect == "stdio"));
                assert!(checked.generic.is_empty());
            }
        }
    }
}
