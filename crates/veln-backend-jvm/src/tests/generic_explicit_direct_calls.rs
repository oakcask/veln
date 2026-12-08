use super::*;

#[test]
fn generic_explicit_instances_emit_one_object_method_per_declaration() {
    let ir = lower_to_ir(include_str!(
        "../../../../examples/specification/run/generic-explicit-direct-calls/main.veln"
    ));
    let program = generate_classfiles_with_entry(&ir, "main");
    let methods = class_methods(program.class("VelnProgram.class").unwrap());
    let functions = methods
        .iter()
        .filter(|(name, _)| name.starts_with("fn_"))
        .collect::<Vec<_>>();
    assert_eq!(functions.len(), ir.functions.len(), "{methods:?}");
    assert_eq!(
        functions
            .iter()
            .filter(|(name, _)| name == "fn_identity")
            .count(),
        1
    );
    assert!(
        methods.contains(&(
            "fn_identity".to_string(),
            "(Ljava/lang/Object;)Ljava/lang/Object;".to_string()
        )),
        "{methods:?}"
    );
    assert!(
        methods.contains(&("fn_empty".to_string(), "()Ljava/lang/Object;".to_string())),
        "{methods:?}"
    );
    assert!(
        methods.contains(&(
            "fn_second".to_string(),
            "(Ljava/lang/Object;Ljava/lang/Object;)Ljava/lang/Object;".to_string()
        )),
        "{methods:?}"
    );
}

#[test]
fn generic_inferred_instances_share_erased_methods_and_retain_typed_ir() {
    let ir = lower_to_ir(include_str!(
        "../../../../examples/specification/run/generic-inferred-direct-calls/main.veln"
    ));
    let program = generate_classfiles_with_entry(&ir, "main");
    let methods = class_methods(program.class("VelnProgram.class").unwrap());
    for name in [
        "identity", "second", "empty", "record", "nested", "callback", "emit", "recurse", "helper",
    ] {
        let function = ir.functions.iter().find(|f| f.name == name).unwrap();
        assert_shared_object_method(&methods, function, function.params.len());
    }
    assert_eq!(
        methods
            .iter()
            .filter(|(name, _)| name.starts_with("fn_"))
            .count(),
        ir.functions.len()
    );
}

// Read the emitted method table, rather than counting constant-pool strings:
// a descriptor or name can be interned once even when several methods use it.
fn class_methods(bytes: &[u8]) -> Vec<(String, String)> {
    assert_eq!(&bytes[..4], &[0xca, 0xfe, 0xba, 0xbe]);
    let mut reader = Reader { bytes, at: 8 };
    let strings = reader.constant_pool();
    reader.skip_class_members();
    let count = reader.u2();
    (0..count)
        .map(|_| {
            reader.skip(2);
            let name = strings[reader.u2()].clone();
            let descriptor = strings[reader.u2()].clone();
            reader.attributes();
            (name, descriptor)
        })
        .collect()
}

struct Reader<'a> {
    bytes: &'a [u8],
    at: usize,
}
impl Reader<'_> {
    fn u1(&mut self) -> u8 {
        let value = self.bytes[self.at];
        self.at += 1;
        value
    }
    fn u2(&mut self) -> usize {
        (usize::from(self.u1()) << 8) | usize::from(self.u1())
    }
    fn u4(&mut self) -> usize {
        (self.u2() << 16) | self.u2()
    }
    fn skip(&mut self, size: usize) {
        self.at += size;
    }
    fn attributes(&mut self) {
        let count = self.u2();
        for _ in 0..count {
            self.skip(2);
            let size = self.u4();
            self.skip(size);
        }
    }
    fn constant_pool(&mut self) -> Vec<String> {
        let count = self.u2();
        let mut strings = vec![String::new(); count];
        let mut index = 1;
        while index < count {
            match self.u1() {
                1 => {
                    let size = self.u2();
                    strings[index] =
                        String::from_utf8_lossy(&self.bytes[self.at..self.at + size]).into_owned();
                    self.skip(size);
                }
                3 | 4 => self.skip(4),
                5 | 6 => {
                    self.skip(8);
                    index += 1;
                }
                7 | 8 | 16 | 19 | 20 => self.skip(2),
                9 | 10 | 11 | 12 | 17 | 18 => self.skip(4),
                15 => self.skip(3),
                tag => panic!("unknown constant pool tag {tag}"),
            }
            index += 1;
        }
        strings
    }

    fn skip_class_members(&mut self) {
        self.skip(6);
        let interfaces = self.u2();
        self.skip(interfaces * 2);
        let fields = self.u2();
        for _ in 0..fields {
            self.skip(6);
            self.attributes();
        }
    }
}

