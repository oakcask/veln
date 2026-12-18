use std::{
    collections::HashSet,
    hash::{Hash, Hasher},
    io::{self, Write},
};

use veln_ast::{
    BodyLine, BodyLineKind, Expr, ExprKind, HandlerApplication, MatchArm, Pattern, PatternKind,
};
use veln_sema::typing_oracle::observations::{
    Body, Declaration, EffectSignatureGap, Evidence, HandlerEntryObservation,
    HandlerSelectionFailure, SchemaCallable, SchemaDirection, SchemaShape, SchemeAliasSource,
};
use veln_source::{LineCol, SourceSpan};

use super::{declaration_key, module_value_key, payload_list, terms::*};

pub(super) struct ExpressionFacts<'a> {
    body: &'a Body,
    refusals: IntegerOperandRefusals<'a>,
}

impl<'a> ExpressionFacts<'a> {
    pub(super) fn new(body: &'a Body) -> Self {
        Self {
            body,
            refusals: integer_operand_refusals(body),
        }
    }

    pub(super) fn write_tree(
        &self,
        out: &mut impl Write,
        owner: u32,
        root: &Expr,
    ) -> io::Result<()> {
        let mut stack = vec![(root, false)];
        while let Some((expr, piped)) = stack.pop() {
            let start = stack.len();
            let injected = pipeline_call_child(expr);
            expr.for_each_child(&mut |child| stack.push((child, injected == Some(child.node_id))));
            let children = list(
                stack[start..]
                    .iter()
                    .map(|(c, _)| c.node_id.as_u32().to_string()),
            );
            stack[start..].reverse();
            let b = self.body;
            write_node(out, owner, expr, &children, b)?;
            write_annotation_and_refusals(out, expr, b, &self.refusals)?;
            write_scope_forms(out, expr, b)?;
            write_references(out, expr, b)?;
            write_constructor(out, expr, b)?;
            write_schema(out, expr, b)?;
            write_performed_operation(out, expr, b)?;
            write_call(out, expr, piped, b)?;
        }
        Ok(())
    }
}

fn pipeline_call_child(e: &Expr) -> Option<veln_ast::NodeId> {
    let ExprKind::Binary {
        op: veln_ast::BinaryOp::PipeGreater,
        right,
        ..
    } = &e.kind
    else {
        return None;
    };
    if matches!(&right.kind, ExprKind::Call { callee, .. } if matches!(callee.kind, ExprKind::NamePath { .. }))
    {
        return Some(right.node_id);
    }
    None
}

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
        NamePath { segments, .. } => return name_form(expr, segments, body),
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

// The expression tree flattens deferred statements into the enclosing body.
// Preserve their syntax separately, including registrations within registrations.
pub(super) fn defer_layout(
    out: &mut impl Write,
    container: u32,
    body: &[BodyLine],
) -> io::Result<()> {
    if body
        .iter()
        .any(|line| matches!(line.kind, BodyLineKind::Defer { .. }))
    {
        write!(out, "fact(defer_layout({container},")?;
        write_statement_layout(out, body)?;
        writeln!(out, ")).")?;
    }
    Ok(())
}

fn write_statement_layout(out: &mut impl Write, body: &[BodyLine]) -> io::Result<()> {
    write!(out, "[")?;
    for (index, line) in body.iter().enumerate() {
        if index > 0 {
            write!(out, ",")?;
        }
        match &line.kind {
            BodyLineKind::Let { expr, .. } | BodyLineKind::Expr { expr } => {
                write!(out, "line({})", expr.node_id.as_u32())?;
            }
            BodyLineKind::Defer { body, .. } => {
                write!(out, "defer(")?;
                write_statement_layout(out, body)?;
                write!(out, ")")?;
            }
        }
    }
    write!(out, "]")
}

// Deferred lines share the enclosing expression walk. Mark only direct
// roots here; their descendants are already connected by child IDs.
pub(super) fn deferred_roots(out: &mut impl Write, body: &[BodyLine]) -> io::Result<()> {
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

fn name_form(expr: &Expr, segments: &[String], body: &Body) -> String {
    if let [name] = segments
        && let Some(key) = body.local_references.get(&expr.node_id)
    {
        return format!("local({},{})", atom(key), atom(name));
    }
    format!("name({})", atoms(segments))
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

// Index final diagnostics once per body. Use SourceSpan equality, including
// generated origins, and leave the output order to the expression walk.
#[derive(PartialEq, Eq)]
struct OperandSpan<'a>(&'a SourceSpan);

impl Hash for OperandSpan<'_> {
    fn hash<H: Hasher>(&self, state: &mut H) {
        fn coordinates(pos: LineCol) -> (usize, usize, usize) {
            (pos.line, pos.column, pos.offset)
        }
        let span = self.0;
        span.file.hash(state);
        coordinates(span.start).hash(state);
        coordinates(span.end).hash(state);
        span.original_path().hash(state);
        span.original_start().map(coordinates).hash(state);
        span.original_end().map(coordinates).hash(state);
    }
}

