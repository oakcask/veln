use super::analysis_fixture::{self as fixture, Fixture};
use super::*;
use std::collections::BTreeMap;

const IDENTITY: &str = "pub fn identity<T>(value: T) -> T\n value\nend\npub fn renamed = identity\npub fn chained = renamed\n";

fn module(text: &str) -> SurfaceModule {
    let parsed = parse(&SourceFile::new("main.veln", text));
    assert!(parsed.diagnostics.is_empty(), "{:#?}", parsed.diagnostics);
    lower_surface_ast(&parsed.tree)
}

// These bounded fixtures have no contract HashMaps. Keep all semantic payload,
// including strings resembling debug metadata, but discard source-local IDs
// and spans. Function ordering is normalized separately, never statement order.
fn normalize(debug: &str) -> String {
    let bytes = debug.as_bytes();
    let mut out = String::new();
    let mut index = 0;
    let mut quoted = false;
    let mut escaped = false;
    while index < bytes.len() {
        let ch = debug[index..].chars().next().unwrap();
        if quoted {
            out.push(ch);
            index += ch.len_utf8();
            if escaped {
                escaped = false;
            } else if ch == '\\' {
                escaped = true;
            } else if ch == '"' {
                quoted = false;
            }
            continue;
        }
        if ch == '"' {
            quoted = true;
        } else if let Some((prefix, open, close)) =
            [("NodeId(", b'(', b')'), ("SourceSpan {", b'{', b'}')]
                .into_iter()
                .find(|(prefix, _, _)| debug[index..].starts_with(prefix))
        {
            out.push_str(if open == b'(' { "<node>" } else { "<span>" });
            index += prefix.len();
            let mut depth = 1;
            let mut inside_string = false;
            let mut escape = false;
            while depth > 0 {
                let byte = *bytes.get(index).expect("balanced debug metadata");
                index += 1;
                if inside_string {
                    if escape {
                        escape = false;
                    } else if byte == b'\\' {
                        escape = true;
                    } else if byte == b'"' {
                        inside_string = false;
                    }
                } else if byte == b'"' {
                    inside_string = true;
                } else if byte == open {
                    depth += 1;
                } else if byte == close {
                    depth -= 1;
                }
            }
            continue;
        }
        out.push(ch);
        index += ch.len_utf8();
    }
    out
}

fn functions(
    lowered: &crate::LoweredSurfaceModule,
) -> (BTreeMap<String, String>, BTreeMap<String, String>) {
    let core = lowered.core.as_ref().expect("retained checked core");
    let ir = lowered.ir.as_ref().expect("accepted program has typed IR");
    veln_ir::verify(ir).expect("metamorphic fixture must satisfy IR invariants");
    (
        core.functions
            .iter()
            .map(|f| (f.name.clone(), normalize(&format!("{f:?}"))))
            .collect(),
        ir.functions
            .iter()
            .map(|f| (f.name.clone(), normalize(&format!("{f:?}"))))
            .collect(),
    )
}

fn diagnostic_locations(
    module: &SurfaceModule,
    diagnostics: &[Diagnostic],
) -> Vec<(String, String, usize, usize)> {
    let mut keys = diagnostics
        .iter()
        .map(|d| {
            let span = d
                .span
                .as_ref()
                .expect("these diagnostics have source spans");
            let owner = module
                .functions
                .iter()
                .find(|f| {
                    f.span.file == span.file
                        && f.span.start.offset <= span.start.offset
                        && span.end.offset <= f.span.end.offset
                })
                .expect("diagnostic belongs to a fixture function");
            (
                d.id.clone(),
                owner.name.clone().unwrap(),
                span.start.offset - owner.span.start.offset,
                span.end.offset - owner.span.start.offset,
            )
        })
        .collect::<Vec<_>>();
    keys.sort();
    keys
}

fn call_facts(fixture: &Fixture, name: &str) -> Vec<String> {
    let mut facts = fixture::facts(fixture, name)
        .generic
        .values()
        .map(|fact| {
            format!(
                "{} {:?} {:?} {:?} {}",
                fact.target_name,
                fact.ordinary_arguments.as_types(),
                fact.params.as_types(),
                fact.result.as_type(),
                fact.callsite
            )
        })
        .collect::<Vec<_>>();
    facts.sort();
    facts
}

