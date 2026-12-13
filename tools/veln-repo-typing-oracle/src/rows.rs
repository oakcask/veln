use std::io::{self, Write};
use veln_sema::typing_oracle::{Row, Universe};

fn term(Row(bits): Row) -> String {
    let labels = match bits & 3 {
        0 => "",
        1 => "ref(owner(left,io),'Log')",
        2 => "ref(owner(right,io),'Log')",
        _ => "ref(owner(left,io),'Log'),ref(owner(right,io),'Log')",
    };
    let tail = match bits >> 2 {
        0 => "",
        1 => "effect_var(ref(owner(demo,calls),caller),'E')",
        2 => "effect_var(ref(owner(demo,calls),apply),'E')",
        _ => panic!("unexpected row tails"),
    };
    format!("row([{labels}],[{tail}])")
}

fn call_result(result: Option<(Row, Row)>) -> String {
    result.map_or_else(
        || "rejected".into(),
        |(s, r)| format!("checked({}, {})", term(s), term(r)),
    )
}

pub(super) fn write_rows(out: &mut impl Write, u: &Universe) -> io::Result<()> {
    let rows = (0..12).map(Row);
    let caller = (0..8).map(Row);
    for a in rows.clone() {
        let x = term(a);
        for b in rows.clone() {
            let d = if a.included_in(b) {
                "accepted"
            } else {
                "rejected"
            };
            writeln!(out, "compiler(includes_row({x},{}),{d}).", term(b))?;
        }
        for b in caller.clone() {
            writeln!(
                out,
                "compiler(substitute_row({x},{}),{}).",
                term(b),
                term(a.substitute(b))
            )?;
        }
    }
    for a in caller.clone() {
        for b in caller.clone() {
            writeln!(
                out,
                "compiler(compose({},{}),{}).",
                term(a),
                term(b),
                term(a.compose(b))
            )?;
        }
    }
    for p in (0..4).map(Row) {
        writeln!(
            out,
            "compiler(result_only({}),{}).",
            term(p),
            call_result(u.solve_row(p, None))
        )?;
        for a in caller.clone() {
            for b in caller.clone() {
                for upper in caller.clone() {
                    let decision = call_result(u.solve_row(p, Some((a, b, upper))));
                    writeln!(
                        out,
                        "compiler(solve_row({},{},{},{}),{decision}).",
                        term(p),
                        term(a),
                        term(b),
                        term(upper)
                    )?;
                }
            }
        }
    }
    Ok(())
}
