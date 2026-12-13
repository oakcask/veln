use super::*;

#[test]
fn saved_builtin_projections_preserve_private_payload_evidence() {
    for (case, payload, calls, expected) in [
        (
            "rejected first",
            "renamed<Int, Missing>(42)",
            "relay(x)\n relay(\"ok\")",
            Type::string(),
        ),
        (
            "rejected last",
            "renamed<Int, Missing>(42)",
            "relay(\"ok\")\n relay(x)",
            Type::string(),
        ),
        (
            "rejected only",
            "renamed<Int, Missing>(42)",
            "relay(x)",
            Type::Unknown,
        ),
        ("clean", "42", "relay(x)", Type::int()),
    ] {
        for (ty, constructor, projection) in [
            ("Result<Int, String>", "Ok(P)", "r?"),
            (
                "Result<Int, String>",
                "Ok(P)",
                "match r\n Ok(v) => v\n _ => P\n end",
            ),
            (
                "Result<String, Int>",
                "Err(P)",
                "match r\n Err(v) => v\n _ => P\n end",
            ),
            (
                "Option<Int>",
                "Some(P)",
                "match r\n Some(v) => v\n _ => P\n end",
            ),
            (
                "List<Int>",
                "Cons(P, Cons(42, Nil))",
                "match r\n Cons(v, _) => v\n _ => P\n end",
            ),
            (
                "List<Int>",
                "Cons(42, Cons(P, Nil))",
                "match r\n Cons(_, Cons(v, _)) => v\n _ => P\n end",
            ),
        ] {
            let errors = 1 + projection.matches('P').count();
            let constructor = constructor.replace('P', payload);
            let projection = projection.replace('P', payload);
            let source = format!(
                "fn renamed<T, U>(x: T) -> T\n x\nend\nfn relay(value)\n value\nend\n\
                 fn run() -> Result<(), String>\n let r: {ty} = {constructor}\n\
                 let x = {projection}\n {calls}\n Ok(())\nend\n"
            );
            let (module, diagnostics) = analyze(&source);
            let environment = TypeEnvironment::from_module(&module);
            let relay = environment.function("relay").unwrap();
            assert_eq!(
                relay.params.as_slice(),
                std::slice::from_ref(&expected),
                "{case}: {source}\n{diagnostics:#?}"
            );
            assert_eq!(relay.return_type, expected, "{case}: {source}");
            assert_eq!(
                diagnostics
                    .iter()
                    .filter(|d| d.id == "name.unresolved")
                    .count(),
                usize::from(payload != "42") * errors,
                "{case}: {source}\n{diagnostics:#?}"
            );
            if payload == "42" {
                assert!(diagnostics.is_empty(), "{case}: {diagnostics:#?}");
            }
        }
    }
}

#[test]
fn rejected_explicit_recovery_never_fixes_an_omitted_private_parameter() {
    for local in [false, true] {
        for reverse in [false, true] {
            for independent in [false, true] {
                for transport in [
                    "direct",
                    "local",
                    "record",
                    "payload",
                    "wrapper",
                    "wrapper_local",
                    "wrapper_block",
                    "wrapper_field",
                    "wrapper_branch",
                ] {
                    let source = rejected_recovery_source(local, reverse, independent, transport);
                    let (module, diagnostics) = analyze(&source);
                    assert_rejected_recovery_diagnostics(&source, &diagnostics, independent);
                    assert_rejected_recovery_publication(
                        &module,
                        &source,
                        transport.starts_with("wrapper"),
                    );
                }
            }
        }
    }
}

fn rejected_recovery_transport(producer: &str, transport: &str) -> (String, String, String) {
    match transport {
        "direct" => (String::new(), String::new(), producer.to_owned()),
        "local" => (
            String::new(),
            format!(" let rejected = {producer}\n let alias = rejected\n"),
            "alias".into(),
        ),
        "record" => (
            String::new(),
            format!(" let rejected = {{value: {producer}}}\n"),
            "rejected.value".into(),
        ),
        "payload" => (
            String::new(),
            format!(" let Some(rejected) = Some({producer})\n"),
            "rejected".into(),
        ),
        transport if transport.starts_with("wrapper") => {
            let body = match transport {
                "wrapper_local" => format!("let rejected = {producer}\n rejected"),
                "wrapper_block" => format!("begin\n {producer}\n end"),
                "wrapper_field" => format!("{{value: {producer}}}.value"),
                "wrapper_branch" => {
                    format!("if true\n {producer}\n else\n \"independent\"\n end")
                }
                _ => producer.to_owned(),
            };
            (
                format!("fn produce()\n let local = renamed\n {body}\nend\n"),
                String::new(),
                "produce()".into(),
            )
        }
        _ => unreachable!(),
    }
}

