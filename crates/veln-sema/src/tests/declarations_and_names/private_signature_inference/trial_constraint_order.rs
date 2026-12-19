use super::*;
use crate::semantic_model::Type;
use std::fmt::Write as _;

type DiagnosticSummary<'a> = (&'a str, String, Option<(usize, usize)>);

fn check_winner(
    case: &str,
    text: &str,
    target: &str,
    expected: Type,
    mismatch: Option<(&str, &str)>,
    failures: &mut Vec<String>,
) {
    eprintln!("{case}");
    let source = SourceFile::new("main.veln", text);
    let parsed = parse(&source);
    assert!(parsed.diagnostics.is_empty(), "{:#?}", parsed.diagnostics);
    let module = lower_surface_ast(&parsed.tree);
    let environment = TypeEnvironment::from_module(&module);
    let signature = environment.function(target).unwrap();
    let diagnostics =
        crate::pipeline::analyze_surface_module_with_environment_for_test(&module, &environment);
    let actual = diagnostics
        .iter()
        .map(|diagnostic| {
            let location = diagnostic.span.as_ref().map(|span| {
                // Compare the offset too: matching argument text at a different
                // call is not the same diagnostic.
                (span.start.offset, span.end.offset)
            });
            (
                diagnostic.id.as_str(),
                diagnostic.message.to_string(),
                location,
            )
        })
        .collect::<Vec<DiagnosticSummary<'_>>>();
    let expected_diagnostics = mismatch
        .map(|(call, arg)| expected_mismatch(text, call, arg))
        .into_iter()
        .collect::<Vec<_>>();
    if signature.params.as_slice() != [expected.clone()]
        || signature.return_type != expected
        || actual != expected_diagnostics
    {
        failures.push(format!(
            "{case}: {target} signature and diagnostics for\n{text}\nexpected ({expected:?}) -> {expected:?}, {expected_diagnostics:?}; got ({:?}) -> {:?}, {actual:?}",
            signature.params, signature.return_type,
        ));
    }
}

fn expected_mismatch(text: &str, call: &str, arg: &str) -> DiagnosticSummary<'static> {
    let start = text.find(call).unwrap() + call.find(arg).unwrap();
    (
        "type.mismatch",
        "expected `Bool`, but found `Float`".to_owned(),
        Some((start, start + arg.len())),
    )
}

#[test]
fn tentative_parameters_keep_buffered_write_order() {
    let mut failures = Vec::new();
    for (case, same_body, compatible, captured, first_call) in [
        ("same body, competing types", true, false, false, "g1(a0)"),
        ("same body, compatible types", true, true, false, "g1(a0)"),
        ("other body, competing types", false, false, false, "g1(a0)"),
        ("other body, compatible types", false, true, false, "g1(a0)"),
        (
            "competing types through a captured local",
            true,
            false,
            true,
            "g1(a0)",
        ),
        (
            "competing types through a list element",
            true,
            false,
            false,
            "let _ = [g1(a0)]",
        ),
        (
            "competing types through a field receiver",
            true,
            false,
            false,
            "let _ = {value: g1(a0)}.value",
        ),
    ] {
        let (ty, seed) = if compatible {
            ("Float", "2.0")
        } else {
            ("Bool", "true")
        };
        let direct_write = if same_body {
            format!("    g1({seed})\n")
        } else {
            String::new()
        };
        let other_write = if same_body {
            String::new()
        } else {
            format!(
                "fn other()\n  g1(witness(f(true)))\n  ()\nend\nfn witness(n: Float) -> {ty}\n  {seed}\nend\n"
            )
        };
        let (prefix, local) = if captured {
            (
                "  let source = g0(f(true))\n  let a0 = source\n",
                "    let spare: Int = 1\n",
            )
        } else {
            ("", "    let a0 = g0(f(true))\n")
        };
        let text = format!(
            "fn f(flag: Bool)
  let seed = if flag
    1.0
  else
    f(true)
  end
{prefix}  defer
{local}    {first_call}
{direct_write}    ()
  end
  seed
end
{other_write}fn g0(n)
  n
end
fn g1(n)
  n
end
"
        );
        check_winner(
            case,
            &text,
            "g1",
            if compatible {
                Type::float()
            } else {
                Type::bool()
            },
            (!compatible).then_some(("g1(a0)", "a0")),
            &mut failures,
        );
    }
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}

#[test]
fn tentative_parameters_keep_write_order_through_inferred_returns() {
    // `gate` and `bool_gate` settle in the same round. `slow` needs one
    // more buffered hop; `fast` needs two. If `fast` advances early, its
    // return reaches `pick` too soon and changes which constraint wins.
    let mut failures = Vec::new();
    for (case, seed, expected, mismatch) in [
        (
            "different types",
            "true",
            Type::bool(),
            Some(("pick(fast())", "fast()")),
        ),
        ("compatible types", "2.0", Type::float(), None),
    ] {
        let mut text = format!(
            "fn f(flag: Bool)
  let seed = if flag
    1.0
  else
    f(true)
  end
  defer
    gate(f(true))
    ()
  end
  seed
end

fn g(flag: Bool)
  let seed = if flag
    {seed}
  else
    g(true)
  end
  defer
    bool_gate(g(true))
    ()
  end
  seed
end

fn fast()
  let a = gate(f(true))
  let b = step(a)
  last(b)
end

fn slow()
  let a = bool_gate(g(true))
  hold(a)
  hold(a)
end

fn write_fast()
  pick(fast())
  ()
end

fn write_slow()
  pick(slow())
  ()
end
"
        );
        for name in ["gate", "bool_gate", "step", "last", "hold", "pick"] {
            writeln!(text, "fn {name}(n)\n  n\nend").unwrap();
        }
        check_winner(case, &text, "pick", expected, mismatch, &mut failures);
    }
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}

#[test]
fn tentative_parameters_keep_distinct_contributors_for_duplicate_functions() {
    let module = merged_modules(vec![
        SourceFile::new(
            "first.veln",
            "fn writer() -> ()\n  defer\n    left(seed(true))\n    left(seed(true))\n    ()\n  end\n  ()\nend\n",
        ),
        SourceFile::new(
            "second.veln",
            "fn writer() -> ()\n  defer\n    right(seed(true))\n    right(seed(true))\n    ()\n  end\n  ()\nend\n",
        ),
        SourceFile::new(
            "declarations.veln",
            "fn seed(flag: Bool)\n  let result = if flag\n    1.0\n  else\n    seed(true)\n  end\n  defer\n    extra(seed(true))\n    ()\n  end\n  result\nend\nfn left(x)\n  x\nend\nfn right(x)\n  x\nend\nfn extra(x)\n  x\nend\n",
        ),
    ]);
    let environment = TypeEnvironment::from_module(&module);
    let diagnostics =
        crate::pipeline::analyze_surface_module_with_environment_for_test(&module, &environment);
    assert_eq!(
        diagnostics
            .iter()
            .map(|diag| diag.id.as_str())
            .collect::<Vec<_>>(),
        ["name.duplicate"],
        "{diagnostics:#?}"
    );
    for name in ["left", "right"] {
        let signature = environment.function(name).unwrap();
        assert_eq!(signature.params.as_slice(), &[Type::float()], "{name}");
        assert_eq!(signature.return_type, Type::float(), "{name}");
    }
}
