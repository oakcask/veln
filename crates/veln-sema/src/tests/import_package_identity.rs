use super::support::*;
use crate::semantic_model::Type;
use crate::types::TypeEnvironment;

fn source_module(path: &str, text: &str, package: Option<&str>, name: &str) -> SurfaceModule {
    let source = SourceFile::new(path, text);
    let parsed = parse(&source);
    assert!(parsed.diagnostics.is_empty(), "{:#?}", parsed.diagnostics);
    let span = source.span(veln_source::TextRange::new(0, 0));
    match package {
        Some(package) => veln_ast::lower_surface_ast_with_package_module_identity(
            &parsed.tree,
            package.to_string(),
            name.to_string(),
            span,
        ),
        None => {
            veln_ast::lower_surface_ast_with_module_identity(&parsed.tree, name.to_string(), span)
        }
    }
}

fn extend(module: &mut SurfaceModule, other: SurfaceModule) {
    module.uses.extend(other.uses);
    module.module_values.extend(other.module_values);
    module.functions.extend(other.functions);
    module.effects.extend(other.effects);
    module.handlers.extend(other.handlers);
    module.types.extend(other.types);
    module.schemas.extend(other.schemas);
    module.aliases.extend(other.aliases);
}

fn set_declaration_module_name(module: &mut SurfaceModule, name: &str) {
    for use_decl in &mut module.uses {
        use_decl.module_name = Some(name.to_string());
    }
    for function in &mut module.functions {
        function.module_name = Some(name.to_string());
    }
    for value in &mut module.module_values {
        value.module_name = Some(name.to_string());
    }
    for effect in &mut module.effects {
        effect.module_name = Some(name.to_string());
    }
    for handler in &mut module.handlers {
        handler.module_name = Some(name.to_string());
    }
    for type_decl in &mut module.types {
        type_decl.module_name = Some(name.to_string());
    }
    for schema in &mut module.schemas {
        schema.module_name = Some(name.to_string());
    }
    for alias in &mut module.aliases {
        alias.module_name = Some(name.to_string());
    }
}

fn same_spelled_module_values_fixture(
    source_order: [usize; 3],
    reverse_imports: bool,
    reverse_declarations: bool,
) -> SurfaceModule {
    let imports = [
        "use shared as first from \"selected/pkg\"\n",
        "use shared as second from \"namesake/pkg\"\n",
    ];
    let imports = if reverse_imports {
        format!("{}{}", imports[1], imports[0])
    } else {
        imports.concat()
    };
    let mut app = source_module(
        "app.veln",
        &format!(
            "{imports}fn first_value() -> first::Marker\n  first::answer\nend\n\
             fn second_value() -> second::Marker\n  second::answer\nend\n\
             fn first_equal_value() -> Int\n  first::distraction\nend\n\
             fn second_equal_value() -> Int\n  second::distraction\nend\n"
        ),
        Some("owner/pkg"),
        "app",
    );
    for use_decl in &mut app.uses {
        use_decl.name = "shared".to_string();
    }
    let declarations = concat!(
        "pub type Marker\n  pub Value\nend\n",
        "pub let answer: Marker = Value\n",
        "pub let distraction: Int = 2\n",
    );
    let mut selected = source_module(
        "selected/shared.veln",
        declarations,
        Some("selected/pkg"),
        "shared",
    );
    let mut namesake = source_module(
        "namesake/shared.veln",
        declarations,
        Some("namesake/pkg"),
        "shared",
    );
    set_declaration_module_name(&mut selected, "shared");
    set_declaration_module_name(&mut namesake, "shared");
    if reverse_declarations {
        selected.module_values.reverse();
        namesake.module_values.reverse();
    }
    let sources = [app, selected, namesake];
    let mut merged = sources[source_order[0]].clone();
    for index in source_order.into_iter().skip(1) {
        extend(&mut merged, sources[index].clone());
    }
    merged
}

fn module_value_for_alias<'a>(
    environment: &'a TypeEnvironment,
    alias: &str,
    name: &str,
) -> crate::types::PublishedModuleValueSignature<'a> {
    match environment.module_value_path_in_owner(
        &[alias.to_string(), name.to_string()],
        Some("owner/pkg::app"),
        Some("owner/pkg"),
    ) {
        crate::types::ModuleValueLookup::Available(value) => value,
        _ => panic!("expected {alias} package value"),
    }
}