fn rejected_recovery_source(
    local: bool,
    reverse: bool,
    independent: bool,
    transport: &str,
) -> String {
    let callee = if local { "local" } else { "renamed" };
    let producer = format!(
        "{callee}<Int, Missing>({})",
        if independent { "\"bad\"" } else { "42" }
    );
    let (helper, setup, value) = rejected_recovery_transport(&producer, transport);
    let rejected = format!(" relay({value})\n");
    let valid = " relay(\"valid\")\n";
    let calls = if reverse {
        format!("{valid}{rejected}")
    } else {
        format!("{rejected}{valid}")
    };
    format!(
        "fn original<T, U, effect E>(value: T) -> T\n value\nend\n\
         pub fn renamed = original\nfn relay(value) -> ()\n ()\nend\n\
         {helper}pub fn main() -> ()\n let local = renamed\n{setup}{calls} ()\nend\n"
    )
}

fn assert_rejected_recovery_diagnostics(
    source: &str,
    diagnostics: &[Diagnostic],
    independent: bool,
) {
    assert_eq!(
        diagnostics
            .iter()
            .filter(|d| d.id == "name.unresolved")
            .count(),
        1,
        "{source}\n{diagnostics:#?}"
    );
    let mismatches = diagnostics
        .iter()
        .filter(|d| d.id == "type.mismatch")
        .collect::<Vec<_>>();
    assert_eq!(
        mismatches.len(),
        usize::from(independent),
        "{source}\n{diagnostics:#?}"
    );
    if independent {
        assert_eq!(mismatches[0].message, "expected `Int`, but found `String`");
        assert_eq!(
            mismatches[0].span.as_ref().unwrap().start.offset,
            source.find("\"bad\"").unwrap()
        );
    }
    assert!(
        diagnostics.iter().all(|d| [
            "name.unresolved",
            "type.mismatch",
            "type.local_inference_incomplete",
            "type.private_inference_incomplete",
            "type.inference_ambiguous",
        ]
        .contains(&d.id.as_str())),
        "{source}\n{diagnostics:#?}"
    );
}

fn assert_rejected_recovery_publication(module: &SurfaceModule, source: &str, wrapper: bool) {
    let environment = TypeEnvironment::from_module(module);
    assert_eq!(
        environment.function("relay").unwrap().params.as_slice(),
        &[Type::string()],
        "{source}"
    );
    assert!(facts(module, "main").generic.is_empty());
    if wrapper {
        let returned = &environment.function("produce").unwrap().return_type;
        assert!(
            returned == &Type::Unknown || returned == &Type::string(),
            "{source}: {returned:?}"
        );
        assert!(facts(module, "produce").generic.is_empty());
    }
}

// This tests compiler admission and rollback, not channel behavior. The host
// call's independent evaluation effect survives even when its annotation fails.
#[test]
fn typed_host_annotation_admission_controls_enclosing_joint_completion() {
    for local in [false, true] {
        for valid in [false, true] {
            for statement in [
                "channel::bounded<TYPE>(1)",
                "let channel = channel::bounded<TYPE>(1)",
            ] {
                let statement = statement.replace("TYPE", if valid { "Int" } else { "Missing" });
                let callee = if local { "local" } else { "sink" };
                let later = if valid { "Int" } else { "String" };
                let source = format!(
                    "fn consume<T, effect E>(value: Vec<T>) -> () effects [net]\n ()\nend\n\
                     pub fn sink = consume\nfn keep<T, effect E>(value: Vec<T>) -> ()\n ()\nend\n\
                     pub fn kept = keep\nfn wrapper() -> ()\n let local = sink\n let xs = []\n\
                     {callee}<Int>(begin\n {statement}\n xs\n end)\n kept<{later}>(xs)\n\
                     let fixed: Vec<{later}> = xs\n ()\nend\npub fn main() -> () effects [concurrency{}]\n wrapper()\nend\n",
                    if valid { ", net" } else { "" }
                );
                let (module, diagnostics) = analyze(&source);
                assert_eq!(
                    diagnostics.len(),
                    usize::from(!valid),
                    "{source}\n{diagnostics:#?}"
                );
                if !valid {
                    assert_eq!(diagnostics[0].id, "name.unresolved", "{diagnostics:#?}");
                }
                let environment = TypeEnvironment::from_module(&module);
                let effects = &environment.function("wrapper").unwrap().effects;
                assert!(effects.iter().any(|e| e == "concurrency"));
                assert_eq!(effects.iter().any(|e| e == "net"), valid, "{source}");
                let checked = facts(&module, "wrapper");
                assert_eq!(checked.generic.len(), 1 + usize::from(valid), "{source}");
                let expected_element = if valid { Type::int() } else { Type::string() };
                assert!(
                    checked
                        .generic
                        .values()
                        .all(|instance| instance.params[0] == Type::vec(expected_element.clone())),
                    "{source}"
                );
                assert!(
                    checked
                        .generic
                        .values()
                        .any(|instance| instance.target_name == "keep")
                );
            }
        }
    }
}

