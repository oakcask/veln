use super::division_outlining::DivisionOutline;
use super::*;

const MAX_IMMEDIATE_SITE: usize = u16::MAX as usize;

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum DivisionEncoding {
    Inline,
    Immediate,
    Helper,
}

pub(super) struct DivisionSite {
    file: String,
    coordinates: [[u32; 3]; 3],
}

impl DivisionSite {
    pub(super) fn new(left: &IrExpr, right: &IrExpr) -> Self {
        let coordinates = [right.span.start, right.span.end, left.span.start]
            .map(|pos| [pos.line as u32, pos.column as u32, pos.offset as u32]);
        Self {
            file: right.span.file.as_str().to_string(),
            coordinates,
        }
    }
}

#[derive(Default)]
pub(super) struct DivisionSites {
    files: Vec<u8>,
    file_indices: HashMap<String, u32>,
    sites: Vec<u8>,
    len: usize,
}

// A layout attempt can reject one class and still examine its siblings.
// Site IDs and patch offsets from that class must not reach another class.
pub(super) struct ClassDivisionSites {
    first_site: usize,
    sites: Vec<DivisionSite>,
    helper_methods: Vec<DivisionHelperCalls>,
    outline_calls: Vec<OutlineCall>,
}

struct OutlineCall {
    caller: usize,
    callee: usize,
    operand: usize,
}

struct DivisionHelperCalls {
    method_index: usize,
    calls: Vec<DivisionHelperCall>,
}

pub(super) struct DivisionHelperCall {
    // Outlined sites have IDs but no helper operands in the caller.
    site: usize,
    operand: usize,
}

impl DivisionSites {
    pub(super) fn for_class(&self) -> ClassDivisionSites {
        ClassDivisionSites {
            first_site: self.len,
            sites: Vec::new(),
            helper_methods: Vec::new(),
            outline_calls: Vec::new(),
        }
    }

    pub(super) fn extend(&mut self, sites: Vec<DivisionSite>) {
        for site in sites {
            self.len += 1;
            let next_index = self.file_indices.len() as u32;
            let file_index = self
                .file_indices
                .entry(site.file)
                .or_insert_with_key(|file| {
                    write_text(&mut self.files, file);
                    next_index
                });
            write_u32(&mut self.sites, *file_index);
            // Divisor start/end and operation start. Both spans share their end.
            for coordinate in site.coordinates.into_iter().flatten() {
                write_u32(&mut self.sites, coordinate);
            }
        }
    }

    pub(super) fn emit(
        self,
        options: &SanitizedOptions,
        classes: &mut Vec<JvmClassFile>,
    ) -> Result<(), JvmBackendError> {
        if self.sites.is_empty() {
            return Ok(());
        }
        let mut contents = Vec::new();
        write_u32(&mut contents, self.file_indices.len() as u32);
        contents.extend(self.files);
        contents.extend(self.sites);
        // The runtime reads this as a resource (see division_sites.java.inc).
        // Reserve a suffix shorter than the mandatory function adapters'
        // `$fn_…`, so location data does not shrink the filename budget.
        let name = format!("{}$D", options.program_class);
        classes.push(JvmClassFile {
            path: format!("{name}.class"),
            contents: ClassBuilder::new(&name)
                .finish_with_attribute(Some(("VelnDivisionSites", &contents)))?,
        });
        Ok(())
    }
}

impl ClassDivisionSites {
    pub(super) fn has_helpers(&self) -> bool {
        !self.helper_methods.is_empty()
    }

    pub(super) fn next_site(&self) -> usize {
        self.first_site + self.sites.len()
    }

    pub(super) fn extend(
        &mut self,
        sites: Vec<DivisionSite>,
        method_index: usize,
        calls: Vec<DivisionHelperCall>,
    ) {
        if !calls.is_empty() {
            self.helper_methods.push(DivisionHelperCalls {
                method_index,
                calls,
            });
        }
        self.sites.extend(sites);
    }

