use super::*;

impl<'a, 'program> FunctionBytecodeEmitter<'a, 'program> {
    pub(super) fn emit_binary(
        &mut self,
        code: &mut MethodCode,
        op: BinaryOp,
        left: &IrExpr,
        right: &IrExpr,
    ) {
        let start = code.mark();
        self.emit_expr(code, left);
        self.emit_expr(code, right);
        let located_method = match (op, &right.kind) {
            (BinaryOp::Remainder, _) => Some("remainder"),
            (BinaryOp::ShiftLeft, IrExprKind::IntConstant(count)) if !(0..64).contains(count) => {
                Some("shiftLeftLocated")
            }
            (BinaryOp::ShiftRight, IrExprKind::IntConstant(count)) if !(0..64).contains(count) => {
                Some("shiftRightLocated")
            }
            (BinaryOp::ShiftRightLogical, IrExprKind::IntConstant(count))
                if !(0..64).contains(count) =>
            {
                Some("shiftRightLogicalLocated")
            }
            _ => None,
        };
        if let Some(method) = located_method {
            Self::emit_operator_spans(code, left, right);
            code.invokestatic(
                &self.program.options.runtime_class,
                method,
                "(Ljava/lang/Object;Ljava/lang/Object;Ljava/lang/String;IIIIIIIIIIII)Ljava/lang/Object;",
            );
            return;
        }
        if division_sites::is_located_division(op, right) {
            self.emit_division_site(code, left, right, start);
            return;
        }
        code.invokestatic(
            &self.program.options.runtime_class,
            binary_method(op),
            "(Ljava/lang/Object;Ljava/lang/Object;)Ljava/lang/Object;",
        );
    }

    fn emit_division_site(
        &self,
        code: &mut MethodCode,
        left: &IrExpr,
        right: &IrExpr,
        start: usize,
    ) {
        if !code.can_locate_division() {
            return;
        }
        let local_site = code.division_sites.len();
        let site = code.first_division_site + local_site;
        code.division_sites.push(DivisionSite::new(left, right));
        if code.division_encoding == DivisionEncoding::Helper
            || self
                .division_outliner
                .as_ref()
                .is_some_and(|outliner| outliner.uses_site_helper(local_site))
        {
            division_sites::emit_divide_helper_call(code, site);
            code.has_division_outline_candidate |=
                code.mark() - start >= division_outlining::MIN_OUTLINE_BYTES;
        } else {
            let token_start = code.mark();
            division_sites::emit_located_divide(code, &self.program.options.runtime_class, site);
            let end = code.mark();
            if let Some(space) = &mut code.caller_space {
                space.record_site(token_start..end, local_site);
            }
        }
    }

    fn emit_operator_spans(code: &mut MethodCode, left: &IrExpr, right: &IrExpr) {
        code.ldc_string(right.span.file.as_str());
        code.push_i32(right.span.start.line as i32);
        code.push_i32(right.span.start.column as i32);
        code.push_i32(right.span.start.offset as i32);
        code.push_i32(right.span.end.line as i32);
        code.push_i32(right.span.end.column as i32);
        code.push_i32(right.span.end.offset as i32);
        code.push_i32(left.span.start.line as i32);
        code.push_i32(left.span.start.column as i32);
        code.push_i32(left.span.start.offset as i32);
        code.push_i32(right.span.end.line as i32);
        code.push_i32(right.span.end.column as i32);
        code.push_i32(right.span.end.offset as i32);
    }

    pub(super) fn emit_record(&mut self, code: &mut MethodCode, fields: &[IrRecordField]) {
        let count = fields.len() * 2;
        self.emit_object_array(code, count, |this, code, index| {
            let field = &fields[index / 2];
            if index % 2 == 0 {
                code.ldc_string(&field.name);
            } else {
                this.emit_expr(code, &field.value);
            }
        });
        code.invokestatic(
            &self.program.options.runtime_class,
            "record",
            "([Ljava/lang/Object;)Ljava/util/Map;",
        );
    }

    pub(super) fn emit_dict(&mut self, code: &mut MethodCode, entries: &[IrDictEntry]) {
        let count = entries.len() * 2;
        self.emit_object_array(code, count, |this, code, index| {
            let entry = &entries[index / 2];
            if index % 2 == 0 {
                this.emit_expr(code, &entry.key);
            } else {
                this.emit_expr(code, &entry.value);
            }
        });
        code.invokestatic(
            &self.program.options.runtime_class,
            "dict",
            "([Ljava/lang/Object;)Ljava/util/Map;",
        );
    }