#[test]
fn same_spelled_module_values_from_distinct_packages_keep_distinct_identity() {
    for source_order in [
        [0, 1, 2],
        [0, 2, 1],
        [1, 0, 2],
        [1, 2, 0],
        [2, 0, 1],
        [2, 1, 0],
    ] {
        for reverse_imports in [false, true] {
            for reverse_declarations in [false, true] {
                let app = same_spelled_module_values_fixture(
                    source_order,
                    reverse_imports,
                    reverse_declarations,
                );
                let context = format!(
                    "source_order={source_order:?}, reverse_imports={reverse_imports}, \
                     reverse_declarations={reverse_declarations}"
                );
                let diagnostics = analyze_surface_module(&app);
                assert!(
                    diagnostics.iter().all(|diagnostic| {
                        !matches!(
                            diagnostic.id.as_str(),
                            "name.unresolved" | "name.ambiguous" | "name.duplicate"
                        )
                    }),
                    "{context}: {diagnostics:#?}"
                );

                let environment = TypeEnvironment::from_module(&app);
                for (alias, package, name) in [
                    ("first", "selected/pkg", "answer"),
                    ("second", "namesake/pkg", "answer"),
                    ("first", "selected/pkg", "distraction"),
                    ("second", "namesake/pkg", "distraction"),
                ] {
                    let value = module_value_for_alias(&environment, alias, name);
                    assert_eq!(
                        (
                            value.declaration.package_name.as_deref(),
                            value.declaration.module_name.as_deref(),
                            value.declaration.name.as_deref(),
                        ),
                        (Some(package), Some("shared"), Some(name)),
                        "alias={alias}, name={name}, {context}"
                    );
                    if name == "answer" {
                        assert!(
                            matches!(
                                value.ty().as_type(),
                                Type::Named { identity, .. }
                                    if identity == &format!("{package}::shared::Marker")
                            ),
                            "alias={alias}, {context}: {:?}",
                            value.ty()
                        );
                    } else {
                        assert_eq!(
                            value.ty().as_type(),
                            &Type::int(),
                            "alias={alias}, {context}"
                        );
                    }
                }

                let lowered = lower_checked_surface_module(&app);
                let core = lowered.core.expect("package identities should reach core");
                let ir = lowered.ir.expect("package identities should reach IR");
                for (function_name, package, value_name) in [
                    ("first_value", "selected/pkg", "answer"),
                    ("second_value", "namesake/pkg", "answer"),
                    ("first_equal_value", "selected/pkg", "distraction"),
                    ("second_equal_value", "namesake/pkg", "distraction"),
                ] {
                    let function = core
                        .functions
                        .iter()
                        .find(|function| function.name.ends_with(function_name))
                        .expect("core function");
                    assert!(
                        matches!(
                            function.body.last().map(|statement| &statement.kind),
                            Some(veln_core::CoreStmtKind::Return {
                                expr: veln_core::CoreExpr {
                                    kind: veln_core::CoreExprKind::ModuleValue(identity),
                                    ..
                                }
                            }) if identity.package.as_deref() == Some(package)
                                && identity.module.as_deref() == Some("shared")
                                && identity.name == value_name
                        ),
                        "{function_name}, {context}: {function:#?}"
                    );
                    let function = ir
                        .functions
                        .iter()
                        .find(|function| function.name.ends_with(function_name))
                        .expect("IR function");
                    assert!(
                        matches!(
                            function.body.last().map(|statement| &statement.kind),
                            Some(veln_ir::IrStmtKind::Return {
                                value: veln_ir::IrExpr {
                                    kind: veln_ir::IrExprKind::ModuleValue(identity),
                                    ..
                                }
                            }) if identity.package.as_deref() == Some(package)
                                && identity.module.as_deref() == Some("shared")
                                && identity.name == value_name
                        ),
                        "{function_name}, {context}: {function:#?}"
                    );
                }
            }
        }
    }
}

#[test]
fn qualified_module_value_match_refinement_uses_declaration_identity_and_restores_scope() {
    let mut app = source_module(
        "app.veln",
        concat!(
            "use a::b as wire\n",
            "fn inspect() -> ()\n",
            "  let current: Int = 0\n",
            "  match wire::current\n",
            "    a::b::State::Ready => begin\n",
            "      let direct: a::b::State::Ready = a::b::current\n",
            "      let aliased: wire::State::Ready = wire::current\n",
            "      ()\n",
            "    end\n",
            "    a::b::State::Closed => begin\n",
            "      let direct: a::b::State::Closed = a::b::current\n",
            "      let aliased: wire::State::Closed = wire::current\n",
            "      ()\n",
            "    end\n",
            "  end\n",
            "  let restored: a::b::State::Ready = wire::current\n",
            "end\n",
        ),
        None,
        "app",
    );
    let values = source_module(
        "a/b.veln",
        concat!(
            "pub type State\n",
            "  pub Ready\n",
            "  pub Closed\n",
            "end\n",
            "pub let current: State = Ready\n",
        ),
        None,
        "a::b",
    );
    extend(&mut app, values);

    let diagnostics = analyze_surface_module(&app);
    assert_eq!(diagnostics.len(), 1, "{diagnostics:#?}");
    assert_eq!(diagnostics[0].id, "type.variant_mismatch");
    assert_eq!(
        diagnostics[0].message,
        "value of type `State` is not assignable to variant type `State::Ready`"
    );
}

