use super::*;

const NOISY: &str = "fn noisy<T>(value: T) -> T effects [stdio]\n value\nend\n";

// Compare the checked instance and private effect inference across the same
// state transition: one argument completes a lexical monotype for its sibling,
// then the unannotated result supplies a subsequent generic call.
#[test]
fn generic_local_scheme_aliases_share_current_call_completion() {
    assert_current_call_completion(true);
}

#[test]
fn generic_local_scheme_aliases_save_current_call_completed_result() {
    assert_current_call_completion(false);
}

fn assert_current_call_completion(effect_on_choose: bool) {
    for (pick, call) in [("choose", "noisy"), ("pick", "call")] {
        for (alias, argument) in [("", "xs"), ("let ys = xs\n", "ys")] {
            let effects = if effect_on_choose {
                " effects [stdio]"
            } else {
                ""
            };
            let next = if effect_on_choose {
                String::new()
            } else {
                format!("let output = {call}(result)\n")
            };
            let source = format!(
                "{NOISY}fn choose<T>(fixed: Vec<Int>, value: T) -> T{effects}\n value\nend\nfn wrapper() -> ()\n let pick = choose\n let call = noisy\n let xs = []\n {alias} let result = {pick}(xs, {argument})\n {next} ()\nend\npub fn entry() -> ()\n wrapper()\nend\n"
            );
            let (module, diagnostics) = analyze(&source);
            // Check the independently accepted body instance even if effect
            // inference incorrectly omits the public-boundary diagnostic.
            let checked = facts(&module, "wrapper");
            assert_eq!(checked.generic.len(), if effect_on_choose { 1 } else { 2 });
            for instance in checked.generic.values() {
                assert!(instance.target_name == "choose" || instance.target_name == "noisy");
                assert_eq!(instance.result, Type::vec(Type::int()), "{source}");
                assert!(
                    instance
                        .params
                        .iter()
                        .all(|ty| ty == &Type::vec(Type::int()))
                );
            }
            assert_eq!(diagnostics.len(), 1, "{source}\n{diagnostics:#?}");
            assert_eq!(diagnostics[0].id, "effect.missing_public");
            assert_eq!(
                TypeEnvironment::from_module(&module)
                    .function("wrapper")
                    .unwrap()
                    .effects,
                ["stdio"],
                "{source}"
            );
            let (_, diagnostics) = analyze(&source.replace(
                "pub fn entry() -> ()",
                "pub fn entry() -> () effects [stdio]",
            ));
            assert!(diagnostics.is_empty(), "{source}\n{diagnostics:#?}");
        }
    }
}

#[test]
fn generic_local_scheme_aliases_reject_current_call_completion_transactionally() {
    for callee in ["choose", "pick"] {
        let source = format!(
            "{NOISY}fn choose<T>(fixed: Vec<Int>, value: T, flag: Bool) -> T effects [time]\n value\nend\nfn argument() -> Int effects [process]\n 42\nend\nfn wrapper() -> ()\n let pick = choose\n let call = noisy\n let xs = []\n let ys = xs\n let bad = {callee}(xs, ys, argument())\n let fixed: Vec<String> = ys\n let result = call(xs)\n ()\nend\npub fn entry() -> () effects [stdio, process]\n wrapper()\nend\n"
        );
        let (module, diagnostics) = analyze(&source);
        assert_eq!(diagnostics.len(), 1, "{source}\n{diagnostics:#?}");
        assert_eq!(diagnostics[0].id, "type.mismatch");
        assert_eq!(
            TypeEnvironment::from_module(&module)
                .function("wrapper")
                .unwrap()
                .effects,
            ["process", "stdio"],
            "{source}"
        );
        let checked = facts(&module, "wrapper");
        assert_eq!(checked.generic.len(), 1, "{source}");
        let instance = checked.generic.values().next().unwrap();
        assert_eq!(instance.target_name, "noisy");
        assert_eq!(instance.params, [Type::vec(Type::string())]);
        assert_eq!(instance.result, Type::vec(Type::string()));
    }
}