#[test]
fn rejected_result_provenance_follows_match_bindings_and_individual_record_fields() {
    for (body, independent) in [
        (
            "match renamed<Int, Missing>(42)\n value => value\n end",
            false,
        ),
        (
            "match renamed<Int, Missing>(42)\n _ => \"independent\"\n end",
            true,
        ),
        (
            "{good: \"independent\", bad: renamed<Int, Missing>(42)}.good",
            true,
        ),
        (
            "{good: \"independent\", bad: renamed<Int, Missing>(42)}.bad",
            false,
        ),
        (
            "let record = {good: \"independent\", bad: renamed<Int, Missing>(42)}\n let alias = record\n alias.good",
            true,
        ),
        (
            "let record = {good: \"independent\", bad: renamed<Int, Missing>(42)}\n let alias = record\n alias.bad",
            false,
        ),
        (
            "let {good: value} = {good: \"independent\", bad: renamed<Int, Missing>(42)}\n value",
            true,
        ),
        (
            "let {bad: value} = {good: \"independent\", bad: renamed<Int, Missing>(42)}\n value",
            false,
        ),
        (
            "match {good: \"independent\", bad: renamed<Int, Missing>(42)}\n {good: value} => value\n end",
            true,
        ),
        (
            "match {good: \"independent\", bad: renamed<Int, Missing>(42)}\n {bad: value} => value\n end",
            false,
        ),
        (
            "match {good: \"independent\", bad: renamed<Int, Missing>(42)}\n record => record.good\n end",
            true,
        ),
        (
            "match {good: \"independent\", bad: renamed<Int, Missing>(42)}\n record => record.bad\n end",
            false,
        ),
    ] {
        let source = format!(
            "fn original<T, U, effect E>(value: T) -> T\n value\nend\npub fn renamed = original\n\
             fn produce()\n {body}\nend\nfn relay(value) -> ()\n ()\nend\n\
             pub fn main() -> ()\n relay(produce())\n relay(\"valid\")\nend\n"
        );
        let (module, diagnostics) = analyze(&source);
        assert_eq!(
            diagnostics
                .iter()
                .filter(|d| d.id == "name.unresolved")
                .count(),
            1,
            "{source}\n{diagnostics:#?}"
        );
        assert!(
            !diagnostics.iter().any(|d| d.id == "type.mismatch"),
            "{source}\n{diagnostics:#?}"
        );
        let environment = TypeEnvironment::from_module(&module);
        assert_eq!(
            environment.function("relay").unwrap().params.as_slice(),
            &[Type::string()],
            "{source}"
        );
        // A later caller can independently supply String context. Check the
        // producer before that context too, so the positive projection control
        // cannot pass merely because of the later relay call.
        let (declarations, _) = analyze(source.split("fn relay(value)").next().unwrap());
        let declaration_environment = TypeEnvironment::from_module(&declarations);
        assert_eq!(
            declaration_environment
                .function("produce")
                .unwrap()
                .return_type,
            if independent {
                Type::string()
            } else {
                Type::Unknown
            },
            "{source}\n{diagnostics:#?}"
        );
        assert_ne!(
            environment.function("produce").unwrap().return_type,
            Type::int()
        );
        assert!(facts(&module, "produce").generic.is_empty());
    }
}