#[test]
fn qualified_module_value_nested_fields_share_direct_alias_and_local_root_identity() {
    let mut app = source_module(
        "app.veln",
        concat!(
            "use a::b as wire\n",
            "fn inspect() -> ()\n",
            "  let local = wire::snapshot\n",
            "  match a::b::snapshot.session.state\n",
            "    a::b::State::Failed => ()\n",
            "    a::b::State::Ready => begin\n",
            "      let direct: wire::State::Ready = a::b::snapshot.session.state\n",
            "      let aliased: wire::State::Ready = wire::snapshot.session.state\n",
            "      let rooted_local: wire::State::Ready = local.session.state\n",
            "      ()\n",
            "    end\n",
            "    a::b::State::Ready => ()\n",
            "    remaining => begin\n",
            "      let direct: wire::State::Closed = wire::snapshot.session.state\n",
            "      let rooted_local: wire::State::Closed = local.session.state\n",
            "      let residual: wire::State::Closed = remaining\n",
            "      ()\n",
            "    end\n",
            "  end\n",
            "  let restored_direct: wire::State::Ready = wire::snapshot.session.state\n",
            "  let restored_local: wire::State::Ready = local.session.state\n",
            "end\n",
        ),
        None,
        "app",
    );
    let values = source_module(
        "a/b.veln",
        concat!(
            "pub type State\n",
            "  pub Ready\n",
            "  pub Closed\n",
            "  pub Failed\n",
            "end\n",
            "pub let snapshot: {session: {state: State::Ready | State::Closed}} = {session: {state: Ready}}\n",
        ),
        None,
        "a::b",
    );
    extend(&mut app, values);

    let diagnostics = analyze_surface_module(&app);
    assert_eq!(diagnostics.len(), 4, "{diagnostics:#?}");
    assert_eq!(diagnostics[0].id, "type.match_impossible_variant");
    assert_eq!(diagnostics[1].id, "type.match_redundant_arm");
    assert!(
        diagnostics[2..]
            .iter()
            .all(|diagnostic| diagnostic.id == "type.variant_mismatch")
    );
}

#[test]
fn qualified_module_value_fields_keep_finite_domain_through_widened_record_local() {
    let mut app = source_module(
        "app.veln",
        concat!(
            "use a::b as wire\n",
            "fn inspect() -> ()\n",
            "  let widened: {session: {state: wire::State}} = wire::snapshot\n",
            "  match widened.session.state\n",
            "    wire::State::Failed => ()\n",
            "    wire::State::Ready => begin\n",
            "      let direct: wire::State::Ready = a::b::snapshot.session.state\n",
            "      let local: wire::State::Ready = widened.session.state\n",
            "      ()\n",
            "    end\n",
            "    remaining => begin\n",
            "      let direct: wire::State::Closed = wire::snapshot.session.state\n",
            "      let local: wire::State::Closed = widened.session.state\n",
            "      let residual: wire::State::Closed = remaining\n",
            "      ()\n",
            "    end\n",
            "  end\n",
            "  let restored_direct: wire::State::Ready = wire::snapshot.session.state\n",
            "  let restored_local: wire::State::Ready = widened.session.state\n",
            "end\n",
        ),
        None,
        "app",
    );
    let values = source_module(
        "a/b.veln",
        concat!(
            "pub type State\n",
            "  pub Ready\n",
            "  pub Closed\n",
            "  pub Failed\n",
            "end\n",
            "pub let snapshot: {session: {state: State::Ready | State::Closed}} = {session: {state: Ready}}\n",
        ),
        None,
        "a::b",
    );
    extend(&mut app, values);

    let diagnostics = analyze_surface_module(&app);
    assert_eq!(diagnostics.len(), 3, "{diagnostics:#?}");
    assert_eq!(diagnostics[0].id, "type.match_impossible_variant");
    assert_eq!(diagnostics[1].id, "type.variant_mismatch");
    assert_eq!(
        diagnostics[1].message,
        "value of type `State::Ready | State::Closed` is not assignable to variant type `State::Ready`"
    );
    assert_eq!(diagnostics[2].id, "type.variant_mismatch");
    assert_eq!(
        diagnostics[2].message,
        "value of type `State` is not assignable to variant type `State::Ready`"
    );
}

#[test]
fn qualified_module_value_aliases_share_transitive_refinement_and_finite_domains() {
    let mut app = source_module(
        "app.veln",
        concat!(
            "use a::b as wire\n",
            "fn inspect() -> ()\n",
            "  let local = ((wire::limited))\n",
            "  let transitive = local\n",
            "  let widened: wire::State = transitive\n",
            "  match wire::limited\n",
            "    a::b::State::Ready => begin\n",
            "      let local_ready: wire::State::Ready = local\n",
            "      let transitive_ready: wire::State::Ready = transitive\n",
            "      let widened_ready: wire::State::Ready = widened\n",
            "      ()\n",
            "    end\n",
            "    remaining => begin\n",
            "      let local_closed: wire::State::Closed = local\n",
            "      let remaining_closed: wire::State::Closed = remaining\n",
            "      ()\n",
            "    end\n",
            "  end\n",
            "  match widened\n",
            "    a::b::State::Ready => begin\n",
            "      let direct_ready: wire::State::Ready = a::b::limited\n",
            "      ()\n",
            "    end\n",
            "    remaining => begin\n",
            "      let direct_closed: wire::State::Closed = wire::limited\n",
            "      match transitive\n",
            "        a::b::State::Closed => begin\n",
            "          let nested_closed: wire::State::Closed = widened\n",
            "          ()\n",
            "        end\n",
            "      end\n",
            "      let restored_outer: wire::State::Closed = local\n",
            "      let remaining_closed: wire::State::Closed = remaining\n",
            "      ()\n",
            "    end\n",
            "    a::b::State::Failed => ()\n",
            "  end\n",
            "  let restored: wire::State::Ready = transitive\n",
            "end\n",
        ),
        None,
        "app",
    );
    let values = source_module(
        "a/b.veln",
        concat!(
            "pub type State\n",
            "  pub Ready\n",
            "  pub Closed\n",
            "  pub Failed\n",
            "end\n",
            "pub let limited: State::Ready | State::Closed = Ready\n",
        ),
        None,
        "a::b",
    );
    extend(&mut app, values);

    let diagnostics = analyze_surface_module(&app);
    assert_eq!(diagnostics.len(), 2, "{diagnostics:#?}");
    assert_eq!(diagnostics[0].id, "type.match_impossible_variant");
    assert_eq!(diagnostics[1].id, "type.variant_mismatch");
}

