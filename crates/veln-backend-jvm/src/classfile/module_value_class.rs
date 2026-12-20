use super::*;

const MODULE_VALUE_HELPER_CODE_LIMIT: usize = 60_000;
const MODULE_VALUE_HELPER_CONSTANT_POOL_LIMIT: usize = 30_000;
const MODULE_VALUE_DISPATCH_FANOUT: usize = 1_000;

enum ModuleValueEmissionWork<'a> {
    Expr(&'a IrExpr),
    PushString(String),
    FinishString(usize),
    FinishUnary {
        method: &'static str,
    },
    FinishListCons,
    PushRecordName(&'a str),
    FinishRecord(usize),
    FinishAdt {
        name: &'a [String],
        payload_count: usize,
    },
}

fn schedule_module_value_unary<'a>(
    work: &mut Vec<ModuleValueEmissionWork<'a>>,
    value: &'a IrExpr,
    method: &'static str,
) {
    work.push(ModuleValueEmissionWork::FinishUnary { method });
    work.push(ModuleValueEmissionWork::Expr(value));
}

fn schedule_module_value_record<'a>(
    work: &mut Vec<ModuleValueEmissionWork<'a>>,
    fields: &'a [IrRecordField],
) {
    work.push(ModuleValueEmissionWork::FinishRecord(fields.len()));
    for field in fields.iter().rev() {
        work.push(ModuleValueEmissionWork::Expr(&field.value));
        work.push(ModuleValueEmissionWork::PushRecordName(&field.name));
    }
}

fn schedule_module_value_adt<'a>(
    work: &mut Vec<ModuleValueEmissionWork<'a>>,
    name: &'a [String],
    payloads: &'a [IrExpr],
) {
    work.push(ModuleValueEmissionWork::FinishAdt {
        name,
        payload_count: payloads.len(),
    });
    work.extend(payloads.iter().rev().map(ModuleValueEmissionWork::Expr));
}

fn emit_module_value_builder_call(
    emitter: &FunctionBytecodeEmitter<'_, '_>,
    code: &mut MethodCode,
    method: &str,
) {
    code.aload(0);
    code.invokestatic(
        &emitter.program.options.runtime_class,
        method,
        "(Ljava/util/ArrayList;)V",
    );
}

fn finish_module_value_push(emitter: &FunctionBytecodeEmitter<'_, '_>, code: &mut MethodCode) {
    code.invokestatic(
        &emitter.program.options.runtime_class,
        "moduleValuePush",
        "(Ljava/util/ArrayList;Ljava/lang/Object;)V",
    );
}

fn emit_module_value_leaf(
    emitter: &mut FunctionBytecodeEmitter<'_, '_>,
    code: &mut MethodCode,
    kind: &IrExprKind,
) -> bool {
    match kind {
        IrExprKind::ModuleValue(identity) => {
            code.aload(0);
            code.getstatic(
                emitter.program.module_value_owner(identity),
                emitter.program.module_value_name(identity),
                MODULE_VALUE_DESCRIPTOR,
            );
        }
        IrExprKind::BoolLiteral(value) => {
            code.aload(0);
            emitter.emit_bool_literal(code, *value);
        }
        IrExprKind::IntLiteral(value) => {
            code.aload(0);
            emitter.emit_int_literal(code, value);
        }
        IrExprKind::IntConstant(value) => {
            code.aload(0);
            emitter.emit_int_constant(code, *value);
        }
        IrExprKind::FloatLiteral(value) => {
            code.aload(0);
            emitter.emit_float_literal(code, *value);
        }
        IrExprKind::Unit => {
            code.aload(0);
            emitter.emit_unit(code);
        }
        IrExprKind::OptionNone => {
            code.aload(0);
            emitter.emit_option_none(code);
        }
        IrExprKind::ListNil => {
            code.aload(0);
            emitter.emit_list_nil(code);
        }
        _ => return false,
    }
    finish_module_value_push(emitter, code);
    true
}

