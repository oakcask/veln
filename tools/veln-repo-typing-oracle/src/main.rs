//! Send one deterministic batch of compiler decisions to the independent model.
use std::io::{self, Write};
use std::process::{Command, Stdio};
use veln_sema::typing_oracle::{Sample, Universe};

mod facts;
mod rows;

fn term(sample: &Sample) -> String {
    const STATE: &str = "adt(owner(demo,states),'State',[])";
    match sample {
        Sample::Int => "int".into(),
        Sample::String => "string".into(),
        Sample::Unit => "unit".into(),
        Sample::State => STATE.into(),
        Sample::Ready => format!("singleton({STATE},'Ready')"),
        Sample::Closed => format!("singleton({STATE},'Closed')"),
        Sample::Signal(variants) => {
            let base = "adt(owner(demo,states),'Signal',[])";
            match variants {
                [] => base.into(),
                [v] => format!("singleton({base},'{v}')"),
                vs => format!("finite_set({base},['{}'])", vs.join("','")),
            }
        }
        Sample::Source(name, arg) => format!("adt(owner(demo,states),'{name}',[{}])", term(arg)),
        Sample::Function(inputs, rest, result) => {
            let params = inputs.iter().map(term).collect::<Vec<_>>().join(",");
            let rest = rest
                .as_ref()
                .map_or_else(|| "none".to_owned(), |t| format!("some({})", term(t)));
            format!("fn([{params}],{rest},{},row([],[]))", term(result))
        }
        Sample::Option(inner) => format!("adt(builtin,'Option',[{}])", term(inner)),
    }
}

fn assignments(out: &mut impl Write) -> io::Result<()> {
    use Sample::*;
    let mut types = vec![];
    for mut sample in [Int, String, Unit, State, Ready, Closed] {
        for _ in 0..=2 {
            types.push(sample.clone());
            sample = Option(Box::new(sample));
        }
    }
    types.extend([
        Signal(&[]),
        Signal(&["Amber"]),
        Signal(&["Green"]),
        Signal(&["Red"]),
        Signal(&["Amber", "Green"]),
        Signal(&["Amber", "Red"]),
        Signal(&["Green", "Red"]),
    ]);
    let sources = ["Producer", "Consumer", "Fixed", "Ignored", "Twice"];
    for name in sources {
        types.extend([State, Ready, Closed].map(|arg| Source(name, Box::new(arg))));
    }
    for result in [State, Ready, Closed].map(Box::new) {
        types.push(Function(vec![], None, result.clone()));
        for input in [State, Ready, Closed] {
            types.push(Function(vec![input.clone()], None, result.clone()));
            types.push(Function(vec![], Some(Box::new(input)), result.clone()));
        }
    }
    let universe = Universe::new(&types);
    for name in sources {
        writeln!(
            out,
            "compiler(variance('{name}'),{}).",
            universe.variance(name)
        )?;
    }
    let terms: Vec<_> = types.iter().map(term).collect();
    for (i, a) in terms.iter().enumerate() {
        for (j, b) in terms.iter().enumerate() {
            let identity = if universe.exact(i, j) {
                "accepted"
            } else {
                "rejected"
            };
            writeln!(out, "compiler(exact({a},{b}),{identity}).")?;
            let decision = if universe.assignable(i, j) {
                "accepted"
            } else {
                "rejected"
            };
            writeln!(out, "compiler(assignable({a},{b}),{decision}).")?;
            for (op, result) in ["join", "meet"].into_iter().zip(universe.bounds(i, j)) {
                let value = result.map_or_else(|| "none".into(), |k| format!("some({})", terms[k]));
                writeln!(out, "compiler({op}({a},{b}),{value}).")?;
            }
        }
    }
    rows::write_rows(out, &universe)
}

fn main() -> io::Result<()> {
    let args = std::env::args().skip(1).collect::<Vec<_>>();
    match args.as_slice() {
        [mode, root, files @ ..] if mode == "--project-facts" && !files.is_empty() => {
            return facts::project(root, files);
        }
        [mode] => return facts::run(mode),
        [] => {}
        _ => {
            return Err(io::Error::other(
                "Use --project-facts ROOT SOURCE [SOURCE ...] for files in a resolved project",
            ));
        }
    }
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
            "Check the reported input against docs/specification/types.md and effects.md. Correct the model or compiler and remove resolved entries from known-divergences.pl.",
        ));
    }
    written
}