#[test]
fn failed_and_computed_initializers_do_not_join_module_value_refinement() {
    let mut app = source_module(
        "app.veln",
        concat!(
            "use states as wire\n",
            "fn inspect() -> ()\n",
            "  let invalid: Option<Int> = wire::current\n",
            "  let constructed = wire::State::Ready\n",
            "  let called = wire::read()\n",
            "  let callback = wire::read\n",
            "  match wire::current\n",
            "    wire::State::Ready => begin\n",
            "      let unchanged: Option<Int> = invalid\n",
            "      let callable = callback\n",
            "      ()\n",
            "    end\n",
            "    wire::State::Closed => ()\n",
            "  end\n",
            "  match constructed\n",
            "    wire::State::Ready => begin\n",
            "      let unrelated: wire::State::Ready = wire::current\n",
            "      ()\n",
            "    end\n",
            "    wire::State::Closed => ()\n",
            "  end\n",
            "  match called\n",
            "    wire::State::Ready => begin\n",
            "      let unrelated: wire::State::Ready = wire::current\n",
            "      ()\n",
            "    end\n",
            "    wire::State::Closed => ()\n",
            "  end\n",
            "end\n",
        ),
        None,
        "app",
    );
    let values = source_module(
        "states.veln",
        concat!(
            "pub type State\n",
            "  pub Ready\n",
            "  pub Closed\n",
            "end\n",
            "pub let current: State = Ready\n",
            "pub fn read() -> State\n",
            "  Ready\n",
            "end\n",
        ),
        None,
        "states",
    );
    extend(&mut app, values);

    let diagnostics = analyze_surface_module(&app);
    assert_eq!(diagnostics.len(), 4, "{diagnostics:#?}");
    assert_eq!(diagnostics[0].id, "type.mismatch");
    assert_eq!(diagnostics[1].id, "type.variant_mismatch");
    assert_eq!(diagnostics[2].id, "type.match_impossible_variant");
    assert_eq!(diagnostics[3].id, "type.variant_mismatch");
}

#[test]
fn exact_companion_refines_an_available_private_module_value_by_declaration_identity() {
    let module = merged_modules_with_identities(vec![
        (
            "math",
            SourceFile::new(
                "math.veln",
                "pub type State\n  pub Ready\n  pub Closed\nend\nlet current: State = Ready\n",
            ),
        ),
        (
            "math.test",
            SourceFile::new(
                "math.test.veln",
                concat!(
                    "use math\n",
                    "fn inspect() -> ()\n",
                    "  match math::current\n",
                    "    math::State::Ready => begin\n",
                    "      let selected: math::State::Ready = math::current\n",
                    "      ()\n",
                    "    end\n",
                    "    math::State::Closed => ()\n",
                    "  end\n",
                    "end\n",
                ),
            ),
        ),
    ]);

    crate::analysis::reset_stable_place_work();
    let diagnostics = analyze_surface_module(&module);
    let work = crate::analysis::take_stable_place_work();

    assert!(diagnostics.is_empty(), "{diagnostics:#?}");
    assert_eq!(work.roots_created, 1, "{work:#?}");
}

#[test]
fn inaccessible_and_unavailable_private_module_values_do_not_create_stable_roots() {
    let stable_roots = |sources| {
        let module = merged_modules_with_identities(sources);
        crate::analysis::reset_stable_place_work();
        let diagnostics = analyze_surface_module(&module);
        let work = crate::analysis::take_stable_place_work();
        (diagnostics, work.roots_created)
    };

    let (ordinary_diagnostics, ordinary_roots) = stable_roots(vec![
        (
            "math",
            SourceFile::new(
                "math.veln",
                "pub type State\n  pub Ready\n  pub Closed\nend\nlet current: State = Ready\n",
            ),
        ),
        (
            "consumer",
            SourceFile::new(
                "consumer.veln",
                "use math\nfn inspect() -> ()\n  match math::current\n    _ => ()\n  end\nend\n",
            ),
        ),
    ]);
    assert_eq!(ordinary_roots, 0);
    assert!(
        ordinary_diagnostics.iter().any(|diagnostic| {
            diagnostic.id == "name.unresolved"
                && diagnostic.message == "unresolved value `math::current`"
        }),
        "{ordinary_diagnostics:#?}"
    );

    let (unavailable_diagnostics, unavailable_roots) = stable_roots(vec![
        (
            "math",
            SourceFile::new("math.veln", "let current: Option<Int> = 0\n"),
        ),
        (
            "math.test",
            SourceFile::new(
                "math.test.veln",
                "use math\nfn inspect() -> ()\n  match math::current\n    _ => ()\n  end\nend\n",
            ),
        ),
    ]);
    assert_eq!(unavailable_roots, 0);
    assert!(
        unavailable_diagnostics.iter().any(|diagnostic| {
            diagnostic.id == "name.unresolved"
                && diagnostic.message == "unresolved value `math::current`"
        }),
        "{unavailable_diagnostics:#?}"
    );
}

