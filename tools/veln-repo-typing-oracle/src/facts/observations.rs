use std::{
    collections::{BTreeMap, BTreeSet},
    io::{self, Write},
};
use veln_ast::{Function, HandlerDecl, ModuleValueDecl, SurfaceModule};
use veln_sema::typing_oracle::observations::{
    Body, Declaration, ExternalSignature, OwnedSource, SourceAdt, SourceObservation,
    observe_prelude_scheme,
};

use super::{
    binders, binding_declarations, declaration_owner,
    expressions::ExpressionFacts,
    external_key, module_value_key, nominal_row, params, payload_list,
    terms::{atom, atoms, list, opt, ty},
    write_function_body,
};

/// Emit one source batch in wire order.
pub(super) fn write_observations(
    out: &mut impl Write,
    module: &SurfaceModule,
    file: Option<OwnedSource<'_>>,
    observed: SourceObservation,
) -> io::Result<()> {
    write_source_adts(out, &observed.types)?;
    write_prelude_schemes(out, &observed)?;
    write_published_module_values(out, &observed)?;
    write_external_signatures(out, &module.functions, &observed.external)?;
    for (index, body) in &observed.bodies {
        write_function_body(out, &module.functions[*index], body)?;
    }
    write_module_initializers(out, &module.module_values, file, &observed)?;
    write_handler_clauses(out, &module.handlers, file, &observed)?;
    writeln!(out, "fact(end_source).")
}

fn write_source_adts(out: &mut impl Write, declarations: &[SourceAdt]) -> io::Result<()> {
    for declaration in declarations {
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
    Ok(())
}

fn function_and_clause_bodies(observed: &SourceObservation) -> impl Iterator<Item = &Body> {
    observed
        .bodies
        .iter()
        .map(|(_, body)| body)
        .chain(observed.clauses.values().map(|clause| &clause.body))
}

fn write_prelude_schemes(out: &mut impl Write, observed: &SourceObservation) -> io::Result<()> {
    let prelude = function_and_clause_bodies(observed)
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
    for value in function_and_clause_bodies(observed)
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
    functions: &[Function],
    signatures: &[ExternalSignature],
) -> io::Result<()> {
    for external in signatures {
        let f = &functions[external.index];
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

fn write_module_initializers(
    out: &mut impl Write,
    values: &[ModuleValueDecl],
    file: Option<OwnedSource<'_>>,
    observed: &SourceObservation,
) -> io::Result<()> {
    let absent = Body::default();
    for value in values {
        if file.is_none_or(|source| source == (&value.span.file, value.package_name.as_deref())) {
            let id = value.node_id.as_u32();
            if let Some(found) = observed.initializers.get(&value.node_id) {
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
                ExpressionFacts::new(&found.body).write_tree(out, id, &value.initializer)?;
            } else {
                ExpressionFacts::new(&absent).write_tree(out, id, &value.initializer)?;
            }
        }
    }
    Ok(())
}

fn write_handler_clauses(
    out: &mut impl Write,
    handlers: &[HandlerDecl],
    file: Option<OwnedSource<'_>>,
    observed: &SourceObservation,
) -> io::Result<()> {
    let absent = Body::default();
    for clause in handlers
        .iter()
        .filter(|h| file.is_none_or(|source| source == (&h.span.file, h.package_name.as_deref())))
        .flat_map(|h| &h.operation_clauses)
    {
        let id = clause.node_id.as_u32();
        if let Some(found) = observed.clauses.get(&clause.node_id) {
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
            ExpressionFacts::new(&found.body).write_tree(out, id, &clause.body)?;
        } else {
            ExpressionFacts::new(&absent).write_tree(out, id, &clause.body)?;
        }
    }
    Ok(())
}