type IntegerOperandRefusals<'a> = HashSet<(&'static str, OperandSpan<'a>)>;

fn integer_operand_refusals(body: &Body) -> IntegerOperandRefusals<'_> {
    body.refused_integer_operands
        .iter()
        .map(|(reason, span)| (*reason, OperandSpan(span)))
        .collect()
}

// Export lexical magnitudes, not the compiler's evaluation of a divisor.
fn integer_evidence(
    out: &mut impl Write,
    e: &Expr,
    refusals: &IntegerOperandRefusals<'_>,
) -> io::Result<()> {
    if let ExprKind::IntLiteral(text) = &e.kind
        && let Ok(integer) = veln_literals::parse_integer_literal(text)
    {
        writeln!(
            out,
            "fact(operator_integer_token({},{})).",
            e.node_id.as_u32(),
            integer.value
        )?;
    }
    if let ExprKind::Binary { op, right, .. } = &e.kind {
        write_refused_integer_operand(out, *op, right, refusals)?;
    }
    Ok(())
}

fn write_refused_integer_operand(
    out: &mut impl Write,
    op: veln_ast::BinaryOp,
    operand: &Expr,
    refusals: &IntegerOperandRefusals<'_>,
) -> io::Result<()> {
    use veln_ast::BinaryOp;
    let reason = match op {
        BinaryOp::Divide => "type.division_by_zero",
        BinaryOp::Remainder => "type.remainder_by_zero",
        BinaryOp::ShiftLeft | BinaryOp::ShiftRight | BinaryOp::ShiftRightLogical => {
            "type.invalid_shift_count"
        }
        _ => return Ok(()),
    };
    if !refusals.contains(&(reason, OperandSpan(&operand.span))) {
        return Ok(());
    }
    let id = operand.node_id.as_u32();
    match op {
        BinaryOp::Divide | BinaryOp::Remainder => {
            writeln!(out, "fact(refused_divisor({id},'{op:?}')).")
        }
        _ => writeln!(
            out,
            "fact(refused_literal_operand({id},shift_out_of_range))."
        ),
    }
}

fn write_node(
    out: &mut impl Write,
    owner: u32,
    e: &Expr,
    children: &str,
    b: &Body,
) -> io::Result<()> {
    let key = e.node_id;
    let id = key.as_u32();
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
    Ok(())
}

fn write_annotation_and_refusals(
    out: &mut impl Write,
    e: &Expr,
    b: &Body,
    refusals: &IntegerOperandRefusals<'_>,
) -> io::Result<()> {
    let key = e.node_id;
    let id = key.as_u32();
    if let Some(annotation) = b.resolved_local_annotations.get(&key) {
        writeln!(
            out,
            "fact(resolved_local_annotation({id},{})).",
            ty(annotation)
        )?;
    }
    integer_evidence(out, e, refusals)?;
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
    Ok(())
}

fn write_scope_forms(out: &mut impl Write, e: &Expr, b: &Body) -> io::Result<()> {
    match &e.kind {
        ExprKind::Match { arms, .. } => write_match_arms(out, e, arms, b),
        ExprKind::Handle { entries, .. } => write_handler_entries(out, e, entries, b),
        ExprKind::Begin { body, .. } | ExprKind::BranchBody { body, .. } => {
            defer_layout(out, e.node_id.as_u32(), body)?;
            nested_lets(out, body)
        }
        _ => Ok(()),
    }
}

fn write_match_arms(out: &mut impl Write, e: &Expr, arms: &[MatchArm], b: &Body) -> io::Result<()> {
    let id = e.node_id.as_u32();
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
    Ok(())
}

fn write_handler_entries(
    out: &mut impl Write,
    e: &Expr,
    entries: &[HandlerApplication],
    b: &Body,
) -> io::Result<()> {
    let key = e.node_id;
    let id = key.as_u32();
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
                    HandlerSelectionFailure::PrivateCompanionTarget => "private_companion_target",
                    HandlerSelectionFailure::QuarantinedImportTarget => "quarantined_import",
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
    Ok(())
}

fn write_references(out: &mut impl Write, e: &Expr, b: &Body) -> io::Result<()> {
    let key = e.node_id;
    let id = key.as_u32();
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
    Ok(())
}

fn write_constructor(out: &mut impl Write, e: &Expr, b: &Body) -> io::Result<()> {
    let key = e.node_id;
    let id = key.as_u32();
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
    Ok(())
}

fn write_schema(out: &mut impl Write, e: &Expr, b: &Body) -> io::Result<()> {
    let key = e.node_id;
    let id = key.as_u32();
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
    Ok(())
}

fn write_performed_operation(out: &mut impl Write, e: &Expr, b: &Body) -> io::Result<()> {
    let key = e.node_id;
    let id = key.as_u32();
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
    Ok(())
}

fn write_call(out: &mut impl Write, e: &Expr, piped: bool, b: &Body) -> io::Result<()> {
    let key = e.node_id;
    let id = key.as_u32();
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
                Some(origin) => format!("some({})", declaration_key(origin).expect("source key")),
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
    Ok(())
}
