use super::argument_admission::assert_effects;
use super::*;

#[test]
fn joint_argument_admission_collects_calls_inside_refined_arms() {
    for callee in ["take", "renamed", "local"] {
        for (setup, scrutinee, ready, closed) in [
            ("", "state", "Ready => CALL(state)", "Closed => Ready"),
            ("", "state", "Ready => CALL(Ready)", "Closed => Ready"),
            (
                "let alias = state",
                "alias",
                "Ready => CALL(state)",
                "Closed => Ready",
            ),
            (
                "let record = {state: state}",
                "record.state",
                "Ready => CALL(record.state)",
                "Closed => Ready",
            ),
            (
                "let record = {state: state}\n let alias = record",
                "alias.state",
                "Ready => begin\n CALL(record.state)\n end",
                "Closed => Ready",
            ),
            (
                "",
                "state",
                "Closed => Ready",
                "remaining => CALL(remaining)",
            ),
        ] {
            let call = format!("{callee}<State::Ready>");
            let source = format!(
                "pub type State\n Ready\n Closed\nend\n\
                 fn take<T, effect E>(value: T) -> T effects [stdio]\n value\nend\n\
                 pub fn renamed = take\nfn wrapper(state: State) -> ()\n let local = renamed\n {setup}\n\
                 match {scrutinee}\n {}\n {}\n end\n ()\nend\n\
                 pub fn caller(state: State) -> ()\n wrapper(state)\nend\n",
                ready.replace("CALL", &call),
                closed.replace("CALL", &call)
            );
            let (module, diagnostics) = analyze(&source);
            assert_effects(&module, &["stdio"], &source);
            assert_eq!(diagnostics.len(), 1, "{source}\n{diagnostics:#?}");
            assert_eq!(diagnostics[0].id, "effect.missing_public");
            assert_eq!(facts(&module, "wrapper").generic.len(), 1);
        }
    }
}

#[test]
fn joint_argument_admission_rejects_invalid_patterns_without_needing_a_stable_place() {
    for callee in ["take", "renamed", "local"] {
        for scrutinee in ["event", "begin\n event\n end"] {
            for payload in ["\"bad\"", "1"] {
                for independent in ["", "argument()"] {
                    let source = format!(
                        "type Event\n Ready(value: Int)\n Closed\nend\n\
                         fn take<T, effect E>(value: T) -> T effects [stdio]\n value\nend\n\
                         pub fn renamed = take\nfn argument() -> () effects [fs]\n ()\nend\n\
                         fn wrapper(event: Event) -> ()\n let local = renamed\n\
                         let result = {callee}<String>(match {scrutinee}\n\
                         Ready({payload}) => begin\n {independent}\n \"ok\"\n end\n Closed => \"ok\"\n end)\n ()\nend\n\
                         pub fn caller(event: Event) -> ()\n wrapper(event)\nend\n"
                    );
                    let (module, diagnostics) = analyze(&source);
                    let accepted = payload == "1";
                    let mut effects = Vec::new();
                    if !independent.is_empty() {
                        effects.push("fs");
                    }
                    if accepted {
                        effects.push("stdio");
                    }
                    assert_effects(&module, &effects, &source);
                    assert_eq!(
                        diagnostics.len(),
                        effects.len() + usize::from(!accepted),
                        "{source}\n{diagnostics:#?}"
                    );
                    assert_eq!(
                        diagnostics
                            .iter()
                            .filter(|d| d.id == "type.mismatch")
                            .count(),
                        usize::from(!accepted)
                    );
                    assert_eq!(
                        facts(&module, "wrapper").generic.len(),
                        usize::from(accepted)
                    );
                }
            }
        }
    }
}

#[test]
fn joint_argument_admission_has_bounded_scoped_match_work() {
    let work = [32, 64, 128].map(|count| {
        let mut source = String::from(
            "pub type State\n Ready\n Closed\nend\n\
             pub type Event\n Item(value: Int)\n Empty\nend\n\
             fn take<T, effect E>(value: T) -> T effects [stdio]\n value\nend\n\
             pub fn renamed = take\nfn wrapper(state: State, event: Event) -> ()\n\
             let record = {state: state}\n let alias = record\n",
        );
        for _ in 0..count {
            source.push_str(
                "match alias.state\n Ready => begin\n renamed<State::Ready>(record.state)\n end\n Closed => Ready\n end\n\
                 renamed<String>(match event\n Item(\"bad\") => \"ok\"\n Empty => \"ok\"\n end)\n",
            );
        }
        source.push_str(" ()\nend\npub fn caller(state: State, event: Event) -> ()\n wrapper(state, event)\nend\n");
        let start = std::time::Instant::now();
        let parsed = parse(&SourceFile::new("main.veln", &source));
        assert!(parsed.diagnostics.is_empty());
        let parse_time = start.elapsed();
        let start = std::time::Instant::now();
        let module = lower_surface_ast(&parsed.tree);
        let lower_time = start.elapsed();
        crate::aggregate_type_join::reset_work();
        let start = std::time::Instant::now();
        let (diagnostics, clones) = crate::semantic_model::measure_type_clone_nodes(|| analyze_surface_module(&module));
        let analyze_time = start.elapsed();
        assert_eq!(diagnostics.len(), count + 1, "{diagnostics:#?}");
        let work = clones + crate::aggregate_type_join::take_work();
        assert_effects(&module, &["stdio"], &source);
        assert_eq!(facts(&module, "wrapper").generic.len(), count);
        eprintln!("joint scoped pairs={count}: parse={parse_time:?}, lower={lower_time:?}, analyze={analyze_time:?}, work={work}");
        work
    });
    for pair in work.windows(2) {
        assert!(pair[1] <= pair[0] * 3, "{work:?}");
    }
}