fn schedule_module_value_expr<'a>(
    emitter: &mut FunctionBytecodeEmitter<'_, '_>,
    code: &mut MethodCode,
    work: &mut Vec<ModuleValueEmissionWork<'a>>,
    expr: &'a IrExpr,
) {
    if emit_module_value_leaf(emitter, code, &expr.kind) {
        return;
    }
    match &expr.kind {
        IrExprKind::StringLiteral(value) => {
            let decoded = veln_string_literal_value(value);
            let chunks = modified_utf8_chunks(&decoded);
            work.push(ModuleValueEmissionWork::FinishString(chunks.len()));
            work.extend(
                chunks
                    .into_iter()
                    .rev()
                    .map(str::to_string)
                    .map(ModuleValueEmissionWork::PushString),
            );
        }
        IrExprKind::Prefix {
            op: PrefixOp::Negate,
            expr,
        } => schedule_module_value_unary(work, expr, "moduleValueNegate"),
        IrExprKind::ResultOk(value) => schedule_module_value_unary(work, value, "moduleValueOk"),
        IrExprKind::ResultErr(value) => schedule_module_value_unary(work, value, "moduleValueErr"),
        IrExprKind::OptionSome(value) => {
            schedule_module_value_unary(work, value, "moduleValueSome")
        }
        IrExprKind::ListCons { head, tail } => {
            work.push(ModuleValueEmissionWork::FinishListCons);
            work.push(ModuleValueEmissionWork::Expr(tail));
            work.push(ModuleValueEmissionWork::Expr(head));
        }
        IrExprKind::Record(fields) => schedule_module_value_record(work, fields),
        IrExprKind::AdtVariant { name, payloads } => {
            schedule_module_value_adt(work, name, payloads)
        }
        kind => {
            unreachable!("unsupported module value initializer reached JVM emission: {kind:?}")
        }
    }
}

fn emit_module_value_work<'a>(
    emitter: &mut FunctionBytecodeEmitter<'_, '_>,
    code: &mut MethodCode,
    work: &mut Vec<ModuleValueEmissionWork<'a>>,
    item: ModuleValueEmissionWork<'a>,
) {
    match item {
        ModuleValueEmissionWork::Expr(expr) => {
            schedule_module_value_expr(emitter, code, work, expr)
        }
        ModuleValueEmissionWork::PushString(value) => {
            code.aload(0);
            code.ldc_string(&value);
            code.invokestatic(
                &emitter.program.options.runtime_class,
                "moduleValuePush",
                "(Ljava/util/ArrayList;Ljava/lang/Object;)V",
            );
        }
        ModuleValueEmissionWork::PushRecordName(value) => {
            code.aload(0);
            code.ldc_string(value);
            code.invokestatic(
                &emitter.program.options.runtime_class,
                "moduleValuePush",
                "(Ljava/util/ArrayList;Ljava/lang/Object;)V",
            );
        }
        ModuleValueEmissionWork::FinishString(count) => {
            code.aload(0);
            code.push_i32(count as i32);
            code.invokestatic(
                &emitter.program.options.runtime_class,
                "moduleValueString",
                "(Ljava/util/ArrayList;I)V",
            );
        }
        ModuleValueEmissionWork::FinishUnary { method } => {
            emit_module_value_builder_call(emitter, code, method);
        }
        ModuleValueEmissionWork::FinishListCons => {
            emit_module_value_builder_call(emitter, code, "moduleValueListCons");
        }
        ModuleValueEmissionWork::FinishRecord(count) => {
            code.aload(0);
            code.push_i32(count as i32);
            code.invokestatic(
                &emitter.program.options.runtime_class,
                "moduleValueRecord",
                "(Ljava/util/ArrayList;I)V",
            );
        }
        ModuleValueEmissionWork::FinishAdt {
            name,
            payload_count,
        } => {
            code.aload(0);
            code.ldc_string(&name.join("::"));
            code.push_i32(payload_count as i32);
            code.invokestatic(
                &emitter.program.options.runtime_class,
                "moduleValueAdt",
                "(Ljava/util/ArrayList;Ljava/lang/String;I)V",
            );
        }
    }
}

struct ModuleValuePart {
    class_name: String,
    class: ClassBuilder,
    code: MethodCode,
}

impl ModuleValuePart {
    fn new(class_name: String) -> Self {
        let mut class = ClassBuilder::new(&class_name);
        class.access_flags = 0x0031;
        let code = MethodCode::new(Rc::clone(&class.constant_pool));
        Self {
            class_name,
            class,
            code,
        }
    }

