use super::argument_admission::assert_effects;
use super::*;

const CONTEXT: &str = "pub type State\n Ready\n Closed\nend\n\
    fn fix<T>(xs: Vec<T>, state: State::Ready) -> ()\n ()\nend\n\
    fn head<T>(xs: Vec<T>) -> T\n head<T>(xs)\nend\n\
    fn noisy<T>(x: T) -> T effects [random]\n x\nend\n\
    fn argument() -> Int effects [fs]\n 1\nend\n\
    fn float_argument() -> Float effects [fs]\n 1.0\nend\n\
    fn consume<T, effect E>(x: T) -> () effects [net]\n ()\nend\npub fn sink = consume\n\
    fn keep<T, effect E>(xs: Vec<T>) -> Vec<T>\n xs\nend\npub fn kept = keep\n";

fn field_source(
    setup: &str,
    scrutinee: &str,
    argument: &str,
    reverse: bool,
    explicit: bool,
) -> String {
    let fixed = format!("(begin\n fix<Float>(xs, {argument})\n head(xs)\nend)");
    let noisy = if explicit {
        "noisy<Float>(float_argument())"
    } else {
        "noisy(argument())"
    };
    let expression = if reverse {
        format!("{noisy} + {fixed}")
    } else {
        format!("{fixed} + {noisy}")
    };
    let later = if explicit { "Float" } else { "String" };
    format!(
        "{CONTEXT}fn wrapper(state: State) -> ()\n {setup}\n let xs = []\n\
         match {scrutinee}\n Ready => sink<Int>(begin\n let value = {expression}\n 0\nend)\n Closed => ()\nend\n\
         kept<{later}>(xs)\n let fixed: Vec<{later}> = xs\n ()\nend\n\
         pub fn caller(state: State) -> ()\n wrapper(state)\nend\n"
    )
}

fn assert_field_evidence(module: &SurfaceModule, source: &str, explicit: bool) {
    let diagnostics = analyze_surface_module(module);
    let mismatches = diagnostics
        .iter()
        .filter(|d| d.id == "type.mismatch")
        .collect::<Vec<_>>();
    assert_eq!(
        mismatches.len(),
        usize::from(!explicit),
        "{source}\n{diagnostics:#?}"
    );
    if !explicit {
        let mismatch = mismatches[0];
        assert!(
            format!("{:?}", mismatch.details).contains("call_argument"),
            "{diagnostics:#?}"
        );
        let span = mismatch.span.as_ref().unwrap();
        assert_eq!(
            &source[span.start.offset..span.end.offset],
            "argument()",
            "{diagnostics:#?}"
        );
    }
    let effects: &[&str] = if explicit {
        &["fs", "net", "random"]
    } else {
        &["fs"]
    };
    assert_effects(module, effects, source);
    assert_eq!(
        diagnostics.len(),
        effects.len() + mismatches.len(),
        "{source}\n{diagnostics:#?}"
    );
    assert_field_instances(module, source, explicit);
}

fn assert_field_instances(module: &SurfaceModule, source: &str, explicit: bool) {
    let checked = facts(module, "wrapper");
    assert_eq!(
        checked.generic.values().any(|i| i.target_name == "consume"),
        explicit,
        "{source}"
    );
    if !explicit {
        // The rejected enclosing call publishes no tentative nested instance.
        assert_eq!(checked.generic.len(), 1, "{source}");
        assert!(
            checked.generic.values().all(|i| i.target_name == "keep"),
            "{source}"
        );
    }

    let keep = checked
        .generic
        .values()
        .find(|i| i.target_name == "keep")
        .unwrap();
    assert_eq!(
        keep.params.as_slice(),
        &[Type::vec(if explicit {
            Type::float()
        } else {
            Type::string()
        })],
        "{source}"
    );
    if explicit {
        let sink = checked
            .generic
            .values()
            .find(|i| i.target_name == "consume")
            .unwrap();
        assert_eq!(sink.params.as_slice(), &[Type::int()]);
        assert_eq!(sink.result, Type::unit());
        let head = checked
            .generic
            .values()
            .find(|i| i.target_name == "head")
            .unwrap();
        assert_eq!(head.params.as_slice(), &[Type::vec(Type::float())]);
        assert_eq!(head.result, Type::float());
    }
}

#[test]
fn numeric_prefix_queries_retain_active_field_and_record_alias_facts() {
    // Each case exercises a distinct adapter boundary, not a Cartesian matrix.
    for (setup, scrutinee, argument, reverse, explicit) in [
        (
            "let holder = {state: state}",
            "holder.state",
            "holder.state",
            false,
            false,
        ),
        (
            "let holder = {state: state}\n let alias = holder",
            "alias.state",
            "holder.state",
            true,
            false,
        ),
        (
            "let holder = {nested: {state: state}}\n let alias = holder",
            "alias.nested.state",
            "begin\n let ignored = alias\n holder.nested.state\nend",
            false,
            false,
        ),
        (
            "let holder = {state: state}",
            "holder.state",
            "Ready",
            false,
            false,
        ),
        (
            "let holder = {state: state}",
            "holder.state",
            "holder.state",
            true,
            true,
        ),
    ] {
        let source = field_source(setup, scrutinee, argument, reverse, explicit);
        let (module, _) = analyze(&source);
        assert_field_evidence(&module, &source, explicit);
    }
}

