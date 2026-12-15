use super::*;

// The body numeric probe and both effect collectors must see the same captured
// declaration, not grant shadow permission to every binding with that name.
#[test]
fn numeric_defer_snapshot_preserves_admission_instances_and_rollback() {
    for shadow in ["x", "y"] {
        for explicit in [false, true] {
            for deferred in [false, true] {
                for later in [false, true] {
                    let source = source(shadow, explicit, deferred, later);
                    assert_snapshot(&source, explicit, later);
                }
            }
        }
    }
}

#[test]
fn numeric_sibling_probes_share_new_capture_identity_but_not_completion() {
    for explicit in [false, true] {
        let noisy = if explicit {
            "noisy<Float>(float_argument())"
        } else {
            "noisy(argument())"
        };
        let source = source("x", explicit, false, true)
            .replace(" defer\n let copied = x\n ()\n end\n", "")
            .replace(&format!(" end) + {noisy}"), " end)")
            .replace("let value = (begin", &format!("let value = (begin\n defer\n let copied = x\n ()\n end\n {noisy}\n end) + (begin"));
        assert_snapshot(&source, explicit, true);
    }
}

#[test]
fn changing_numeric_alias_captures_preserve_rejected_joint_call_rollback() {
    for explicit in [false, true] {
        for deferred in [false, true] {
            let source = source("x", explicit, deferred, true)
                .replace("let xs = []", "let xs = []\n let ys = xs\n let zs = ys")
                .replace("fix<Float>(xs,", "fix<Float>(zs,")
                .replace(
                    "head(xs)",
                    "(if true\n head(xs)\nelse\n head(ys)\nend) + head(zs)",
                );
            let element = if explicit { "Float" } else { "String" };
            let source = source.replace(
                &format!("let fixed: Vec<{element}> = xs"),
                &format!("let fixed: Vec<{element}> = xs\n let middle: Vec<{element}> = ys\n let last: Vec<{element}> = zs"),
            );
            assert_snapshot(&source, explicit, true);
        }
    }
}

fn assert_snapshot(source: &str, explicit: bool, later: bool) {
    let (module, diagnostics) = analyze(source);
    let errors = diagnostics
        .iter()
        .filter(|d| d.id != "effect.missing_public" && d.id != "type.local_inference_incomplete")
        .collect::<Vec<_>>();
    assert_eq!(
        errors.len(),
        usize::from(!explicit),
        "{source}\n{diagnostics:#?}"
    );
    if !explicit {
        assert_eq!(errors[0].id, "type.mismatch", "{diagnostics:#?}");
        let span = errors[0].span.as_ref().unwrap();
        assert_eq!(&source[span.start.offset..span.end.offset], "argument()");
        assert!(format!("{:?}", errors[0].details).contains("call_argument"));
        assert!(errors[0].message.contains("`Float`"));
        assert!(errors[0].message.contains("`Int`"));
    }
    let effects: &[&str] = if explicit {
        &["fs", "net", "random"]
    } else {
        &["fs"]
    };
    super::argument_admission::assert_effects(&module, effects, source);
    let incomplete = diagnostics
        .iter()
        .filter(|d| d.id == "type.local_inference_incomplete")
        .count();
    assert_eq!(
        incomplete,
        usize::from(!explicit && !later),
        "{source}\n{diagnostics:#?}"
    );
    assert_eq!(
        diagnostics.len(),
        errors.len() + effects.len() + incomplete,
        "{source}\n{diagnostics:#?}"
    );
    let checked = facts(&module, "wrapper");
    assert_eq!(
        checked.generic.values().any(|i| i.target_name == "consume"),
        explicit,
        "{source}"
    );
    if !explicit {
        assert!(
            !checked.generic.values().any(|i| i.target_name == "noisy"),
            "{source}"
        );
    }
    if explicit {
        assert_explicit_noisy_core(source);
    }
    if later {
        let keep = checked
            .generic
            .values()
            .find(|i| i.target_name == "keep")
            .unwrap();
        assert_eq!(
            keep.params,
            [Type::vec(if explicit {
                Type::float()
            } else {
                Type::string()
            })],
            "{source}"
        );
    }
}