fn cross_module_ir() -> TypedProgram {
    let files = [
        ("main.veln", include_str!("../../../../examples/specification/run/generic-cross-module-explicit-calls/main.veln")),
        ("library/api.veln", include_str!("../../../../examples/specification/run/generic-cross-module-explicit-calls/library/api.veln")),
        ("other.veln", include_str!("../../../../examples/specification/run/generic-cross-module-explicit-calls/other.veln")),
    ].into_iter().map(|(path, text)| SourceFile::new(path, text)).collect();
    let analysis = analyze_project(
        Project {
            root: Default::default(),
            files,
            manifest: None,
        },
        DoctestMode::Exclude,
    );
    assert!(analysis.checked_diagnostics().is_empty());
    let lowered = analysis
        .lower_reachable_entry("main", FunctionKind::Function)
        .lowered;
    assert!(lowered.diagnostics.is_empty(), "{:#?}", lowered.diagnostics);
    lowered.ir.unwrap()
}

fn assert_shared_object_method(
    methods: &[(String, String)],
    function: &veln_ir::IrFunction,
    arity: usize,
) {
    let descriptor = format!("({})Ljava/lang/Object;", "Ljava/lang/Object;".repeat(arity));
    let method = format!("fn_{}", sanitize_identifier_text(&function.name));
    assert_eq!(
        methods.iter().filter(|(name, _)| name == &method).count(),
        1
    );
    assert!(methods.contains(&(method, descriptor)), "{methods:?}");
}

#[test]
fn generic_cross_module_reachability_links_one_shared_body_per_owner() {
    let ir = cross_module_ir();
    let program = generate_classfiles_with_entry(&ir, "main");
    let methods = class_methods(program.class("VelnProgram.class").unwrap());
    let functions = methods
        .iter()
        .filter(|(name, _)| name.starts_with("fn_"))
        .collect::<Vec<_>>();
    assert_eq!(functions.len(), ir.functions.len(), "{methods:?}");
    // Distinct owners of `bounded` must survive reachability as distinct bodies.
    let bounded = ir
        .functions
        .iter()
        .filter(|f| f.name.ends_with("::bounded"))
        .collect::<Vec<_>>();
    assert_eq!(
        bounded.len(),
        2,
        "{:?}",
        ir.functions.iter().map(|f| &f.name).collect::<Vec<_>>()
    );
    for function in bounded {
        assert_shared_object_method(&methods, function, 1);
    }
    for name in ["record", "nested", "callback", "emit", "recurse", "second"] {
        let function = ir
            .functions
            .iter()
            .find(|f| f.name == name || f.name.ends_with(&format!("::{name}")))
            .unwrap();
        assert_shared_object_method(&methods, function, function.params.len());
    }
}

#[test]
fn generic_cross_package_source_reachability_emits_one_object_method_per_owner() {
    for case in [
        "generic-cross-package-explicit-calls",
        "generic-cross-package-inferred-calls",
    ] {
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../examples/specification/run")
            .join(case);
        let project = Project::discover(root, &[".".into()]).unwrap();
        let analysis = analyze_project(project, DoctestMode::Exclude);
        let diagnostics = analysis.checked_diagnostics();
        assert!(diagnostics.is_empty(), "{diagnostics:#?}");
        let lowered = analysis
            .lower_reachable_entry("main", FunctionKind::Function)
            .lowered;
        assert!(lowered.diagnostics.is_empty(), "{:#?}", lowered.diagnostics);
        let ir = lowered.ir.unwrap();
        let program = generate_classfiles_with_entry(&ir, "main");
        let methods = class_methods(program.class("VelnProgram.class").unwrap());
        assert_eq!(
            methods
                .iter()
                .filter(|(name, _)| name.starts_with("fn_"))
                .count(),
            ir.functions.len()
        );
        assert_dependency_object_methods(&methods, &ir);
    }
}