#[test]
fn qualified_module_value_match_refinement_keeps_package_identities_distinct() {
    let mut app = source_module(
        "app.veln",
        concat!(
            "use shared as first from \"first/pkg\"\n",
            "use shared as second from \"second/pkg\"\n",
            "fn inspect() -> ()\n",
            "  let selected = first::current\n",
            "  let namesake = second::current\n",
            "  match selected\n",
            "    Some(_) => begin\n",
            "      let direct: Option<Int>::Some = first::current\n",
            "      let unrelated: Option<Int>::Some = second::current\n",
            "      let unrelated_local: Option<Int>::Some = namesake\n",
            "      ()\n",
            "    end\n",
            "    None => ()\n",
            "  end\n",
            "end\n",
        ),
        Some("owner/pkg"),
        "app",
    );
    for use_decl in &mut app.uses {
        use_decl.name = "shared".to_string();
    }
    let declarations = "pub let current: Option<Int> = Some(1)\n";
    let mut first = source_module(
        "first/shared.veln",
        declarations,
        Some("first/pkg"),
        "shared",
    );
    let mut second = source_module(
        "second/shared.veln",
        declarations,
        Some("second/pkg"),
        "shared",
    );
    set_declaration_module_name(&mut first, "shared");
    set_declaration_module_name(&mut second, "shared");
    extend(&mut app, first);
    extend(&mut app, second);

    let diagnostics = analyze_surface_module(&app);
    assert_eq!(diagnostics.len(), 2, "{diagnostics:#?}");
    assert!(
        diagnostics
            .iter()
            .all(|diagnostic| diagnostic.id == "type.variant_mismatch")
    );
}

#[test]
fn qualified_module_value_field_refinement_keeps_package_identities_distinct() {
    let mut app = source_module(
        "app.veln",
        concat!(
            "use shared as first from \"first/pkg\"\n",
            "use shared as second from \"second/pkg\"\n",
            "fn inspect() -> ()\n",
            "  let namesake = second::snapshot\n",
            "  match first::snapshot.state\n",
            "    Some(_) => begin\n",
            "      let selected: Option<Int>::Some = first::snapshot.state\n",
            "      let unrelated: Option<Int>::Some = second::snapshot.state\n",
            "      let unrelated_local: Option<Int>::Some = namesake.state\n",
            "      ()\n",
            "    end\n",
            "    None => ()\n",
            "  end\n",
            "end\n",
        ),
        Some("owner/pkg"),
        "app",
    );
    for use_decl in &mut app.uses {
        use_decl.name = "shared".to_string();
    }
    let declarations = "pub let snapshot: {state: Option<Int>} = {state: Some(1)}\n";
    let mut first = source_module(
        "first/shared.veln",
        declarations,
        Some("first/pkg"),
        "shared",
    );
    let mut second = source_module(
        "second/shared.veln",
        declarations,
        Some("second/pkg"),
        "shared",
    );
    set_declaration_module_name(&mut first, "shared");
    set_declaration_module_name(&mut second, "shared");
    extend(&mut app, first);
    extend(&mut app, second);

    let diagnostics = analyze_surface_module(&app);
    assert_eq!(diagnostics.len(), 2, "{diagnostics:#?}");
    assert!(
        diagnostics
            .iter()
            .all(|diagnostic| diagnostic.id == "type.variant_mismatch")
    );
}

#[test]
fn qualified_calls_do_not_acquire_module_value_match_identity() {
    let mut app = source_module(
        "app.veln",
        concat!(
            "use states\n",
            "fn inspect() -> ()\n",
            "  match states::read()\n",
            "    states::State::Ready => begin\n",
            "      let repeated: states::State::Ready = states::read()\n",
            "      ()\n",
            "    end\n",
            "    states::State::Closed => ()\n",
            "  end\n",
            "end\n",
        ),
        None,
        "app",
    );
    let states = source_module(
        "states.veln",
        concat!(
            "pub type State\n",
            "  pub Ready\n",
            "  pub Closed\n",
            "end\n",
            "pub fn read() -> State\n",
            "  Ready\n",
            "end\n",
        ),
        None,
        "states",
    );
    extend(&mut app, states);

    let diagnostics = analyze_surface_module(&app);
    assert_eq!(diagnostics.len(), 1, "{diagnostics:#?}");
    assert_eq!(diagnostics[0].id, "type.variant_mismatch");
}

