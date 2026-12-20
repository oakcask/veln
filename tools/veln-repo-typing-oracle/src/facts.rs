mod terms;
use std::{
    collections::{BTreeMap, BTreeSet, HashMap},
    fs,
    io::{self, BufRead, Write},
    path::{Path, PathBuf},
    process::Command,
    thread,
};
use terms::*;
use veln_ast::{BodyLine, BodyLineKind, Expr, ExprKind, Pattern, PatternKind};
use veln_project::Project;
use veln_repo_toolchain_case::{CaseManifest, fixture_effect_sources};
use veln_sema::typing_oracle::observations::{
    Body, Declaration, DeclaredNominalRow, EffectSignatureGap, Evidence, HandlerEntryObservation,
    HandlerSelectionFailure, ModuleValueRead, ObservedType, OwnedSource, Payload, SchemaCallable,
    SchemaDirection, SchemaShape, SchemeAliasSource, SourceObservation, observe_prelude_scheme,
    observe_project_sources, observe_source,
};

fn signature_gap(gap: &EffectSignatureGap) -> &'static str {
    match gap {
        EffectSignatureGap::Quarantined => "quarantined",
        EffectSignatureGap::IncompleteType => "incomplete_type",
    }
}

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
        Handle { entries, .. } => return format!("handle({})", entries.len()),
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
            } => {
                let initializer = expr.node_id.as_u32();
                writeln!(
                    out,
                    "fact(decompose({initializer},{},{})).",
                    annotation.is_some(),
                    pattern_term(pattern)
                )?;
                if let Some(text) = annotation {
                    writeln!(
                        out,
                        "fact(written_local_annotation({initializer},{})).",
                        atom(text)
                    )?;
                }
            }
            BodyLineKind::Defer { body, .. } => {
                deferred_roots(out, body)?;
                nested_lets(out, body)?;
            }
            BodyLineKind::Expr { .. } => {}
        }
    }
    Ok(())
}

// Dependency declarations live outside the wire range of every AST node.
fn external_key(index: usize) -> u64 {
    u64::from(u32::MAX) + 1 + index as u64
}

fn declaration_key(declaration: Declaration) -> Option<u64> {
    match declaration {
        Declaration::Source(id) => Some(id.as_u32().into()),
        Declaration::External(index) => Some(external_key(index)),
        Declaration::Prelude | Declaration::Runtime => None,
    }
}

fn module_value_key(value: &ModuleValueRead) -> String {
    let (package, module, name) = &value.identity;
    format!(
        "ref(owner({},{}),{})",
        atom(package.as_deref().unwrap_or_default()),
        atom(module.as_deref().unwrap_or_default()),
        atom(name),
    )
}

enum PatternStep<'a> {
    Field(&'a str),
    Payload(usize),
}

fn selected_patterns<'a>(
    out: &mut impl Write,
    matched: u32,
    arm: u32,
    pattern: &'a Pattern,
    path: &mut Vec<PatternStep<'a>>,
    body: &Body,
) -> io::Result<()> {
    if let Some(selected) = body.selected_patterns.get(&pattern.node_id) {
        writeln!(
            out,
            "fact(selected_pattern({matched},{arm},{},{},{})).",
            list(path.iter().map(|step| match step {
                PatternStep::Field(name) => format!("field({})", atom(name)),
                PatternStep::Payload(index) => format!("payload({index})"),
            })),
            atom(&selected.identity),
            atom(&selected.variant)
        )?;
    }
    match &pattern.kind {
        PatternKind::Record(fields) => {
            for field in fields {
                path.push(PatternStep::Field(&field.name));
                selected_patterns(out, matched, arm, &field.pattern, path, body)?;
                path.pop();
            }
        }
        PatternKind::Constructor { args, .. } => {
            for (index, arg) in args.iter().enumerate() {
                path.push(PatternStep::Payload(index));
                selected_patterns(out, matched, arm, arg, path, body)?;
                path.pop();
            }
        }
        _ => {}
    }
    Ok(())
}

// Group final diagnostics once per body. Offsets narrow the lookup; exact
// span equality also distinguishes files and generated origins.
struct IntegerRefusals<'a> {
    by_offsets: HashMap<(&'static str, usize, usize), Vec<&'a veln_source::SourceSpan>>,
}

impl<'a> IntegerRefusals<'a> {
    fn new(body: &'a Body) -> Self {
        let mut by_offsets = HashMap::<_, Vec<_>>::new();
        for (tag, span) in &body.refused_integer_operands {
            by_offsets
                .entry((*tag, span.start.offset, span.end.offset))
                .or_default()
                .push(span);
        }
        Self { by_offsets }
    }

    fn contains(&self, tag: &'static str, span: &veln_source::SourceSpan) -> bool {
        self.by_offsets
            .get(&(tag, span.start.offset, span.end.offset))
            .is_some_and(|candidates| candidates.contains(&span))
    }

    fn write(&self, out: &mut impl Write, expr: &Expr) -> io::Result<()> {
        use veln_ast::BinaryOp;
        // Lexical magnitudes are inputs; prefix and binary shapes are separate
        // nodes. Do not serialize the compiler's evaluated constant.
        if let ExprKind::IntLiteral(text) = &expr.kind
            && let Ok(integer) = veln_literals::parse_integer_literal(text)
        {
            writeln!(
                out,
                "fact(operator_integer_token({},{})).",
                expr.node_id.as_u32(),
                integer.value
            )?;
        }
        if let ExprKind::Binary { op, right, .. } = &expr.kind {
            let id = right.node_id.as_u32();
            match op {
                BinaryOp::Divide if self.contains("type.division_by_zero", &right.span) => {
                    writeln!(out, "fact(refused_divisor({id},'Divide')).")?;
                }
                BinaryOp::Remainder if self.contains("type.remainder_by_zero", &right.span) => {
                    writeln!(out, "fact(refused_divisor({id},'Remainder')).")?;
                }
                BinaryOp::ShiftLeft | BinaryOp::ShiftRight | BinaryOp::ShiftRightLogical
                    if self.contains("type.invalid_shift_count", &right.span) =>
                {
                    writeln!(
                        out,
                        "fact(refused_literal_operand({id},shift_out_of_range))."
                    )?;
                }
                _ => {}
            }
        }
        Ok(())
    }
}