fn assert_dependency_object_methods(methods: &[(String, String)], ir: &veln_ir::TypedProgram) {
    let bounded = ir
        .functions
        .iter()
        .filter(|f| f.name.ends_with("::bounded"))
        .collect::<Vec<_>>();
    // The consumer and two dependencies all own api::bounded, with distinct binders.
    assert_eq!(bounded.len(), 3, "{bounded:#?}");
    assert!(bounded.iter().any(|f| f.name.contains("example/selected")));
    assert!(bounded.iter().any(|f| f.name.contains("example/other")));
    for function in bounded {
        assert_shared_object_method(methods, function, 1);
    }
    for name in [
        "record", "nested", "callback", "emit", "recurse", "second", "concrete",
    ] {
        let suffix = format!("::{name}");
        let functions = ir
            .functions
            .iter()
            .filter(|f| f.name.ends_with(&suffix))
            .collect::<Vec<_>>();
        assert_eq!(functions.len(), 1, "{functions:#?}");
        assert!(functions[0].name.contains("example/selected"));
        assert_shared_object_method(methods, functions[0], functions[0].params.len());
    }
}

#[test]
fn pending_local_instances_use_shared_owner_methods_after_typed_lowering() {
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../examples/specification/run/generic-pending-local-completion");
    let project = Project::discover(root, &[".".into()]).unwrap();
    let analysis = analyze_project(project, DoctestMode::Exclude);
    let diagnostics = analysis.checked_diagnostics();
    assert!(diagnostics.is_empty(), "{diagnostics:#?}");
    let lowered = analysis
        .lower_reachable_entry("main", FunctionKind::Function)
        .lowered;
    assert!(lowered.diagnostics.is_empty(), "{:#?}", lowered.diagnostics);
    let ir = lowered.ir.unwrap();
    let program = generate_classfiles_with_entry(&ir, "main");
    let methods = class_methods(program.class("VelnProgram.class").unwrap());
    for suffix in ["::pending", "empty"] {
        let functions = ir
            .functions
            .iter()
            .filter(|f| f.name.ends_with(suffix))
            .collect::<Vec<_>>();
        assert_eq!(
            functions.len(),
            1,
            "suffix={suffix}, functions={:?}",
            ir.functions.iter().map(|f| &f.name).collect::<Vec<_>>()
        );
        assert_shared_object_method(&methods, functions[0], functions[0].params.len());
    }
    assert_eq!(
        methods
            .iter()
            .filter(|(name, _)| name.starts_with("fn_"))
            .count(),
        ir.functions.len()
    );
}

#[test]
fn generic_monotype_function_values_share_object_methods_and_keep_concrete_ir() {
    let ir = lower_to_ir(include_str!(
        "../../../../examples/specification/run/generic-monotype-function-values/main.veln"
    ));
    let program = generate_classfiles_with_entry(&ir, "main");
    let methods = class_methods(program.class("VelnProgram.class").unwrap());
    for name in ["identity", "noisy"] {
        let function = ir.functions.iter().find(|f| f.name == name).unwrap();
        assert_shared_object_method(&methods, function, 1);
    }
    let main = ir.functions.iter().find(|f| f.name == "main").unwrap();
    for statement in main.body.iter().take(8) {
        let veln_ir::IrStmtKind::Let { value, .. } = &statement.kind else {
            panic!()
        };
        assert!(
            matches!(&value.kind, veln_ir::IrExprKind::FunctionValue { name, .. } if name == "identity" || name == "noisy")
        );
        assert!(!value.ty.contains_unknown());
    }
    assert_eq!(
        methods
            .iter()
            .filter(|(name, _)| name.starts_with("fn_"))
            .count(),
        ir.functions.len()
    );
}

fn local_scheme_aliases_ir() -> TypedProgram {
    let files = [
        ("main.veln", include_str!("../../../../examples/specification/run/generic-local-scheme-aliases/main.veln")),
        ("library/api.veln", include_str!("../../../../examples/specification/run/generic-local-scheme-aliases/library/api.veln")),
    ].into_iter().map(|(path, text)| SourceFile::new(path, text)).collect();
    let analysis = analyze_project(
        Project {
            root: Default::default(),
            files,
            manifest: None,
        },
        DoctestMode::Exclude,
    );
    assert!(
        analysis.checked_diagnostics().is_empty(),
        "{:#?}",
        analysis.checked_diagnostics()
    );
    let lowered = analysis
        .lower_reachable_entry("main", FunctionKind::Function)
        .lowered;
    assert!(lowered.diagnostics.is_empty(), "{:#?}", lowered.diagnostics);
    lowered.ir.unwrap()
}