    pub(super) fn add_outlines(
        &mut self,
        class: &mut ClassBuilder,
        caller: usize,
        outlines: Vec<DivisionOutline>,
    ) {
        for DivisionOutline { method, operand } in outlines {
            self.outline_calls.push(OutlineCall {
                caller,
                callee: class.methods.len(),
                operand,
            });
            class.add_method(method);
        }
    }

    pub(super) fn link_calls(
        self,
        class: &mut ClassBuilder,
        runtime: &str,
    ) -> Result<Vec<DivisionSite>, JvmBackendError> {
        // Link only after body emission. A new method reference must not
        // change ldc widths between the size probe and the final layout.
        for OutlineCall {
            caller,
            callee,
            operand,
        } in self.outline_calls
        {
            let callee = &class.methods[callee];
            let method_ref = class.constant_pool.borrow_mut().methodref(
                &class.name,
                &callee.name,
                &callee.descriptor,
            );
            class.methods[caller].code[operand..operand + 2]
                .copy_from_slice(&method_ref.to_be_bytes());
        }
        let descriptor = object_method_descriptor(2);
        for calls in self.helper_methods {
            for DivisionHelperCall { site, operand } in calls.calls {
                let name = format!("$divide{site}");
                // The body layout is fixed. Intern the whole reference now so
                // its entries cannot widen ldc instructions in any body.
                let method_ref =
                    class
                        .constant_pool
                        .borrow_mut()
                        .methodref(&class.name, &name, &descriptor);
                class.methods[calls.method_index].code[operand..operand + 2]
                    .copy_from_slice(&method_ref.to_be_bytes());
                let max_stack = if site <= MAX_IMMEDIATE_SITE { 3 } else { 4 };
                let mut code =
                    MethodCode::with_max_stack(Rc::clone(&class.constant_pool), max_stack);
                code.aload(0);
                code.aload(1);
                emit_immediate_site_token(&mut code, site);
                invoke_divide_at(&mut code, runtime);
                if let Some(error) = class.constant_pool.borrow().error() {
                    return Err(error);
                }
                code.op(0xb0);
                class.add_method(MethodInfo {
                    access_flags: 0x000a,
                    name,
                    descriptor: descriptor.clone(),
                    max_stack: code.max_stack,
                    max_locals: code.max_locals,
                    code: code.code,
                    exceptions: code.exceptions,
                });
            }
        }
        Ok(self.sites)
    }
}

pub(super) fn emit_located_divide(code: &mut MethodCode, runtime: &str, site: usize) {
    // Use the full signed immediate range before using pool entries. The
    // runtime decodes negative tokens as unsigned 16-bit site IDs.
    if site <= MAX_IMMEDIATE_SITE || code.division_encoding == DivisionEncoding::Immediate {
        emit_immediate_site_token(code, site);
    } else {
        code.ldc_division_site(site as i32);
    }
    invoke_divide_at(code, runtime);
}

fn emit_immediate_site_token(code: &mut MethodCode, site: usize) {
    if site <= MAX_IMMEDIATE_SITE {
        code.push_i32(i32::from(site as i16));
        return;
    }
    // In a compact helper or an outlined layout, assemble the token
    // without spending one constant-pool entry per high site.
    code.push_i32(i32::from((site >> 16) as i16));
    code.push_i32(16);
    code.op(0x78); // ishl
    code.push_i32(i32::from(site as i16));
    code.op(0x92); // i2c: zero-extend the low half
    code.op(0x80); // ior
}

fn invoke_divide_at(code: &mut MethodCode, runtime: &str) {
    code.invokestatic(
        runtime,
        "divideAt",
        "(Ljava/lang/Object;Ljava/lang/Object;I)Ljava/lang/Object;",
    );
}

pub(super) fn emit_divide_helper_call(code: &mut MethodCode, site: usize) {
    code.op(0xb8); // invokestatic, with a fixed-width reference resolved at class finish
    code.division_helper_calls.push(DivisionHelperCall {
        site,
        operand: code.code.len(),
    });
    write_u16(&mut code.code, 0);
}