fn tree(
    out: &mut impl Write,
    owner: u32,
    root: &Expr,
    b: &Body,
    refusals: &IntegerRefusals<'_>,
) -> io::Result<()> {
    let mut stack = vec![(root, false)];
    while let Some((e, piped)) = stack.pop() {
        let key = e.node_id;
        let id = key.as_u32();
        let start = stack.len();
        let injected = match &e.kind {
            ExprKind::Binary {
                op: veln_ast::BinaryOp::PipeGreater,
                right,
                ..
            } if matches!(&right.kind,
                ExprKind::Call { callee, .. } if matches!(callee.kind, ExprKind::NamePath { .. })) =>
            {
                Some(right.node_id)
            }
            _ => None,
        };
        e.for_each_child(&mut |child| stack.push((child, injected == Some(child.node_id))));
        let children = list(
            stack[start..]
                .iter()
                .map(|(c, _)| c.node_id.as_u32().to_string()),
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
        if let Some(annotation) = b.resolved_local_annotations.get(&key) {
            writeln!(
                out,
                "fact(resolved_local_annotation({id},{})).",
                ty(annotation)
            )?;
        }
        refusals.write(out, e)?;
        if b.refused_operator_operands.contains(&id) {
            writeln!(out, "fact(refused_operator_operand({id})).")?;
        }
        if b.refused_pipeline_targets.contains(&id) {
            writeln!(out, "fact(refused_pipeline_target({id})).")?;
        }
        if let Some(blocked) = b.blocked_selections.get(&id) {
            for (namespace, reason) in blocked {
                writeln!(out, "fact(blocked_selection({id},{namespace},{reason})).")?;
            }
        }
        match &e.kind {
            ExprKind::Match { arms, .. } => {
                for arm in arms {
                    let arm_id = arm.expr.node_id.as_u32();
                    writeln!(
                        out,
                        "fact(arm({id},{arm_id},{})).",
                        pattern_term(&arm.pattern)
                    )?;
                    if !b.selected_patterns.is_empty() {
                        selected_patterns(out, id, arm_id, &arm.pattern, &mut Vec::new(), b)?;
                    }
                }
            }
            ExprKind::Handle { entries, .. } => {
                for (index, entry) in entries.iter().enumerate() {
                    let Some(observation) = b.handler_entries.get(&(key, index)) else {
                        continue;
                    };
                    let selected = match observation {
                        HandlerEntryObservation::Selected(selected) => selected,
                        HandlerEntryObservation::UnavailableSignature(gap) => {
                            let reason = signature_gap(gap);
                            writeln!(out, "fact(handler_signature_gap({id},{index},{reason})).")?;
                            continue;
                        }
                        HandlerEntryObservation::Unselected(failure) => {
                            let reason = match failure {
                                HandlerSelectionFailure::Unresolved => "unresolved",
                                HandlerSelectionFailure::PrivateCompanionTarget => {
                                    "private_companion_target"
                                }
                                HandlerSelectionFailure::QuarantinedImportTarget => {
                                    "quarantined_import"
                                }
                            };
                            writeln!(
                                out,
                                "fact(handler_selection_failure({id},{index},{reason}))."
                            )?;
                            continue;
                        }
                    };
                    writeln!(
                        out,
                        "fact(handler_entry({id},{index},{},{},{},{},{},{})).",
                        atom(&selected.target),
                        atom(&selected.effect),
                        list(selected.parameters.iter().map(ty)),
                        atoms(&selected.retained),
                        list(
                            entry
                                .args
                                .iter()
                                .map(|arg| arg.node_id.as_u32().to_string())
                        ),
                        selected.admitted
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
        for (fact, alias) in [
            ("selected_scheme_alias", b.scheme_alias_targets.get(&key)),
            (
                "scheme_alias_initializer",
                b.scheme_alias_initializers.get(&key),
            ),
        ] {
            if let Some(alias) = alias
                && let Some(declaration) = declaration_key(alias.declaration)
            {
                let (kind, source) = match &alias.source {
                    SchemeAliasSource::Local(binding) => ("local", binding),
                    SchemeAliasSource::Public(name) => ("public_alias", name),
                };
                writeln!(
                    out,
                    "fact({fact}({id},{declaration},{kind}({}))).",
                    atom(source)
                )?;
            }
        }
        if let Some(types) = b.resolved_type_arguments.get(&key) {
            writeln!(
                out,
                "fact(resolved_type_arguments({id},{})).",
                list(types.iter().map(ty))
            )?;
        }
        if let Some(helper) = b.prelude_helpers.get(&key) {
            writeln!(out, "fact(helper({id},{})).", atom(helper))?;
        }
        if let Some(key) = b
            .function_references
            .get(&key)
            .and_then(|d| declaration_key(*d))
        {
            writeln!(out, "fact(reference({id},{key})).")?;
        }
        if let Some(value) = b.module_value_reads.get(&key) {
            writeln!(
                out,
                "fact(module_value_reference({id},{})).",
                module_value_key(value)
            )?;
        }
        if let Some((arguments, callable)) = b.value_instances.get(&key) {
            writeln!(
                out,
                "fact(value_instance({id},{},{})).",
                list(arguments.iter().map(ty)),
                ty(callable)
            )?;
        }
        if let Some(constructor) = b.constructors.get(&key) {
            let owner = nominal_owner(&constructor.identity);
            writeln!(
                out,
                "fact(selected_constructor({id},{owner},{},{})).",
                atom(&constructor.type_name),
                atom(&constructor.variant)
            )?;
            if let Some(payloads) = &constructor.runtime_payloads {
                writeln!(
                    out,
                    "fact(runtime_constructor({id},{})).",
                    list(payloads.iter().map(ty))
                )?;
            }
            if let Some(template) = &constructor.runtime_template {
                writeln!(
                    out,
                    "fact(runtime_constructor_template({id},{},{})).",
                    template.arity,
                    payload_list(&template.payloads)
                )?;
            }
            if let Some(terminal) = &constructor.alias_terminal {
                writeln!(
                    out,
                    "fact(selected_constructor_alias({id},{})).",
                    atom(terminal)
                )?;
            }
            if let Some(payloads) = &constructor.exposed_payloads {
                writeln!(
                    out,
                    "fact(exposed_constructor_payloads({id},{})).",
                    list(payloads.iter().map(ty))
                )?;
            }
            if constructor.projected {
                writeln!(
                    out,
                    "fact(projected_constructor({id},{})).",
                    constructor.committed
                )?;
            }
        }
        if let Some(callable) = b.schema_callables.get(&key) {
            match callable {
                SchemaCallable::Codec {
                    identity,
                    direction,
                    binary,
                    record,
                } => {
                    let format = if *binary { "binary" } else { "neutral" };
                    let direction = match direction {
                        SchemaDirection::Decode => "decode",
                        SchemaDirection::DecodeStep => "step",
                        SchemaDirection::Encode => "encode",
                    };
                    writeln!(
                        out,
                        "fact(schema_callable({id},{},{direction},{format},{})).",
                        atom(identity),
                        ty(record)
                    )?;
                }
                SchemaCallable::RefinementValidator {
                    identity,
                    erased,
                    refined,
                } => writeln!(
                    out,
                    "fact(schema_callable({id},{},validate,neutral,refined_validate({},{}))).",
                    atom(identity),
                    ty(erased),
                    ty(refined)
                )?,
            }
        }
        if let Some(reason) = b.schema_selection_failures.get(&id) {
            writeln!(out, "fact(schema_selection_failure({id},{reason})).")?;
        }
        if let Some(operation) = b.schema_operations.get(&key) {
            let shape = match &operation.shape {
                SchemaShape::BinaryDecode(record) => format!("binary_decode({})", ty(record)),
                SchemaShape::BinaryEncode(record) => format!("binary_encode({})", ty(record)),
                SchemaShape::NeutralEncode(record) => format!("neutral_encode({})", ty(record)),
                SchemaShape::Validate { erased, refined } => {
                    format!("refined_validate({},{})", ty(erased), ty(refined))
                }
            };
            writeln!(
                out,
                "fact(schema_operation({id},{},{shape},{})).",
                atom(&operation.identity),
                operation.admitted
            )?;
        }
        if let Some(operation) = b.performed.get(&key) {
            writeln!(
                out,
                "fact(performed({id},{},{},{},{},{})).",
                atom(&operation.effect),
                atom(&operation.name),
                list(operation.parameters.iter().map(ty)),
                ty(&operation.result),
                operation.admitted,
            )?;
        } else if let Some(gap) = b.operation_signature_gaps.get(&key) {
            let reason = signature_gap(gap);
            writeln!(out, "fact(operation_signature_gap({id},{reason})).")?;
        } else if matches!(&e.kind, ExprKind::Perform { .. })
            && let Some(reason) = b.operation_selection_failures.get(&id)
        {
            writeln!(out, "fact(operation_selection_failure({id},{reason})).")?;
        }
        if let Some(d) = b.decisions.get(&key) {
            if let Some(alias) = &d.fixed_alias
                && let Some(declaration) = d.declaration.and_then(declaration_key)
                && let ExprKind::Call { callee, .. } = &e.kind
            {
                writeln!(
                    out,
                    "fact(selected_fixed_alias({},{declaration},{})).",
                    callee.node_id.as_u32(),
                    atom(alias)
                )?;
            }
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
            let decision = if piped {
                "pipeline_decision"
            } else {
                "decision"
            };
            writeln!(
                out,
                "fact({decision}({id},{},{},{},{},{args})).",
                atom(&d.target),
                match d.declaration {
                    Some(Declaration::Prelude) => "prelude".into(),
                    Some(Declaration::Runtime) => "runtime".into(),
                    Some(origin) =>
                        format!("some({})", declaration_key(origin).expect("source key")),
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
fn lines(
    out: &mut impl Write,
    owner: u32,
    body: &[BodyLine],
    b: &Body,
    refusals: &IntegerRefusals<'_>,
) -> io::Result<()> {
    for line in body {
        let (form, expr) = match &line.kind {
            BodyLineKind::Let {
                pattern,
                annotation,
                expr,
                ..
            } => {
                let name = match &pattern.kind {
                    veln_ast::PatternKind::Binding(_) => {
                        if let Some(declaration) = b
                            .scheme_alias_bindings
                            .get(&pattern.node_id)
                            .and_then(|declaration| declaration_key(*declaration))
                        {
                            writeln!(
                                out,
                                "fact(scheme_alias_binding({owner},{},{declaration})).",
                                atom(&pattern.node_id.display("pattern"))
                            )?;
                        }
                        pattern_term(pattern)
                    }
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
                lines(out, owner, body, b, refusals)?;
                continue;
            }
        };
        writeln!(out, "fact(root({owner},{form},{})).", expr.node_id.as_u32())?;
        tree(out, owner, expr, b, refusals)?;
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
    let module = veln_ast::lower_surface_ast(&parsed.tree);
    write_observations(out, &module, None, observe_source(&module))
}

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

fn payload_list(fields: &[Payload]) -> String {
    list(fields.iter().map(|field| match field {
        Payload::Parameter(index) => format!("parameter({index})"),
        Payload::Recursive => "self_type".into(),
        Payload::Concrete(t) => ty(t),
    }))
}

fn write_observations(
    out: &mut impl Write,
    m: &veln_ast::SurfaceModule,
    file: Option<OwnedSource<'_>>,
    observed: SourceObservation,
) -> io::Result<()> {
    let declarations = observed.types;
    let bodies = observed.bodies;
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
    let prelude = bodies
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
    let mut module_values = BTreeMap::new();
    for value in bodies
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
    for external in observed.external {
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
    for (index, b) in bodies {
        let f = &m.functions[index];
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
        binding_declarations(out, id, &b)?;
        lines(out, id, &f.body, &b, &IntegerRefusals::new(&b))?;
    }
    let absent = Body::default();
    for value in &m.module_values {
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
                tree(
                    out,
                    id,
                    &value.initializer,
                    &found.body,
                    &IntegerRefusals::new(&found.body),
                )?;
            } else {
                tree(
                    out,
                    id,
                    &value.initializer,
                    &absent,
                    &IntegerRefusals::new(&absent),
                )?;
            }
        }
    }
    for clause in m
        .handlers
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
            tree(
                out,
                id,
                &clause.body,
                &found.body,
                &IntegerRefusals::new(&found.body),
            )?;
        } else {
            tree(
                out,
                id,
                &clause.body,
                &absent,
                &IntegerRefusals::new(&absent),
            )?;
        }
    }
    writeln!(out, "fact(end_source).")
}

// These cases invoke `check .` or `run main .`; each fixture's own files
// share one implicit project. Do not group unrelated examples or fixtures
// whose manifest selects a file, nested project or other workspace root.
// Keep an explicit allowlist: probe a candidate against the unchanged corpus
// before replacing its standalone observations.
const CORPUS_PROJECTS: &[&str] = &[
    "crates/veln-stdlib/veln/",
    "examples/specification/check/generic-cross-module-explicit-arity-human/",
    "examples/specification/check/generic-cross-module-explicit-arity-json/",
    "examples/specification/check/generic-cross-module-explicit-calls/",
    "examples/specification/check/generic-cross-module-explicit-calls-human/",
    "examples/specification/check/generic-cross-module-explicit-calls-json/",
    "examples/specification/run/generic-cross-module-explicit-calls/",
    "examples/specification/check/generic-joint-public-admission-boundaries-human/",
    "examples/specification/check/generic-joint-public-admission-recovery-human/",
    "examples/specification/check/generic-joint-public-admission-recovery-json/",
    "examples/specification/check/generic-joint-public-call-admission-human/",
    "examples/specification/check/generic-joint-public-callable-result-cycles-human/",
    "examples/specification/check/generic-joint-public-callable-result-cycles-json/",
    "examples/specification/check/generic-joint-public-conflicting-release-human/",
    "examples/specification/check/generic-joint-public-conflicting-release-json/",
    "examples/specification/check/generic-joint-public-constant-comparison-controls/",
    "examples/specification/check/generic-joint-public-constant-comparison-orbits-human/",
    "examples/specification/check/generic-joint-public-constant-comparison-orbits-json/",
    "examples/specification/check/generic-joint-public-effect-annotation-errors-human/",
    "examples/specification/check/generic-joint-public-effect-annotation-errors-json/",
    "examples/specification/check/generic-joint-public-explicit-effect-arguments/",
    "examples/specification/check/generic-joint-public-explicit-effect-arguments-human/",
    "examples/specification/check/generic-joint-public-explicit-effect-arguments-json/",
    "examples/specification/check/generic-joint-public-factory-orbits-human/",
    "examples/specification/check/generic-joint-public-factory-orbits-json/",
    "examples/specification/check/generic-joint-public-function-selection-human/",
    "examples/specification/check/generic-joint-public-mixed-rejection-orbits-human/",
    "examples/specification/check/generic-joint-public-mixed-rejection-orbits-json/",
    "examples/specification/check/generic-joint-public-nominal-annotations-human/",
    "examples/specification/check/generic-joint-public-nominal-annotations-json/",
    "examples/specification/check/generic-joint-public-ordinary-shape-orbits-human/",
    "examples/specification/check/generic-joint-public-ordinary-shape-orbits-json/",
    "examples/specification/check/generic-joint-public-prelude-admission-human/",
    "examples/specification/check/generic-joint-public-stable-shared-rows/",
    "examples/specification/run/generic-joint-public-admission-recovery/",
    "examples/specification/run/generic-joint-public-nested-callable-annotations/",
    "examples/specification/run/generic-joint-public-stable-shared-rows/",
];

// These JSON checks select the root directory. Reproduce that command only
// if the loader selects exactly the same files as the tracked case batches.
const CORPUS_DIRECTORY_CHECKS: &[&str] = &[
    "examples/specification/check/generic-joint-public-admission-boundaries-json/",
    "examples/specification/check/generic-joint-public-call-admission-json/",
    "examples/specification/check/generic-joint-public-function-selection-json/",
    "examples/specification/check/generic-joint-public-nominal-private-results/",
    "examples/specification/check/generic-joint-public-prelude-admission-json/",
];

// Each listed example or case selects its own package root. Dependencies resolve
// declarations from their manifests, but tracked vendor sources remain
// separate standalone inputs; they are not root package source batches.
const CORPUS_MANIFEST_PROJECTS: &[&str] = &[
    "examples/distributed_kvs/veln/",
    "examples/order_desk/backend/",
    "examples/specification/check/generic-cross-package-explicit-calls-human/",
    "examples/specification/check/generic-cross-package-explicit-calls-json/",
    "examples/specification/check/generic-cross-package-source-identity-effect-declared/",
    "examples/specification/check/generic-cross-package-source-identity-effect-missing/",
    "examples/specification/check/generic-cross-package-source-identity-types/",
    "examples/specification/check/generic-explicit-joint-calls/",
    "examples/specification/check/generic-joint-local-explicit-aliases/",
    "examples/specification/check/generic-joint-public-alias-package-publication/",
    "examples/specification/check/generic-joint-public-explicit-aliases/",
    "examples/specification/check/generic-joint-public-omitted-effects-human/",
    "examples/specification/check/generic-joint-public-omitted-effects-json/",
    "examples/specification/check/generic-public-alias-package-publication/",
    "examples/specification/check/generic-public-scheme-aliases/",
    "examples/specification/check/module-value-exact-import-owner-collision-human/",
    "examples/specification/check/module-value-exact-import-owner-collision-json/",
    "examples/specification/check/numeric-syntax-source-identity-owners-forward-json/",
    "examples/specification/check/numeric-syntax-source-identity-owners-reverse-json/",
    "examples/specification/run/generic-cross-package-explicit-calls/",
    "examples/specification/run/generic-cross-package-inferred-calls/",
    "examples/specification/run/generic-explicit-joint-calls/",
    "examples/specification/run/generic-joint-local-explicit-aliases/",
    "examples/specification/run/generic-joint-public-explicit-aliases/",
    "examples/specification/run/generic-pending-local-completion/",
    "examples/specification/run/generic-public-scheme-aliases/",
];

const COMPANION_SCHEMA_PROJECT: &str =
    "examples/specification/check/companion-private-schema-access/";

// Explicit checks inside a package load dependency declarations through its
// manifest. Tracked vendor files are not counted as files of that invocation.
const CORPUS_EXPLICIT_PACKAGE_PROJECTS: &[&str] = &[
    "examples/specification/check/dependency-source-adt-variance/",
    "examples/specification/check/dependency-source-adt-variance-diagnostics/",
    "examples/specification/check/explicit-import-alias-canonical-standard/",
    "examples/specification/check/explicit-import-alias-carriers/",
    "examples/specification/check/explicit-import-alias-casing-human/",
    "examples/specification/check/explicit-import-alias-casing-json/",
    "examples/specification/check/explicit-import-alias-combined-order-human/",
    "examples/specification/check/explicit-import-alias-combined-order-json/",
    "examples/specification/check/explicit-import-alias-distinct-origins/",
    "examples/specification/check/explicit-import-alias-duplicate-human/",
    "examples/specification/check/explicit-import-alias-duplicate-json/",
    "examples/specification/check/explicit-import-alias-exact-path-constructor-pattern/",
    "examples/specification/check/explicit-import-alias-independent-carrier-failures-human/",
    "examples/specification/check/explicit-import-alias-independent-carrier-failures-json/",
    "examples/specification/check/explicit-import-alias-local-std-origin/",
    "examples/specification/check/explicit-import-alias-package/",
    "examples/specification/check/explicit-import-alias-package-boundaries/",
    "examples/specification/check/explicit-import-alias-target-casing-human/",
    "examples/specification/check/explicit-import-alias-target-casing-json/",
];

// These cases select specific tracked files. Read their case commands so
// an extra source next to the entry cannot participate in name selection.
const CORPUS_EXPLICIT_PROJECTS: &[&str] = &[
    COMPANION_SCHEMA_PROJECT,
    "examples/specification/check/adt-variant-refinement-generic-alias-boundaries/",
    "examples/specification/check/channel-first-stream-routing-effects/",
    "examples/specification/check/channel-first-stream-routing-four-route-effects/",
    "examples/specification/check/channel-first-stream-routing-three-route-effects/",
    "examples/specification/check/companion-private-schema-boundaries/",
    "examples/specification/check/filesystem-io-append-file-missing-syncer/",
    "examples/specification/check/filesystem-io-atomic-state-nominal-boundary/",
    "examples/specification/check/filesystem-io-capability-boundaries/",
    "examples/specification/check/filesystem-io-filesystem-boundaries/",
    "examples/specification/check/filesystem-io-missing-capabilities/",
    "examples/specification/check/filesystem-io-opaque-identities/",
    "examples/specification/check/filesystem-io-private-adapters/",
    "examples/specification/check/filesystem-io-static-api/",
    "examples/specification/check/filesystem-io-update-file-missing-writer-at/",
    "examples/specification/check/filesystem-io-write-file-missing-truncater/",
    "examples/specification/check/http2-adapter-core-write-boundary-effects/",
    "examples/specification/check/http2-client-service-effect-row/",
    "examples/specification/check/http2-connection-application-boundary-effects/",
    "examples/specification/check/http2-connection-transport-handler-effects/",
    "examples/specification/check/http2-core-header-list-validation/",
    "examples/specification/check/http2-service-effect-row/",
    "examples/specification/check/http2-service-task-effect-row/",
    "examples/specification/check/http2-service-task-handler-boundary/",
    "examples/specification/check/http2-service-transport-effect-replacement/",
    "examples/specification/check/identifier-casing-qualified-use-paths-human/",
    "examples/specification/check/identifier-casing-qualified-use-paths-json/",
    "examples/specification/check/implicit-prelude-qualified-imports/",
    "examples/specification/check/local-source-imports/",
    "examples/specification/check/module-imports/",
    "examples/specification/check/schema-decode-expression-diagnostics/",
    "examples/specification/check/schema-encode-expression-diagnostics/",
    "examples/specification/check/schema-runtime-validation-targets-human/",
    "examples/specification/check/schema-runtime-validation-targets-json/",
    "examples/specification/check/socket-stream-adapter-accept-loop-effects/",
    "examples/specification/check/socket-stream-adapter-cancel-owner-lifecycle-effects/",
    "examples/specification/check/socket-stream-adapter-cancellable-deadline-lifecycle-effects/",
    "examples/specification/check/socket-stream-adapter-cancellable-lifecycle-effects/",
    "examples/specification/check/socket-stream-adapter-cancellable-write-drain-effects/",
    "examples/specification/check/socket-stream-adapter-clean-shutdown-effects/",
    "examples/specification/check/socket-stream-adapter-deadline-lifecycle-effects/",
    "examples/specification/check/socket-stream-adapter-owned-lifecycle-effects/",
    "examples/specification/check/socket-stream-adapter-production-cancel-pending-after-failure-effects/",
    "examples/specification/check/socket-stream-adapter-production-cancellable-deadline-lifecycle-effects/",
    "examples/specification/check/socket-stream-adapter-production-concurrent-task-drain-effects/",
    "examples/specification/check/socket-stream-adapter-production-multi-chunk-routing-effects/",
    "examples/specification/check/socket-stream-adapter-production-owner-drain-effects/",
    "examples/specification/check/socket-stream-adapter-routing-helper-effects/",
    "examples/specification/check/socket-stream-adapter-write-chunks-ordering-effects/",
    "examples/specification/check/transport-wall-clock-type-resolution/",
    "examples/specification/run/direct-conditional-bodies/",
    "examples/specification/run/filesystem-host-positional-write/",
    "examples/specification/run/filesystem-host-read-file/",
    "examples/specification/run/filesystem-host-truncate/",
    "examples/specification/run/hpack-fixture-codec-boundary/",
    "examples/specification/run/hpack-fixture-codec-human/",
    "examples/specification/run/hpack-fixture-codec-json/",
    "examples/specification/run/hpack-fixture-dynamic-index-human/",
    "examples/specification/run/hpack-fixture-dynamic-index-json/",
    "examples/specification/run/hpack-fixture-dynamic-name-continuation-json/",
    "examples/specification/run/hpack-static-codec-boundary/",
    "examples/specification/run/hpack-static-index-unsupported-human/",
    "examples/specification/run/hpack-static-index-unsupported-json/",
    "examples/specification/run/http2-protocol-core-outbound-hpack-table-size-update-json/",
    "examples/specification/run/numeric-constants/",
    "examples/specification/run/observability-buffered-json-lines-host-boundary/",
    "examples/specification/run/observability-event-callsite/",
    "examples/specification/run/observability-json-lines-encoder/",
    "examples/specification/run/observability-json-lines-host-boundary/",
    "examples/specification/run/observability-log-severities/",
    "examples/specification/run/observability-metric-recording/",
    "examples/specification/run/observability-noop-handler/",
    "examples/specification/run/observability-span-runtime-failure-human/",
    "examples/specification/run/observability-span-runtime-failure-json/",
    "examples/specification/run/observability-traced-channel-context/",
    "examples/specification/run/observability-traced-task-context/",
    "examples/specification/run/paired-defer-timing/",
    "examples/specification/run/standard-library-network-system-handler/",
    "examples/specification/run/unit-conditionals/",
    "examples/specification/test/multiple-handler-child-cancellation-restoration/",
    "examples/specification/test/multiple-handler-cleanup-failure-precedence/",
    "examples/specification/test/multiple-handler-context-failure-restoration/",
];

// A single-file command still loads declarations from its imported package.
// Do not give it a neighboring file, a fixture or a different command root.
fn single_main_project(case: &str, root: &str, check: bool) -> io::Result<Option<Project>> {
    let case = Path::new(case);
    let root = Path::new(root);
    let manifest = CaseManifest::parse_for_source_selection(case, &fs::read_to_string(case)?)
        .map_err(io::Error::other)?;
    if !selects_only_main(&manifest, root)
        || (check && !manifest.checks_only_explicit_input("main.veln"))
    {
        return Ok(None);
    }
    let project = Project::discover(root, &[PathBuf::from("main.veln")])?;
    Ok((project.files.len() == 1).then_some(project))
}

fn selects_only_main(manifest: &CaseManifest, root: &Path) -> bool {
    manifest.command_root(root) == root
        && manifest.selected_source_inputs(root, root) == [PathBuf::from("main.veln")]
}

fn directory_check_project(case: &str, root: &str, files: &[&str]) -> io::Result<Project> {
    let case = Path::new(case);
    let root = Path::new(root);
    let manifest = CaseManifest::parse_for_source_selection(case, &fs::read_to_string(case)?)
        .map_err(io::Error::other)?;
    if manifest.command_root(root) != root || !manifest.checks_only_explicit_input(".") {
        return Err(io::Error::other(format!(
            "{}: expected a same-root `check .`; update the corpus route to match the command before sharing declaration observations",
            case.display()
        )));
    }
    let project = Project::discover(root, &[PathBuf::from(".")])?;
    if project.manifest.is_some()
        || !project
            .files
            .iter()
            .map(|f| f.path().as_str())
            .eq(files.iter().copied())
    {
        return Err(io::Error::other(format!(
            "{}: the loader did not select exactly the tracked inputs as an implicit project; reconcile the sources or update the corpus route to avoid sharing unrelated declarations",
            case.display()
        )));
    }
    Ok(project)
}

fn explicit_corpus_project(
    repository: &Path,
    case: &str,
    root: &str,
    files: &[&str],
    uses_effect_fixture: bool,
) -> io::Result<Project> {
    let case = Path::new(case);
    let root = Path::new(root);
    let manifest = CaseManifest::parse_for_source_selection(case, &fs::read_to_string(case)?)
        .map_err(io::Error::other)?;
    let mut inputs = manifest.selected_source_inputs(root, root);
    inputs.sort();
    inputs.dedup();
    let mut support = Vec::new();
    if uses_effect_fixture {
        support.extend(fixture_effect_sources(root).filter(|(name, _)| {
            inputs
                .binary_search_by(|path| path.as_path().cmp(Path::new(name)))
                .is_ok()
        }));
    }
    let mut tracked: Vec<_> = files.iter().map(PathBuf::from).collect();
    let mut expected = tracked.clone();
    expected.extend(support.iter().map(|(name, _)| PathBuf::from(name)));
    expected.sort();
    if manifest.command_root(root) != root
        || inputs.is_empty()
        || inputs != expected
        || (uses_effect_fixture && support.is_empty())
    {
        return Err(io::Error::other(format!(
            "{}: explicit case inputs no longer match the expected source batch and fixture support; review corpus grouping",
            case.display()
        )));
    }
    if support.is_empty() {
        return Project::discover(root, &inputs);
    }
    // The temporary case project supplies each extra input under its local
    // name. Reproduce only that source input here, without executing the case
    // or adding the shared source to the counted batches.
    tracked.sort();
    let mut project = Project::discover(root, &tracked)?;
    for (name, path) in support {
        project.files.push(veln_source::SourceFile::new(
            name,
            fs::read_to_string(repository.join(path))?,
        ));
    }
    project.files.sort_by(|a, b| a.path().cmp(b.path()));
    Ok(project)
}

// The check command selects the companion. Project discovery adds its target;
// it must not fall back to loading the whole case directory.
fn companion_schema_project(
    repository: &Path,
    case: &str,
    root: &str,
    files: &[&str],
) -> io::Result<Project> {
    let project = explicit_corpus_project(repository, case, root, &["math.test.veln"], false)?;
    if files != ["math.test.veln", "math.veln"]
        || !project
            .files
            .iter()
            .map(|file| file.path().as_str())
            .eq(files.iter().copied())
    {
        return Err(io::Error::other(format!(
            "{case}: companion and discovered target no longer match the expected source batch; review corpus grouping"
        )));
    }
    Ok(project)
}

fn effect_fixture_project(path: &str) -> Option<&str> {
    let prefix = path.strip_suffix("fixture_effects.veln")?;
    if prefix == "examples/specification/test/injected-effect-worker-isolation/" {
        return Some(prefix);
    }
    let case = prefix
        .strip_prefix("examples/specification/run/")?
        .strip_suffix('/')?;
    // The harness prepares support for a fixture at the case root. The
    // manifest still has to select exactly the tracked and shared inputs.
    (!case.is_empty() && !case.contains('/')).then_some(prefix)
}

fn corpus_project<'a>(path: &'a str, fixtures: &BTreeSet<&'a str>) -> Option<(&'a str, &'a str)> {
    let (parent, relative) = path.rsplit_once('/')?;
    let prefix = &path[..parent.len() + 1];
    if fixtures.contains(prefix) {
        return Some((prefix, relative));
    }
    CORPUS_PROJECTS
        .iter()
        .chain(CORPUS_EXPLICIT_PROJECTS)
        .chain(CORPUS_DIRECTORY_CHECKS)
        .find_map(|&prefix| path.strip_prefix(prefix).map(|relative| (prefix, relative)))
        .or_else(|| {
            CORPUS_MANIFEST_PROJECTS
                .iter()
                .chain(CORPUS_EXPLICIT_PACKAGE_PROJECTS)
                .find_map(|&prefix| {
                    let relative = path.strip_prefix(prefix)?;
                    (!relative.starts_with("vendor/")).then_some((prefix, relative))
                })
        })
}

// Saved references requests use the package at the case root. Nested and
// dependency packages are not source inputs of that root.
const SCHEMA_REFERENCE_WORKSPACES: &[&str] = &[
    "examples/specification/lsp/references-dependency-schema-alias/",
    "examples/specification/mcp/references-dependency-schema-alias/",
    "examples/specification/mcp/references-dependency-schema-operation-boundaries/",
];

fn workspace_batches<'a>(
    repository: &Path,
    tracked: &BTreeSet<&'a str>,
) -> io::Result<BTreeMap<&'a str, Vec<u8>>> {
    let mut batches = BTreeMap::new();
    for &prefix in SCHEMA_REFERENCE_WORKSPACES {
        let root = repository.join(prefix);
        let project = Project::discover(&root, &[])?;
        if project.manifest.is_none() || project.files.is_empty() {
            return Err(io::Error::other(format!(
                "{prefix}: expected a nonempty workspace package"
            )));
        }
        let mut paths = BTreeMap::new();
        for file in &project.files {
            let name = file.path().as_str();
            let full_path = format!("{prefix}{name}");
            let path = tracked.get(full_path.as_str()).ok_or_else(|| {
                io::Error::other(format!(
                    "{full_path}: workspace source is not tracked in the corpus"
                ))
            })?;
            // The package loader leaves these sources out of semantic analysis.
            // Retain their standalone recovery observations in the corpus.
            if veln_syntax::parse(file)
                .diagnostics
                .iter()
                .all(|d| d.allows_semantic_analysis())
            {
                paths.insert(name, *path);
            }
        }
        let files: Vec<_> = paths.keys().copied().collect();
        visit_project_sources(
            &project,
            &files,
            |module, source, diagnostic_count, observed| {
                let path = paths[source.0.as_str()];
                let mut batch = Vec::new();
                write_observed_source(
                    &mut batch,
                    path,
                    module,
                    source,
                    diagnostic_count,
                    observed,
                )?;
                batches.insert(path, batch);
                Ok(())
            },
        )?;
    }
    Ok(batches)
}

// Each command has an independent declaration environment. Observe eligible
// inputs on at most four workers; the writer still emits batches in Git order.
fn single_file_batches<'a>(
    paths: impl Iterator<Item = &'a str>,
    case_paths: &BTreeMap<&str, &str>,
    fixtures: &BTreeSet<&'a str>,
) -> io::Result<BTreeMap<&'a str, Vec<u8>>> {
    let mut projects = Vec::new();
    for path in paths {
        let Some(prefix) = path.strip_suffix("main.veln").filter(|p| p.ends_with('/')) else {
            continue;
        };
        let check = prefix.starts_with("examples/specification/check/");
        if (!check && !prefix.starts_with("examples/specification/run/"))
            || corpus_project(path, fixtures).is_some()
        {
            continue;
        }
        let Some(case) = case_paths.get(prefix) else {
            continue;
        };
        let bytes = fs::read(path)?;
        let Ok(text) = std::str::from_utf8(&bytes) else {
            continue;
        };
        let source = veln_source::SourceFile::new(path, text);
        let parsed = veln_syntax::parse(&source);
        if parsed
            .diagnostics
            .iter()
            .any(|d| !d.allows_semantic_analysis())
        {
            continue;
        }
        let module = veln_ast::lower_surface_ast(&parsed.tree);
        if module.uses.iter().any(|import| {
            !import.recovered
                && import.package.as_deref() == Some("std")
                && (check || import.name.split("::").next() == Some("http2"))
        }) && let Some(project) = single_main_project(case, prefix.trim_end_matches('/'), check)?
        {
            projects.push((path, prefix, project));
        }
    }
    let workers = thread::available_parallelism().map_or(1, |count| count.get().min(4));
    let chunk_size = projects.len().div_ceil(workers).max(1);
    thread::scope(|scope| {
        let workers: Vec<_> = projects
            .chunks(chunk_size)
            .map(|chunk| {
                scope.spawn(move || {
                    chunk
                        .iter()
                        .map(|(path, prefix, project)| {
                            let mut batch = Vec::new();
                            write_project_sources(
                                &mut batch,
                                project,
                                &["main.veln"],
                                prefix,
                                None,
                            )?;
                            Ok((*path, batch))
                        })
                        .collect::<io::Result<Vec<_>>>()
                })
            })
            .collect();
        let mut batches = BTreeMap::new();
        for worker in workers {
            batches.extend(worker.join().map_err(|_| {
                io::Error::other("A single-file typing observation worker stopped")
            })??);
        }
        Ok(batches)
    })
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
    let fixtures: BTreeSet<_> = files
        .split('\0')
        .filter_map(effect_fixture_project)
        .collect();
    let mut projects: BTreeMap<&str, Vec<&str>> = BTreeMap::new();
    let mut case_paths = BTreeMap::new();
    for path in files.split('\0') {
        if let Some(prefix) = path.strip_suffix("case.toml").filter(|p| p.ends_with('/')) {
            case_paths.insert(prefix, path);
        } else if path.ends_with(".veln")
            && let Some((prefix, relative)) = corpus_project(path, &fixtures)
        {
            projects.entry(prefix).or_default().push(relative);
        }
    }
    let mut observed = single_file_batches(files.split('\0'), &case_paths, &fixtures)?;
    // Nested roots and case markers may sort between sources in a workspace.
    // Keep those positions while observing the root package just once.
    let tracked = files
        .split('\0')
        .filter(|path| path.ends_with(".veln"))
        .collect();
    observed.extend(workspace_batches(Path::new("."), &tracked)?);
    let mut count = 0;
    let mut cases = 0;
    let mut emitted_case = None;
    for path in files.split('\0') {
        if path.ends_with("/case.toml") {
            cases += 1;
            if emitted_case != Some(path) {
                write_case(out, path)?;
            }
        }
        if !path.ends_with(".veln") {
            continue;
        }
        if let Some((prefix, _)) = corpus_project(path, &fixtures) {
            // Each subtree is contiguous in Git's path order. Its source
            // batches keep that order but share one resolved project.
            if let Some(paths) = projects.remove(prefix) {
                // The root case marker can sort between two root sources.
                // Emit it during the shared pass, not after the last batch.
                let case = case_paths.get(prefix).copied();
                let root = prefix.trim_end_matches('/');
                let fixture = fixtures.contains(prefix);
                let explicit = fixture
                    || CORPUS_EXPLICIT_PROJECTS.contains(&prefix)
                    || CORPUS_EXPLICIT_PACKAGE_PROJECTS.contains(&prefix);
                let directory_check = CORPUS_DIRECTORY_CHECKS.contains(&prefix);
                let project = if directory_check {
                    let case = case.ok_or_else(|| {
                        io::Error::other("Corpus directory check requires a case manifest")
                    })?;
                    directory_check_project(case, root, &paths)?
                } else if explicit {
                    let case = case.ok_or_else(|| {
                        io::Error::other("Explicit corpus project requires a case manifest")
                    })?;
                    if prefix == COMPANION_SCHEMA_PROJECT {
                        companion_schema_project(Path::new("."), case, root, &paths)?
                    } else {
                        explicit_corpus_project(Path::new("."), case, root, &paths, fixture)?
                    }
                } else {
                    Project::discover(root, &[])?
                };
                let case = case.filter(|_| {
                    (CORPUS_MANIFEST_PROJECTS.contains(&prefix) || explicit || directory_check)
                        && paths.first().is_some_and(|p| *p < "case.toml")
                        && paths.last().is_some_and(|p| *p > "case.toml")
                });
                write_project_sources(out, &project, &paths, prefix, case)?;
                emitted_case = case;
                count += paths.len();
            }
            continue;
        }
        count += 1;
        if let Some(batch) = observed.remove(path) {
            out.write_all(&batch)?;
            continue;
        }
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
fn write_case(out: &mut impl Write, path: &str) -> io::Result<()> {
    writeln!(out, "fact(case({})).", atom(path))
}

// Generated sources are NUL-delimited UTF-8, one independent module per frame.
// The normal fact header and end_source marker bound each reply.
fn generated(mut input: impl BufRead, out: &mut impl Write) -> io::Result<()> {
    let mut frame = Vec::new();
    while input.read_until(0, &mut frame)? != 0 {
        if frame.pop() != Some(0) {
            return Err(io::Error::new(
                io::ErrorKind::UnexpectedEof,
                "Terminate each generated source frame before closing the input",
            ));
        }
        let text = std::str::from_utf8(&frame).map_err(io::Error::other)?;
        let source = veln_source::SourceFile::new("stdin.veln", text);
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
        writeln!(out, "typing_facts(56).")?;
        writeln!(out, "fact(source('stdin.veln',0)).")?;
        write_observations(out, &module, None, observe_source(&module))?;
        out.flush()?;
        frame.clear();
    }
    Ok(())
}

pub fn run(mode: &str) -> io::Result<()> {
    let mut out = io::BufWriter::new(io::stdout().lock());
    if mode == "--generated-batch" {
        return generated(io::stdin().lock(), &mut out);
    }
    writeln!(out, "typing_facts(56).")?;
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

/// Resolve the dependency environment once and export separate source batches.
pub fn project(root: &str, files: &[String]) -> io::Result<()> {
    let mut out = io::BufWriter::new(io::stdout().lock());
    writeln!(out, "typing_facts(56).")?;
    let paths: Vec<_> = files.iter().map(String::as_str).collect();
    write_project_sources(&mut out, &Project::discover(root, &[])?, &paths, "", None)?;
    out.flush()
}

fn write_project_sources(
    out: &mut impl Write,
    project: &Project,
    files: &[&str],
    path_prefix: &str,
    mut interleaved_case: Option<&str>,
) -> io::Result<()> {
    visit_project_sources(
        project,
        files,
        |module, source, diagnostic_count, observed| {
            let relative = source.0.as_str();
            if let Some(case) = interleaved_case
                && relative > "case.toml"
            {
                write_case(out, case)?;
                interleaved_case = None;
            }
            write_observed_source(
                out,
                &format!("{path_prefix}{relative}"),
                module,
                source,
                diagnostic_count,
                observed,
            )
        },
    )
}

fn write_observed_source(
    out: &mut impl Write,
    path: &str,
    module: &veln_ast::SurfaceModule,
    source: OwnedSource<'_>,
    diagnostic_count: usize,
    observed: SourceObservation,
) -> io::Result<()> {
    writeln!(out, "fact(source({},{})).", atom(path), diagnostic_count)?;
    write_observations(out, module, Some(source), observed)
}

fn visit_project_sources(
    project: &Project,
    files: &[&str],
    mut visit: impl FnMut(
        &veln_ast::SurfaceModule,
        OwnedSource<'_>,
        usize,
        SourceObservation,
    ) -> io::Result<()>,
) -> io::Result<()> {
    let sources: BTreeMap<_, _> = project
        .files
        .iter()
        .map(|file| (file.path(), file))
        .collect();
    let selected = files
        .iter()
        .map(|file| {
            sources
                .get_key_value(&veln_source::SourcePath::new(*file))
                .map(|(path, _)| *path)
                .ok_or_else(|| {
                    io::Error::other(
                        "Select project-relative Veln source files discovered under ROOT",
                    )
                })
        })
        .collect::<io::Result<Vec<_>>>()?;
    let owner = veln_analysis::project_source_package(project);
    let (module, _) = veln_analysis::load_surface_module(project);
    observe_project_sources(
        &module,
        selected.into_iter().map(|path| (path, owner)),
        |source @ (path, _), observed| {
            let diagnostic_count = veln_syntax::parse(sources[path]).diagnostics.len();
            visit(&module, source, diagnostic_count, observed)
        },
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn generated_batch_matches_isolated_module_observations() {
        let good = "fn sample() -> String\n\t\"été\"\nend\n";
        let bad = "fn sample() -> Int\n\t\"été\"\nend\n";
        let mut expected = Vec::new();
        let mut requests = Vec::new();
        for (source, rejected) in [(good, false), (bad, true), (good, false)] {
            let frame = format!("{source}\0");
            let mut isolated = Vec::new();
            generated(frame.as_bytes(), &mut isolated).unwrap();
            assert!(isolated.starts_with(format!("rejected({rejected}).\n").as_bytes()));
            assert!(isolated.ends_with(b"fact(end_source).\n"));
            expected.extend(isolated);
            requests.extend(frame.bytes());
        }
        let mut batch = Vec::new();
        generated(requests.as_slice(), &mut batch).unwrap();
        assert_eq!(batch, expected);
    }

    #[test]
    fn generated_batch_rejects_unterminated_source() {
        let mut out = Vec::new();
        let err = generated("fn sample() -> Int\n\t7\nend\n".as_bytes(), &mut out).unwrap_err();
        assert_eq!(err.kind(), io::ErrorKind::UnexpectedEof);
        assert!(out.is_empty());
    }

    #[test]
    fn nested_let_annotations_keep_written_types_at_initializer_keys() {
        let source = concat!(
            "fn sample() -> ()\n",
            "\tlet outer: Int = 1\n",
            "\tbegin\n",
            "\t\tlet _: Vec<Int, String> = [1]\n",
            "\t\tlet unannotated = true\n",
            "\t\t()\n",
            "\tend\n",
            "end\n\0",
        );
        let mut out = Vec::new();
        generated(source.as_bytes(), &mut out).unwrap();
        let text = String::from_utf8(out).unwrap();
        assert!(text.starts_with("rejected(true).\n"));
        let annotations: Vec<_> = text
            .lines()
            .filter_map(|line| line.strip_prefix("fact(written_local_annotation("))
            .collect();
        let [annotation] = annotations.as_slice() else {
            panic!("expected exactly one nested annotation: {annotations:?}");
        };
        let (initializer, written) = annotation.split_once(',').unwrap();
        assert_eq!(written, "'Vec<Int, String>')).");
        assert!(text.contains(&format!("fact(decompose({initializer},true,wildcard)).")));
        assert!(text.lines().any(|line| {
            line.starts_with("fact(node(") && line.contains(&format!(",{initializer},vec,["))
        }));
    }

    #[test]
    fn resolved_local_annotation_is_independent_of_initializer_admission() {
        let source = concat!(
            "effect Supply\n\tvalue() -> Int\nend\n",
            "fn probe() -> ()\n\tbegin\n",
            "\t\tlet bad: fn() -> Int effects [Supply] = 1\n",
            "\t\tlet unresolved: fn() -> Int effects [Missing] = 2\n",
            "\t\tlet inferred = 3\n\t\t()\n\tend\nend\n",
        );
        let mut out = Vec::new();
        module(&mut out, "main.veln", source).unwrap();
        let text = String::from_utf8(out).unwrap();
        assert!(text.starts_with("fact(source('main.veln',0)).\n"));
        assert!(text.lines().any(|line| line.starts_with("fact(signature(")
            && line.ends_with(",'probe',[],unit,[],true)).")));
        let inputs: Vec<_> = text
            .lines()
            .filter_map(|line| line.strip_prefix("fact(resolved_local_annotation("))
            .collect();
        let [input] = inputs.as_slice() else {
            panic!("expected only the valid written annotation: {inputs:?}");
        };
        let (initializer, annotation) = input.split_once(',').unwrap();
        assert_eq!(annotation, "fn([],none,int,effects(['Supply'])))).");
        assert!(text.contains(&format!(
            "fact(written_local_annotation({initializer},'fn() -> Int effects [Supply]'))."
        )));
    }

    #[test]
    fn resolved_local_annotation_preserves_the_imported_effect_owner() {
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).join(
            "../../examples/specification/check/generic-joint-public-nominal-private-results",
        );
        let project = Project::discover(root, &[PathBuf::from(".")]).unwrap();
        let mut out = Vec::new();
        write_project_sources(&mut out, &project, &["main.veln"], "", None).unwrap();
        let text = String::from_utf8(out).unwrap();
        for (written, identity) in [("Ask", "main::Ask"), ("chosen::Ask", "api::Ask")] {
            let expected = format!(",'fn() -> Int effects [{written}]')).");
            let initializer = text
                .lines()
                .filter_map(|line| line.strip_prefix("fact(written_local_annotation("))
                .find_map(|line| line.strip_suffix(&expected))
                .unwrap_or_else(|| panic!("no local annotation naming {written}"));
            assert!(text.contains(&format!("fact(resolved_local_annotation({initializer},fn([],none,int,effects(['{identity}'])))).")));
        }
    }

    #[test]
    fn cleanup_precedence_case_shares_selected_declarations() {
        let prefix = "examples/specification/test/multiple-handler-cleanup-failure-precedence/";
        let root = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../..")
            .join(prefix);
        let case = root.join("case.toml");
        let files = ["fixture_effects.veln", "main_test.veln"];
        for file in files {
            let path = format!("{prefix}{file}");
            assert_eq!(
                corpus_project(&path, &BTreeSet::new()),
                Some((prefix, file))
            );
        }
        let project = explicit_corpus_project(
            Path::new("."),
            case.to_str().unwrap(),
            root.to_str().unwrap(),
            &files,
            false,
        )
        .unwrap();
        let mut batch = Vec::new();
        write_project_sources(&mut batch, &project, &files, prefix, None).unwrap();
        let text = String::from_utf8(batch).unwrap();
        let batches: Vec<_> = text.split_terminator("fact(end_source).\n").collect();
        assert_eq!(batches.len(), files.len());
        for (batch, path) in batches.iter().zip(files) {
            assert!(batch.starts_with(&format!("fact(source('{prefix}{path}',0)).\n")));
        }
        assert!(batches[0].lines().any(|line| {
            line.starts_with("fact(handler_clause(")
                && line.contains("'std::host_effects::Network','request',")
        }));
    }

    #[test]
    fn handler_tests_retain_the_selected_fixture_declaration() {
        let repository = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
        let files = ["fixture_effects.veln", "main_test.veln"];
        for (prefix, uses_support, handler) in [
            (
                "examples/specification/test/multiple-handler-child-cancellation-restoration/",
                false,
                "'fixture_effects::inner_inherited','fixture_effects::InnerInherited'",
            ),
            (
                "examples/specification/test/multiple-handler-context-failure-restoration/",
                false,
                "'fixture_effects::selected','fixture_effects::Selected'",
            ),
            (
                "examples/specification/test/injected-effect-worker-isolation/",
                true,
                "'fake_effects::network','std::host_effects::Network'",
            ),
        ] {
            let fixture_path = format!("{prefix}fixture_effects.veln");
            let fixtures = effect_fixture_project(&fixture_path).into_iter().collect();
            assert_eq!(
                corpus_project(&fixture_path, &fixtures),
                Some((prefix, files[0])),
                "{prefix}"
            );
            assert_eq!(fixtures.contains(prefix), uses_support, "{prefix}");
            let root = repository.join(prefix);
            let project = explicit_corpus_project(
                &repository,
                root.join("case.toml").to_str().unwrap(),
                root.to_str().unwrap(),
                &files,
                uses_support,
            )
            .unwrap_or_else(|err| panic!("{prefix}: {err}"));
            let mut batch = Vec::new();
            write_project_sources(&mut batch, &project, &files, prefix, None).unwrap();
            let text = String::from_utf8(batch).unwrap();
            let batches: Vec<_> = text.split_terminator("fact(end_source).\n").collect();
            assert_eq!(batches.len(), files.len(), "{prefix}");
            for (batch, file) in batches.iter().zip(files) {
                assert!(batch.starts_with(&format!("fact(source('{prefix}{file}',0)).\n")));
            }
            assert!(
                batches[1].lines().any(|line| {
                    line.starts_with("fact(handler_entry(") && line.contains(handler)
                }),
                "{prefix}: missing selection of {handler}"
            );
        }
    }

    #[test]
    fn schema_diagnostic_projects_keep_selected_input_boundaries() {
        let repository = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
        let codecs = ["facade.veln", "main.veln", "wire.veln"];
        let validation = [
            "first.veln",
            "hidden.veln",
            "other.test.veln",
            "other.veln",
            "second.veln",
        ];
        for (case, files, reason) in [
            (
                "schema-decode-expression-diagnostics",
                codecs.as_slice(),
                "wrong_kind",
            ),
            (
                "schema-encode-expression-diagnostics",
                codecs.as_slice(),
                "wrong_kind",
            ),
            (
                "schema-runtime-validation-targets-human",
                validation.as_slice(),
                "private",
            ),
            (
                "schema-runtime-validation-targets-json",
                validation.as_slice(),
                "private",
            ),
            (
                "companion-private-schema-boundaries",
                [
                    "isolated.test.veln",
                    "isolated.veln",
                    "math.test.veln",
                    "math.veln",
                    "math_test.veln",
                    "other.test.veln",
                    "support.veln",
                ]
                .as_slice(),
                "private",
            ),
        ] {
            let prefix = format!("examples/specification/check/{case}/");
            for file in files {
                let path = format!("{prefix}{file}");
                assert_eq!(
                    corpus_project(&path, &BTreeSet::new()),
                    Some((prefix.as_str(), *file)),
                    "{prefix}: {file}"
                );
            }
            let root = repository.join(&prefix);
            let project = explicit_corpus_project(
                &repository,
                root.join("case.toml").to_str().unwrap(),
                root.to_str().unwrap(),
                files,
                false,
            )
            .unwrap_or_else(|err| panic!("{prefix}: {err}"));
            let mut batch = Vec::new();
            write_project_sources(&mut batch, &project, files, &prefix, None).unwrap();
            let text = String::from_utf8(batch).unwrap();
            assert_eq!(
                text.lines()
                    .filter(|line| line.starts_with("fact(source("))
                    .count(),
                files.len(),
                "{prefix}"
            );
            let suffix = format!(",{reason})).");
            assert!(
                text.lines()
                    .any(|line| line.starts_with("fact(schema_selection_failure(")
                        && line.ends_with(&suffix)),
                "{prefix}: missing {reason} observation"
            );
        }
    }

    #[test]
    fn dependency_variance_cases_observe_exact_consumer_inputs() {
        let repository = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
        let fixtures = BTreeSet::new();
        for (suffix, callback, failed) in [
            ("", "fn([],none,unit", false),
            ("-diagnostics", "fn([parameter(0)],none,unit", true),
        ] {
            let prefix =
                format!("examples/specification/check/dependency-source-adt-variance{suffix}/");
            let root = repository.join(&prefix);
            let entry = format!("{prefix}main.veln");
            assert_eq!(
                corpus_project(&entry, &fixtures),
                Some((prefix.as_str(), "main.veln"))
            );
            assert_eq!(
                corpus_project(&format!("{prefix}vendor/example/math.veln"), &fixtures),
                None
            );
            let project = explicit_corpus_project(
                &repository,
                root.join("case.toml").to_str().unwrap(),
                root.to_str().unwrap(),
                &["main.veln"],
                false,
            )
            .unwrap();
            let mut batch = Vec::new();
            write_project_sources(&mut batch, &project, &["main.veln"], &prefix, None).unwrap();
            let text = String::from_utf8(batch).unwrap();
            let source = format!("fact(source('{entry}',0)).");
            assert_eq!(
                text.lines()
                    .filter(|line| line.starts_with("fact(source("))
                    .collect::<Vec<_>>(),
                [source.as_str()]
            );
            assert!(
                text.lines().any(|line| line
                    .starts_with("fact(source_adt('example/pkg::math::Producer',")
                    && line.contains(callback)),
                "{prefix}: missing selected payload template"
            );
            assert!(
                text.lines().any(|line| line.starts_with("fact(signature(")
                    && line.contains(",'verify',")
                    && line.ends_with(&format!(",unit,[],{failed}))."))),
                "{prefix}: missing consumer body outcome"
            );
        }
    }

    #[test]
    fn explicit_adt_alias_case_retains_the_imported_payload_template() {
        let repository = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
        let prefix =
            "examples/specification/check/adt-variant-refinement-generic-alias-boundaries/";
        let files = ["app.veln", "api.veln"];
        assert_eq!(
            corpus_project(&format!("{prefix}app.veln"), &BTreeSet::new()),
            Some((prefix, "app.veln"))
        );
        let root = repository.join(prefix);
        let project = explicit_corpus_project(
            &repository,
            root.join("case.toml").to_str().unwrap(),
            root.to_str().unwrap(),
            &files,
            false,
        )
        .unwrap();
        let mut output = Vec::new();
        write_project_sources(&mut output, &project, &files, prefix, None).unwrap();
        let text = String::from_utf8(output).unwrap();
        let (app, api) = text.split_once("fact(end_source).\n").unwrap();
        assert!(app.starts_with(&format!("fact(source('{prefix}app.veln',0)).\n")));
        assert!(api.starts_with(&format!("fact(source('{prefix}api.veln',0)).\n")));
        assert!(app.lines().any(|line| line ==
            "fact(source_adt('api::Box',['A'],[variant('Empty',[]),variant('Boxed',[parameter(0)])]))."));
        assert!(
            app.lines()
                .any(|line| line.starts_with("fact(selected_pattern(")
                    && line.ends_with(",[],'api::Box','Boxed'))."))
        );
    }

    #[test]
    fn qualified_path_cases_use_only_exact_selected_names() {
        let repository = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
        let files = [
            "consumer.veln",
            "foo/bar.veln",
            "main.veln",
            "modOnly.veln",
            "modType.veln",
        ];
        for suffix in ["human", "json"] {
            let prefix = format!(
                "examples/specification/check/identifier-casing-qualified-use-paths-{suffix}/"
            );
            assert_eq!(
                corpus_project(&format!("{prefix}consumer.veln"), &BTreeSet::new()),
                Some((prefix.as_str(), "consumer.veln"))
            );
            let root = repository.join(&prefix);
            let project = explicit_corpus_project(
                &repository,
                root.join("case.toml").to_str().unwrap(),
                root.to_str().unwrap(),
                &files,
                false,
            )
            .unwrap();
            let mut output = Vec::new();
            write_project_sources(&mut output, &project, &files, &prefix, None).unwrap();
            let text = String::from_utf8(output).unwrap();
            let consumer = text.split_once("fact(end_source).\n").unwrap().0;
            let selected: Vec<_> = consumer
                .lines()
                .filter(|line| line.starts_with("fact(decision(") && line.contains(",some("))
                .collect();
            assert_eq!(selected.len(), 1, "{suffix}: {selected:?}");
            assert!(selected[0].contains(",'foo::bar::double',some("));
            assert!(
                consumer
                    .lines()
                    .any(|line| line.starts_with("fact(blocked_selection(")
                        && line.ends_with(",value,unresolved))."))
            );
        }
    }

    #[test]
    fn explicit_case_inputs_supply_selected_declarations() {
        let repository = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
        let fixtures = BTreeSet::new();
        for (case, files, declaration) in [
            (
                "check/local-source-imports",
                &["app.veln", "foo/bar.veln"][..],
                Some(("foo/bar.veln", "double", "foo::bar::double")),
            ),
            (
                "run/hpack-fixture-dynamic-index-json",
                &["main.veln", "hpack_fixture.veln"][..],
                Some((
                    "hpack_fixture.veln",
                    "decode_header_block",
                    "decode_header_block",
                )),
            ),
            (
                "run/http2-protocol-core-outbound-hpack-table-size-update-json",
                &["main.veln", "hpack_fixture.veln"][..],
                Some((
                    "hpack_fixture.veln",
                    "encode_table_size_update_with_state",
                    "hpack_fixture::encode_table_size_update_with_state",
                )),
            ),
            ("run/numeric-constants", &["main.veln"][..], None),
        ] {
            let prefix = format!("examples/specification/{case}/");
            let root = repository.join(&prefix);
            for file in files {
                assert_eq!(
                    corpus_project(&format!("{prefix}{file}"), &fixtures),
                    Some((prefix.as_str(), *file))
                );
            }
            let project = explicit_corpus_project(
                &repository,
                root.join("case.toml").to_str().unwrap(),
                root.to_str().unwrap(),
                files,
                false,
            )
            .unwrap();
            let mut output = Vec::new();
            write_project_sources(&mut output, &project, files, &prefix, None).unwrap();
            let text = String::from_utf8(output).unwrap();
            assert_eq!(
                text.lines()
                    .filter(|line| line.starts_with("fact(source("))
                    .collect::<Vec<_>>(),
                files
                    .iter()
                    .map(|file| format!("fact(source({},0)).", atom(&format!("{prefix}{file}"))))
                    .collect::<Vec<_>>()
            );
            let consumer = text.split_once("fact(end_source).").unwrap().0;
            if let Some((file, name, target)) = declaration {
                let signature = format!(",{},{},", atom(file), atom(name));
                let key = consumer
                    .lines()
                    .filter_map(|line| line.strip_prefix("fact(external_signature("))
                    .find_map(|line| line.split_once(&signature).map(|(key, _)| key))
                    .unwrap_or_else(|| panic!("{case}: no explicit input declares {name}"));
                assert!(
                    consumer
                        .lines()
                        .any(|line| line.starts_with("fact(decision(")
                            && line.contains(&format!(",{},some({key}),true,true,", atom(target))))
                );
            } else {
                let owner = "ref(owner('std','std::num::float'),'min')";
                assert!(
                    consumer.contains(&format!("fact(published_module_value({owner},float))."))
                );
                assert!(
                    consumer
                        .lines()
                        .any(|line| line.starts_with("fact(module_value_reference(")
                            && line.ends_with(&format!(",{owner})).")))
                );
            }
        }
    }

    #[test]
    fn import_alias_projects_keep_selected_and_ambiguous_owners_distinct() {
        let repository = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
        let fixtures = BTreeSet::new();
        for (case, files, declaration) in [
            (
                "carriers",
                &["api.veln", "app.veln", "impl.veln"][..],
                Some(("api.veln", "handled", "facade::handled")),
            ),
            (
                "package",
                &["app.veln"][..],
                Some(("foo.veln", "public_value", "dependency::public_value")),
            ),
            ("distinct-origins", &["app.veln", "foo.veln"][..], None),
        ] {
            let prefix = format!("examples/specification/check/explicit-import-alias-{case}/");
            for file in files {
                let path = format!("{prefix}{file}");
                assert_eq!(
                    corpus_project(&path, &fixtures),
                    Some((prefix.as_str(), *file))
                );
            }
            assert!(corpus_project(&format!("{prefix}vendor/foo/foo.veln"), &fixtures).is_none());
            let root = repository.join(&prefix);
            let project = explicit_corpus_project(
                &repository,
                root.join("case.toml").to_str().unwrap(),
                root.to_str().unwrap(),
                files,
                false,
            )
            .unwrap();
            let mut batch = Vec::new();
            write_project_sources(&mut batch, &project, files, &prefix, None).unwrap();
            let text = String::from_utf8(batch).unwrap();
            let app = text
                .split_once(&format!("fact(source('{prefix}app.veln',"))
                .unwrap()
                .1;
            let app = app.split_once("fact(end_source).").unwrap().0;
            if let Some((file, symbol, target)) = declaration {
                let signature = format!(",{},{},", atom(file), atom(symbol));
                let key = app
                    .lines()
                    .filter_map(|line| line.strip_prefix("fact(external_signature("))
                    .find_map(|line| line.split_once(&signature).map(|(key, _)| key))
                    .unwrap_or_else(|| panic!("{case}: missing declaration {file}:{symbol}"));
                assert!(
                    app.lines().any(|line| line.starts_with("fact(decision(")
                        && line.contains(&format!(",{},some({key}),", atom(target)))),
                    "{case}: no decision for {target} selects {key}"
                );
            } else {
                assert!(
                    app.lines()
                        .any(|line| line.starts_with("fact(blocked_selection(")
                            && line.ends_with(",value,ambiguous)).")),
                    "{case}: missing qualified name ambiguity"
                );
                assert!(
                    !app.lines().any(|line| line.starts_with("fact(decision(")
                        && line.contains(",'foo::value',some(")),
                    "{case}: ambiguous call selected a declaration"
                );
            }
        }
    }

    #[test]
    fn schema_reference_workspaces_observe_only_checked_root_sources() {
        let repository = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
        let alias = ["main.veln", "other.veln", "same.veln"];
        let boundaries = [
            "ambiguous-order-a.veln",
            "ambiguous-order-b.veln",
            "conflicting-order-a.veln",
            "conflicting-order-b.veln",
            "duplicate-import.veln",
            "exact-order-a.veln",
            "exact-order-b.veln",
            "main.veln",
            "recovered-import.veln",
            "recovery.veln",
        ];
        let expected: Vec<_> = [alias.as_slice(), alias.as_slice(), boundaries.as_slice()]
            .into_iter()
            .zip(SCHEMA_REFERENCE_WORKSPACES)
            .flat_map(|(files, prefix)| files.iter().map(move |file| format!("{prefix}{file}")))
            .collect();
        let nested = format!("{}nested/main.veln", SCHEMA_REFERENCE_WORKSPACES[0]);
        let dependency = format!("{}vendor/dep/lib/wire.veln", SCHEMA_REFERENCE_WORKSPACES[0]);
        let discarded_by_loader = format!("{}syntax-recovery.veln", SCHEMA_REFERENCE_WORKSPACES[2]);
        let tracked = expected
            .iter()
            .chain([&nested, &dependency, &discarded_by_loader])
            .map(String::as_str)
            .collect();
        let batches = workspace_batches(&repository, &tracked).unwrap();
        assert_eq!(batches.keys().copied().collect::<Vec<_>>(), expected);
        for (pos, prefix) in SCHEMA_REFERENCE_WORKSPACES.iter().enumerate() {
            let main =
                std::str::from_utf8(&batches[format!("{prefix}main.veln").as_str()]).unwrap();
            assert!(
                main.lines()
                    .any(|line| line.starts_with("fact(schema_selection_failure(")
                        && line.ends_with(",private)).")),
                "{prefix}: missing private target"
            );
            if pos < 2 {
                assert!(
                    main.lines()
                        .any(|line| line.starts_with("fact(schema_operation(")
                            && line.contains("'other/dep::other::lib::Packet',neutral_encode(")),
                    "{prefix}: dependency selection missing"
                );
            } else {
                assert!(
                    main.lines()
                        .any(|line| line.starts_with("fact(schema_selection_failure(")
                            && line.ends_with(",selected_without_helper)).")),
                    "{prefix}: helper eligibility missing"
                );
            }
        }
    }

    #[test]
    fn schema_companion_loads_its_implicitly_selected_target() {
        let repository = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
        let root = repository.join(COMPANION_SCHEMA_PROJECT);
        let case = root.join("case.toml");
        let files = ["math.test.veln", "math.veln"];
        for file in files {
            assert_eq!(
                corpus_project(
                    &format!("{COMPANION_SCHEMA_PROJECT}{file}"),
                    &BTreeSet::new()
                ),
                Some((COMPANION_SCHEMA_PROJECT, file)),
            );
        }
        let project = companion_schema_project(
            &repository,
            case.to_str().unwrap(),
            root.to_str().unwrap(),
            &files,
        )
        .unwrap();
        let mut batch = Vec::new();
        write_project_sources(&mut batch, &project, &files, COMPANION_SCHEMA_PROJECT, None)
            .unwrap();
        let text = String::from_utf8(batch).unwrap();
        let (companion, target) = text.split_once("fact(end_source).\n").unwrap();
        for selected in [
            "'Packet',binary_decode(",
            "'Packet',binary_encode(",
            "'RefinedPacket',neutral_encode(",
            "'CompanionEnvelope',binary_decode(",
        ] {
            assert!(
                companion
                    .lines()
                    .any(|line| line.starts_with("fact(schema_operation(")
                        && line.contains(selected)),
                "missing {selected}"
            );
        }
        assert!(target.starts_with(&format!(
            "fact(source('{COMPANION_SCHEMA_PROJECT}math.veln',0)).\n"
        )));
    }

    #[test]
    fn explicit_network_checks_preserve_selected_nominal_rows() {
        let repository = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
        for (case, target) in [
            ("channel-first-stream-routing", "read"),
            ("channel-first-stream-routing-three-route", "read"),
            ("channel-first-stream-routing-four-route", "read"),
            ("http2-adapter-core-write-boundary", "write_all"),
            ("socket-stream-adapter-owned-lifecycle", "read"),
            (
                "socket-stream-adapter-production-cancellable-deadline-lifecycle",
                "accept_with",
            ),
        ] {
            let prefix = format!("examples/specification/check/{case}-effects/");
            let path = format!("{prefix}main.veln");
            assert_eq!(
                corpus_project(&path, &BTreeSet::new()),
                Some((prefix.as_str(), "main.veln"))
            );
            let root = repository.join(&prefix);
            let files = ["main.veln"];
            let project = explicit_corpus_project(
                &repository,
                root.join("case.toml").to_str().unwrap(),
                root.to_str().unwrap(),
                &files,
                false,
            )
            .unwrap();
            let mut batch = Vec::new();
            write_project_sources(&mut batch, &project, &files, &prefix, None).unwrap();
            let text = String::from_utf8(batch).unwrap();
            assert_eq!(
                text.lines()
                    .filter(|line| line.starts_with("fact(source("))
                    .collect::<Vec<_>>(),
                [format!("fact(source('{path}',0)).")]
            );
            let symbol = format!(",'net::{target}',some(");
            let decl = text
                .lines()
                .filter_map(|line| line.strip_prefix("fact(decision("))
                .find_map(|line| {
                    let (_, selected) = line.split_once(&symbol)?;
                    let (decl, _) = selected.split_once("),true,true,[evidence(")?;
                    Some(decl)
                })
                .unwrap_or_else(|| panic!("{path}: no admitted external selection for {target}"));
            assert!(
                text.lines().any(|line| {
                    line.starts_with(&format!(
                        "fact(external_signature({decl},'net.veln','{target}',"
                    )) && line.ends_with(",['std::net::IO'])).")
                }),
                "{path}: missing selected {target} signature"
            );
            let row = format!("fact(declared_nominal_row({decl},[],['std::net::IO'])).");
            assert!(
                text.lines().any(|line| line == row),
                "{path}: missing selected nominal row"
            );
        }
    }

    #[test]
    fn single_file_observability_runs_select_std_declarations() {
        let repository = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
        for (case, module, name) in [
            ("metric-recording", "metric", "counter_increment"),
            ("noop-handler", "log", "info"),
            ("traced-channel-context", "observe", "recorded"),
            ("traced-task-context", "traced", "spawn"),
        ] {
            let prefix = format!("examples/specification/run/observability-{case}/");
            let path = format!("{prefix}main.veln");
            assert_eq!(
                corpus_project(&path, &BTreeSet::new()),
                Some((prefix.as_str(), "main.veln"))
            );
            let root = repository.join(&prefix);
            let files = ["main.veln"];
            let project = explicit_corpus_project(
                &repository,
                root.join("case.toml").to_str().unwrap(),
                root.to_str().unwrap(),
                &files,
                false,
            )
            .unwrap();
            let mut batch = Vec::new();
            write_project_sources(&mut batch, &project, &files, &prefix, None).unwrap();
            let facts = String::from_utf8(batch).unwrap();
            assert_eq!(
                facts
                    .lines()
                    .filter(|line| line.starts_with("fact(source("))
                    .collect::<Vec<_>>(),
                [format!("fact(source('{path}',0)).")]
            );
            let symbol = format!(",'{module}::{name}',some(");
            let declaration = facts
                .lines()
                .filter_map(|line| line.strip_prefix("fact(decision("))
                .find_map(|line| {
                    let (_, selected) = line.split_once(&symbol)?;
                    let (decl, _) = selected.split_once("),true,true,")?;
                    Some(decl)
                })
                .unwrap_or_else(|| panic!("{case}: missing admitted {module}::{name}"));
            let owner = format!("fact(declaration_owner({declaration},'std','std::{module}')).");
            assert!(facts.lines().any(|line| line == owner), "{case}: {owner}");
        }
    }

    #[test]
    fn filesystem_cases_preserve_selected_std_declarations() {
        let repository = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
        for (case, files, target, admitted) in [
            (
                "check/filesystem-io-static-api",
                &["main.veln"][..],
                "io::write",
                true,
            ),
            (
                "check/filesystem-io-capability-boundaries",
                &["main.veln"][..],
                "io::write",
                false,
            ),
            (
                "run/filesystem-host-positional-write",
                &["lexical_guards_test.veln", "main.veln"][..],
                "io::write_at",
                true,
            ),
        ] {
            let prefix = format!("examples/specification/{case}/");
            let root = repository.join(&prefix);
            let project = explicit_corpus_project(
                &repository,
                root.join("case.toml").to_str().unwrap(),
                root.to_str().unwrap(),
                files,
                false,
            )
            .unwrap();
            for file in files {
                assert_eq!(
                    corpus_project(&format!("{prefix}{file}"), &BTreeSet::new()),
                    Some((prefix.as_str(), *file))
                );
            }
            let mut batch = Vec::new();
            write_project_sources(&mut batch, &project, files, &prefix, None).unwrap();
            let text = String::from_utf8(batch).unwrap();
            let batches: Vec<_> = text.split_terminator("fact(end_source).\n").collect();
            assert_eq!(batches.len(), files.len(), "{case}");
            for (batch, file) in batches.iter().zip(files) {
                assert!(batch.starts_with(&format!("fact(source('{prefix}{file}',")));
            }
            let main = batches.last().unwrap();
            let symbol = format!(",'{target}',some(");
            let decl = main
                .lines()
                .filter_map(|line| line.strip_prefix("fact(decision("))
                .find_map(|line| {
                    let (_, selected) = line.split_once(&symbol)?;
                    let (decl, _) = selected.split_once(&format!("),true,{admitted},"))?;
                    Some(decl)
                })
                .unwrap_or_else(|| {
                    panic!("{case}: missing {target} decision, admitted={admitted}")
                });
            let name = target.strip_prefix("io::").unwrap();
            assert!(
                main.lines().any(|line| {
                    line.starts_with(&format!(
                        "fact(external_signature({decl},'io.veln','{name}',"
                    ))
                }),
                "{case}: missing selected {target} signature"
            );
        }
    }

    #[test]
    fn wall_clock_case_preserves_the_selected_operation_signature() {
        let repository = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
        let prefix = "examples/specification/check/transport-wall-clock-type-resolution/";
        let path = format!("{prefix}main.veln");
        assert_eq!(
            corpus_project(&path, &BTreeSet::new()),
            Some((prefix, "main.veln"))
        );
        let root = repository.join(prefix);
        let files = ["main.veln"];
        let project = explicit_corpus_project(
            &repository,
            root.join("case.toml").to_str().unwrap(),
            root.to_str().unwrap(),
            &files,
            false,
        )
        .unwrap();
        let mut batch = Vec::new();
        write_project_sources(&mut batch, &project, &files, prefix, None).unwrap();
        let text = String::from_utf8(batch).unwrap();
        assert_eq!(
            text.lines()
                .filter(|line| line.starts_with("fact(source("))
                .collect::<Vec<_>>(),
            [format!("fact(source('{}',0)).", path)]
        );
        let signature = text
            .lines()
            .filter(|line| line.starts_with("fact(performed("))
            .find_map(|line| line.split_once(",'main::ClockRelay','round_trip',"))
            .map(|(_, signature)| signature)
            .expect("the selected operation has a complete signature");
        let (input, result) = signature.split_once("],").unwrap();
        assert!(input.starts_with("[record("));
        assert_eq!(result.strip_suffix(",true))."), input.strip_prefix('['));
    }

    #[test]
    fn trace_run_cases_observe_selected_operation_signatures() {
        let repository = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
        let files = ["fixture_trace.veln", "main.veln"];
        for case in [
            "direct-conditional-bodies",
            "paired-defer-timing",
            "unit-conditionals",
        ] {
            let prefix = format!("examples/specification/run/{case}/");
            for file in files {
                let path = format!("{prefix}{file}");
                assert_eq!(
                    corpus_project(&path, &BTreeSet::new()),
                    Some((prefix.as_str(), file))
                );
            }
            let root = repository.join(&prefix);
            let project = explicit_corpus_project(
                &repository,
                root.join("case.toml").to_str().unwrap(),
                root.to_str().unwrap(),
                &files,
                false,
            )
            .unwrap_or_else(|err| panic!("{prefix}: {err}"));
            let mut batch = Vec::new();
            write_project_sources(&mut batch, &project, &files, &prefix, None).unwrap();
            let text = String::from_utf8(batch).unwrap();
            let batches: Vec<_> = text.split_terminator("fact(end_source).\n").collect();
            assert_eq!(batches.len(), files.len(), "{prefix}");
            for (batch, file) in batches.iter().zip(files) {
                assert!(batch.starts_with(&format!("fact(source('{prefix}{file}',0)).\n")));
            }
            assert!(
                batches[1].lines().any(|line| {
                    line.starts_with("fact(performed(")
                        && line.ends_with(",'fixture_trace::Trace','record',[string],unit,true)).")
                }),
                "{prefix}: missing the selected Trace::record(String) -> () signature"
            );
        }
        for case in ["direct-conditional-bodies", "unit-conditionals"] {
            let formatter_path = format!("examples/specification/fmt/{case}/main.veln");
            assert_eq!(corpus_project(&formatter_path, &BTreeSet::new()), None);
        }
    }

    #[test]
    fn observability_encoder_case_keeps_nested_input_and_marker_order() {
        let repository = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
        let prefix = "examples/specification/run/observability-json-lines-encoder/";
        let root = repository.join(prefix);
        let case = root.join("case.toml");
        let manifest = format!("{prefix}case.toml");
        let files = ["a/b.veln", "clock.veln", "exporter.veln", "main.veln"];
        for file in files {
            let path = format!("{prefix}{file}");
            assert_eq!(
                corpus_project(&path, &BTreeSet::new()),
                Some((prefix, file))
            );
        }
        let project = explicit_corpus_project(
            &repository,
            case.to_str().unwrap(),
            root.to_str().unwrap(),
            &files,
            false,
        )
        .unwrap();
        let mut batch = Vec::new();
        write_project_sources(&mut batch, &project, &files, prefix, Some(&manifest)).unwrap();
        let text = String::from_utf8(batch).unwrap();
        let markers: Vec<_> = text
            .lines()
            .filter(|line| line.starts_with("fact(source(") || line.starts_with("fact(case("))
            .collect();
        assert_eq!(
            markers,
            [
                format!("fact(source('{prefix}a/b.veln',0))."),
                format!("fact(case('{manifest}'))."),
                format!("fact(source('{prefix}clock.veln',0))."),
                format!("fact(source('{prefix}exporter.veln',0))."),
                format!("fact(source('{prefix}main.veln',0)).")
            ]
        );
        let main = text.split("fact(end_source).").nth(3).unwrap();
        assert!(main.lines().any(|line| {
            line.starts_with("fact(external_signature(")
                && line.contains(",'a/b.veln','emit_nested_log',")
        }));
    }

    #[test]
    fn effect_runs_observe_only_selected_tracked_batches() {
        let repository = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
        assert_eq!(
            effect_fixture_project("examples/specification/run/case/nested/fixture_effects.veln"),
            None
        );
        for case in [
            "transport-socket-write-until-cancellable-production-outcomes",
            "http2-connection-application-one-request",
            "transport-deadline-at-boundary",
        ] {
            let prefix = format!("examples/specification/run/{case}/");
            let files = ["fixture_effects.veln", "main.veln"];
            let fixture = format!("{prefix}{}", files[0]);
            let fixtures: BTreeSet<_> = effect_fixture_project(&fixture).into_iter().collect();
            assert_eq!(
                corpus_project(&fixture, &fixtures),
                Some((prefix.as_str(), files[0]))
            );
            let root = repository.join(&prefix);
            let project = explicit_corpus_project(
                &repository,
                root.join("case.toml").to_str().unwrap(),
                root.to_str().unwrap(),
                &files,
                true,
            )
            .unwrap();
            assert!(project.files.iter().map(|f| f.path().as_str()).eq([
                "fake_effects.veln",
                "fixture_effects.veln",
                "main.veln"
            ]));
            let mut batch = Vec::new();
            write_project_sources(&mut batch, &project, &files, &prefix, None).unwrap();
            let text = String::from_utf8(batch).unwrap();
            assert_eq!(
                text.lines()
                    .filter(|line| line.starts_with("fact(source("))
                    .collect::<Vec<_>>(),
                files.map(|file| format!("fact(source('{prefix}{file}',0))."))
            );
            assert!(text.lines().any(|line| {
                line.starts_with("fact(handler_entry(")
                    && line.contains("'fake_effects::network','std::host_effects::Network'")
            }));
        }
    }

    const HTTP2_SERVICE_FIXTURE_CASES: &[&str] = &[
        "http2-service-callback-failure",
        "http2-service-join-failure-json",
        "http2-service-protocol-failure-json",
        "http2-service-transport-failure-json",
        "http2-service-two-connections",
    ];

    #[test]
    fn http2_service_cases_load_support_without_counting_support_bodies() {
        let repository = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
        let files = ["fixture_effects.veln", "main.veln"];
        for case in HTTP2_SERVICE_FIXTURE_CASES {
            let prefix = format!("examples/specification/run/{case}/");
            let fixture = format!("{prefix}fixture_effects.veln");
            assert_eq!(effect_fixture_project(&fixture), Some(prefix.as_str()));
            let root = repository.join(&prefix);
            let manifest = root.join("case.toml");
            let project = explicit_corpus_project(
                &repository,
                manifest.to_str().unwrap(),
                root.to_str().unwrap(),
                &files,
                true,
            )
            .unwrap();
            let inputs: Vec<_> = project
                .files
                .iter()
                .map(|file| file.path().as_str())
                .collect();
            assert_eq!(
                inputs,
                [
                    "fake_effects.veln",
                    "fixture_effects.veln",
                    "http2_service_effects.veln",
                    "main.veln"
                ],
                "{case}"
            );
            // Every manifest selects the same support files. Observe one case
            // to check the separate output boundary without replaying its peers.
            if *case != "http2-service-callback-failure" {
                continue;
            }
            let mut batch = Vec::new();
            write_project_sources(&mut batch, &project, &files, &prefix, None).unwrap();
            let text = String::from_utf8(batch).unwrap();
            let emitted: Vec<_> = text
                .lines()
                .filter(|line| line.starts_with("fact(source("))
                .collect();
            assert_eq!(
                emitted,
                files.map(|file| format!("fact(source('{prefix}{file}',0)).")),
                "{case}"
            );
            assert!(
                text.lines().any(|line| {
                    line.starts_with("fact(external_signature(")
                        && line.contains(",'fake_effects.veln','create_state',")
                }),
                "{case}: expected a signature from the selected support file"
            );
        }
    }

    #[test]
    fn directory_check_retains_selected_and_ambiguous_call_targets() {
        let prefix = "examples/specification/check/generic-joint-public-call-admission-json/";
        let root = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../..")
            .join(prefix);
        let manifest = root.join("case.toml");
        let files = ["aliased.veln", "library.veln", "main.veln", "second.veln"];
        let project =
            directory_check_project(manifest.to_str().unwrap(), root.to_str().unwrap(), &files)
                .unwrap();
        let mut buffer = Vec::new();
        write_project_sources(&mut buffer, &project, &["main.veln"], prefix, None).unwrap();
        let facts = String::from_utf8(buffer).unwrap();
        let lines: Vec<_> = facts.lines().collect();
        let declaration = lines
            .iter()
            .filter_map(|line| line.strip_prefix("fact(external_signature("))
            .find_map(|line| line.split_once(",'library.veln','touch',"))
            .filter(|(_, signature)| *signature == "[],unit,['random'])).")
            .map(|(key, _)| key)
            .expect("the imported library supplies the declaration of touch");
        assert!(lines.iter().any(|line| {
            line.starts_with("fact(decision(")
                && line.contains(&format!(",'library::touch',some({declaration}),true,true,"))
        }));
        let blocked = lines
            .iter()
            .filter_map(|line| line.strip_prefix("fact(node("))
            .find_map(|line| line.split_once(",name(['clash']),"))
            .and_then(|(keys, _)| keys.split_once(','))
            .map(|(_, id)| id)
            .expect("the case contains the ambiguous bare name");
        assert!(lines.contains(
            &format!("fact(blocked_selection({blocked},call_target,ambiguous)).").as_str()
        ));
    }

    #[test]
    fn directory_check_refuses_a_source_set_that_omits_a_discovered_file() {
        let root = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../examples/specification/check/generic-joint-public-call-admission-json");
        let manifest = root.join("case.toml");
        let error = directory_check_project(
            manifest.to_str().unwrap(),
            root.to_str().unwrap(),
            &["aliased.veln", "library.veln", "main.veln"],
        )
        .unwrap_err();
        assert!(
            error
                .to_string()
                .contains("did not select exactly the tracked inputs")
        );
    }

    #[test]
    fn explicit_std_check_loads_selected_declarations_without_dependency_batches() {
        let prefix = "examples/specification/check/portable-path-pure-calls/";
        let root = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../..")
            .join(prefix);
        let manifest = root.join("case.toml");
        let project = single_main_project(manifest.to_str().unwrap(), root.to_str().unwrap(), true)
            .unwrap()
            .unwrap();
        let mut buffer = Vec::new();
        write_project_sources(&mut buffer, &project, &["main.veln"], prefix, None).unwrap();
        let facts = String::from_utf8(buffer).unwrap();
        let paths: Vec<_> = facts
            .lines()
            .filter(|line| line.starts_with("fact(source("))
            .collect();
        assert_eq!(paths, [format!("fact(source('{prefix}main.veln',0)).")]);
        let declaration = facts
            .lines()
            .filter_map(|line| line.strip_prefix("fact(external_signature("))
            .find_map(|line| line.split_once(",'path.veln','parse',"))
            .filter(|(_, signature)| signature.contains("'std::path::Path'"))
            .map(|(key, _)| key)
            .expect("the explicitly imported path module supplies its parse signature");
        assert!(facts.lines().any(|line| {
            line.starts_with("fact(decision(")
                && line.contains(&format!(
                    ",'portable::parse',some({declaration}),true,true,"
                ))
        }));
    }

    #[test]
    fn single_main_observation_requires_exact_case_inputs() {
        let root = Path::new("case");
        let case = root.join("case.toml");
        for (name, selection, expected) in [
            ("single input", r#"["run", "main", "main.veln"]"#, true),
            (
                "program argument is not a source input",
                r#"["run", "main", "main.veln", "--", "other.veln"]"#,
                true,
            ),
            ("different file", r#"["run", "main", "other.veln"]"#, false),
            ("directory input", r#"["run", "main", "."]"#, false),
            (
                "extra input",
                r#"["run", "main", "main.veln", "other.veln"]"#,
                false,
            ),
            (
                "different command root",
                "[\"run\", \"main\", \"main.veln\"]\ncwd = \"nested\"",
                false,
            ),
        ] {
            let text = format!("command = {selection}\n");
            let manifest = CaseManifest::parse_for_source_selection(&case, &text).unwrap();
            assert_eq!(selects_only_main(&manifest, root), expected, "{name}");
        }
    }
}