    pub(super) fn emit_object_array<F>(&mut self, code: &mut MethodCode, len: usize, mut emit: F)
    where
        F: FnMut(&mut Self, &mut MethodCode, usize),
    {
        code.push_i32(len as i32);
        code.anewarray(JAVA_LANG_OBJECT);
        for index in 0..len {
            code.op(0x59);
            code.push_i32(index as i32);
            emit(self, code, index);
            code.op(0x53);
        }
    }

    pub(super) fn emit_try(&mut self, code: &mut MethodCode, value: &IrExpr) {
        self.emit_expr(code, value);
        let temp = self.alloc_local();
        code.astore(temp);
        code.aload(temp);
        code.invokestatic(
            &self.program.options.runtime_class,
            "isErr",
            "(Ljava/lang/Object;)Z",
        );
        let ok = code.branch(0x99);
        self.emit_try_unwind(code, temp);
        code.bind(ok);
        code.aload(temp);
        code.invokestatic(
            &self.program.options.runtime_class,
            "unwrapOk",
            "(Ljava/lang/Object;)Ljava/lang/Object;",
        );
    }

    pub(super) fn emit_match(
        &mut self,
        code: &mut MethodCode,
        scrutinee: &IrExpr,
        arms: &[IrMatchArm],
    ) {
        self.emit_expr(code, scrutinee);
        let value_slot = self.alloc_local();
        let result_slot = self.alloc_local();
        code.astore(value_slot);
        let end = code.new_label();
        let locals_mark = self.locals.mark();
        let saved_next = self.next_local;
        for arm in arms {
            self.locals.rollback(locals_mark);
            self.next_local = saved_next;
            let next = code.new_label();
            self.emit_pattern_condition(code, &arm.pattern, ValueRef::Local(value_slot));
            code.branch_to(0x99, next);
            self.emit_pattern_bindings(code, &arm.pattern, ValueRef::Local(value_slot));
            self.emit_expr(code, &arm.value);
            code.astore(result_slot);
            code.branch_to(0xa7, end);
            code.bind(next);
        }
        code.new_class("java/lang/IllegalStateException");
        code.op(0x59);
        code.ldc_string("non-exhaustive match");
        code.invokespecial(
            "java/lang/IllegalStateException",
            "<init>",
            "(Ljava/lang/String;)V",
        );
        code.op(0xbf);
        code.bind(end);
        code.aload(result_slot);
        self.locals.rollback(locals_mark);
        self.next_local = self.next_local.max(result_slot + 1);
    }

    pub(super) fn emit_pattern_condition(
        &mut self,
        code: &mut MethodCode,
        pattern: &IrPattern,
        value: ValueRef,
    ) {
        match &pattern.kind {
            IrPatternKind::Wildcard | IrPatternKind::Binding(_) => code.push_i32(1),
            IrPatternKind::StringLiteral(text) => {
                value.emit_load(code);
                code.ldc_string(&veln_string_literal_value(text));
                code.invokestatic(
                    "java/util/Objects",
                    "equals",
                    "(Ljava/lang/Object;Ljava/lang/Object;)Z",
                );
            }
            IrPatternKind::IntLiteral(text) => {
                value.emit_load(code);
                code.ldc_long(
                    parse_integer_literal(text)
                        .map(|literal| literal.value)
                        .unwrap_or(0),
                );
                code.invokestatic("java/lang/Long", "valueOf", "(J)Ljava/lang/Long;");
                code.invokestatic(
                    "java/util/Objects",
                    "equals",
                    "(Ljava/lang/Object;Ljava/lang/Object;)Z",
                );
            }
            IrPatternKind::FloatLiteral(value_float) => {
                value.emit_load(code);
                code.ldc_double(*value_float);
                code.invokestatic("java/lang/Double", "valueOf", "(D)Ljava/lang/Double;");
                code.invokestatic(
                    "java/util/Objects",
                    "equals",
                    "(Ljava/lang/Object;Ljava/lang/Object;)Z",
                );
            }
            IrPatternKind::BoolLiteral(value_bool) => {
                value.emit_load(code);
                code.getstatic(
                    "java/lang/Boolean",
                    if *value_bool { "TRUE" } else { "FALSE" },
                    "Ljava/lang/Boolean;",
                );
                code.invokestatic(
                    "java/util/Objects",
                    "equals",
                    "(Ljava/lang/Object;Ljava/lang/Object;)Z",
                );
            }
            IrPatternKind::Unit => {
                value.emit_load(code);
                code.getstatic(
                    &self.program.options.runtime_class,
                    "UNIT",
                    &format!("L{}$Unit;", self.program.options.runtime_class),
                );
                code.invokestatic(
                    "java/util/Objects",
                    "equals",
                    "(Ljava/lang/Object;Ljava/lang/Object;)Z",
                );
            }
            IrPatternKind::Record(fields) => {
                self.emit_record_pattern_condition(code, fields, value)
            }
            IrPatternKind::Constructor { name, args } => {
                self.emit_constructor_pattern_condition(code, name, args, value);
            }
        }
    }