    fn reached_limit(&self) -> bool {
        self.code.code.len() >= MODULE_VALUE_HELPER_CODE_LIMIT
            || self.class.constant_pool.borrow().slot_count()
                >= MODULE_VALUE_HELPER_CONSTANT_POOL_LIMIT
    }

    fn is_empty(&self) -> bool {
        self.code.code.is_empty()
    }

    fn finish(mut self) -> Result<(String, JvmClassFile), JvmBackendError> {
        self.code.op(0xb1);
        self.class.add_method(MethodInfo {
            access_flags: 0x0009,
            name: "apply".to_string(),
            descriptor: "(Ljava/util/ArrayList;)V".to_string(),
            max_stack: self.code.max_stack,
            max_locals: self.code.max_locals,
            code: self.code.code,
            exceptions: self.code.exceptions,
        });
        let class_file = JvmClassFile {
            path: format!("{}.class", self.class_name),
            contents: self.class.finish()?,
        };
        Ok((self.class_name, class_file))
    }
}

fn emit_module_value_parts(
    class_name: &str,
    method_stem: &str,
    emitter: &mut FunctionBytecodeEmitter<'_, '_>,
    initializer: &IrExpr,
    helper_classes: &mut Vec<JvmClassFile>,
) -> Result<Vec<String>, JvmBackendError> {
    let mut part_index = 0;
    let mut part = ModuleValuePart::new(format!("{class_name}${method_stem}Part{part_index}"));
    let mut part_class_names = Vec::new();
    let mut work = vec![ModuleValueEmissionWork::Expr(initializer)];
    while let Some(item) = work.pop() {
        emit_module_value_work(emitter, &mut part.code, &mut work, item);
        if part.reached_limit() {
            let (part_class_name, part_class_file) = part.finish()?;
            part_class_names.push(part_class_name);
            helper_classes.push(part_class_file);
            part_index += 1;
            part = ModuleValuePart::new(format!("{class_name}${method_stem}Part{part_index}"));
        }
    }
    if !part.is_empty() {
        let (part_class_name, part_class_file) = part.finish()?;
        part_class_names.push(part_class_name);
        helper_classes.push(part_class_file);
    }
    Ok(part_class_names)
}

fn emit_module_value_initializer(
    class: &mut ClassBuilder,
    class_name: &str,
    method_stem: &str,
    emitter: &mut FunctionBytecodeEmitter<'_, '_>,
    initializer: &IrExpr,
    helper_classes: &mut Vec<JvmClassFile>,
) -> Result<MethodCode, JvmBackendError> {
    let mut initializer_code = MethodCode::new(Rc::clone(&class.constant_pool));
    // Bounded leaves need neither a construction stack nor a helper class.
    // Keep compound values and potentially large strings on the split path.
    if matches!(
        initializer.kind,
        IrExprKind::ModuleValue(_)
            | IrExprKind::BoolLiteral(_)
            | IrExprKind::IntLiteral(_)
            | IrExprKind::IntConstant(_)
            | IrExprKind::FloatLiteral(_)
            | IrExprKind::Unit
            | IrExprKind::OptionNone
            | IrExprKind::ListNil
    ) {
        emitter.emit_expr(&mut initializer_code, initializer);
        return Ok(initializer_code);
    }
    initializer_code.invokestatic(
        &emitter.program.options.runtime_class,
        "moduleValueBuilder",
        "()Ljava/util/ArrayList;",
    );
    initializer_code.astore(0);

    let part_class_names = emit_module_value_parts(
        class_name,
        method_stem,
        emitter,
        initializer,
        helper_classes,
    )?;
    let root_class_name =
        emit_module_value_dispatchers(class_name, method_stem, part_class_names, helper_classes)?;
    initializer_code.aload(0);
    initializer_code.invokestatic(&root_class_name, "apply", "(Ljava/util/ArrayList;)V");
    initializer_code.aload(0);
    initializer_code.invokestatic(
        &emitter.program.options.runtime_class,
        "moduleValueFinish",
        "(Ljava/util/ArrayList;)Ljava/lang/Object;",
    );
    Ok(initializer_code)
}

