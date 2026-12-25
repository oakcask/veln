use super::*;
use crate::tests::support::assert_source_cases;

#[test]
fn http2_join_adapter_preserves_selected_spawn_effects_across_private_calls() {
    const GENERIC_JOB: &str =
        "fn empty<T>() -> Option<T> effects [stdio]\n stdio::println(\"job\")\n None\nend\n";
    const PICK_JOB: &str = "fn pick(received: Option<fn() -> Int effects [stdio]>, fallback: fn() -> Int effects [stdio]) -> fn() -> Int effects [stdio] effects [time]\n time::monotonic_ms()\n match received\n Some(job) => job\n None => fallback\n end\nend\n";
    const RECEIVER: &str =
        ", rx: Receiver<fn() -> Int effects [stdio]>, fallback: fn() -> Int effects [stdio]";
    let mut cases = Vec::new();
    for (case, setup, inputs, forwarded, spawn, declared, missing, evaluation_effects) in [
        (
            "received job",
            "",
            RECEIVER,
            ", rx, fallback",
            "let launched: Task<Int> = task::spawn(match channel::recv(rx)\n Some(job) => job\n None => fallback\nend)",
            "net::IO, concurrency",
            "stdio",
            &[][..],
        ),
        (
            "generic job selected by a local Task annotation",
            GENERIC_JOB,
            "",
            "",
            "let launched: Task<Option<Int>> = task::spawn(empty)",
            "stdio, concurrency",
            "std::net::IO",
            &[],
        ),
        (
            "generic job selected by explicit spawn arguments",
            GENERIC_JOB,
            "",
            "",
            "let launched = task::spawn<Option<Int>>(empty)",
            "stdio, concurrency",
            "std::net::IO",
            &[],
        ),
        (
            "job-producing call evaluates independently of the job",
            PICK_JOB,
            RECEIVER,
            ", rx, fallback",
            "let launched: Task<Int> = task::spawn(pick(channel::recv(rx), fallback))",
            "net::IO, concurrency, stdio",
            "time",
            &["time"],
        ),
    ] {
        let params = format!("{PARAMS}{inputs}");
        let call = adapter_call(&format!("worker, begin\n {spawn}\n stream\nend, listener"));
        let body = format!("\n let joined = {call}\n joined\nend\n");
        let complete_effects = ["net::IO", "concurrency", "stdio"]
            .into_iter()
            .chain(evaluation_effects.iter().copied())
            .collect::<Vec<_>>()
            .join(", ");
        for (path, public) in [("public direct", true), ("private wrapper", false)] {
            for (effects, required) in
                [(declared, Some(missing)), (complete_effects.as_str(), None)]
            {
                let program = if public {
                    format!("{setup}pub fn direct({params}) -> {RESULT} effects [{effects}]{body}")
                } else {
                    format!(
                        "{setup}fn direct({params}) -> {RESULT}{body}\n\
                         pub fn wrapper({params}) -> {RESULT} effects [{effects}]\n direct(worker, stream, listener{forwarded})\nend\n"
                    )
                };
                cases.push((
                    format!("{case}: {path}"),
                    program,
                    (required, evaluation_effects),
                ));
            }
        }
    }
    let cases = cases
        .iter()
        .map(|(name, source, expected)| (name.as_str(), source.as_str(), *expected))
        .collect::<Vec<_>>();
    assert_source_cases(&cases, assert_selected_spawn_effects);
}

fn assert_selected_spawn_effects(
    source: &str,
    (missing, evaluation_effects): (Option<&str>, &[&str]),
) {
    let module = adapter_caller(veln_stdlib::PACKAGE_NAME, source);
    if let Some(missing) = missing {
        let lowered = lower_checked_surface_module(&module);
        assert!(lowered.core.is_none(), "expected absent `{missing}`");
        assert!(
            matches!(lowered.diagnostics.as_slice(), [d]
                if d.id == "effect.missing_public" && d.message.contains(&format!("`{missing}`"))),
            "expected only missing `{missing}`, got {:#?}",
            lowered.diagnostics,
        );
    } else {
        let effects = ["stdio"]
            .into_iter()
            .chain(evaluation_effects.iter().copied())
            .collect::<Vec<_>>();
        assert_adapter_core("complete effect row", &module, &effects);
    }
}