    pub(super) fn emit_record_pattern_condition(
        &mut self,
        code: &mut MethodCode,
        fields: &[IrPatternField],
        value: ValueRef,
    ) {
        let fail = code.new_label();
        let done = code.new_label();
        for field in fields {
            value.emit_load(code);
            code.ldc_string(&field.name);
            code.invokestatic(
                &self.program.options.runtime_class,
                "recordHasField",
                "(Ljava/lang/Object;Ljava/lang/String;)Z",
            );
            code.branch_to(0x99, fail);
            let field_value = ValueRef::RecordField {
                base: Box::new(value.clone()),
                field: field.name.clone(),
                runtime: self.program.options.runtime_class.clone(),
            };
            self.emit_pattern_condition(code, &field.pattern, field_value);
            code.branch_to(0x99, fail);
        }
        code.push_i32(1);
        code.branch_to(0xa7, done);
        code.bind(fail);
        code.push_i32(0);
        code.bind(done);
    }

    pub(super) fn emit_constructor_pattern_condition(
        &mut self,
        code: &mut MethodCode,
        name: &[String],
        args: &[IrPattern],
        value: ValueRef,
    ) {
        let Some(constructor) = name.last().map(String::as_str) else {
            code.push_i32(0);
            return;
        };
        match constructor {
            "None" if args.is_empty() => {
                value.emit_load(code);
                code.invokestatic(
                    &self.program.options.runtime_class,
                    "isNone",
                    "(Ljava/lang/Object;)Z",
                );
            }
            "Some" if args.len() == 1 => {
                self.emit_constructor_inner_condition(
                    code,
                    value,
                    "isSome",
                    "optionValue",
                    &args[0],
                );
            }
            "Ok" if args.len() == 1 => {
                self.emit_constructor_inner_condition(code, value, "isOk", "resultValue", &args[0]);
            }
            "Err" if args.len() == 1 => {
                self.emit_constructor_inner_condition(
                    code,
                    value,
                    "isErr",
                    "resultValue",
                    &args[0],
                );
            }
            "Nil" if args.is_empty() => {
                value.emit_load(code);
                code.invokestatic(
                    &self.program.options.runtime_class,
                    "isNil",
                    "(Ljava/lang/Object;)Z",
                );
            }
            "Cons" if args.len() == 2 => {
                self.emit_constructor_pair_condition(
                    code,
                    value,
                    "isCons",
                    ("listHead", &args[0]),
                    ("listTail", &args[1]),
                );
            }
            _ => self.emit_generic_constructor_condition(code, value, name, args),
        }
    }

    pub(super) fn emit_generic_constructor_condition(
        &mut self,
        code: &mut MethodCode,
        value: ValueRef,
        name: &[String],
        args: &[IrPattern],
    ) {
        self.emit_boolean_condition(code, |this, code, fail| {
            value.emit_load(code);
            code.ldc_string(&name.join("::"));
            code.invokestatic(
                &this.program.options.runtime_class,
                "isAdt",
                "(Ljava/lang/Object;Ljava/lang/String;)Z",
            );
            code.branch_to(0x99, fail);
            for (index, pattern) in args.iter().enumerate() {
                let inner_value = ValueRef::AdtPayload {
                    base: Box::new(value.clone()),
                    index,
                    runtime: this.program.options.runtime_class.clone(),
                };
                this.emit_pattern_condition(code, pattern, inner_value);
                code.branch_to(0x99, fail);
            }
        });
    }

