//! Send one deterministic batch of compiler decisions to the independent model.
use std::io::{self, Write};
use std::process::{Command, Stdio};
use veln_sema::typing_oracle::Sample;

fn term(sample: &Sample) -> String {
    const STATE: &str = "adt(owner(demo,states),'State',[])";
    match sample {
        Sample::Int => "int".into(),
        Sample::String => "string".into(),
        Sample::Unit => "unit".into(),
        Sample::State => STATE.into(),
        Sample::Ready => format!("singleton({STATE},'Ready')"),
        Sample::Closed => format!("singleton({STATE},'Closed')"),
        Sample::Option(inner) => format!("adt(builtin,'Option',[{}])", term(inner)),
    }
}

fn assignments(out: &mut impl Write) -> io::Result<()> {
    use Sample::*;
    let mut types = vec![];
    for mut sample in [Int, String, Unit, State, Ready, Closed] {
        for _ in 0..=2 {
            types.push((sample.clone(), term(&sample)));
            sample = Option(Box::new(sample));
        }
    }
    for (actual, a) in &types {
        for (expected, b) in &types {
            let decision = if actual.assignable_to(expected) {
                "accepted"
            } else {
                "rejected"
            };
            writeln!(out, "compiler(assignable({a},{b}),{decision}).")?;
        }
    }
    Ok(())
}

fn main() -> io::Result<()> {
    let mut child = Command::new("swipl")
        .args([
            "-q",
            "--on-error=halt",
            "-f",
            "none",
            "-s",
            "docs/specification/typing/typing-executable.pl",
            "--",
            "--compare",
        ])
        .stdin(Stdio::piped())
        .spawn()?;
    let written = assignments(&mut child.stdin.take().unwrap());
    let status = child.wait()?;
    if !status.success() {
        return Err(io::Error::other(
            "Check the reported input against docs/specification/types.md. Correct the model or compiler and remove resolved entries from known-divergences.pl.",
        ));
    }
    written
}
