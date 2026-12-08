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

// Local-completion retries see a concrete result *shape* from the independent
// unresolved call. Reusing that evidence must not accept it or retain the
// sibling's tentative Vec<Int> completion after the enclosing call is rejected.
#[test]
fn generic_local_scheme_aliases_mixed_completion_retains_acceptance_and_rollback() {
    for choose in ["first", "pick"] {
        for inner in ["unresolved", "call"] {
            let source = format!(
                "{IDENTITY}fn empty<T>() -> Vec<T>\n []\nend\nfn first<T>(left: T, right: T) -> T\n left\nend\nfn unresolved<T>(callback: fn(T) -> T, n: Int) -> Vec<Int> effects [stdio]\n []\nend\nfn argument() -> Int effects [time]\n 42\nend\nfn step<T, U>(value: {{items: Vec<T>, marker: Vec<U>}}, hint: U) -> Vec<T>\n value.items\nend\nfn hint() -> Result<Int, String>\n Ok(1)\nend\nfn wrapper() -> Result<(), String>\n let id = identity\n let pick = first\n let call = unresolved\n let pending = []\n let rejected = step({{items: {choose}(begin\n let _ = pending\n {inner}(id, argument())\n end, begin\n let fixed: Vec<Int> = pending\n [42]\n end), marker: empty()}}, hint()?)\n let after: Vec<String> = pending\n let n = id(42)\n let s = id(\"ok\")\n Ok(())\nend\npub fn entry() -> Result<(), String> effects [time]\n wrapper()\nend\n"
            );
            let (module, diagnostics) = analyze(&source);
            assert_eq!(diagnostics.len(), 1, "{source}\n{diagnostics:#?}");
            assert_eq!(diagnostics[0].id, "type.generic_ambiguity");
            assert_eq!(
                TypeEnvironment::from_module(&module)
                    .function("wrapper")
                    .unwrap()
                    .effects,
                ["time"],
                "{source}"
            );
            let checked = facts(&module, "wrapper");
            assert!(checked.generic_values.is_empty(), "{source}");
            assert!(
                checked.generic.values().all(|instance| {
                    !["unresolved", "first", "step"].contains(&instance.target_name.as_str())
                }),
                "{source}"
            );
            for ty in [Type::int(), Type::string()] {
                assert!(
                    checked.generic.values().any(|instance| {
                        instance.target_name == "identity"
                            && instance.params == [ty.clone()]
                            && instance.result == ty
                    }),
                    "{source}"
                );
            }
        }
    }
}

// A fixed sibling parameter completes an alias group before the nested call
// selects its callback. Reusing read-only shape evidence must not replace the
// completing query's writes, including across the enclosing step's retries.
#[test]
fn generic_local_scheme_aliases_nested_capture_completion_still_journals_writes() {
    for callee in ["resolve", "call"] {
        let source = format!(
            "{IDENTITY}fn resolve<T>(callback: fn(T) -> T, values: Vec<T>, n: Int) -> Vec<Int> effects [stdio]\n []\nend\nfn argument() -> Int effects [time]\n 42\nend\nfn choose<T>(fixed: Vec<String>, value: T) -> T\n value\nend\nfn empty<T>() -> Vec<T>\n []\nend\nfn step<T, U>(value: {{items: Vec<T>, marker: Vec<U>}}, hint: U) -> Vec<T>\n value.items\nend\nfn hint() -> Result<Int, String>\n Ok(1)\nend\nfn wrapper() -> Result<(), String>\n let id = identity\n let call = resolve\n let pending = []\n let alias = pending\n let result = step({{items: choose(alias, begin\n begin\n {callee}(id, pending, argument())\n end\n end), marker: empty()}}, hint()?)\n let after: Vec<String> = pending\n Ok(())\nend\npub fn entry() -> Result<(), String> effects [time, stdio]\n wrapper()\nend\n"
        );
        let (module, diagnostics) = analyze(&source);
        assert!(diagnostics.is_empty(), "{source}\n{diagnostics:#?}");
        assert_eq!(wrapper_effects(&module), ["stdio", "time"], "{source}");
        let checked = facts(&module, "wrapper");
        let instance = checked
            .generic
            .values()
            .find(|i| i.target_name == "resolve")
            .unwrap();
        assert_eq!(instance.params[1], Type::vec(Type::string()));
        assert_eq!(instance.result, Type::vec(Type::int()));
        let callback = checked.generic_values.values().next().unwrap();
        assert_eq!(callback.target_name, "identity");
        assert_eq!(callback.ty.render(), "fn(String) -> String");
    }
}

// Completing the captured Vec<U> does NOT determine the callback's separate T.
// Its fixed result shape must remain unaccepted across retries. The rejected
// enclosing call must roll back completion of the whole alias group, while an
// independent argument's effects survive and the rejected callee's do not.
#[test]
fn generic_local_scheme_aliases_nested_capture_rejection_preserves_alias_group_and_effects() {
    for callee in ["unresolved", "call"] {
        let source = format!(
            "{IDENTITY}fn unresolved<T, U>(callback: fn(T) -> T, values: Vec<U>, n: Int) -> Vec<Int> effects [stdio]\n []\nend\nfn argument() -> Int effects [time]\n 42\nend\nfn first<T>(left: T, right: T) -> T effects [process]\n left\nend\nfn wrapper() -> ()\n let id = identity\n let call = unresolved\n let pending = []\n let alias = pending\n let rejected = first(begin\n begin\n {callee}(id, pending, argument())\n end\n end, begin\n let fixed: Vec<Int> = alias\n [42]\n end)\n let after: Vec<String> = alias\n let recovered = id(pending)\n let n = id(42)\n let s = id(\"ok\")\n ()\nend\npub fn entry() -> () effects [time]\n wrapper()\nend\n"
        );
        let (module, diagnostics) = analyze(&source);
        assert_eq!(diagnostics.len(), 1, "{source}\n{diagnostics:#?}");
        assert_eq!(diagnostics[0].id, "type.generic_ambiguity");
        assert_eq!(wrapper_effects(&module), ["time"], "{source}");
        let checked = facts(&module, "wrapper");
        assert!(checked.generic_values.is_empty());
        assert_eq!(checked.generic.len(), 3);
        for ty in [Type::vec(Type::string()), Type::int(), Type::string()] {
            assert!(
                checked
                    .generic
                    .values()
                    .any(|instance| instance.target_name == "identity"
                        && instance.params == [ty.clone()]
                        && instance.result == ty),
                "{source}"
            );
        }
    }
}
