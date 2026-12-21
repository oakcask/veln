use super::*;
use veln_sema::typing_oracle::observations::{DeclaredNominalRow, observe_prelude_scheme};

fn params(f: &veln_ast::Function, parameters: &[Option<ObservedType>]) -> String {
    list(f.params.iter().enumerate().map(|(i, p)| {
        format!(
            "param({},{},{},{})",
            atom(&p.node_id.display("param")),
            atom(&p.name),
            p.is_variadic,
            opt(parameters.get(i).and_then(Option::as_ref))
        )
    }))
}

fn binders(out: &mut impl Write, id: u64, f: &veln_ast::Function) -> io::Result<()> {
    if !f.type_binders.is_empty() || f.effect_binder.is_some() {
        let names = list(f.type_binders.iter().map(|binder| atom(&binder.name)));
        let effect = f.effect_binder.as_ref().map_or_else(
            || "none".into(),
            |binder| format!("some({})", atom(&binder.name)),
        );
        writeln!(out, "fact(binders({id},{names},{effect})).")?;
    }
    Ok(())
}

fn declaration_owner(out: &mut impl Write, id: u64, f: &veln_ast::Function) -> io::Result<()> {
    if let (Some(package), Some(module)) = (&f.package_name, &f.module_name) {
        writeln!(
            out,
            "fact(declaration_owner({id},{},{})).",
            atom(package),
            atom(module)
        )?;
    }
    Ok(())
}

fn nominal_row(out: &mut impl Write, id: u64, row: Option<&DeclaredNominalRow>) -> io::Result<()> {
    if let Some(row) = row {
        writeln!(
            out,
            "fact(declared_nominal_row({id},{},{})).",
            atoms(&row.builtin),
            atoms(&row.nominal),
        )?;
    }
    Ok(())
}

fn binding_declarations(out: &mut impl Write, id: u32, b: &Body) -> io::Result<()> {
    for (kind, declarations) in [
        ("match_binding", &b.match_bindings),
        ("completed_local", &b.completed_locals),
    ] {
        let mut bindings = declarations.iter().collect::<Vec<_>>();
        bindings.sort_unstable_by_key(|(pattern, _)| pattern.as_u32());
        for (pattern, value) in bindings {
            writeln!(
                out,
                "fact({kind}({id},{},{})).",
                atom(&pattern.display("pattern")),
                ty(value)
            )?;
        }
    }
    Ok(())
}

pub(super) fn write_observations(
    out: &mut impl Write,
    m: &veln_ast::SurfaceModule,
    file: Option<OwnedSource<'_>>,
    observed: SourceObservation,
) -> io::Result<()> {
    write_declaration_facts(out, &observed)?;
    write_published_module_values(out, &observed)?;
    write_external_signatures(out, m, &observed)?;
    write_function_bodies(out, m, &observed)?;
    write_module_initializers(out, m, file, &observed)?;
    write_handler_clauses(out, m, file, &observed)?;
    writeln!(out, "fact(end_source).")
}

fn write_declaration_facts(out: &mut impl Write, observed: &SourceObservation) -> io::Result<()> {
    for declaration in &observed.types {
        let variants = list(declaration.variants.iter().map(|(name, fields)| {
            let payloads = payload_list(fields);
            format!("variant({},{payloads})", atom(name))
        }));
        writeln!(
            out,
            "fact(source_adt({},{},{variants})).",
            atom(&declaration.identity),
            atoms(&declaration.parameters)
        )?;
    }
    let prelude = observed
        .bodies
        .iter()
        .map(|(_, b)| b)
        .chain(observed.clauses.values().map(|clause| &clause.body))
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
    Ok(())
}

fn write_published_module_values(
    out: &mut impl Write,
    observed: &SourceObservation,
) -> io::Result<()> {
    let mut module_values = BTreeMap::new();
    for value in observed
        .bodies
        .iter()
        .map(|(_, body)| body)
        .chain(observed.clauses.values().map(|clause| &clause.body))
        .chain(
            observed
                .initializers
                .values()
                .map(|initializer| &initializer.body),
        )
        .flat_map(|body| body.module_value_reads.values())
    {
        let key = &value.identity;
        if let Some(previous) = module_values.insert(key, value)
            && ty(&previous.annotation) != ty(&value.annotation)
        {
            return Err(io::Error::other(
                "Selected module value has inconsistent published annotations",
            ));
        }
    }
    for value in module_values.into_values() {
        writeln!(
            out,
            "fact(published_module_value({},{})).",
            module_value_key(value),
            ty(&value.annotation)
        )?;
    }
    Ok(())
}

