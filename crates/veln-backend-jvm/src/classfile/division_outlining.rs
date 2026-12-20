use super::local_bindings::LocalBindings;
use super::*;

// Pick useful chunks that fit even with full-width location tokens. The
// enclosing method is laid out and checked again with the cuts in place.
pub(super) const MIN_OUTLINE_BYTES: usize = 4_096;
const MAX_OUTLINE_BYTES: usize = 49_152;

#[derive(Clone, Copy)]
pub(super) enum OutlinePolicy {
    LargeRegions,
    SavePoolSlots,
}

impl OutlinePolicy {
    fn accepts(self, shape: Shape) -> bool {
        if shape.bytes > MAX_OUTLINE_BYTES {
            return false;
        }
        match self {
            Self::LargeRegions => shape.bytes >= MIN_OUTLINE_BYTES,
            Self::SavePoolSlots => {
                // A per-site helper costs a name, name-and-type, and method
                // reference. One outline uses those same three entries and
                // at most one new descriptor. The owner and divideAt target
                // are shared. A profitable cut replaces multiple 3-byte
                // calls by one call plus at most two captured local loads.
                const SLOTS_PER_HELPER: usize = 3;
                const SLOTS_PER_OUTLINE: usize = 4;
                shape.sites * SLOTS_PER_HELPER > SLOTS_PER_OUTLINE
            }
        }
    }
}

pub(super) struct DivisionOutliner {
    owner: String,
    policy: OutlinePolicy,
    // Scoped to one source expression and its emission. Deferred bodies may
    // be cloned and emitted at several points, so do not keep their addresses.
    shapes: HashMap<*const IrExpr, Option<Shape>>,
}

impl DivisionOutliner {
    pub(super) fn new(owner: &str, policy: OutlinePolicy) -> Self {
        Self {
            owner: owner.to_string(),
            policy,
            shapes: HashMap::new(),
        }
    }
}

impl FunctionBytecodeEmitter<'_, '_> {
    pub(super) fn emit_outline_candidate(&mut self, code: &mut MethodCode, expr: &IrExpr) {
        let outliner = self.division_outliner.as_mut().expect("outline layout");
        let mut enclosing_shapes = None;
        let shape = match outliner.shapes.get(&std::ptr::from_ref(expr)) {
            Some(shape) => *shape,
            None => {
                // A node behind a non-relocatable operation was not measured
                // with its parent. Plan it independently, without moving the
                // intervening operation or keeping pointers into its body.
                enclosing_shapes = Some(std::mem::take(&mut outliner.shapes));
                measure(expr, &mut outliner.shapes)
            }
        };
        if let Some(shape) = shape
            && outliner.policy.accepts(shape)
            && let Some(captures) = captures(expr)
        {
            self.emit_division_outline(code, expr, shape, captures);
        } else {
            self.emit_expr_body(code, expr);
        }
        if let Some(shapes) = enclosing_shapes {
            self.division_outliner
                .as_mut()
                .expect("outline layout")
                .shapes = shapes;
        }
    }

    fn emit_division_outline(
        &mut self,
        caller: &mut MethodCode,
        expr: &IrExpr,
        shape: Shape,
        captures: Vec<&str>,
    ) {
        let first_site = caller.first_division_site + caller.division_sites.len();
        let name = format!("$quotient{first_site}");
        let descriptor = object_method_descriptor(captures.len());
        let outliner = self.division_outliner.take().expect("outline layout");
        let mut code = caller.fragment(shape.stack);
        code.first_division_site = first_site;
        code.division_encoding = DivisionEncoding::Immediate;
        let mut locals = BTreeMap::new();
        for (slot, name) in captures.into_iter().enumerate() {
            caller.aload(self.local_slot(name));
            locals.insert(name.to_string(), slot as u16);
        }
        let locals = std::mem::replace(&mut self.locals, LocalBindings::new(locals));
        // Emit only the expression, not a function entry/return, so there is
        // no extra cancellation checkpoint or contract check. Its call sits
        // inside the original exception/cleanup range. Both operands and all
        // nested calls still execute once, in their original order.
        self.emit_expr_body(&mut code, expr);
        self.locals = locals;
        caller.invokestatic(&outliner.owner, &name, &descriptor);
        self.division_outliner = Some(outliner);
        code.op(0xb0);
        caller.division_sites.extend(code.division_sites);
        caller.division_outlines.push(MethodInfo {
            access_flags: 0x000a,
            name,
            descriptor,
            max_stack: code.max_stack,
            max_locals: code.max_locals,
            code: code.code,
            exceptions: code.exceptions,
        });
    }
}

#[derive(Clone, Copy)]
struct Shape {
    bytes: usize,
    stack: usize,
    sites: usize,
}

impl Shape {
    fn leaf(bytes: usize, stack: usize) -> Self {
        Self {
            bytes,
            stack,
            sites: 0,
        }
    }
}

fn measure(expr: &IrExpr, shapes: &mut HashMap<*const IrExpr, Option<Shape>>) -> Option<Shape> {
    let shape = match &expr.kind {
        IrExprKind::Binary { op, left, right }
            if division_sites::is_located_division(*op, right) =>
        {
            let left = measure(left, shapes);
            let right = measure(right, shapes);
            left.zip(right).map(|(left, right)| Shape {
                bytes: 14 + left.bytes + right.bytes,
                stack: left.stack.max(1 + right.stack).max(4),
                sites: 1 + left.sites + right.sites,
            })
        }
        IrExprKind::Call {
            target: IrCallTarget::Function(_),
            args,
        } => {
            let mut shape = Some(Shape::leaf(3, 1));
            for (index, arg) in args.iter().enumerate() {
                let arg = measure(arg, shapes);
                shape = shape.zip(arg).map(|(call, arg)| Shape {
                    bytes: call.bytes + arg.bytes,
                    stack: call.stack.max(index + arg.stack),
                    sites: call.sites + arg.sites,
                });
            }
            shape
        }
        // Keep the field read at its original point in operand evaluation.
        IrExprKind::ModuleValue(_) => Some(Shape::leaf(3, 1)),
        IrExprKind::Local(_) => Some(Shape::leaf(2, 1)),
        IrExprKind::IntLiteral(_) | IrExprKind::IntConstant(_) => Some(Shape::leaf(6, 2)),
        // Only straight-line evaluation of divisions, direct calls, and inputs
        // is relocatable here. Never move control flow, handlers, or defers.
        _ => None,
    };
    shapes.insert(std::ptr::from_ref(expr), shape);
    shape
}

fn captures(expr: &IrExpr) -> Option<Vec<&str>> {
    fn collect<'a>(expr: &'a IrExpr, names: &mut Vec<&'a str>) -> bool {
        match &expr.kind {
            IrExprKind::Binary { left, right, .. } => collect(left, names) && collect(right, names),
            IrExprKind::Call { args, .. } => args.iter().all(|arg| collect(arg, names)),
            IrExprKind::Local(name) if !names.contains(&name.as_str()) => {
                // Do not require extra caller stack space: a division already
                // uses two operand slots, so pass at most two immutable locals.
                if names.len() == 2 {
                    return false;
                }
                names.push(name);
                true
            }
            _ => true,
        }
    }
    let mut names = Vec::new();
    collect(expr, &mut names).then_some(names)
}