    pub(super) fn emit_constructor_inner_condition(
        &mut self,
        code: &mut MethodCode,
        value: ValueRef,
        test: &str,
        getter: &str,
        inner: &IrPattern,
    ) {
        self.emit_constructor_components_condition(code, value, test, &[(getter, inner)]);
    }

    fn emit_constructor_components_condition(
        &mut self,
        code: &mut MethodCode,
        value: ValueRef,
        test: &str,
        components: &[(&str, &IrPattern)],
    ) {
        self.emit_boolean_condition(code, |this, code, fail| {
            value.emit_load(code);
            code.invokestatic(
                &this.program.options.runtime_class,
                test,
                "(Ljava/lang/Object;)Z",
            );
            code.branch_to(0x99, fail);
            for (getter, pattern) in components {
                let inner_value = ValueRef::RuntimeUnary {
                    base: Box::new(value.clone()),
                    method: (*getter).to_string(),
                    runtime: this.program.options.runtime_class.clone(),
                };
                this.emit_pattern_condition(code, pattern, inner_value);
                code.branch_to(0x99, fail);
            }
        });
    }

    fn emit_boolean_condition(
        &mut self,
        code: &mut MethodCode,
        emit_checks: impl FnOnce(&mut Self, &mut MethodCode, usize),
    ) {
        let fail = code.new_label();
        let done = code.new_label();
        emit_checks(self, code, fail);
        code.push_i32(1);
        code.branch_to(0xa7, done);
        code.bind(fail);
        code.push_i32(0);
        code.bind(done);
    }

    pub(super) fn emit_constructor_pair_condition(
        &mut self,
        code: &mut MethodCode,
        value: ValueRef,
        test: &str,
        left: (&str, &IrPattern),
        right: (&str, &IrPattern),
    ) {
        self.emit_constructor_components_condition(code, value, test, &[left, right]);
    }

    pub(super) fn emit_pattern_bindings(
        &mut self,
        code: &mut MethodCode,
        pattern: &IrPattern,
        value: ValueRef,
    ) {
        if let IrPatternKind::Binding(name) = &pattern.kind {
            value.emit_load(code);
            let slot = self.bind_local(name);
            code.astore(slot);
            return;
        }

        for (child_pattern, child_value) in self.pattern_binding_children(pattern, &value) {
            self.emit_pattern_bindings(code, child_pattern, child_value);
        }
    }

    fn pattern_binding_children<'pattern>(
        &self,
        pattern: &'pattern IrPattern,
        value: &ValueRef,
    ) -> Vec<(&'pattern IrPattern, ValueRef)> {
        let runtime = &self.program.options.runtime_class;
        match &pattern.kind {
            IrPatternKind::Record(fields) => fields
                .iter()
                .map(|field| {
                    (
                        &field.pattern,
                        ValueRef::RecordField {
                            base: Box::new(value.clone()),
                            field: field.name.clone(),
                            runtime: runtime.clone(),
                        },
                    )
                })
                .collect(),
            IrPatternKind::Constructor { name, args } => {
                let Some(constructor) = name.last().map(String::as_str) else {
                    return Vec::new();
                };
                match (constructor, args.as_slice()) {
                    ("Some", [inner]) => {
                        vec![(inner, runtime_unary_value(value, "optionValue", runtime))]
                    }
                    ("Ok" | "Err", [inner]) => {
                        vec![(inner, runtime_unary_value(value, "resultValue", runtime))]
                    }
                    ("Cons", [head, tail]) => vec![
                        (head, runtime_unary_value(value, "listHead", runtime)),
                        (tail, runtime_unary_value(value, "listTail", runtime)),
                    ],
                    ("Some" | "Ok" | "Err" | "Cons", _) => Vec::new(),
                    _ => args
                        .iter()
                        .enumerate()
                        .map(|(index, pattern)| {
                            (
                                pattern,
                                ValueRef::AdtPayload {
                                    base: Box::new(value.clone()),
                                    index,
                                    runtime: runtime.clone(),
                                },
                            )
                        })
                        .collect(),
                }
            }
            _ => Vec::new(),
        }
    }
}

fn runtime_unary_value(value: &ValueRef, method: &str, runtime: &str) -> ValueRef {
    ValueRef::RuntimeUnary {
        base: Box::new(value.clone()),
        method: method.to_string(),
        runtime: runtime.to_string(),
    }
}
