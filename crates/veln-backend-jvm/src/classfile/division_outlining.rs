use super::local_bindings::LocalBindings;
use super::*;

mod caller_space;
use caller_space::CallerLayout;
pub(super) use caller_space::CallerSpace;

// Leave one byte for the outline return, even with full-width site tokens.
const MAX_OUTLINE_BYTES: usize = u16::MAX as usize - 1;
pub(super) const MIN_OUTLINE_BYTES: usize = 4_096;
const MAX_PACKED_OUTLINE_BYTES: usize = 49_152;

#[derive(Clone, Copy)]
pub(super) enum OutlinePolicy {
    LargeRegions,
    SavePoolSlots,
    RecoverCallerSpace,
}

impl OutlinePolicy {
    fn accepts(self, shape: &Shape) -> bool {
        if shape.bytes > MAX_PACKED_OUTLINE_BYTES {
            return false;
        }
        match self {
            Self::LargeRegions => shape.bytes >= MIN_OUTLINE_BYTES,
            Self::RecoverCallerSpace => unreachable!("caller recovery uses measured sizes"),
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

pub(super) struct DivisionOutline {
    pub(super) method: MethodInfo,
    pub(super) operand: usize,
}

pub(super) struct DivisionOutliner {
    mode: OutlineMode,

    // Scoped to one source expression and its emission. Deferred bodies may
    // be cloned and emitted at several points, so do not keep their addresses.
    shapes: HashMap<*const IrExpr, Option<Shape>>,
}

enum OutlineMode {
    Divisions(OutlinePolicy),
    MeasureRegions,
    ApplyLayout { layout: CallerLayout, next: usize },
}

impl DivisionOutliner {
    pub(super) fn divisions(policy: OutlinePolicy) -> Self {
        Self::new(OutlineMode::Divisions(policy))
    }

    pub(super) fn measure_regions() -> Self {
        Self::new(OutlineMode::MeasureRegions)
    }

    pub(super) fn apply_layout(layout: CallerLayout) -> Self {
        Self::new(OutlineMode::ApplyLayout { layout, next: 0 })
    }

    pub(super) fn uses_site_helper(&self, site: usize) -> bool {
        match &self.mode {
            OutlineMode::ApplyLayout { layout, .. } => layout.helpers[site],
            _ => false,
        }
    }

    fn new(mode: OutlineMode) -> Self {
        Self {
            mode,
            shapes: HashMap::new(),
        }
    }

    pub(super) fn measures_regions(&self) -> bool {
        matches!(self.mode, OutlineMode::MeasureRegions)
    }

    fn recovers_caller_space(&self) -> bool {
        !matches!(self.mode, OutlineMode::Divisions(_))
    }

    pub(super) fn considers(&self, expr: &IrExpr) -> bool {
        match &expr.kind {
            IrExprKind::Binary { op, left, right } => {
                division_sites::is_located_division(*op, right)
                    || (self.recovers_caller_space() && is_integer_addition(*op, left, right))
            }
            IrExprKind::Call {
                target: IrCallTarget::Function(_),
                args,
            } => self.recovers_caller_space() && !args.is_empty(),
            IrExprKind::Prefix {
                op: PrefixOp::Negate,
                expr,
            } => self.recovers_caller_space() && expr.ty == CoreType::int(),
            _ => false,
        }
    }
}

impl FunctionBytecodeEmitter<'_, '_> {
    pub(super) fn emit_outline_candidate(&mut self, code: &mut MethodCode, expr: &IrExpr) {
        let outliner = self.division_outliner.as_mut().expect("outline layout");
        let recovers_caller_space = outliner.recovers_caller_space();
        let mut enclosing_shapes = None;
        let shape = match outliner.shapes.get(&std::ptr::from_ref(expr)) {
            Some(shape) => shape.clone(),
            None => {
                // A node behind a non-relocatable operation was not measured
                // with its parent. Plan it independently, without moving the
                // intervening operation or keeping pointers into its body.
                enclosing_shapes = Some(std::mem::take(&mut outliner.shapes));
                measure(expr, recovers_caller_space, &mut outliner.shapes)
            }
        };
        let eligible = shape.filter(|shape| match outliner.mode {
            OutlineMode::Divisions(policy) => policy.accepts(shape),
            // A single simple division already has a compact site helper.
            // Avoid trading large sets of isolated helpers for almost as
            // many outlines instead of moving substantial regions.
            _ => shape.bytes <= MAX_OUTLINE_BYTES && (shape.calls_with_args || shape.sites > 1),
        });
        if let Some(shape) = eligible {
            self.handle_outline_candidate(code, expr, shape);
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

    fn handle_outline_candidate(&mut self, code: &mut MethodCode, expr: &IrExpr, shape: Shape) {
        let mut outliner = self.division_outliner.take().expect("outline layout");
        match &mut outliner.mode {
            OutlineMode::Divisions(_) => {
                let first_site = code.first_division_site + code.division_sites.len();
                self.emit_outline(code, expr, shape, format!("$quotient{first_site}"));
            }
            OutlineMode::MeasureRegions => {
                let start = code.mark();
                let replacement = 3 + shape
                    .captures()
                    .map(|name| if self.local_slot(name) < 4 { 1 } else { 2 })
                    .sum::<usize>();
                // Use disjoint maximal regions, in emission order. Their
                // descendants use inline tokens even if the region stays put.
                let mut space = code.caller_space.take().expect("caller space probe");
                self.emit_expr_body(code, expr);
                space.record_region(start..code.mark(), replacement);
                code.caller_space = Some(space);
            }
            OutlineMode::ApplyLayout { layout, next } => {
                if layout.regions[*next] {
                    let name = format!("$region{}_{}", code.first_division_site, *next);
                    self.emit_outline(code, expr, shape, name);
                } else {
                    self.emit_expr_body(code, expr);
                }
                *next += 1;
            }
        }
        self.division_outliner = Some(outliner);
    }

    fn emit_outline(&mut self, caller: &mut MethodCode, expr: &IrExpr, shape: Shape, name: String) {
        let first_site = caller.first_division_site + caller.division_sites.len();
        let descriptor = object_method_descriptor(shape.captures().count());
        let mut code = caller.fragment(shape.stack);
        code.first_division_site = first_site;
        code.division_encoding = DivisionEncoding::Immediate;
        let mut locals = BTreeMap::new();
        for (slot, name) in shape.captures().enumerate() {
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
        caller.op(0xb8); // invokestatic, resolved after emitting the class bodies
        let operand = caller.mark();
        write_u16(&mut caller.code, 0);
        code.op(0xb0);
        caller.division_sites.extend(code.division_sites);
        caller.division_outlines.push(DivisionOutline {
            operand,
            method: MethodInfo {
                access_flags: 0x000a,
                name,
                descriptor,
                max_stack: code.max_stack,
                max_locals: code.max_locals,
                code: code.code,
                exceptions: code.exceptions,
            },
        });
    }
}

#[derive(Clone)]
struct Shape {
    bytes: usize,
    stack: usize,
    sites: usize,
    calls_with_args: bool,
    captures: [Option<Rc<str>>; 2],
}

impl Shape {
    fn leaf(bytes: usize, stack: usize) -> Self {
        Self {
            bytes,
            stack,
            sites: 0,
            calls_with_args: false,
            captures: [None, None],
        }
    }

    fn binary_operator(is_division: bool) -> Self {
        if is_division {
            // A full token plus divideAt uses at most 14 bytes and
            // needs up to two slots above the operands.
            Self {
                sites: 1,
                ..Self::leaf(14, 4)
            }
        } else {
            Self::leaf(3, 2) // ordinary add runtime call
        }
    }

    fn local_read(name: &str) -> Self {
        Self {
            captures: [Some(Rc::from(name)), None],
            ..Self::leaf(2, 1)
        }
    }

    fn captures(&self) -> impl Iterator<Item = &str> {
        self.captures.iter().flatten().map(Rc::as_ref)
    }

    fn include(mut self, child: Self, stack_base: usize) -> Option<Self> {
        self.bytes += child.bytes;
        self.stack = self.stack.max(stack_base + child.stack);
        self.sites += child.sites;
        self.calls_with_args |= child.calls_with_args;
        for name in child.captures.into_iter().flatten() {
            if !self.captures().any(|capture| capture == name.as_ref()) {
                // Pass at most two immutable locals. An eligible expression
                // that references two different locals already has at least
                // two operands live at some point in its evaluation.
                *self.captures.iter_mut().find(|slot| slot.is_none())? = Some(name);
            }
        }
        Some(self)
    }
}

fn is_integer_addition(op: BinaryOp, left: &IrExpr, right: &IrExpr) -> bool {
    op == BinaryOp::Add && left.ty == CoreType::int() && right.ty == CoreType::int()
}

fn measure(
    expr: &IrExpr,
    recovers_caller_space: bool,
    shapes: &mut HashMap<*const IrExpr, Option<Shape>>,
) -> Option<Shape> {
    let shape = match &expr.kind {
        IrExprKind::Binary { op, left, right }
            if division_sites::is_located_division(*op, right)
                || (recovers_caller_space && is_integer_addition(*op, left, right)) =>
        {
            let left_shape = measure(left, recovers_caller_space, shapes);
            let right_shape = measure(right, recovers_caller_space, shapes);
            let operator = Shape::binary_operator(division_sites::is_located_division(*op, right));
            left_shape
                .zip(right_shape)
                .and_then(|(left, right)| operator.include(left, 0)?.include(right, 1))
        }
        IrExprKind::Call {
            target: IrCallTarget::Function(_),
            args,
        } => measure_call(args, recovers_caller_space, shapes),
        IrExprKind::Prefix {
            op: PrefixOp::Negate,
            expr,
        } if recovers_caller_space && expr.ty == CoreType::int() => {
            measure(expr, recovers_caller_space, shapes)
                .and_then(|operand| Shape::leaf(3, 1).include(operand, 0))
        }
        // Keep the field read at its original point in operand evaluation.
        IrExprKind::ModuleValue(_) => Some(Shape::leaf(3, 1)),
        IrExprKind::Local(name) => Some(Shape::local_read(name)),
        IrExprKind::IntLiteral(_) | IrExprKind::IntConstant(_) => Some(Shape::leaf(6, 2)),
        // Only straight-line evaluation is relocatable here. Never move
        // control flow, handlers, or defers.
        _ => None,
    };
    shapes.insert(std::ptr::from_ref(expr), shape.clone());
    shape
}

fn measure_call(
    args: &[IrExpr],
    recovers_caller_space: bool,
    shapes: &mut HashMap<*const IrExpr, Option<Shape>>,
) -> Option<Shape> {
    let mut shape = Some(Shape {
        calls_with_args: !args.is_empty(),
        ..Shape::leaf(3, 1)
    });
    for (index, arg) in args.iter().enumerate() {
        // Measure every argument even if the call cannot be moved as a whole.
        let arg = measure(arg, recovers_caller_space, shapes);
        shape = shape
            .zip(arg)
            .and_then(|(call, arg)| call.include(arg, index));
    }
    shape
}
