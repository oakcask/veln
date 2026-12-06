use super::*;

#[test]
fn backend_materializes_complete_finite_module_value_surface() {
    let ir = lower_to_ir(concat!(
        "type State\n",
        "  Idle\n",
        "  Active(count: Int)\n",
        "end\n",
        "let nested: { state: State, text: String, flag: Bool } = { state: Active(number), text: text, flag: truth }\n",
        "let number: Int = -3\n",
        "let text: String = \"ready\"\n",
        "let truth: Bool = true\n",
        "let nothing: () = ()\n",
        "let idle: State = Idle\n",
        "fn print_state(state: State) -> () effects [stdio]\n",
        "  match state\n",
        "    Idle => stdio::println(\"idle\")\n",
        "    Active(count) => stdio::println(int_to_string(count))\n",
        "  end\n",
        "end\n",
        "pub fn main() -> () effects [stdio]\n",
        "  nothing\n",
        "  stdio::println(nested.text)\n",
        "  print_state(nested.state)\n",
        "  print_state(idle)\n",
        "  if nested.flag\n",
        "    stdio::println(\"true\")\n",
        "  else\n",
        "    stdio::println(\"false\")\n",
        "  end\n",
        "end\n",
    ));
    let program = generate_classfiles_with_entry(&ir, "main");
    let Some(output) =
        run_jvm_program_when_java_is_available("module-value-finite-data", &program, &[])
    else {
        return;
    };

    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    assert_eq!(
        String::from_utf8_lossy(&output.stdout),
        "ready\n-3\nidle\ntrue\n"
    );
}

#[test]
fn backend_materializes_module_strings_requiring_modified_utf8() {
    let ir = lower_to_ir(concat!(
        "let supplementary: String = \"prefix 😀 suffix\"\n",
        "let containing_nul: String = \"left\0right\"\n",
        "pub fn main() -> () effects [stdio]\n",
        "  stdio::println(supplementary)\n",
        "  stdio::println(containing_nul)\n",
        "end\n",
    ));
    let program = generate_classfiles_with_entry(&ir, "main");
    let Some(output) =
        run_jvm_program_when_java_is_available("module-value-modified-utf8", &program, &[])
    else {
        return;
    };

    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    assert_eq!(output.stdout, "prefix 😀 suffix\nleft\0right\n".as_bytes());
}

#[test]
fn backend_materializes_module_strings_larger_than_one_constant_pool_entry() {
    let literal = format!("A{}B{}CZ", "x".repeat(32_767), "y".repeat(32_765));
    assert_eq!(literal.len(), usize::from(u16::MAX) + 1);
    let ir = lower_to_ir(&format!(
        concat!(
            "let oversized: String = \"{}\"\n",
            "pub fn main() -> () effects [stdio]\n",
            "  stdio::println(oversized)\n",
            "end\n",
        ),
        literal,
    ));
    let program = generate_classfiles_with_entry(&ir, "main");
    let Some(output) =
        run_jvm_program_when_java_is_available("module-value-oversized-string", &program, &[])
    else {
        return;
    };

    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    assert_eq!(output.stdout.len(), 65_537);
    assert_eq!(output.stdout[0], b'A');
    assert_eq!(output.stdout[32_768], b'B');
    assert_eq!(output.stdout[65_534], b'C');
    assert_eq!(output.stdout[65_535], b'Z');
    assert_eq!(output.stdout[65_536], b'\n');
}

#[test]
fn backend_materializes_nested_module_records_at_and_beyond_the_former_stack_limit() {
    let mut source = String::new();
    for (name, depth, leaf) in [("boundary", 21, 2_101), ("beyond", 24, 2_401)] {
        let record_type = format!("{{ value: {}", "{ value: ".repeat(depth - 1));
        let initializer = format!("{{ value: {}", "{ value: ".repeat(depth - 1));
        let closings = " }".repeat(depth);
        source.push_str(&format!(
            "let {name}: {record_type}Int{closings} = {initializer}{leaf}{closings}\n"
        ));
    }
    source.push_str(concat!(
        "pub fn main() -> () effects [stdio]\n",
        "  stdio::println(int_to_string(boundary",
    ));
    source.push_str(&".value".repeat(21));
    source.push_str("))\n  stdio::println(int_to_string(beyond");
    source.push_str(&".value".repeat(24));
    source.push_str("))\nend\n");

    let ir = lower_to_ir(&source);
    let program = generate_classfiles_with_entry(&ir, "main");
    let Some(output) =
        run_jvm_program_when_java_is_available("module-value-nested-record-stack", &program, &[])
    else {
        return;
    };

    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    assert_eq!(output.stdout, b"2101\n2401\n");
}

