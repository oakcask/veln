use std::fmt::Write;
use veln_sema::typing_oracle::{Shape, observations::ObservedType};

pub fn atom(value: &str) -> String {
    let mut out = String::from("'");
    for c in value.chars() {
        match c {
            '\\' | '\'' => {
                out.push('\\');
                out.push(c);
            }
            c if c.is_control() => write!(out, "\\x{:x}\\", c as u32).unwrap(),
            c => out.push(c),
        }
    }
    out.push('\'');
    out
}
pub fn list(values: impl Iterator<Item = String>) -> String {
    format!("[{}]", values.collect::<Vec<_>>().join(","))
}
pub fn atoms(values: &[String]) -> String {
    list(values.iter().map(|x| atom(x)))
}
pub fn opt(t: Option<&ObservedType>) -> String {
    t.map_or_else(|| "none".into(), ty)
}
pub fn ty(t: &ObservedType) -> String {
    term(&t.shape())
}
pub fn nominal_owner(identity: &str) -> String {
    if identity.starts_with("internal:compiler:") {
        "builtin".into()
    } else {
        format!("resolved({})", atom(identity))
    }
}
fn term(t: &Shape<'_>) -> String {
    match t {
        Shape::Named {
            identity,
            name,
            args,
        } => {
            if args.is_empty()
                && identity == name
                && matches!(*identity, "Int" | "String" | "Bool" | "Float" | "Unit")
            {
                return identity.to_ascii_lowercase();
            }
            // Nested descriptor arguments use the registry's positional names.
            if args.is_empty()
                && identity == name
                && let Some(index) = name
                    .strip_prefix("$param")
                    .and_then(|s| s.parse::<usize>().ok())
            {
                return format!("parameter({index})");
            }
            if identity.starts_with("type-parameter:") {
                return format!("rigid({},{})", atom(identity), atom(name));
            }
            let owner = nominal_owner(identity);
            format!(
                "adt({owner},{},{})",
                atom(name),
                list(args.iter().map(term))
            )
        }
        Shape::Refined {
            base,
            variants,
            unresolved,
        } => {
            let base = term(base);
            if !unresolved.is_empty() {
                return format!(
                    "unresolved({base},{},{})",
                    atoms(variants),
                    list(unresolved.iter().map(|(n, ts, v)| format!(
                        "alternative({},{},{})",
                        atom(n),
                        list(ts.iter().map(term)),
                        atom(v)
                    )))
                );
            }
            match variants {
                [v] => format!("singleton({base},{})", atom(v)),
                vs => format!("finite_set({base},{})", atoms(vs)),
            }
        }
        Shape::Record(fields) => format!(
            "record({})",
            list(
                fields
                    .iter()
                    .map(|(n, t)| format!("{}-{}", atom(n), term(t)))
            )
        ),
        Shape::Function {
            params,
            rest,
            result,
            effects,
        } => format!(
            "fn({},{},{},effects({}))",
            list(params.iter().map(term)),
            rest.as_ref()
                .map_or_else(|| "none".to_owned(), |t| format!("some({})", term(t))),
            term(result),
            atoms(effects)
        ),
    }
}

pub fn pattern_term(pattern: &veln_ast::Pattern) -> String {
    use veln_ast::PatternKind::*;
    match &pattern.kind {
        Binding(name) => format!(
            "binding({},{})",
            atom(&pattern.node_id.display("pattern")),
            atom(name)
        ),
        Record(fields) => format!(
            "fields({})",
            list(fields.iter().map(|field| format!(
                "{}-{}",
                atom(&field.name),
                pattern_term(&field.pattern)
            )))
        ),
        Constructor { name, args, .. } => format!(
            "variant({},{})",
            atoms(name),
            list(args.iter().map(pattern_term))
        ),
        Wildcard => "wildcard".into(),
        StringLiteral(_) => "string".into(),
        IntLiteral(_) => "int".into(),
        FloatLiteral { .. } => "float".into(),
        BoolLiteral(_) => "bool".into(),
        Unit => "unit".into(),
    }
}
