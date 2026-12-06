use super::*;

#[test]
fn direct_conditional_cleanup_trace_survives_indentation_removal_and_formatting() {
    let canonical =
        include_str!("../../../../examples/specification/run/direct-conditional-bodies/main.veln");
    let support = include_str!(
        "../../../../examples/specification/run/direct-conditional-bodies/fixture_trace.veln"
    );
    let expected = include_str!(
        "../../../../examples/specification/run/direct-conditional-bodies/case-text/stdout.txt"
    );
    let flat = canonical
        .lines()
        .map(str::trim_start)
        .collect::<Vec<_>>()
        .join("\n")
        + "\n";
    let parsed = parse(&SourceFile::new("main.veln", flat.clone()));
    assert!(parsed.diagnostics.is_empty());
    let formatted = veln_syntax::format_tree(&parsed.tree);
    assert_eq!(
        formatted,
        include_str!(
            "../../../../examples/specification/fmt/direct-conditional-bodies/case-text/formatted.txt"
        )
    );
    for (shape, source) in [("flat", flat), ("formatted", formatted)] {
        let analysis = analyze_project(
            Project {
                root: std::path::PathBuf::new(),
                files: vec![
                    SourceFile::new("main.veln", source),
                    SourceFile::new("fixture_trace.veln", support),
                ],
                manifest: None,
            },
            DoctestMode::Exclude,
        );
        let diagnostics = analysis.checked_diagnostics();
        assert!(diagnostics.is_empty(), "{diagnostics:#?}");
        let lowered = analysis
            .lower_reachable_entry("main", FunctionKind::Function)
            .lowered;
        assert!(lowered.diagnostics.is_empty(), "{:#?}", lowered.diagnostics);
        let program = generate_classfiles_with_entry(&lowered.ir.expect("typed IR"), "main");
        let Some(output) = run_jvm_program_when_java_is_available(
            &format!("direct-conditional-{shape}"),
            &program,
            &[],
        ) else {
            return;
        };
        assert!(
            output.status.success(),
            "{}",
            String::from_utf8_lossy(&output.stderr)
        );
        assert_eq!(String::from_utf8_lossy(&output.stdout), expected);
    }
}

#[test]
fn direct_conditional_tail_calls_cross_only_cleanup_free_regions() {
    let ir = lower_to_ir(
        "fn countdown(remaining: Int) -> Int\nif remaining == 0\n0\nelse\nlet next = remaining - 1\ncountdown(next)\nend\nend\nfn retained(remaining: Int) -> Int\nif remaining == 0\n0\nelse\ndefer ()\nretained(remaining - 1)\nend\nend\nfn non_tail(remaining: Int) -> Int\nlet value = if remaining == 0\n0\nelse\nnon_tail(remaining - 1)\nend\nvalue + 1\nend\npub fn main() -> () effects [stdio]\nstdio::println(int_to_string(countdown(20000)))\nend\n",
    );
    for (name, expected) in [
        ("countdown", TailRecursionEligibility::Eligible),
        ("retained", TailRecursionEligibility::NonTailSelfCall),
        ("non_tail", TailRecursionEligibility::NonTailSelfCall),
    ] {
        let function = ir.functions.iter().find(|f| f.name == name).unwrap();
        assert_eq!(classify_tail_recursion(function), expected);
    }
    let program = generate_classfiles_with_entry(&ir, "main");
    let Some(output) = run_jvm_program_with_java_args_when_java_is_available(
        "direct-conditional-tail-call",
        &program,
        &["-Xss256k"],
        &[],
    ) else {
        return;
    };
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    assert_eq!(output.stdout, b"0\n");
}