#[test]
fn non_module_value_qualified_paths_do_not_create_stable_roots() {
    let stable_roots = |module: &SurfaceModule| {
        crate::analysis::reset_stable_place_work();
        let _ = analyze_surface_module(module);
        crate::analysis::take_stable_place_work().roots_created
    };

    let mut app = source_module(
        "app.veln",
        concat!(
            "use states\n",
            "fn inspect() -> ()\n",
            "  match states::State::Ready\n",
            "    states::State::Ready => ()\n",
            "  end\n",
            "  match states::read\n",
            "    _ => ()\n",
            "  end\n",
            "  match states::read()\n",
            "    states::State::Ready => ()\n",
            "    states::State::Closed => ()\n",
            "  end\n",
            "  match missing::current\n",
            "    _ => ()\n",
            "  end\n",
            "end\n",
        ),
        None,
        "app",
    );
    let states = source_module(
        "states.veln",
        concat!(
            "pub type State\n",
            "  pub Ready\n",
            "  pub Closed\n",
            "end\n",
            "pub fn read() -> State\n",
            "  Ready\n",
            "end\n",
        ),
        None,
        "states",
    );
    extend(&mut app, states);
    assert_eq!(stable_roots(&app), 0);

    let mut ambiguous = source_module(
        "ambiguous.veln",
        concat!(
            "use alpha as shared\n",
            "use beta as shared\n",
            "fn inspect() -> ()\n",
            "  match shared::current\n",
            "    _ => ()\n",
            "  end\n",
            "end\n",
        ),
        None,
        "ambiguous",
    );
    for (name, value) in [("alpha", "1"), ("beta", "2")] {
        extend(
            &mut ambiguous,
            source_module(
                &format!("{name}.veln"),
                &format!("pub let current: Int = {value}\n"),
                None,
                name,
            ),
        );
    }
    assert_eq!(stable_roots(&ambiguous), 0);

    let mut unavailable = source_module(
        "consumer.veln",
        concat!(
            "use values\n",
            "fn inspect() -> ()\n",
            "  match values::current\n",
            "    _ => ()\n",
            "  end\n",
            "end\n",
        ),
        None,
        "consumer",
    );
    extend(
        &mut unavailable,
        source_module(
            "values.veln",
            "pub let current: Int = missing\n",
            None,
            "values",
        ),
    );
    assert_eq!(stable_roots(&unavailable), 0);
}

#[test]
fn dependency_owned_module_value_annotations_use_imported_sibling_types() {
    let states = concat!(
        "type Secret\n",
        "  pub Value\n",
        "end\n",
        "pub type State\n",
        "  pub Ready\n",
        "  Hidden\n",
        "end\n",
    );
    let shared = concat!(
        "use states\n",
        "pub let ready: states::State::Ready = states::State::Ready\n",
        "pub let nested: {state: states::State::Ready} = {state: states::State::Ready}\n",
        "pub let private_named: {secret: states::Secret} = 0\n",
        "pub let private_variant: Option<states::State::Hidden> = 0\n",
    );

    for reverse in [false, true] {
        let mut one_states = source_module("one/states.veln", states, Some("one/pkg"), "states");
        let mut one_shared = source_module("one/shared.veln", shared, Some("one/pkg"), "shared");
        let mut two_states = source_module("two/states.veln", states, Some("two/pkg"), "states");
        let mut two_shared = source_module("two/shared.veln", shared, Some("two/pkg"), "shared");
        set_declaration_module_name(&mut one_states, "states");
        set_declaration_module_name(&mut one_shared, "shared");
        set_declaration_module_name(&mut two_states, "states");
        set_declaration_module_name(&mut two_shared, "shared");
        assert!(one_shared.types.is_empty());
        assert!(two_shared.types.is_empty());

        let ordered = if reverse {
            [two_shared, one_states, two_states, one_shared]
        } else {
            [one_shared, two_states, one_states, two_shared]
        };
        let mut module = ordered[0].clone();
        for other in ordered.into_iter().skip(1) {
            extend(&mut module, other);
        }

        let diagnostics = analyze_surface_module(&module);
        assert!(
            diagnostics.iter().all(|diagnostic| {
                diagnostic.id != "type.invalid_annotation"
                    && !(diagnostic.id == "name.unresolved"
                        && diagnostic.message.contains("State::Ready"))
            }),
            "reverse={reverse}: {diagnostics:#?}"
        );
        assert_eq!(
            diagnostics
                .iter()
                .filter(|diagnostic| diagnostic.id == "type.public_annotation_private")
                .count(),
            2,
            "reverse={reverse}: {diagnostics:#?}"
        );
        assert_eq!(
            diagnostics
                .iter()
                .filter(|diagnostic| diagnostic.id == "type.variant_refinement_private")
                .count(),
            2,
            "reverse={reverse}: {diagnostics:#?}"
        );
        for package in ["one/pkg::states", "two/pkg::states"] {
            assert!(
                diagnostics
                    .iter()
                    .any(|diagnostic| format!("{diagnostic:?}").contains(package)),
                "missing provenance for {package}: {diagnostics:#?}"
            );
        }
    }
}