#[test]
fn joint_argument_admission_preserves_captured_field_alias_identity() {
    for expression in [
        "match holder.state\n remaining => match remaining\n Ready => renamed<State::Ready>(holder.state)\n Closed => Ready\n end\n end",
        "match holder.state\n remaining => match remaining\n Ready => renamed<State::Ready>(match remaining\n Ready => remaining\n end)\n Closed => Ready\n end\n end",
        "match holder.state\n a => match a\n b => match b\n Ready => renamed<State::Ready>(holder.state)\n Closed => Ready\n end\n end\n end",
        "match holder.state\n remaining => match holder.state\n Ready => renamed<State::Ready>(begin\n remaining\n end)\n Closed => Ready\n end\n end",
        "match holder.state\n z => match z\n a => match a\n Ready => renamed<State::Ready>(begin\n holder.state\n end)\n Closed => Ready\n end\n end\n end",
    ] {
        let source = format!(
            "pub type State\n Ready\n Closed\nend\n\
             fn take<T, effect E>(value: T) -> T effects [stdio]\n value\nend\n\
             pub fn renamed = take\nfn wrapper(state: State) -> ()\n let holder = {{state: state}}\n\
             {expression}\n ()\nend\npub fn caller(state: State) -> ()\n wrapper(state)\nend\n"
        );
        let (module, diagnostics) = analyze(&source);
        assert_effects(&module, &["stdio"], &source);
        assert_eq!(diagnostics.len(), 1, "{source}\n{diagnostics:#?}");
        assert_eq!(diagnostics[0].id, "effect.missing_public");
        assert_eq!(facts(&module, "wrapper").generic.len(), 1);
    }
}

#[test]
fn joint_argument_admission_preserves_pattern_rejection_scope_in_captures() {
    for (modifier, setup, binding, id) in [
        ("", "let x = 1", "x", "name.duplicate"),
        (" callsite", "", "callsite", "name.callsite_shadow"),
    ] {
        for independent in ["", "argument()"] {
            let source = format!(
                "pub type Event\n Ready(value: Int)\n Closed\nend\n\
                 fn take<T, effect E>(value: T) -> T effects [stdio]\n value\nend\n\
                 pub fn renamed = take\nfn argument() -> () effects [fs]\n ()\nend\n\
                 fn wrapper(event: Event) -> (){modifier}\n {setup}\n\
                 renamed<String>(match event\n Ready({binding}) => begin\n {independent}\n \"ok\"\n end\n Closed => \"ok\"\n end)\n ()\nend\n\
                 pub fn caller(event: Event) -> ()\n wrapper(event)\nend\n"
            );
            let (module, diagnostics) = analyze(&source);
            assert_effects(
                &module,
                if independent.is_empty() { &[] } else { &["fs"] },
                &source,
            );
            assert_eq!(
                diagnostics.len(),
                1 + usize::from(!independent.is_empty()),
                "{source}\n{diagnostics:#?}"
            );
            assert!(diagnostics.iter().any(|d| d.id == id), "{diagnostics:#?}");
            assert!(facts(&module, "wrapper").generic.is_empty());
        }
    }
}

#[test]
fn joint_argument_admission_does_not_confuse_pattern_admission_with_refinability() {
    for scrutinee in ["event", "begin\n event\n end"] {
        for pattern in ["Ready", "Ready(_, _)", "Ready(_, 1)"] {
            let source = format!(
                "pub type Event\n Ready(value: Int)\n Closed\nend\n\
             fn take<T, effect E>(value: T) -> T effects [stdio]\n value\nend\n\
             pub fn renamed = take\nfn wrapper(event: Event) -> ()\n\
             renamed<String>(match {scrutinee}\n {pattern} => \"ok\"\n Closed => \"ok\"\n end)\n ()\nend\n\
             pub fn caller(event: Event) -> ()\n wrapper(event)\nend\n"
            );
            let (module, diagnostics) = analyze(&source);
            assert_effects(&module, &["stdio"], &source);
            assert_eq!(diagnostics.len(), 1, "{source}\n{diagnostics:#?}");
            assert_eq!(diagnostics[0].id, "effect.missing_public");
            assert_eq!(facts(&module, "wrapper").generic.len(), 1);
        }
    }
}