fn emit_module_value_dispatchers(
    class_name: &str,
    method_stem: &str,
    mut child_class_names: Vec<String>,
    helper_classes: &mut Vec<JvmClassFile>,
) -> Result<String, JvmBackendError> {
    assert!(
        !child_class_names.is_empty(),
        "a module value initializer must emit at least one construction part"
    );
    let mut level = 0;
    while child_class_names.len() > 1 {
        let mut parent_class_names = Vec::new();
        for (group_index, children) in child_class_names
            .chunks(MODULE_VALUE_DISPATCH_FANOUT)
            .enumerate()
        {
            let parent_class_name =
                format!("{class_name}${method_stem}Dispatch{level}_{group_index}");
            let mut parent_class = ClassBuilder::new(&parent_class_name);
            parent_class.access_flags = 0x0031;
            let mut code = MethodCode::new(Rc::clone(&parent_class.constant_pool));
            for child_class_name in children {
                code.aload(0);
                code.invokestatic(child_class_name, "apply", "(Ljava/util/ArrayList;)V");
            }
            code.op(0xb1);
            parent_class.add_method(MethodInfo {
                access_flags: 0x0009,
                name: "apply".to_string(),
                descriptor: "(Ljava/util/ArrayList;)V".to_string(),
                max_stack: code.max_stack,
                max_locals: code.max_locals,
                code: code.code,
                exceptions: code.exceptions,
            });
            parent_class_names.push(parent_class_name.clone());
            helper_classes.push(JvmClassFile {
                path: format!("{parent_class_name}.class"),
                contents: parent_class.finish()?,
            });
        }
        child_class_names = parent_class_names;
        level += 1;
    }
    Ok(child_class_names.pop().expect("dispatcher root class"))
}

impl ClassfileEmitter<'_> {
    pub(super) fn emit_module_value_class(
        &self,
        class_name: &str,
        declarations: &[usize],
    ) -> Result<Vec<JvmClassFile>, JvmBackendError> {
        let mut class = ClassBuilder::new(class_name);
        class.access_flags = 0x0031;
        let mut helper_classes = Vec::new();
        let function = self
            .program
            .functions
            .first()
            .expect("JVM program requires an entry or test function");

        for declaration_index in declarations {
            let declaration = &self.program.module_values[*declaration_index];
            class.add_field(FieldInfo {
                access_flags: 0x0008,
                name: self.module_value_name(&declaration.identity).to_string(),
                descriptor: MODULE_VALUE_DESCRIPTOR.to_string(),
            });
        }
        for (initializer_index, declaration_index) in declarations.iter().enumerate() {
            let declaration = &self.program.module_values[*declaration_index];
            let mut emitter = FunctionBytecodeEmitter::new(self, function);
            let method_name = format!("init_{}", self.module_value_name(&declaration.identity));
            let helper_stem = format!("Value{initializer_index}");
            let mut method = emit_module_value_initializer(
                &mut class,
                class_name,
                &helper_stem,
                &mut emitter,
                &declaration.initializer,
                &mut helper_classes,
            )?;
            method.putstatic(
                class_name,
                self.module_value_name(&declaration.identity),
                MODULE_VALUE_DESCRIPTOR,
            );
            method.op(0xb1);
            class.add_method(MethodInfo {
                access_flags: 0x000a,
                name: method_name,
                descriptor: "()V".to_string(),
                max_stack: method.max_stack,
                max_locals: method.max_locals,
                code: method.code,
                exceptions: method.exceptions,
            });
        }

        self.add_module_value_dispatch(&mut class, class_name, declarations);
        let mut classes = vec![JvmClassFile {
            path: format!("{class_name}.class"),
            contents: class.finish()?,
        }];
        classes.extend(helper_classes);
        Ok(classes)
    }

    fn add_module_value_dispatch(
        &self,
        class: &mut ClassBuilder,
        class_name: &str,
        declarations: &[usize],
    ) {
        let mut method = MethodCode::new(Rc::clone(&class.constant_pool));
        for declaration_index in declarations {
            let declaration = &self.program.module_values[*declaration_index];
            method.invokestatic(
                class_name,
                &format!("init_{}", self.module_value_name(&declaration.identity)),
                "()V",
            );
        }
        method.op(0xb1);
        class.add_method(MethodInfo {
            access_flags: 0x0008,
            name: "initialize".to_string(),
            descriptor: "()V".to_string(),
            max_stack: method.max_stack,
            max_locals: 0,
            code: method.code,
            exceptions: method.exceptions,
        });
    }
}