#[test]
fn alias_routes_preserve_acceptance_rejection_and_lowered_call_identity() {
    let mut accepted = None;
    let mut rejected = None;
    // All routes resolve the same declaration owner, including the local and
    // re-export chains. Only transport statements are omitted from comparison.
    for (owner, imports, setup, callee) in [
        ("api", "", "", "identity"),
        ("api", "", "", "chained"),
        ("consumer", "use api\n", "", "identity"),
        ("consumer", "use api as selected\n", "", "selected::chained"),
        (
            "consumer",
            "use api\n",
            " let f = chained\n let g = ((f))\n",
            "g",
        ),
        (
            "consumer",
            "use facade as selected\n",
            "",
            "selected::exported",
        ),
    ] {
        for argument in ["42", "\"wrong\""] {
            let caller =
                format!("{imports}fn caller() -> Int\n{setup} {callee}<Int>({argument})\nend\n");
            let api = if owner == "api" {
                format!("{IDENTITY}{caller}")
            } else {
                IDENTITY.to_owned()
            };
            let mut source = package_module("api.veln", &api, "app/pkg", "api");
            if owner != "api" {
                extend_surface_module(
                    &mut source,
                    package_module("consumer.veln", &caller, "app/pkg", "consumer"),
                );
            }
            extend_surface_module(
                &mut source,
                package_module(
                    "facade.veln",
                    "use api\npub fn exported = api::chained\n",
                    "app/pkg",
                    "facade",
                ),
            );
            let lowered = lower_checked_surface_module(&source);
            if argument != "42" {
                assert!(lowered.ir.is_none());
                let mut codes = lowered
                    .diagnostics
                    .iter()
                    .map(|d| d.id.clone())
                    .collect::<Vec<_>>();
                codes.sort();
                assert_eq!(codes, ["type.mismatch"]);
                assert_eq!(rejected.get_or_insert(codes.clone()), &codes);
                continue;
            }
            assert!(
                lowered.diagnostics.is_empty(),
                "{owner}/{callee}: {:#?}",
                lowered.diagnostics
            );
            let core = lowered.core.as_ref().unwrap();
            let ir = lowered.ir.as_ref().unwrap();
            veln_ir::verify(ir).unwrap();
            let core_fn = core
                .functions
                .iter()
                .find(|f| f.name.ends_with("::caller"))
                .unwrap();
            let ir_fn = ir
                .functions
                .iter()
                .find(|f| f.name == core_fn.name)
                .unwrap();
            let CoreStmtKind::Return { expr } = &core_fn.body.last().unwrap().kind else {
                panic!("{core_fn:?}")
            };
            let IrStmtKind::Return { value } = &ir_fn.body.last().unwrap().kind else {
                panic!("{ir_fn:?}")
            };
            let snapshot = (
                normalize(&format!("{expr:?}")),
                normalize(&format!("{value:?}")),
            );
            assert!(snapshot.0.contains("app/pkg::api::identity"));
            assert!(snapshot.1.contains("app/pkg::api::identity"));
            assert_eq!(
                accepted.get_or_insert(snapshot.clone()),
                &snapshot,
                "{callee}"
            );
        }
    }
    assert!(accepted.is_some() && rejected.is_some());
}

#[test]
fn unrelated_valid_declarations_do_not_pollute_rejection_or_good_inference() {
    let original = format!(
        "{IDENTITY}fn broken() -> Int\n identity<Int>(\"wrong\")\nend\nfn good()\n identity(\"stable\")\nend\n"
    );
    let (baseline, diagnostics) = fixture::analyze(&original);
    let expected = diagnostic_locations(&baseline, &diagnostics);
    assert_eq!(expected.len(), 1);
    let expected_facts = call_facts(&baseline, "good");
    assert_eq!(expected_facts.len(), 1);
    for changed in [
        format!("fn unrelated() -> Bool\n true\nend\n{original}"),
        format!("{original}fn unrelated() -> Bool\n true\nend\n"),
    ] {
        let (fixture, diagnostics) = fixture::analyze(&changed);
        assert_eq!(diagnostic_locations(&fixture, &diagnostics), expected);
        assert_eq!(call_facts(&fixture, "good"), expected_facts);
        let before = baseline.environment.function("good").unwrap();
        let after = fixture.environment.function("good").unwrap();
        assert_eq!(before.return_type, after.return_type);
        assert_eq!(before.effects, after.effects);
        let lowered = lower_checked_surface_module(&fixture);
        assert!(lowered.ir.is_none(), "errors never publish executable IR");
        assert!(
            lowered.core.is_none(),
            "source errors block checked-core publication"
        );
    }
    let mut with_module = module(&original);
    extend_surface_module(
        &mut with_module,
        package_module(
            "extra.veln",
            "pub fn unrelated() -> Bool\n true\nend\n",
            "extra/pkg",
            "extra",
        ),
    );
    let (fixture, diagnostics) = fixture::from_module(with_module);
    assert_eq!(diagnostic_locations(&fixture, &diagnostics), expected);
    assert_eq!(call_facts(&fixture, "good"), expected_facts);
}

