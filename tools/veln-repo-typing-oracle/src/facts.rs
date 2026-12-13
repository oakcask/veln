mod terms;
use std::{
    collections::BTreeSet,
    fs,
    io::{self, Write},
    process::Command,
};
use terms::*;
use veln_ast::{BodyLine, BodyLineKind, Expr, ExprKind};
use veln_sema::typing_oracle::observations::{
    Body, Declaration, Evidence, Payload, observe_module, observe_prelude_scheme,
};

fn form(expr: &Expr, body: &Body) -> String {
    use ExprKind::*;
    match &expr.kind {
        Missing => "missing",
        Hole { .. } => "hole",
        NamePath { segments, .. } => {
            if let [name] = segments.as_slice()
                && let Some(key) = body.local_references.get(&expr.node_id)
            {
                return format!("local({},{})", atom(key), atom(name));
            }
            return format!("name({})", atoms(segments));
        }
        StringLiteral(_) => "string",
        IntLiteral(_) => "int",
        FloatLiteral { .. } => "float",
        BoolLiteral(_) => "bool",
        Unit => "unit",
        TypeApply { type_args, .. } => return format!("apply({})", atoms(type_args)),
        Call { .. } => "call",
        Perform {
            effect, operation, ..
        } => return format!("perform({},{})", atoms(effect), atom(operation)),
        Handle { .. } => "handle",
        SchemaDecode { .. } => "decode",
        SchemaEncode { .. } => "encode",
        SchemaValidate { .. } => "validate",
        FieldAccess { field, .. } => return format!("field({})", atom(field)),
        Try { .. } => "try",
        Record(fields) => return format!("record({})", list(fields.iter().map(|f| atom(&f.name)))),
        Dict(_) => "dict",
        List(_) => "vec",
        Match { .. } => "match",
        If { .. } => "if",
        Begin { .. } => "begin",
        BranchBody { .. } => "branch",
        Prefix { op, .. } => return format!("prefix('{op:?}')"),
        Binary { op, .. } => return format!("binary('{op:?}')"),
    }
    .into()
}

// Deferred lines share the enclosing expression walk. Mark only direct
// roots here; their descendants are already connected by child IDs.
fn deferred_roots(out: &mut impl Write, body: &[BodyLine]) -> io::Result<()> {
    for line in body {
        match &line.kind {
            BodyLineKind::Let { expr, .. } | BodyLineKind::Expr { expr } => {
                writeln!(out, "fact(deferred({})).", expr.node_id.as_u32())?;
            }
            BodyLineKind::Defer { .. } => {}
        }
    }
    Ok(())
}

fn nested_lets(out: &mut impl Write, lines: &[BodyLine]) -> io::Result<()> {
    for line in lines {
        match &line.kind {
            BodyLineKind::Let {
                pattern,
                annotation,
                expr,
                ..
            } => writeln!(
                out,
                "fact(decompose({},{},{})).",
                expr.node_id.as_u32(),
                annotation.is_some(),
                pattern_term(pattern)
            )?,
            BodyLineKind::Defer { body, .. } => {
                deferred_roots(out, body)?;
                nested_lets(out, body)?;
            }
            BodyLineKind::Expr { .. } => {}
        }
    }
    Ok(())
}

