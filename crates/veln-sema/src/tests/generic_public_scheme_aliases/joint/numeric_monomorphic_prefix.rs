use super::*;

// Compiler contract: scratch shape discovery and effect admission must discard
// completion owned by a rejected monomorphic prefix, not just explicit schemes.
#[test]
fn monomorphic_prefix_completion_commits_only_accepted_arguments() {
    for local in [false, true] {
        for bad in ["identity<Int, String>(1)", "1", "(), ()", "missing", "()"] {
            let valid = bad == "()";
            let target = if local { "local" } else { "discard" };
            let noisy = if valid { "noisy<Int>" } else { "noisy" };
            let later = if valid { "Float" } else { "String" };
            let arguments = if bad == "missing" {
                "xs".to_owned()
            } else {
                format!("xs, {bad}")
            };
            let source = format!(
                "fn noisy<T>(x: T) -> T effects [random]\n x\nend\n\
                 fn argument() -> Int effects [fs]\n 1\nend\n\
                 fn consume<T, effect E>(x: T) -> () effects [net]\n ()\nend\npub fn sink = consume\n\
                 fn identity<T>(x: T) -> T\n x\nend\n\
                 fn head<T>(xs: Vec<T>) -> T\n head<T>(xs)\nend\n\
                 fn discard(x: Vec<Float>, y: ()) -> () effects [stdio]\n ()\nend\n\
                 fn complete(x: Vec<Int>, y: ()) -> () effects [db]\n ()\nend\n\
                 fn keep<T, effect E>(xs: Vec<T>) -> Vec<T>\n xs\nend\npub fn kept = keep\n\
                 fn wrapper() -> ()\n let local = discard\n let next = complete\n let xs = []\n\
                 sink<Int>(begin\n let value = (begin\n {target}({arguments})\n {}\n head(xs)\nend) + {noisy}(argument())\n 0\nend)\n\
                 kept<{later}>(xs)\n let fixed: Vec<{later}> = xs\n ()\nend\n\
                 pub fn caller() -> ()\n wrapper()\nend\n",
                if valid {
                    ""
                } else if local {
                    "next(xs, ())"
                } else {
                    "complete(xs, ())"
                },
            );
            let (module, diagnostics) = analyze(&source);
            let expected_error = if bad == "(), ()" || bad == "missing" {
                "core.call_arity_mismatch"
            } else if bad.starts_with("identity") {
                "type.type_argument_count"
            } else {
                "type.mismatch"
            };
            let errors = diagnostics
                .iter()
                .filter(|d| d.id != "effect.missing_public")
                .collect::<Vec<_>>();
            let delayed_arity = matches!(bad, "(), ()" | "missing");
            assert_eq!(
                errors.len(),
                usize::from(!valid && !delayed_arity),
                "{source}\n{diagnostics:#?}"
            );
            if !valid && !delayed_arity {
                assert_eq!(errors[0].id, expected_error, "{source}\n{diagnostics:#?}");
                if bad == "1" {
                    let span = errors[0].span.as_ref().unwrap();
                    assert_eq!(&source[span.start.offset..span.end.offset], "1");
                    assert!(format!("{:?}", errors[0].details).contains("call_argument"));
                }
            }
            let effects: &[&str] = if valid {
                &["fs", "net", "random", "stdio"]
            } else {
                &["db", "fs", "random"]
            };
            super::argument_admission::assert_effects(&module, effects, &source);
            assert_eq!(
                diagnostics.len(),
                errors.len() + effects.len(),
                "{source}\n{diagnostics:#?}"
            );
            let checked = facts(&module, "wrapper");
            assert_eq!(
                checked.generic.values().any(|i| i.target_name == "consume"),
                valid,
                "{source}"
            );
            let keep = checked
                .generic
                .values()
                .find(|i| i.target_name == "keep")
                .unwrap();
            assert_eq!(
                keep.params.as_slice(),
                &[Type::vec(if valid {
                    Type::float()
                } else {
                    Type::string()
                })],
                "{source}"
            );
            if delayed_arity {
                // Preserve checked lowering's ownership of value arity errors.
                let declared = source.replace(
                    "pub fn caller() -> ()",
                    "pub fn caller() -> () effects [db, fs, random]",
                );
                let (module, diagnostics) = analyze(&declared);
                assert!(diagnostics.is_empty(), "{declared}\n{diagnostics:#?}");
                let lowered = lower_checked_surface_module(&module);
                assert_eq!(
                    lowered.diagnostics.len(),
                    1,
                    "{source}\n{:#?}",
                    lowered.diagnostics
                );
                assert_eq!(lowered.diagnostics[0].id, "core.call_arity_mismatch");
            }
            if valid {
                let declared = source.replace(
                    "pub fn caller() -> ()",
                    "pub fn caller() -> () effects [fs, net, random, stdio]",
                );
                let (module, diagnostics) = analyze(&declared);
                assert!(diagnostics.is_empty(), "{declared}\n{diagnostics:#?}");
                assert!(lower_checked_surface_module(&module).diagnostics.is_empty());
            }
        }
    }
}