#[test]
fn generic_local_scheme_aliases_link_one_erased_body_per_owner_with_concrete_instances() {
    let ir = local_scheme_aliases_ir();
    let program = generate_classfiles_with_entry(&ir, "main");
    let methods = class_methods(program.class("VelnProgram.class").unwrap());
    for name in ["library::api::identity", "noisy", "first", "empty"] {
        let f = ir.functions.iter().find(|f| f.name == name).unwrap();
        assert_shared_object_method(&methods, f, f.params.len());
    }
    assert_eq!(
        methods
            .iter()
            .filter(|(name, _)| name.starts_with("fn_"))
            .count(),
        ir.functions.len()
    );
    assert_independent_empty_call_results(&ir);
    assert!(
        !ir.functions.iter().any(|f| f.name == "identity"),
        "consumer namesake must not be reachable"
    );
}

fn assert_independent_empty_call_results(ir: &TypedProgram) {
    let main = ir.functions.iter().find(|f| f.name == "main").unwrap();
    // Two pending call results finish independently; the initializer itself
    // stays at its original position and is never duplicated for completion.
    let results = main
        .body
        .iter()
        .filter_map(|s| match &s.kind {
            veln_ir::IrStmtKind::Let { value, .. } => match &value.kind {
                veln_ir::IrExprKind::Call {
                    target: veln_ir::IrCallTarget::Function(name),
                    ..
                } if name == "empty" => Some(value.ty.clone()),
                _ => None,
            },
            _ => None,
        })
        .collect::<Vec<_>>();
    assert_eq!(
        results,
        [
            veln_ir::CoreType::vec(veln_ir::CoreType::int()),
            veln_ir::CoreType::vec(veln_ir::CoreType::string())
        ]
    );
}

#[test]
fn generic_same_call_regions_keep_one_shared_body_per_owner() {
    for source in [
        include_str!("../../../../examples/specification/run/generic-same-call-regions/main.veln"),
        include_str!("../../../../examples/specification/run/generic-known-call-regions/main.veln"),
    ] {
        let ir = lower_to_ir(source);
        let program = generate_classfiles_with_entry(&ir, "main");
        let methods = class_methods(program.class("VelnProgram.class").unwrap());
        for name in ["choose", "noisy"] {
            let function = ir.functions.iter().find(|f| f.name == name).unwrap();
            assert_shared_object_method(&methods, function, function.params.len());
        }
        for wrapper in ir.functions.iter().filter(|f| f.name.ends_with("_wrapper")) {
            assert_same_call_region_wrapper(wrapper);
        }
        assert_eq!(
            methods
                .iter()
                .filter(|(name, _)| name.starts_with("fn_"))
                .count(),
            ir.functions.len()
        );
    }
}

// The wrapper assertions protect concrete call representation and local alias
// linkage; erased declaration-body counting belongs to the enclosing test.
fn assert_same_call_region_wrapper(wrapper: &veln_ir::IrFunction) {
    let vector = veln_ir::CoreType::vec(veln_ir::CoreType::int());
    assert_eq!(wrapper.effects, ["stdio"], "{}", wrapper.name);
    let calls = wrapper
        .body
        .iter()
        .filter_map(|statement| match &statement.kind {
            veln_ir::IrStmtKind::Let { value, .. } => match &value.kind {
                veln_ir::IrExprKind::Call { target, args } => Some((value, target, args)),
                _ => None,
            },
            _ => None,
        })
        .collect::<Vec<_>>();
    assert_eq!(calls.len(), 1, "{}", wrapper.name);
    let (value, owner, args) = calls[0];
    if wrapper.name == "mono_alias_wrapper" {
        assert!(
            matches!(owner, veln_ir::IrCallTarget::CallsiteValue { name, .. } if name == "local")
        );
        assert!(
            wrapper
                .body
                .iter()
                .any(|statement| matches!(&statement.kind,
            veln_ir::IrStmtKind::Let { name, value, .. } if name == "local" && matches!(&value.kind,
                veln_ir::IrExprKind::FunctionValue { name, .. } if name == "mono")))
        );
    } else {
        let expected = if wrapper.name.starts_with("mono_") {
            "mono"
        } else {
            "choose"
        };
        assert!(matches!(owner, veln_ir::IrCallTarget::Function(name) if name == expected));
    }
    assert_eq!(value.ty, vector);
    assert!(args.iter().all(|arg| arg.ty == vector));
}