pub(super) fn is_located_division(op: BinaryOp, right: &IrExpr) -> bool {
    op == BinaryOp::Divide && right.ty == CoreType::int()
}

// Only needed on a shared layout limit. Walk executable bodies, not the
// separate contract and schema expression forms.
pub(super) fn region_has_located_division(body: &[IrStmt]) -> bool {
    for stmt in body {
        match &stmt.kind {
            IrStmtKind::Return { value } => return expr_has_located_division(value),
            _ if stmt_has_located_division(stmt) => return true,
            _ => {}
        }
    }
    false
}

fn stmt_has_located_division(stmt: &IrStmt) -> bool {
    match &stmt.kind {
        IrStmtKind::Let { value, .. }
        | IrStmtKind::Expr { value }
        | IrStmtKind::Return { value } => expr_has_located_division(value),
        IrStmtKind::Defer(block) => block.body.iter().any(stmt_has_located_division),
    }
}

fn expr_has_located_division(expr: &IrExpr) -> bool {
    match &expr.kind {
        IrExprKind::Binary { op, left, right } => {
            is_located_division(*op, right)
                || expr_has_located_division(left)
                || expr_has_located_division(right)
        }
        IrExprKind::Call { target, args } => call_has_located_division(target, args),
        IrExprKind::ResultOk(value)
        | IrExprKind::ResultErr(value)
        | IrExprKind::OptionSome(value)
        | IrExprKind::Try(value)
        | IrExprKind::Prefix { expr: value, .. }
        | IrExprKind::FieldAccess { base: value, .. } => expr_has_located_division(value),
        IrExprKind::ListCons { head, tail } => {
            expr_has_located_division(head) || expr_has_located_division(tail)
        }
        IrExprKind::AdtVariant { payloads, .. }
        | IrExprKind::List(payloads)
        | IrExprKind::Perform { args: payloads, .. } => {
            payloads.iter().any(expr_has_located_division)
        }
        IrExprKind::Record(fields) => fields
            .iter()
            .any(|field| expr_has_located_division(&field.value)),
        IrExprKind::Dict(entries) => entries.iter().any(|entry| {
            expr_has_located_division(&entry.key) || expr_has_located_division(&entry.value)
        }),
        IrExprKind::Match { scrutinee, arms } => {
            expr_has_located_division(scrutinee)
                || arms.iter().any(|arm| expr_has_located_division(&arm.value))
        }
        IrExprKind::Handle { entries, body } => handled_body_has_located_division(entries, body),
        IrExprKind::CleanupRegion { region } => region_has_located_division(region),
        IrExprKind::Local(_)
        | IrExprKind::ModuleValue(_)
        | IrExprKind::BoolLiteral(_)
        | IrExprKind::StringLiteral(_)
        | IrExprKind::IntLiteral(_)
        | IrExprKind::IntConstant(_)
        | IrExprKind::FloatLiteral(_)
        | IrExprKind::Unit
        | IrExprKind::OptionNone
        | IrExprKind::ListNil
        | IrExprKind::FunctionValue { .. } => false,
    }
}

fn handled_body_has_located_division(entries: &[IrHandlerApplication], body: &IrExpr) -> bool {
    entries
        .iter()
        .any(|entry| entry.context_args.iter().any(expr_has_located_division))
        || expr_has_located_division(body)
}

fn call_has_located_division(target: &IrCallTarget, args: &[IrExpr]) -> bool {
    args.iter().any(expr_has_located_division)
        || match target {
            IrCallTarget::CallsiteValue { callsite, .. } => expr_has_located_division(callsite),
            IrCallTarget::CallbackBoundary { callsite, .. }
                if args
                    .iter()
                    .any(|arg| matches!(arg.ty, CoreType::Function { .. })) =>
            {
                expr_has_located_division(callsite)
            }
            _ => false,
        }
}

fn write_text(output: &mut Vec<u8>, text: &str) {
    write_u32(output, text.len() as u32);
    output.extend_from_slice(text.as_bytes());
}