#[test]
fn joint_argument_admission_keeps_outer_bindings_after_pattern_name_rejection() {
    for (argument_type, other_arm, accepted) in [("Int", "1", false), ("String", "\"ok\"", true)] {
        for call in ["renamed<TYPE>(x)", "begin\n renamed<TYPE>(x)\n end"] {
            let source = format!(
                "pub type Event\n Ready(value: Int)\n Closed\nend\n\
                 fn take<T, effect E>(value: T) -> T effects [stdio]\n value\nend\n\
                 pub fn renamed = take\nfn wrapper(event: Event) -> ()\n let x = \"outer\"\n\
                 match event\n Ready(x) => {}\n Closed => {other_arm}\n end\n ()\nend\n\
                 pub fn caller(event: Event) -> ()\n wrapper(event)\nend\n",
                call.replace("TYPE", argument_type)
            );
            let (module, diagnostics) = analyze(&source);
            assert_effects(&module, if accepted { &["stdio"] } else { &[] }, &source);
            assert_eq!(diagnostics.len(), 2, "{source}\n{diagnostics:#?}");
            assert_eq!(
                diagnostics
                    .iter()
                    .filter(|d| d.id == "name.duplicate")
                    .count(),
                1
            );
            assert_eq!(
                diagnostics
                    .iter()
                    .filter(|d| d.id == "type.mismatch")
                    .count(),
                usize::from(!accepted)
            );
            assert_eq!(
                facts(&module, "wrapper").generic.len(),
                usize::from(accepted)
            );
        }
    }
}

#[test]
fn joint_argument_admission_links_non_adt_stable_catch_all_aliases() {
    let source = "pub type State\n Ready\n Closed\nend\n\
        fn take<T, effect E>(value: T) -> T effects [stdio]\n value\nend\n\
        pub fn renamed = take\nfn wrapper(state: State) -> ()\n\
        let holder = {inner: {state: state}}\n match holder.inner\n\
        whole => match whole.state\n Ready => renamed<State::Ready>(holder.inner.state)\n Closed => Ready\n end\n end\n ()\nend\n\
        pub fn caller(state: State) -> ()\n wrapper(state)\nend\n";
    let (module, diagnostics) = analyze(source);
    assert_effects(&module, &["stdio"], source);
    assert_eq!(diagnostics.len(), 1, "{diagnostics:#?}");
    assert_eq!(diagnostics[0].id, "effect.missing_public");
    assert_eq!(facts(&module, "wrapper").generic.len(), 1);
}

#[test]
fn joint_argument_admission_does_not_invent_record_root_catch_all_field_aliases() {
    for expression in [
        "match holder\n whole => match whole.state\n Ready => renamed<State::Ready>(holder.state)\n Closed => Ready\n end\n end",
        "match holder\n whole => match whole.state\n Ready => begin\n renamed<State::Ready>(holder.state)\n end\n Closed => Ready\n end\n end",
        "renamed<State::Ready>(match holder\n whole => match whole.state\n Ready => holder.state\n Closed => Ready\n end\n end)",
    ] {
        let source = format!(
            "pub type State\n Ready\n Closed\nend\n\
             fn take<T, effect E>(value: T) -> T effects [stdio]\n value\nend\n\
             pub fn renamed = take\nfn wrapper(state: State) -> ()\n let holder = {{state: state}}\n\
             {expression}\n ()\nend\npub fn caller(state: State) -> ()\n wrapper(state)\nend\n"
        );
        let (module, diagnostics) = analyze(&source);
        assert_effects(&module, &[], &source);
        assert_eq!(diagnostics.len(), 1, "{source}\n{diagnostics:#?}");
        assert_eq!(diagnostics[0].id, "type.variant_mismatch");
        assert!(facts(&module, "wrapper").generic.is_empty());
    }
}

#[test]
fn joint_argument_admission_preserves_field_backed_kind_without_captured_ancestors() {
    let source = "pub type State\n Ready\n Closed\nend\n\
        fn take<T, effect E>(value: T) -> T effects [stdio]\n value\nend\n\
        pub fn renamed = take\nfn wrapper(state: State) -> ()\n\
        let holder = {inner: {state: state}}\n match holder.inner\n\
        whole => match whole\n other => match other.state\n Ready => renamed<State::Ready>(whole.state)\n Closed => Ready\n end\n end\n end\n ()\nend\n\
        pub fn caller(state: State) -> ()\n wrapper(state)\nend\n";
    let (module, diagnostics) = analyze(source);
    assert_effects(&module, &["stdio"], source);
    assert_eq!(diagnostics.len(), 1, "{diagnostics:#?}");
    assert_eq!(diagnostics[0].id, "effect.missing_public");
    assert_eq!(facts(&module, "wrapper").generic.len(), 1);
}