fn tree(out: &mut impl Write, owner: u32, root: &Expr, b: &Body) -> io::Result<()> {
    let mut stack = vec![root];
    while let Some(e) = stack.pop() {
        let key = e.node_id;
        let id = key.as_u32();
        let start = stack.len();
        e.for_each_child(&mut |child| stack.push(child));
        let children = list(
            stack[start..]
                .iter()
                .map(|c| c.node_id.as_u32().to_string()),
        );
        stack[start..].reverse();
        let data = b.expressions.get(&key);
        let expected = opt(data.and_then(|x| x.expected.as_ref()));
        let actual = opt(data.and_then(|x| x.synthesized.as_ref()));
        let effects = b
            .effects
            .get(&key)
            .map_or_else(|| "[]".into(), |xs| atoms(xs));
        writeln!(
            out,
            "fact(node({owner},{id},{},{children},{expected},{actual},{effects})).",
            form(e, b)
        )?;
        match &e.kind {
            ExprKind::Match { arms, .. } => {
                for arm in arms {
                    writeln!(
                        out,
                        "fact(arm({id},{},{})).",
                        arm.expr.node_id.as_u32(),
                        pattern_term(&arm.pattern)
                    )?;
                }
            }
            ExprKind::Begin { body, .. } | ExprKind::BranchBody { body, .. } => {
                nested_lets(out, body)?
            }
            _ => {}
        }
        if let Some(binding) = b.local_targets.get(&key) {
            writeln!(out, "fact(local_target({id},{})).", atom(binding))?;
        }
        if let Some(helper) = b.prelude_helpers.get(&key) {
            writeln!(out, "fact(helper({id},{})).", atom(helper))?;
        }
        if let Some(declaration) = b.function_references.get(&key) {
            writeln!(out, "fact(reference({id},{})).", declaration.as_u32())?;
        }
        if let Some((arguments, callable)) = b.value_instances.get(&key) {
            writeln!(
                out,
                "fact(value_instance({id},{},{})).",
                list(arguments.iter().map(ty)),
                ty(callable)
            )?;
        }
        if let Some(d) = b.decisions.get(&key) {
            let args = list(d.arguments.iter().map(|(a, status)| {
                format!(
                    "evidence({},{})",
                    a.as_u32(),
                    match status {
                        Evidence::Accepted => "accepted",
                        Evidence::Rejected => "rejected",
                        Evidence::Recovery => "recovery",
                    }
                )
            }));
            writeln!(
                out,
                "fact(decision({id},{},{},{},{},{args})).",
                atom(&d.target),
                match d.declaration {
                    Some(Declaration::Local(key)) => format!("some({})", key.as_u32()),
                    Some(Declaration::Prelude) => "prelude".into(),
                    None => "none".into(),
                },
                d.arity_matches,
                d.admitted
            )?;
        }
        if let Some(i) = b.instances.get(&key) {
            let rows = list(
                i.rows
                    .iter()
                    .map(|(v, xs)| format!("bind({},{})", atom(v), atoms(xs))),
            );
            writeln!(
                out,
                "fact(instance({id},{},{rows},{})).",
                list(i.types.iter().map(ty)),
                ty(&i.result)
            )?;
        }
    }
    Ok(())
}
fn lines(out: &mut impl Write, owner: u32, body: &[BodyLine], b: &Body) -> io::Result<()> {
    for line in body {
        let (form, expr) = match &line.kind {
            BodyLineKind::Let {
                pattern,
                annotation,
                expr,
                ..
            } => {
                let name = match &pattern.kind {
                    veln_ast::PatternKind::Binding(_) => pattern_term(pattern),
                    _ => {
                        writeln!(
                            out,
                            "fact(decompose({},{},{})).",
                            expr.node_id.as_u32(),
                            annotation.is_some(),
                            pattern_term(pattern)
                        )?;
                        "pattern".into()
                    }
                };
                (
                    format!(
                        "let({name},{})",
                        annotation
                            .as_deref()
                            .map_or_else(|| "none".into(), |a| format!("some({})", atom(a)))
                    ),
                    expr,
                )
            }
            BodyLineKind::Expr { expr } => ("expr".into(), expr),
            BodyLineKind::Defer { body, .. } => {
                deferred_roots(out, body)?;
                lines(out, owner, body, b)?;
                continue;
            }
        };
        writeln!(out, "fact(root({owner},{form},{})).", expr.node_id.as_u32())?;
        tree(out, owner, expr, b)?;
    }
    Ok(())
}
fn module(out: &mut impl Write, path: &str, text: &str) -> io::Result<()> {
    let source = veln_source::SourceFile::new(path, text);
    let parsed = veln_syntax::parse(&source);
    writeln!(
        out,
        "fact(source({},{})).",
        atom(path),
        parsed.diagnostics.len()
    )?;
    let m = veln_ast::lower_surface_ast(&parsed.tree);
    observations(out, &m)
}