#[test]
fn generic_local_scheme_aliases_row_callbacks_share_erased_bodies() {
    let ir = lower_to_ir(include_str!(
        "../../../../examples/specification/check/generic-row-argument-effects-declared/main.veln"
    ));
    let program = generate_classfiles_with_entry(&ir, "main");
    let methods = class_methods(program.class("VelnProgram.class").unwrap());
    for name in ["identity", "noisy"] {
        let function = ir.functions.iter().find(|f| f.name == name).unwrap();
        assert_shared_object_method(&methods, function, function.params.len());
    }
    assert_eq!(
        methods
            .iter()
            .filter(|(name, _)| name.starts_with("fn_"))
            .count(),
        ir.functions.len()
    );
    let wrapper = ir.functions.iter().find(|f| f.name == "wrapper").unwrap();
    let mut effects = wrapper.effects.clone();
    effects.sort();
    assert_eq!(effects, ["random", "stdio"]);
}

#[test]
fn generic_row_lists_keep_one_shared_transport_body_and_effects() {
    let ir = lower_to_ir(include_str!(
        "../../../../examples/specification/run/generic-row-lists/main.veln"
    ));
    let program = generate_classfiles_with_entry(&ir, "main");
    let methods = class_methods(program.class("VelnProgram.class").unwrap());
    let identity = ir.functions.iter().find(|f| f.name == "identity").unwrap();
    assert_shared_object_method(&methods, identity, 1);
    for name in ["begin_wrapper", "pending_wrapper"] {
        let wrapper = ir.functions.iter().find(|f| f.name == name).unwrap();
        let mut effects = wrapper.effects.clone();
        effects.sort();
        assert_eq!(effects, ["stdio", "time"]);
    }
    assert_eq!(
        methods
            .iter()
            .filter(|(name, _)| name.starts_with("fn_"))
            .count(),
        ir.functions.len()
    );
}

#[test]
fn generic_handler_context_instances_keep_shared_bodies_and_concrete_arguments() {
    let ir = lower_to_ir(include_str!(
        "../../../../examples/specification/check/generic-handler-context-effects-declared/main.veln"
    ));
    let program = generate_classfiles_with_entry(&ir, "main");
    let methods = class_methods(program.class("VelnProgram.class").unwrap());
    for name in ["identity", "noisy"] {
        let function = ir.functions.iter().find(|f| f.name == name).unwrap();
        assert_shared_object_method(&methods, function, function.params.len());
    }
    for name in [
        "wrapper",
        "block_wrapper",
        "direct_wrapper",
        "explicit_wrapper",
        "annotated_wrapper",
    ] {
        let wrapper = ir.functions.iter().find(|f| f.name == name).unwrap();
        assert_handler_wrapper_arguments(wrapper);
    }
    assert_eq!(
        methods
            .iter()
            .filter(|(name, _)| name.starts_with("fn_"))
            .count(),
        ir.functions.len()
    );
}

fn assert_handler_wrapper_arguments(wrapper: &veln_ir::IrFunction) {
    let name = wrapper.name.as_str();
    assert_eq!(wrapper.effects, ["stdio"], "{name}");
    let veln_ir::IrStmtKind::Return { value } = &wrapper.body.last().unwrap().kind else {
        panic!("{name}")
    };
    let veln_ir::IrExprKind::Handle { entries, .. } = &value.kind else {
        panic!("{name}")
    };
    assert_eq!(value.ty, veln_ir::CoreType::int());
    let mut argument = &entries[0].context_args[0];
    assert_eq!(
        argument.ty,
        veln_ir::CoreType::vec(veln_ir::CoreType::int())
    );
    if let veln_ir::IrExprKind::CleanupRegion { region } = &argument.kind {
        let veln_ir::IrStmtKind::Return { value } = &region.last().unwrap().kind else {
            panic!()
        };
        argument = value;
    }
    if name != "annotated_wrapper" {
        let veln_ir::IrExprKind::Call { target, args } = &argument.kind else {
            panic!("{name}")
        };
        assert!(
            matches!(target, veln_ir::IrCallTarget::Function(name) | veln_ir::IrCallTarget::CallbackBoundary { target: veln_ir::IrCallbackTarget::Function(name), .. } if name == "noisy")
        );
        assert_eq!(args[1].ty, argument.ty);
        assert_eq!(
            args[0].ty,
            veln_ir::CoreType::Function {
                params: vec![veln_ir::CoreType::int()],
                variadic: None,
                return_type: Box::new(veln_ir::CoreType::int()),
                effects: vec![],
            }
        );
    }
}