// Lower the accepted control independently of rejection/recovery diagnostics.
fn assert_explicit_noisy_core(source: &str) {
    let declared = source.replace(
        "pub fn caller() -> ()",
        "pub fn caller() -> () effects [fs, net, random]",
    );
    let (module, diagnostics) = analyze(&declared);
    assert!(diagnostics.is_empty(), "{declared}\n{diagnostics:#?}");
    let lowered = lower_checked_surface_module(&module);
    assert!(lowered.diagnostics.is_empty(), "{:#?}", lowered.diagnostics);
    let core = lowered.core.unwrap();
    let wrapper = core.functions.iter().find(|f| f.name == "wrapper").unwrap();
    // Explicit ordinary direct calls use signature queries,
    // not retained generic facts. Inspect their checked core.
    assert_eq!(count_float_noisy(&wrapper.body), 1);
    assert!(lowered.ir.is_some());
}

fn source(shadow: &str, explicit: bool, deferred: bool, later: bool) -> String {
    let noisy = if explicit {
        "noisy<Float>(float_argument())"
    } else {
        "noisy(argument())"
    };
    let completion = if explicit { "Float" } else { "String" };
    let later = if later {
        format!("kept<{completion}>(xs)\n let fixed: Vec<{completion}> = xs\n")
    } else {
        String::new()
    };
    format!(
        "fn fix<T>(xs: Vec<T>, ignored: ()) -> ()\n ()\nend\n\
         fn head<T>(xs: Vec<T>) -> T\n head<T>(xs)\nend\n\
         fn noisy<T>(x: T) -> T effects [random]\n x\nend\n\
         fn argument() -> Int effects [fs]\n 1\nend\n\
    fn float_argument() -> Float effects [fs]\n 1.0\nend\n\
         fn consume<T, effect E>(x: T) -> () effects [net]\n ()\nend\npub fn sink = consume\n\
         fn keep<T, effect E>(xs: Vec<T>) -> Vec<T>\n xs\nend\npub fn kept = keep\n\
         fn wrapper() -> ()\n let x = 1\n defer\n let copied = x\n ()\n end\n let xs = []\n\
         {}sink<Int>(begin\n let value = (begin\n fix<Float>(xs, begin\n let {shadow} = 2\n ()\n end)\n head(xs)\n end) + {noisy}\n 0\n end)\n\
         {}{later} ()\nend\npub fn caller() -> ()\n wrapper()\nend\n",
        if deferred { "defer\n" } else { "" },
        if deferred { "()\nend\n" } else { "" },
    )
}

fn count_float_noisy(body: &[veln_core::CoreStmt]) -> usize {
    fn expression(expr: &veln_core::CoreExpr) -> usize {
        match &expr.kind {
            CoreExprKind::Call { target, args } => {
                let here = if matches!(target, CoreCallTarget::Function(name) if name == "noisy") {
                    assert_eq!(expr.ty, crate::type_lowering::core_type(&Type::float()));
                    assert_eq!(args[0].ty, crate::type_lowering::core_type(&Type::float()));
                    1
                } else {
                    0
                };
                here + args.iter().map(expression).sum::<usize>()
            }
            CoreExprKind::Binary { left, right, .. } => expression(left) + expression(right),
            CoreExprKind::CleanupRegion { region } => count_float_noisy(region),
            _ => 0,
        }
    }
    body.iter()
        .map(|stmt| match &stmt.kind {
            CoreStmtKind::Let { expr, .. }
            | CoreStmtKind::Expr { expr }
            | CoreStmtKind::Return { expr } => expression(expr),
            CoreStmtKind::Defer(block) => count_float_noisy(&block.body),
        })
        .sum()
}