fn observations(out: &mut impl Write, m: &veln_ast::SurfaceModule) -> io::Result<()> {
    let (declarations, bodies) = observe_module(m);
    for declaration in declarations {
        let variants = list(declaration.variants.iter().map(|(name, fields)| {
            let payloads = list(fields.iter().map(|field| match field {
                Payload::Parameter(index) => format!("parameter({index})"),
                Payload::Recursive => "self_type".into(),
                Payload::Concrete(t) => ty(t),
            }));
            format!("variant({},{payloads})", atom(name))
        }));
        writeln!(
            out,
            "fact(source_adt({},{},{variants})).",
            atom(&declaration.identity),
            atoms(&declaration.parameters)
        )?;
    }
    let prelude = bodies
        .iter()
        .flat_map(|b| b.decisions.values())
        .filter(|d| d.declaration == Some(Declaration::Prelude))
        .map(|d| d.target.as_str())
        .collect::<BTreeSet<_>>();
    for symbol in prelude {
        if let Some(scheme) = observe_prelude_scheme(symbol) {
            let effect = scheme
                .effect_binder
                .map_or_else(|| "none".into(), |name| format!("some({})", atom(name)));
            writeln!(
                out,
                "fact(prelude_scheme({},{},{effect},{})).",
                atom(symbol),
                atoms(&scheme.binders),
                ty(&scheme.callable)
            )?;
        }
    }
    assert_eq!(m.functions.len(), bodies.len(), "missing body observation");
    for (f, b) in m.functions.iter().zip(bodies) {
        let id = f.node_id.as_u32();
        let params = list(f.params.iter().enumerate().map(|(i, p)| {
            format!(
                "param({},{},{},{})",
                atom(&p.node_id.display("param")),
                atom(&p.name),
                p.is_variadic,
                opt(b.parameters.get(i).and_then(Option::as_ref))
            )
        }));
        writeln!(
            out,
            "fact(signature({id},{},{params},{},{},{})).",
            atom(f.name.as_deref().unwrap_or_default()),
            opt(b.result.as_ref()),
            atoms(&b.signature_effects),
            b.failed
        )?;
        if !f.type_binders.is_empty() || f.effect_binder.is_some() {
            let names = list(f.type_binders.iter().map(|binder| atom(&binder.name)));
            let effect = f.effect_binder.as_ref().map_or_else(
                || "none".into(),
                |binder| format!("some({})", atom(&binder.name)),
            );
            writeln!(out, "fact(binders({id},{names},{effect})).")?;
        }
        if matches!(f.kind, veln_ast::FunctionKind::Function)
            && matches!(f.visibility, veln_ast::Visibility::Private)
        {
            let omitted = f
                .params
                .iter()
                .filter(|p| p.ty.is_none())
                .map(|p| atom(&p.node_id.display("param")))
                .collect::<Vec<_>>();
            let result = f.return_type.is_none();
            if result || !omitted.is_empty() {
                writeln!(
                    out,
                    "fact(omitted({id},{},{result})).",
                    list(omitted.into_iter())
                )?;
            }
        }
        lines(out, id, &f.body, &b)?;
    }
    let absent = Body::default();
    for value in &m.module_values {
        tree(out, value.node_id.as_u32(), &value.initializer, &absent)?;
    }
    for clause in m.handlers.iter().flat_map(|h| &h.operation_clauses) {
        tree(out, clause.node_id.as_u32(), &clause.body, &absent)?;
    }
    writeln!(out, "fact(end_source).")
}

fn corpus(out: &mut impl Write) -> io::Result<()> {
    let files = Command::new("git")
        .args([
            "ls-files",
            "-z",
            "--",
            "examples",
            "crates/veln-cli/tests/toolchain_cases",
            "crates/veln-stdlib/veln",
        ])
        .output()?;
    if !files.status.success() {
        return Err(io::Error::other(
            "Run from the repository root to enumerate the tracked typing corpus",
        ));
    }
    let files = String::from_utf8(files.stdout).map_err(io::Error::other)?;
    let mut count = 0;
    let mut cases = 0;
    for path in files.split('\0') {
        if path.ends_with("/case.toml") {
            cases += 1;
            writeln!(out, "fact(case({})).", atom(path))?;
        }
        if !path.ends_with(".veln") {
            continue;
        }
        count += 1;
        let bytes = fs::read(path)?;
        match std::str::from_utf8(&bytes) {
            Ok(text) => module(out, path, text)?,
            Err(_) => writeln!(out, "fact(invalid_utf8({})).", atom(path))?,
        }
    }
    if count == 0 || cases == 0 {
        return Err(io::Error::other(
            "No corpus inputs: run the oracle from the repository root",
        ));
    }
    writeln!(out, "fact(end_corpus({cases},{count})).")
}
pub fn run(mode: &str) -> io::Result<()> {
    let mut out = io::BufWriter::new(io::stdout().lock());
    if mode == "--generated" {
        let text = io::read_to_string(io::stdin())?;
        let source = veln_source::SourceFile::new("stdin.veln", &text);
        let parsed = veln_syntax::parse(&source);
        if !parsed.diagnostics.is_empty() || veln_syntax::format_tree(&parsed.tree) != text {
            return Err(io::Error::other(
                "Correct the generated program: typing comparisons require parsed, canonical source",
            ));
        }
        let module = veln_ast::lower_surface_ast(&parsed.tree);
        let rejected = veln_sema::analyze_surface_module(&module)
            .iter()
            .any(|d| d.severity == veln_diagnostics::Severity::Error);
        writeln!(out, "rejected({rejected}).")?;
        writeln!(out, "typing_facts(13).")?;
        writeln!(out, "fact(source('stdin.veln',0)).")?;
        return observations(&mut out, &module).and_then(|()| out.flush());
    }
    writeln!(out, "typing_facts(13).")?;
    match mode {
        "--corpus" => corpus(&mut out)?,
        "--facts" => module(&mut out, "stdin.veln", &io::read_to_string(io::stdin())?)?,
        _ => {
            return Err(io::Error::other(
                "Use --facts for standard input or --corpus for all tracked sources",
            ));
        }
    }
    out.flush()
}