#[test]
fn generic_input_context_instances_share_erased_owners_and_retain_wrapper_effects() {
    let ir = lower_to_ir(include_str!(
        "../../../../examples/specification/run/generic-input-context/main.veln"
    ));
    let program = generate_classfiles_with_entry(&ir, "main");
    let methods = class_methods(program.class("VelnProgram.class").unwrap());
    for name in ["identity", "noisy_match", "noisy_schema", "noisy_vec"] {
        let function = ir.functions.iter().find(|f| f.name == name).unwrap();
        assert_shared_object_method(&methods, function, function.params.len());
    }
    // Contextual transports retain the same shared owners, including nested
    // constructor payloads and variadic consumers, with and without blocks.
    let wrappers = ir
        .functions
        .iter()
        .filter(|f| {
            f.name.starts_with("match_")
                || f.name.starts_with("schema_")
                || f.name.starts_with("variadic_")
        })
        .collect::<Vec<_>>();
    assert_eq!(wrappers.len(), 16);
    for wrapper in wrappers {
        assert_eq!(wrapper.effects, ["stdio"], "{}", wrapper.name);
    }
    assert_eq!(
        methods
            .iter()
            .filter(|(name, _)| name.starts_with("fn_"))
            .count(),
        ir.functions.len()
    );
}

#[test]
fn generic_public_scheme_aliases_link_one_shared_body_per_original_declaration() {
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../examples/specification/run/generic-public-scheme-aliases");
    let analysis = analyze_project(
        Project::discover(root, &[".".into()]).unwrap(),
        DoctestMode::Exclude,
    );
    assert!(
        analysis.checked_diagnostics().is_empty(),
        "{:#?}",
        analysis.checked_diagnostics()
    );
    let reachable = analysis.lower_reachable_entry("main", FunctionKind::Function);
    let lowered = reachable.lowered;
    assert!(lowered.diagnostics.is_empty(), "{:#?}", lowered.diagnostics);
    let ir = veln_ir::lower_checked_core(lowered.core.as_ref().unwrap()).unwrap();
    let program = generate_classfiles_with_entry(&ir, "main");
    let methods = class_methods(program.class("VelnProgram.class").unwrap());
    for name in ["identity", "empty", "emit"] {
        let owners = ir
            .functions
            .iter()
            .filter(|f| f.name.ends_with(&format!("::api::{name}")))
            .collect::<Vec<_>>();
        assert_eq!(owners.len(), 1, "{name}");
        assert_shared_object_method(&methods, owners[0], owners[0].params.len());
    }
    assert_eq!(
        methods
            .iter()
            .filter(|(name, _)| name.starts_with("fn_"))
            .count(),
        ir.functions.len()
    );
    assert!(!ir.functions.iter().any(|f| f.name == "identity"
        || f.name.ends_with("::renamed")
        || f.name.ends_with("::chained")));
}

#[test]
fn generic_explicit_joint_calls_share_erased_bodies_and_keep_callback_rows() {
    // Use the checked runtime source, excluding only the import-dependent calls.
    let source = include_str!(
        "../../../../examples/specification/run/generic-explicit-joint-calls/main.veln"
    )
    .lines()
    .filter(|line| {
        !line.starts_with("use ")
            && !line.contains("selected::apply")
            && !line.contains("channel::bounded")
            && !line.contains("api::bounded")
    })
    .collect::<Vec<_>>()
    .join("\n");
    let ir = lower_to_ir(&source);
    let program = generate_classfiles_with_entry(&ir, "main");
    let methods = class_methods(program.class("VelnProgram.class").unwrap());
    for name in ["apply", "keep", "forward"] {
        let function = ir.functions.iter().find(|f| f.name == name).unwrap();
        assert_shared_object_method(&methods, function, function.params.len());
    }
    assert_eq!(
        methods
            .iter()
            .filter(|(name, _)| name.starts_with("fn_"))
            .count(),
        ir.functions.len()
    );
    let main = ir.functions.iter().find(|f| f.name == "main").unwrap();
    assert_eq!(main.effects, ["stdio"]);
    let forward = ir.functions.iter().find(|f| f.name == "forward").unwrap();
    assert_eq!(forward.effects, ["...R"]);
}