#[test]
fn declaration_permutations_preserve_mapped_diagnostics_and_normalized_core_and_ir() {
    let pieces = [
        "pub fn identity<T>(value: T) -> T\n value\nend\n",
        "pub fn renamed = identity\n",
        "pub fn chained = renamed\n",
        "fn first()\n chained(42)\nend\n",
        "fn second()\n renamed(\"stable\")\nend\n",
        "fn caller() -> Int\n first()\nend\n",
    ];
    let permutations = [
        [0, 1, 2, 3, 4, 5],
        [5, 4, 3, 2, 1, 0],
        [2, 0, 5, 1, 4, 3],
        [1, 3, 0, 5, 2, 4],
    ];
    for invalid in [false, true] {
        let mut expected_diagnostics = None;
        let mut expected_program = None;
        for order in permutations {
            let text = order.iter().map(|&i| pieces[i]).collect::<String>();
            let text = if invalid {
                text.replace("chained(42)", "chained<Int>(\"wrong\")")
            } else {
                text
            };
            let module = module(&text);
            let lowered = lower_checked_surface_module(&module);
            let locations = diagnostic_locations(&module, &lowered.diagnostics);
            assert_eq!(locations.is_empty(), !invalid, "{:#?}", lowered.diagnostics);
            assert_eq!(
                expected_diagnostics.get_or_insert(locations.clone()),
                &locations
            );
            if invalid {
                assert!(lowered.ir.is_none());
            } else {
                let program = functions(&lowered);
                assert!(!program.0.is_empty() && !program.1.is_empty());
                assert_eq!(expected_program.get_or_insert(program.clone()), &program);
            }
        }
    }
}

#[test]
fn recovery_keeps_independent_field_argument_and_arm_facts() {
    let declarations =
        format!("{IDENTITY}fn consume(left: Int, middle: String, right: Bool) -> ()\n ()\nend\n");
    for body in [
        " let record = {left: identity<Int>(1), middle: identity<String>(\"stable\"), right: identity<Bool>(true)}\n",
        " consume(identity<Int>(1), identity<String>(\"stable\"), identity<Bool>(true))\n",
        " let chosen = match flag\n true => begin\n let left = identity<Int>(1)\n ()\n end\n false => begin\n let middle = identity<String>(\"stable\")\n ()\n end\n end\n let right = identity<Bool>(true)\n",
    ] {
        let original = format!("{declarations}fn caller(flag: Bool) -> ()\n{body} ()\nend\n");
        let ((baseline, diagnostics), before) =
            crate::analysis::with_call_type_observations(|| fixture::analyze(&original));
        assert!(diagnostics.is_empty(), "{diagnostics:#?}");
        assert_eq!(call_facts(&baseline, "caller").len(), 3);
        functions(&lower_checked_surface_module(&baseline));
        let changed = original.replace("identity<Int>(1)", "identity<Int>(\"wrong\")");
        let ((fixture, diagnostics), after) =
            crate::analysis::with_call_type_observations(|| fixture::analyze(&changed));
        assert!(
            diagnostics.iter().any(|d| d.id == "type.mismatch"),
            "{diagnostics:#?}"
        );
        // A rejected enclosing expression may quarantine all nested admission
        // facts. Compare final checker types of independent siblings instead;
        // this scoped trace is deliberately not usable as publication evidence.
        for (call, ty) in [
            (
                "identity<String>(\"stable\")",
                crate::semantic_model::Type::string(),
            ),
            ("identity<Bool>(true)", crate::semantic_model::Type::bool()),
        ] {
            let extract = |text: &str,
                           observations: &BTreeMap<
                (veln_source::SourcePath, usize, usize),
                crate::semantic_model::Type,
            >| {
                let start = text.find(call).unwrap();
                observations
                    .get(&(
                        veln_source::SourcePath::new("main.veln"),
                        start,
                        start + call.len(),
                    ))
                    .cloned()
                    .unwrap_or_else(|| {
                        panic!("missing {call} in {text:?}; observations={observations:?}")
                    })
            };
            assert_eq!(extract(&original, &before), ty, "baseline {body}");
            assert_eq!(extract(&changed, &after), ty, "mutated {body}");
        }
        assert!(lower_checked_surface_module(&fixture).ir.is_none());
    }
}

#[test]
fn normalization_ignores_only_debug_metadata_not_program_payload() {
    assert_eq!(
        normalize("NodeId(1) SourceSpan { nested: { x: 1 }, text: \"}\" }"),
        normalize("NodeId(99) SourceSpan { x: 2 }")
    );
    assert_eq!(
        normalize("\"NodeId(1) SourceSpan { } 日本語\""),
        "\"NodeId(1) SourceSpan { } 日本語\""
    );
    for (before, after) in [
        ("Int", "String"),
        ("Function(\"one\")", "Function(\"two\")"),
        ("IntLiteral(\"1\")", "IntLiteral(\"2\")"),
    ] {
        assert_ne!(normalize(before), normalize(after));
    }
}