#[test]
fn backend_materializes_builtin_adt_module_values_and_nested_dependencies() {
    let ir = lower_to_ir(concat!(
        "let optional: Option<Int> = Some(later)\n",
        "let absent: Option<Int> = None\n",
        "let success: Result<Int, String> = Ok(later)\n",
        "let failure: Result<Int, String> = Err(\"failed\")\n",
        "let items: List<Int> = Cons(later, empty)\n",
        "let empty: List<Int> = Nil\n",
        "let later: Int = 7\n",
        "pub fn main() -> () effects [stdio]\n",
        "  match optional\n",
        "    Some(value) => stdio::println(int_to_string(value))\n",
        "    None => stdio::println(\"unexpected none\")\n",
        "  end\n",
        "  match absent\n",
        "    Some(_) => stdio::println(\"unexpected some\")\n",
        "    None => stdio::println(\"none\")\n",
        "  end\n",
        "  match success\n",
        "    Ok(value) => stdio::println(int_to_string(value))\n",
        "    Err(_) => stdio::println(\"unexpected error\")\n",
        "  end\n",
        "  match failure\n",
        "    Ok(_) => stdio::println(\"unexpected success\")\n",
        "    Err(message) => stdio::println(message)\n",
        "  end\n",
        "  match items\n",
        "    Cons(head, _) => stdio::println(int_to_string(head))\n",
        "    Nil => stdio::println(\"unexpected nil\")\n",
        "  end\n",
        "  match empty\n",
        "    Cons(_, _) => stdio::println(\"unexpected cons\")\n",
        "    Nil => stdio::println(\"nil\")\n",
        "  end\n",
        "end\n",
    ));
    let program = generate_classfiles_with_entry(&ir, "main");
    let Some(output) =
        run_jvm_program_when_java_is_available("module-value-builtin-adts", &program, &[])
    else {
        return;
    };

    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    assert_eq!(
        String::from_utf8_lossy(&output.stdout),
        "7\nnone\n7\nfailed\n7\nnil\n"
    );
}

#[test]
fn backend_module_value_identity_is_independent_of_source_import_and_first_use_order() {
    for reverse_sources in [false, true] {
        for reverse_imports in [false, true] {
            for reverse_first_use in [false, true] {
                assert_module_value_identity_order(
                    reverse_sources,
                    reverse_imports,
                    reverse_first_use,
                );
            }
        }
    }
}

#[test]
fn backend_allocates_colliding_package_value_names_with_linear_work() {
    let mut ir = lower_to_ir("let selected: Int = 0\npub fn main() -> Int\n  selected\nend\n");
    let template = ir.module_values.pop().expect("module value template");
    let mut previous_work = None;
    for declaration_count in [2_048, 4_096] {
        let mut case = ir.clone();
        for index in 0..declaration_count {
            let mut declaration = template.clone();
            let package_character = char::from_u32(0x4e00 + index as u32)
                .expect("CJK package character should be valid Unicode");
            assert!(!package_character.is_whitespace());
            let package = package_character.to_string();
            veln_project::PackageIdentity::new(package.clone())
                .expect("CJK package identity should be portable NFC");
            assert_eq!(sanitize_identifier_text(&package), "_");
            declaration.identity.package = Some(package);
            case.module_values.push(declaration);
        }

        let (names, allocation_work) = module_value_identifier_allocation(&case);
        let unique_names = names.iter().collect::<std::collections::BTreeSet<_>>();

        assert_eq!(names.len(), declaration_count);
        assert_eq!(unique_names.len(), declaration_count);
        assert!(
            allocation_work <= declaration_count * 2 + case.functions.len(),
            "colliding identifier allocation used {allocation_work} candidate checks"
        );
        if let Some(smaller_work) = previous_work {
            assert!(
                allocation_work <= smaller_work * 3,
                "doubling declarations increased work from {smaller_work} to {allocation_work}"
            );
        }
        previous_work = Some(allocation_work);
    }
}

#[test]
fn backend_builds_module_value_dependency_order_once_per_emitter() {
    let ir = lower_to_ir(concat!(
        "let first: Int = second\n",
        "let second: Int = third\n",
        "let third: Int = 3\n",
        "pub fn main() -> Int\n",
        "  first\n",
        "end\n",
    ));

    assert_eq!(module_value_dependency_order_builds(&ir, "main"), 1);
}