#[test]
fn module_value_annotation_does_not_fall_back_to_a_namesake_package() {
    for reverse in [false, true] {
        let one = source_module(
            "one/shared.veln",
            "type Secret\n  Value\nend\n",
            Some("one/pkg"),
            "shared",
        );
        let two = source_module(
            "two/shared.veln",
            "pub let leaked: Secret = 0\n",
            Some("two/pkg"),
            "shared",
        );
        let mut module = if reverse { two.clone() } else { one.clone() };
        if reverse {
            extend(&mut module, one);
        } else {
            extend(&mut module, two);
        }

        let diagnostics = analyze_surface_module(&module);

        assert!(
            diagnostics.iter().any(|diagnostic| {
                diagnostic.id == "name.unresolved"
                    && diagnostic.message == "unresolved type `Secret`"
            }),
            "reverse={reverse}: {diagnostics:#?}"
        );
        assert!(
            diagnostics.iter().all(|diagnostic| {
                diagnostic.id != "type.public_annotation_private"
                    && !diagnostic.message.contains("one/pkg::shared::Secret")
                    && diagnostic
                        .related
                        .iter()
                        .all(|related| !format!("{related:?}").contains("one/pkg::shared::Secret"))
            }),
            "reverse={reverse}: {diagnostics:#?}"
        );
    }
}

#[test]
fn exact_import_matching_owner_module_selects_dependency_annotation_identity() {
    for dependency_first in [false, true] {
        let mut owner = source_module(
            "owner/values.veln",
            concat!(
                "use values from \"dep/pkg\"\n",
                "type Secret\n",
                "  Owner\n",
                "end\n",
                "pub let selected: values::Secret = 0\n",
                "pub let rejected: Secret = 0\n",
            ),
            Some("owner/pkg"),
            "values",
        );
        let mut dependency = source_module(
            "dep/values.veln",
            "pub type Secret\n  pub Dependency\nend\n",
            Some("dep/pkg"),
            "values",
        );
        set_declaration_module_name(&mut owner, "values");
        set_declaration_module_name(&mut dependency, "values");
        let mut project = if dependency_first {
            dependency.clone()
        } else {
            owner.clone()
        };
        if dependency_first {
            extend(&mut project, owner);
        } else {
            extend(&mut project, dependency);
        }

        let diagnostics = analyze_surface_module(&project);
        let visibility = diagnostics
            .iter()
            .filter(|diagnostic| diagnostic.id == "type.public_annotation_private")
            .collect::<Vec<_>>();
        assert_eq!(
            visibility.len(),
            1,
            "dependency_first={dependency_first}: {diagnostics:#?}"
        );
        assert!(
            visibility[0].message.contains("owner/pkg::values::Secret"),
            "dependency_first={dependency_first}: {diagnostics:#?}"
        );

        let environment = TypeEnvironment::from_module(&project);
        let selected = match environment.module_value_path_in_owner(
            &["selected".to_string()],
            Some("values"),
            Some("owner/pkg"),
        ) {
            crate::types::ModuleValueLookup::Available(value) => value,
            _ => panic!("expected selected owner value"),
        };
        let rejected = match environment.module_value_path_in_owner(
            &["rejected".to_string()],
            Some("values"),
            Some("owner/pkg"),
        ) {
            crate::types::ModuleValueLookup::Available(value) => value,
            _ => panic!("expected rejected owner value"),
        };
        assert!(matches!(
            selected.ty().as_type(),
            Type::Named { identity, .. } if identity == "dep/pkg::values::Secret"
        ));
        assert!(matches!(
            rejected.ty().as_type(),
            Type::Named { identity, .. } if identity == "owner/pkg::values::Secret"
        ));
        assert_ne!(selected.ty(), rejected.ty());
    }
}

#[test]
fn same_qualified_module_value_path_from_distinct_packages_is_ambiguous() {
    let mut app = source_module(
        "app.veln",
        concat!(
            "use shared from \"one/pkg\"\n",
            "use shared from \"two/pkg\"\n",
            "fn read() -> Int\n  shared::answer\nend\n",
        ),
        Some("owner/pkg"),
        "app",
    );
    app.uses[0].name = "shared".to_string();
    app.uses[1].name = "shared".to_string();
    set_declaration_module_name(&mut app, "app");
    let mut one = source_module(
        "one/shared.veln",
        "pub let answer: Int = 1\n",
        Some("one/pkg"),
        "shared",
    );
    set_declaration_module_name(&mut one, "shared");
    extend(&mut app, one);
    let mut two = source_module(
        "two/shared.veln",
        "pub let answer: Int = 1\n",
        Some("two/pkg"),
        "shared",
    );
    set_declaration_module_name(&mut two, "shared");
    extend(&mut app, two);

    let diagnostics = analyze_surface_module(&app);

    assert_eq!(
        diagnostics
            .iter()
            .filter(|diagnostic| diagnostic.id == "name.ambiguous")
            .count(),
        1,
        "{diagnostics:#?}"
    );
}

