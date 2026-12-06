use super::*;

#[test]
fn paired_defer_timing_and_snapshots_survive_formatting_and_indentation_removal() {
    let main =
        include_str!("../../../../../examples/specification/run/paired-defer-timing/main.veln");
    let support = include_str!(
        "../../../../../examples/specification/run/paired-defer-timing/fixture_trace.veln"
    );
    let expected = include_str!(
        "../../../../../examples/specification/run/paired-defer-timing/case-text/stdout.txt"
    );
    let formatted = veln_syntax::format_tree(&parse(&SourceFile::new("main.veln", main)).tree);
    let flat = main
        .lines()
        .map(str::trim_start)
        .collect::<Vec<_>>()
        .join("\n")
        + "\n";
    for main in [main, formatted.as_str(), flat.as_str()] {
        let analysis = analyze_project(
            Project {
                root: std::path::PathBuf::new(),
                files: vec![
                    SourceFile::new("main.veln", main),
                    SourceFile::new("fixture_trace.veln", support),
                ],
                manifest: None,
            },
            DoctestMode::Exclude,
        );
        assert!(
            analysis.checked_diagnostics().is_empty(),
            "{:#?}",
            analysis.checked_diagnostics()
        );
        let lowered = analysis
            .lower_reachable_entry("main", FunctionKind::Function)
            .lowered;
        assert!(lowered.diagnostics.is_empty(), "{:#?}", lowered.diagnostics);
        let program = generate_classfiles_with_entry(&lowered.ir.unwrap(), "main");
        let Some(output) =
            run_jvm_program_when_java_is_available("paired-defer-formatted-trace", &program, &[])
        else {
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
fn paired_defer_argument_failure_happens_during_cleanup_and_does_not_stop_unwind() {
    for short in [false, true] {
        let failing = if short {
            "defer record(argument(64))\n"
        } else {
            "defer\n record(argument(64))\nend\n"
        };
        let remaining = if short {
            "defer stdio::println(\"remaining\")\n"
        } else {
            "defer\n stdio::println(\"remaining\")\nend\n"
        };
        let source = format!(
            "fn argument(count: Int) -> Int effects [stdio]\n stdio::println(\"argument\")\n 1 << count\nend\nfn record(value: Int) -> () effects [stdio]\n stdio::println(\"unexpected record\")\nend\npub fn main() -> () effects [stdio]\n{remaining}{failing}stdio::println(\"body\")\nend\n"
        );
        let ir = lower_deferred_cleanup_foundation_to_ir(&source);
        let program = generate_classfiles_with_entry(&ir, "main");
        let Some(output) = run_jvm_program_when_java_is_available(
            "paired-defer-late-argument-failure",
            &program,
            &[],
        ) else {
            return;
        };
        assert_eq!(output.status.code(), Some(1));
        assert_eq!(
            String::from_utf8_lossy(&output.stdout),
            "body\nargument\nremaining\n"
        );
        assert!(
            String::from_utf8_lossy(&output.stderr)
                .starts_with("invalid shift count 64 for operator `<<`")
        );
    }
}

#[test]
fn paired_defer_captures_callee_identity_without_evaluating_arguments() {
    for deferred in [
        "defer callback(argument())\n",
        "defer\n callback(argument())\nend\n",
    ] {
        let source = format!(
            "fn first(value: Int) -> () effects [stdio]\n stdio::println(\"first\")\nend\nfn second(value: Int) -> () effects [stdio]\n stdio::println(\"second\")\nend\nfn argument() -> Int effects [stdio]\n stdio::println(\"next_value\")\n 7\nend\npub fn main() -> () effects [stdio]\n let callback: fn(Int) -> () effects [stdio] = first\n{deferred}let callback: fn(Int) -> () effects [stdio] = second\ncallback(0)\nend\n"
        );
        let ir = lower_deferred_cleanup_foundation_to_ir(&source);
        let program = generate_classfiles_with_entry(&ir, "main");
        let Some(output) =
            run_jvm_program_when_java_is_available("paired-defer-callee-snapshot", &program, &[])
        else {
            return;
        };
        assert!(
            output.status.success(),
            "{}",
            String::from_utf8_lossy(&output.stderr)
        );
        assert_eq!(
            String::from_utf8_lossy(&output.stdout),
            "second\nnext_value\nfirst\n"
        );
    }
}