#[test]
fn numeric_prefix_queries_retain_owner_aware_module_places() {
    for (setup, scrutinee, argument, reverse, explicit) in [
        (
            "",
            "selected::holder.state",
            "selected::holder.state",
            false,
            false,
        ),
        (
            "let alias = selected::holder",
            "alias.state",
            "selected::holder.state",
            true,
            false,
        ),
        (
            "let alias = selected::holder",
            "selected::holder.state",
            "alias.state",
            false,
            false,
        ),
        ("", "selected::current", "selected::current", true, false),
        (
            "",
            "selected::holder.state",
            "selected::holder.state",
            false,
            true,
        ),
    ] {
        let source = field_source(setup, scrutinee, argument, reverse, explicit).replacen(
            "pub type State\n Ready\n Closed\nend\n",
            "use values as selected\npub type State = selected::State\n",
            1,
        );
        let module = merged_modules_with_identities(vec![
            ("app", SourceFile::new("app.veln", &source)),
            (
                "values",
                SourceFile::new(
                    "values.veln",
                    "pub type State\n pub Ready\n pub Closed\nend\npub let holder: {state: State} = {state: Ready}\npub let current: State = Ready\n",
                ),
            ),
        ]);
        assert_field_evidence(&module, &source, explicit);
    }
}

#[test]
fn numeric_field_facts_restore_after_the_arm_without_narrowing_the_record() {
    let source = field_source("let holder = {state: state}", "holder.state", "holder.state", false, false)
        .replace("kept<String>(xs)",
            "sink<Int>(begin\n let value = (begin\n fix<Float>([], holder.state)\n 1\nend) + noisy(argument())\n 0\nend)\n kept<String>(xs)");
    let (module, diagnostics) = analyze(&source);
    let mismatches = diagnostics
        .iter()
        .filter(|d| d.id != "effect.missing_public")
        .collect::<Vec<_>>();
    assert_eq!(mismatches.len(), 2, "{source}\n{diagnostics:#?}");
    let spans = mismatches
        .iter()
        .map(|d| {
            let span = d.span.as_ref().unwrap();
            &source[span.start.offset..span.end.offset]
        })
        .collect::<Vec<_>>();
    assert_eq!(spans, ["argument()", "holder.state"], "{diagnostics:#?}");
    assert_eq!(mismatches[1].id, "type.variant_mismatch");
    // The unrefined prefix rejects only fix, not its independently legal
    // noisy<Int> sibling. Neither rejected sink publishes net or completion.
    assert_effects(&module, &["fs", "random"], &source);
    assert_eq!(diagnostics.len(), 4, "{diagnostics:#?}");
    let checked = facts(&module, "wrapper");
    assert!(!checked.generic.values().any(|i| i.target_name == "consume"));
    let keep = checked
        .generic
        .values()
        .find(|i| i.target_name == "keep")
        .unwrap();
    assert_eq!(keep.params.as_slice(), &[Type::vec(Type::string())]);
}

#[test]
fn numeric_field_snapshots_clone_only_the_referenced_place_subset() {
    fn measure(count: usize, query: bool) -> (usize, usize) {
        let source = snapshot_source(count, query);
        let parsed = parse(&SourceFile::new("main.veln", source));
        assert!(parsed.diagnostics.is_empty(), "{:#?}", parsed.diagnostics);
        let module = lower_surface_ast(&parsed.tree);
        let environment = TypeEnvironment::from_module(&module);
        let function = module
            .functions
            .iter()
            .find(|f| f.name.as_deref() == Some("wrapper"))
            .unwrap();
        crate::semantic_model::reset_binding_clone_count();
        let started = std::time::Instant::now();
        let (checked, types) = crate::semantic_model::measure_type_clone_nodes(|| {
            crate::analysis::check_function_body_with_facts(
                function,
                &environment,
                &mut crate::analysis::VariantDiagnosticInterner::default(),
            )
        });
        assert!(checked.diagnostics.is_empty(), "{:#?}", checked.diagnostics);
        let bindings = crate::semantic_model::binding_clone_count();
        eprintln!(
            "numeric field places={count}, query={query}: body={:?}, binding clones={bindings}, type clones={types}",
            started.elapsed()
        );
        (bindings, types)
    }
    // Grow interned, unrelated field places as well as the lexical scope.
    // Both forms check the same non-generic argument() calls, whose existing
    // signature lookup reads visible types. Only the field-prefix probes differ.
    let measurements = [32, 64, 128].map(|count| {
        let baseline = measure(count, false);
        let queried = measure(count, true);
        (queried.0 - baseline.0, queried.1 - baseline.1)
    });
    assert_eq!(measurements[0], measurements[1], "{measurements:?}");
    assert_eq!(measurements[1], measurements[2], "{measurements:?}");
}

fn snapshot_source(count: usize, query: bool) -> String {
    let mut source = format!("{CONTEXT}fn wrapper(state: State) -> ()\n");
    for index in 0..count {
        source.push_str(&format!(
                " let unrelated{index} = {{state: state}}\n match unrelated{index}.state\n Ready => ()\n Closed => ()\nend\n"
            ));
    }
    source.push_str(" let holder = {state: state}\n let xs: Vec<Float> = []\n match holder.state\n Ready => begin\n");
    for index in 0..16 {
        let expression = if query {
            "(begin\n fix<Float>(xs, holder.state)\n head(xs)\nend) + noisy<Float>(float_argument())"
        } else {
            "1.0 + noisy<Float>(float_argument())"
        };
        source.push_str(&format!(" let value{index} = {expression}\n"));
    }
    source.push_str(" ()\nend\n Closed => ()\nend\n ()\nend\n");
    source
}