#[test]
fn public_alias_diagnostics_match_only_the_selected_package() {
    let alias_source = concat!(
        "use math as wire from \"selected/pkg\"\n",
        "pub fn renamed = wire::target\n",
        "pub type Renamed = wire::Payload\n",
    );
    let declarations = concat!(
        "pub fn target() -> Int\n  1\nend\n",
        "pub type Payload\n  pub Data\nend\n",
    );
    for (include_selected, expected_unresolved) in [(false, 2), (true, 0)] {
        let mut module = source_module("app.veln", alias_source, None, "app");
        module.uses[0].name = "selected/pkg::math".to_string();
        extend(
            &mut module,
            source_module("other/math.veln", declarations, Some("other/pkg"), "math"),
        );
        if include_selected {
            extend(
                &mut module,
                source_module(
                    "selected/math.veln",
                    declarations,
                    Some("selected/pkg"),
                    "math",
                ),
            );
        }
        let diagnostics = analyze_surface_module(&module);
        assert_eq!(
            diagnostics
                .iter()
                .filter(|diagnostic| diagnostic.id == "name.unresolved")
                .count(),
            expected_unresolved,
            "selected={include_selected}: {diagnostics:#?}",
        );
        let environment = TypeEnvironment::from_module(&module);
        assert_eq!(
            environment
                .function_path_in_owner(&["renamed".to_string()], Some("app"), None)
                .is_some(),
            include_selected,
        );
        assert_eq!(
            environment
                .adts
                .descriptor_for_type_path("Renamed", 0, Some("app"), &environment.uses,)
                .is_some(),
            include_selected,
        );
    }
}

fn effect_alias_fixture(alias: &str, reverse: bool) -> SurfaceModule {
    let other_alias = if alias == "local" { "remote" } else { "local" };
    let mut module = source_module(
        "app.veln",
        &format!(
            "use std::shared as local\nuse shared as remote from \"std\"\n\
             fn retained() -> Int\n  {alias}::read()\nend\n\
             fn handled() -> Int\n  handle {alias}::read() with {alias}::answer()\nend\n\
             fn partial() -> Int\n  handle {alias}::read() with {other_alias}::answer()\nend\n"
        ),
        None,
        "app",
    );
    module.uses[1].name = "std::shared".to_string();
    let body = "pub effect Ask\n  value() -> Int\nend\n\
                fn helper() -> Int\n  perform Ask::value()\nend\n\
                pub fn read() -> Int effects [Ask]\n  helper()\nend\n\
                pub handler answer() for Ask\n  value() => 41\nend\n";
    let local = source_module("workspace/shared.veln", body, None, "std::shared");
    let remote = source_module("standard/shared.veln", body, Some("std"), "shared");
    for other in if reverse {
        [remote, local]
    } else {
        [local, remote]
    } {
        extend(&mut module, other);
    }
    module
}

fn assert_effect_alias_signatures(
    module: &SurfaceModule,
    alias: &str,
    label: &str,
    other_label: &str,
    reverse: bool,
) {
    let environment = TypeEnvironment::from_module(module);
    for (name, expected) in [
        ("retained", vec![label.to_string()]),
        ("handled", vec![]),
        ("partial", vec![label.to_string()]),
    ] {
        let signature = environment
            .function_path_in_owner(&[name.to_string()], Some("app"), None)
            .unwrap();
        assert_eq!(
            signature.effects, expected,
            "alias={alias}, function={name}, reverse={reverse}"
        );
        assert!(!signature.effects.iter().any(|effect| effect == other_label));
    }
}

fn assert_lowered_effect_alias_helpers(
    module: &SurfaceModule,
    alias: &str,
    label: &str,
    other_label: &str,
    reverse: bool,
) {
    let lowered = lower_checked_surface_module(module);
    assert!(
        lowered.diagnostics.is_empty(),
        "alias={alias}, reverse={reverse}, {:#?}",
        lowered.diagnostics
    );
    let helper_effects = lowered
        .core
        .as_ref()
        .unwrap()
        .functions
        .iter()
        .filter(|function| {
            function.span.file.as_str().ends_with("shared.veln")
                && (function.name.ends_with("::helper") || function.name.ends_with("$helper"))
        })
        .map(|function| function.effects.clone())
        .collect::<Vec<_>>();
    assert_eq!(helper_effects.len(), 2);
    assert!(
        helper_effects
            .iter()
            .any(|effects| effects == &[label.to_string()])
    );
    assert!(
        helper_effects
            .iter()
            .any(|effects| effects == &[other_label.to_string()])
    );
}

#[test]
fn each_effect_alias_excludes_the_other_package_from_inference_and_discharge() {
    for (alias, label, other_label) in [
        ("local", "workspace::std::shared::Ask", "std::shared::Ask"),
        ("remote", "std::shared::Ask", "workspace::std::shared::Ask"),
    ] {
        for reverse in [false, true] {
            let module = effect_alias_fixture(alias, reverse);
            assert_effect_alias_signatures(&module, alias, label, other_label, reverse);
            assert_lowered_effect_alias_helpers(&module, alias, label, other_label, reverse);
        }
    }
}

mod module_value_owners;
mod package_scoped_helpers;
mod quarantine_recovery;
mod schema_type_identity;

mod function_visibility;