fn assert_module_value_identity_order(
    reverse_sources: bool,
    reverse_imports: bool,
    reverse_first_use: bool,
) {
    let merged = module_value_identity_fixture(reverse_sources, reverse_imports, reverse_first_use);
    let lowered = lower_checked_surface_module(&merged);
    assert!(
        lowered.diagnostics.is_empty(),
        "sources={reverse_sources} imports={reverse_imports} first_use={reverse_first_use}: {:#?}",
        lowered.diagnostics
    );
    let ir = lowered.ir.expect("ordered module values should lower");
    let entry = ir
        .functions
        .iter()
        .find(|function| function.name == "main" || function.name.ends_with("::main"))
        .map(|function| function.name.as_str())
        .expect("package-aware main function");
    let program = generate_classfiles_with_entry(&ir, entry);
    let Some(output) = run_jvm_program_when_java_is_available(
        &format!(
            "module-value-order-s{}-i{}-u{}",
            u8::from(reverse_sources),
            u8::from(reverse_imports),
            u8::from(reverse_first_use),
        ),
        &program,
        &[],
    ) else {
        return;
    };

    assert!(
        output.status.success(),
        "sources={reverse_sources} imports={reverse_imports} first_use={reverse_first_use}: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    let expected = if reverse_first_use {
        b"22\n11\n".as_slice()
    } else {
        b"11\n22\n".as_slice()
    };
    assert_eq!(
        output.stdout, expected,
        "sources={reverse_sources} imports={reverse_imports} first_use={reverse_first_use}"
    );
}

fn module_value_identity_app(
    reverse_imports: bool,
    reverse_first_use: bool,
) -> veln_ast::SurfaceModule {
    let imports = if reverse_imports {
        concat!(
            "use shared as second from \"丁\"\n",
            "use shared as first from \"一\"\n",
        )
    } else {
        concat!(
            "use shared as first from \"一\"\n",
            "use shared as second from \"丁\"\n",
        )
    };
    let reads = if reverse_first_use {
        concat!(
            "  stdio::println(int_to_string(second::selected))\n",
            "  stdio::println(int_to_string(first::selected))\n",
        )
    } else {
        concat!(
            "  stdio::println(int_to_string(first::selected))\n",
            "  stdio::println(int_to_string(second::selected))\n",
        )
    };
    let mut app = package_module(
        "app.veln",
        &format!("{imports}pub fn main() -> () effects [stdio]\n{reads}end\n"),
        "owner/pkg",
        "app",
    );
    for use_decl in &mut app.uses {
        use_decl.name = "shared".to_string();
    }
    app
}

fn module_value_identity_fixture(
    reverse_sources: bool,
    reverse_imports: bool,
    reverse_first_use: bool,
) -> veln_ast::SurfaceModule {
    let app = module_value_identity_app(reverse_imports, reverse_first_use);
    let mut selected = package_module(
        "selected/shared.veln",
        "pub let selected: Int = 11\n",
        "一",
        "shared",
    );
    let mut namesake = package_module(
        "namesake/shared.veln",
        "pub let selected: Int = 22\n",
        "丁",
        "shared",
    );
    set_module_value_declaration_module(&mut selected, "shared");
    set_module_value_declaration_module(&mut namesake, "shared");

    let sources = [app, selected, namesake];
    let source_order = if reverse_sources {
        [2, 1, 0]
    } else {
        [0, 1, 2]
    };
    let mut merged = sources[source_order[0]].clone();
    for index in source_order.into_iter().skip(1) {
        extend_surface_module(&mut merged, sources[index].clone());
    }
    merged
}

fn package_module(path: &str, text: &str, package: &str, module: &str) -> veln_ast::SurfaceModule {
    let source = SourceFile::new(path, text);
    let parsed = parse(&source);
    assert!(parsed.diagnostics.is_empty(), "{:#?}", parsed.diagnostics);
    veln_ast::lower_surface_ast_with_package_module_identity(
        &parsed.tree,
        package.to_string(),
        module.to_string(),
        source.span(TextRange::at(0)),
    )
}

fn extend_surface_module(module: &mut veln_ast::SurfaceModule, other: veln_ast::SurfaceModule) {
    module.uses.extend(other.uses);
    module.module_values.extend(other.module_values);
    module.functions.extend(other.functions);
    module.effects.extend(other.effects);
    module.handlers.extend(other.handlers);
    module.types.extend(other.types);
    module.schemas.extend(other.schemas);
    module.aliases.extend(other.aliases);
}

fn set_module_value_declaration_module(module: &mut veln_ast::SurfaceModule, name: &str) {
    for value in &mut module.module_values {
        value.module_name = Some(name.to_string());
    }
}