fn write_external_signatures(
    out: &mut impl Write,
    m: &veln_ast::SurfaceModule,
    observed: &SourceObservation,
) -> io::Result<()> {
    for external in &observed.external {
        let f = &m.functions[external.index];
        let id = external_key(external.index);
        writeln!(
            out,
            "fact(external_signature({id},{},{},{},{},{})).",
            atom(f.span.file.as_str()),
            atom(f.name.as_deref().unwrap_or_default()),
            params(f, &external.parameters),
            ty(&external.result),
            atoms(&external.effects),
        )?;
        nominal_row(out, id, external.declared_nominal_row.as_ref())?;
        declaration_owner(out, id, f)?;
        binders(out, id, f)?;
    }
    Ok(())
}

fn write_function_bodies(
    out: &mut impl Write,
    m: &veln_ast::SurfaceModule,
    observed: &SourceObservation,
) -> io::Result<()> {
    for (index, b) in &observed.bodies {
        let f = &m.functions[*index];
        let id = f.node_id.as_u32();
        writeln!(
            out,
            "fact(signature({id},{},{},{},{},{})).",
            atom(f.name.as_deref().unwrap_or_default()),
            params(f, &b.parameters),
            opt(b.result.as_ref()),
            atoms(&b.signature_effects),
            b.failed
        )?;
        nominal_row(out, id.into(), b.declared_nominal_row.as_ref())?;
        declaration_owner(out, id.into(), f)?;
        binders(out, id.into(), f)?;
        write_omitted_slots(out, f, id)?;
        binding_declarations(out, id, b)?;
        lines(out, id, &f.body, b, &IntegerRefusals::new(b))?;
    }
    Ok(())
}

fn write_omitted_slots(out: &mut impl Write, f: &veln_ast::Function, id: u32) -> io::Result<()> {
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
    Ok(())
}

fn write_module_initializers(
    out: &mut impl Write,
    m: &veln_ast::SurfaceModule,
    file: Option<OwnedSource<'_>>,
    observed: &SourceObservation,
) -> io::Result<()> {
    for value in &m.module_values {
        if file.is_none_or(|source| source == (&value.span.file, value.package_name.as_deref())) {
            let id = value.node_id.as_u32();
            let found = observed.initializers.get(&value.node_id);
            if let Some(found) = found {
                writeln!(
                    out,
                    "fact(module_initializer({id},{},{})).",
                    ty(&found.result),
                    found.body.failed
                )?;
                writeln!(
                    out,
                    "fact(root({id},expr,{})).",
                    value.initializer.node_id.as_u32()
                )?;
            }
            write_expression_tree(out, id, &value.initializer, found.map(|found| &found.body))?;
        }
    }
    Ok(())
}

fn write_handler_clauses(
    out: &mut impl Write,
    m: &veln_ast::SurfaceModule,
    file: Option<OwnedSource<'_>>,
    observed: &SourceObservation,
) -> io::Result<()> {
    for clause in m
        .handlers
        .iter()
        .filter(|h| file.is_none_or(|source| source == (&h.span.file, h.package_name.as_deref())))
        .flat_map(|h| &h.operation_clauses)
    {
        let id = clause.node_id.as_u32();
        let found = observed.clauses.get(&clause.node_id);
        if let Some(found) = found {
            let params = list(found.parameters().map(|(key, name, ty)| {
                format!("param({},{},false,{})", atom(key), atom(name), opt(ty))
            }));
            writeln!(
                out,
                "fact(handler_clause({id},{},{},{params},{},{})).",
                atom(&found.effect),
                atom(&found.operation),
                ty(&found.result),
                found.body.failed
            )?;
            binding_declarations(out, id, &found.body)?;
            writeln!(
                out,
                "fact(root({id},expr,{})).",
                clause.body.node_id.as_u32()
            )?;
        }
        write_expression_tree(out, id, &clause.body, found.map(|found| &found.body))?;
    }
    Ok(())
}

fn write_expression_tree(
    out: &mut impl Write,
    owner: u32,
    root: &Expr,
    observed: Option<&Body>,
) -> io::Result<()> {
    let absent = Body::default();
    let body = observed.unwrap_or(&absent);
    tree(out, owner, root, body, &IntegerRefusals::new(body))
}
