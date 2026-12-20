use super::*;
use crate::model::EntryArgScalar;

const VELN_ENTRY: &str = "VelnEntry";
const INVOKE_PREPARED_ENTRY: &str = "invokePreparedEntry";
const REPORT_HOST_FAILURE: &str = "reportHostFailure";
const THROWABLE_REPORTER: &str = "(Ljava/lang/Throwable;)V";

impl ClassfileEmitter<'_> {
    pub(super) fn emit_entry_class(
        &self,
        entry_function: &str,
        entry_arg_types: &[EntryArgType],
    ) -> Result<Vec<u8>, JvmBackendError> {
        let mut class = ClassBuilder::new(VELN_ENTRY);
        class.access_flags = 0x0031;
        class.add_default_constructor(0x0002);

        let mut code = MethodCode::new(Rc::clone(&class.constant_pool));
        let try_start = code.mark();
        code.aload(0);
        code.invokestatic(
            &self.options.runtime_class,
            "setProcessArgs",
            "([Ljava/lang/String;)V",
        );
        self.emit_entry_argument_conversions(&mut code, entry_arg_types);
        let descriptor = object_method_descriptor(entry_arg_types.len());
        self.emit_entry_invocation(&mut code, entry_function, &descriptor);
        code.astore(1);
        self.emit_entry_result(&mut code);
        let try_end = code.mark();
        code.op(0xb1);

        self.add_entry_handlers_and_main(&mut class, code, try_start, try_end);
        if self.has_split_program_classes() {
            self.add_prepared_entry_invoker(
                &mut class,
                entry_function,
                descriptor,
                entry_arg_types.len(),
            )?;
        }
        class.finish()
    }

    pub(super) fn emit_test_entry_class(
        &self,
        entry_functions: &[String],
    ) -> Result<Vec<u8>, JvmBackendError> {
        let mut class = ClassBuilder::new(VELN_ENTRY);
        class.access_flags = 0x0031;
        class.add_default_constructor(0x0002);

        let mut code = MethodCode::new(Rc::clone(&class.constant_pool));
        let try_start = code.mark();
        code.push_i32(0);
        code.istore(3);
        let loop_start = code.new_label();
        let loop_done = code.new_label();
        code.bind(loop_start);
        code.iload(3);
        code.aload(0);
        code.op(0xbe);
        if self.has_split_program_classes() {
            // The dispatch table also contains per-arm program preparation
            // calls. Its loop edges may exceed a short offset.
            let in_range = code.branch(0xa1);
            code.branch_wide_to(loop_done);
            code.bind(in_range);
        } else {
            code.branch_to(0xa2, loop_done);
        }

        let dispatched = code.new_label();
        self.emit_test_entry_dispatch(&mut code, entry_functions, dispatched);

        code.bind(dispatched);
        code.iinc(3, 1);
        self.emit_test_dispatch_jump(&mut code, loop_start);
        code.bind(loop_done);
        let try_end = code.mark();
        code.op(0xb1);

        self.add_entry_handlers_and_main(&mut class, code, try_start, try_end);
        class.finish()
    }

    fn emit_test_entry_dispatch(
        &self,
        code: &mut MethodCode,
        entry_functions: &[String],
        dispatched: usize,
    ) {
        for entry_function in entry_functions {
            code.aload(0);
            code.iload(3);
            code.op(0x32);
            code.ldc_string(entry_function);
            code.invokevirtual("java/lang/String", "equals", "(Ljava/lang/Object;)Z");
            let next = code.branch(0x99);
            self.emit_program_preparation(code);
            self.emit_user_entry_call(code, entry_function, &object_method_descriptor(0));
            code.astore(1);
            self.emit_entry_result(code);
            self.emit_test_dispatch_jump(code, dispatched);
            code.bind(next);
        }
        code.getstatic("java/lang/System", "err", "Ljava/io/PrintStream;");
        code.ldc_string("unknown test entry");
        code.invokevirtual("java/io/PrintStream", "println", "(Ljava/lang/String;)V");
        code.push_i32(1);
        code.invokestatic("java/lang/System", "exit", "(I)V");
        code.op(0xb1);
    }

    fn emit_test_dispatch_jump(&self, code: &mut MethodCode, target: usize) {
        if self.has_split_program_classes() {
            code.branch_wide_to(target);
        } else {
            code.branch_to(0xa7, target);
        }
    }

    fn add_entry_handlers_and_main(
        &self,
        class: &mut ClassBuilder,
        mut code: MethodCode,
        try_start: usize,
        try_end: usize,
    ) {
        self.emit_entry_contract_failure_handler(&mut code, try_start, try_end);
        self.emit_entry_runtime_failure_handler(&mut code, try_start, try_end);
        self.emit_entry_host_failure_handler(&mut code, try_start, try_end);
        self.add_entry_main_method(class, code);
        self.add_entry_host_failure_reporter(class);
    }

    fn emit_entry_argument_conversions(
        &self,
        code: &mut MethodCode,
        entry_arg_types: &[EntryArgType],
    ) {
        let mut raw_index = 0usize;
        for ty in entry_arg_types {
            match ty {
                EntryArgType::String => {
                    self.emit_entry_scalar_argument(code, raw_index, EntryArgScalar::String);
                    raw_index += 1;
                }
                EntryArgType::Int => {
                    self.emit_entry_scalar_argument(code, raw_index, EntryArgScalar::Int);
                    raw_index += 1;
                }
                EntryArgType::Float => {
                    self.emit_entry_scalar_argument(code, raw_index, EntryArgScalar::Float);
                    raw_index += 1;
                }
                EntryArgType::Bool => {
                    self.emit_entry_scalar_argument(code, raw_index, EntryArgScalar::Bool);
                    raw_index += 1;
                }
                EntryArgType::VariadicList { element, count } => {
                    self.emit_entry_variadic_list(code, raw_index, *element, *count);
                    raw_index += count;
                }
            }
        }
    }

    fn emit_entry_scalar_argument(
        &self,
        code: &mut MethodCode,
        raw_index: usize,
        ty: EntryArgScalar,
    ) {
        code.aload(0);
        code.push_i32(raw_index as i32);
        code.op(0x32);
        self.emit_entry_argument_conversion(code, ty);
    }

    fn emit_entry_argument_conversion(&self, code: &mut MethodCode, ty: EntryArgScalar) {
        match ty {
            EntryArgScalar::String => {}
            EntryArgScalar::Int => {
                code.invokestatic("java/lang/Long", "parseLong", "(Ljava/lang/String;)J");
                code.invokestatic("java/lang/Long", "valueOf", "(J)Ljava/lang/Long;");
            }
            EntryArgScalar::Float => {
                code.invokestatic("java/lang/Double", "parseDouble", "(Ljava/lang/String;)D");
                code.invokestatic("java/lang/Double", "valueOf", "(D)Ljava/lang/Double;");
            }
            EntryArgScalar::Bool => {
                code.invokestatic(
                    "java/lang/Boolean",
                    "valueOf",
                    "(Ljava/lang/String;)Ljava/lang/Boolean;",
                );
            }
        }
    }

    fn emit_entry_variadic_list(
        &self,
        code: &mut MethodCode,
        raw_start: usize,
        element: EntryArgScalar,
        count: usize,
    ) {
        code.invokestatic(
            &self.options.runtime_class,
            "listNil",
            "()Ljava/lang/Object;",
        );
        for index in (0..count).rev() {
            self.emit_entry_scalar_argument(code, raw_start + index, element);
            code.op(0x5f);
            code.invokestatic(
                &self.options.runtime_class,
                "listCons",
                "(Ljava/lang/Object;Ljava/lang/Object;)Ljava/lang/Object;",
            );
        }
    }

    fn emit_entry_invocation(&self, code: &mut MethodCode, entry_function: &str, descriptor: &str) {
        if self.has_split_program_classes() {
            // Keep the call inside the entry's try range, without charging
            // program preparation to the argument conversion code budget.
            code.invokestatic(VELN_ENTRY, INVOKE_PREPARED_ENTRY, descriptor);
        } else {
            self.emit_user_entry_call(code, entry_function, descriptor);
        }
    }

    fn add_prepared_entry_invoker(
        &self,
        class: &mut ClassBuilder,
        entry_function: &str,
        descriptor: String,
        arg_count: usize,
    ) -> Result<(), JvmBackendError> {
        // Each converted argument occupies one parameter slot in this static method.
        let arg_count = u8::try_from(arg_count)
            .map_err(|_| JvmBackendError::new("JVM method parameter count exceeds 255 slots"))?;
        let mut code = MethodCode::with_max_stack(
            Rc::clone(&class.constant_pool),
            usize::from(arg_count.max(1)),
        );
        self.emit_program_preparation(&mut code);
        for index in 0..arg_count {
            code.aload(u16::from(index));
        }
        self.emit_user_entry_call(&mut code, entry_function, &descriptor);
        code.op(0xb0);
        class.add_method(MethodInfo {
            access_flags: 0x000a,
            name: INVOKE_PREPARED_ENTRY.to_string(),
            descriptor,
            max_stack: code.max_stack,
            max_locals: code.max_locals,
            code: code.code,
            exceptions: code.exceptions,
        });
        Ok(())
    }

    fn emit_user_entry_call(&self, code: &mut MethodCode, entry_function: &str, descriptor: &str) {
        code.invokestatic(
            self.function_owner(entry_function),
            &self.function_name(entry_function),
            descriptor,
        );
    }

    fn emit_entry_result(&self, code: &mut MethodCode) {
        code.aload(1);
        code.invokestatic(
            &self.options.runtime_class,
            "isErr",
            "(Ljava/lang/Object;)Z",
        );
        let result_ok = code.branch(0x99);
        self.emit_entry_failure(code, 1);
        code.bind(result_ok);

        self.emit_projected_entry_failure(code, "isEncodeStepInvalid", "encodeStepInvalidAsErr");
        self.emit_projected_entry_failure(code, "isDecodeStepInvalid", "decodeStepInvalidAsErr");
        self.emit_projected_entry_failure(code, "isDecodeStepNeedMore", "decodeStepNeedMoreAsErr");
    }

    fn emit_projected_entry_failure(
        &self,
        code: &mut MethodCode,
        predicate: &str,
        projection: &str,
    ) {
        code.aload(1);
        code.invokestatic(
            &self.options.runtime_class,
            predicate,
            "(Ljava/lang/Object;)Z",
        );
        let ok = code.branch(0x99);
        code.aload(1);
        code.invokestatic(
            &self.options.runtime_class,
            projection,
            "(Ljava/lang/Object;)Ljava/lang/Object;",
        );
        code.astore(2);
        self.emit_entry_failure(code, 2);
        code.bind(ok);
    }

    fn emit_entry_failure(&self, code: &mut MethodCode, local: u16) {
        code.aload(local);
        code.invokestatic(
            &self.options.runtime_class,
            "recordResultFailure",
            "(Ljava/lang/Object;)V",
        );
        code.getstatic("java/lang/System", "err", "Ljava/io/PrintStream;");
        code.aload(local);
        code.invokestatic(
            &self.options.runtime_class,
            "formatResultFailure",
            "(Ljava/lang/Object;)Ljava/lang/String;",
        );
        code.invokevirtual("java/io/PrintStream", "println", "(Ljava/lang/String;)V");
        code.push_i32(1);
        code.invokestatic("java/lang/System", "exit", "(I)V");
    }

    fn emit_entry_contract_failure_handler(
        &self,
        code: &mut MethodCode,
        try_start: usize,
        try_end: usize,
    ) {
        self.emit_entry_failure_handler(code, try_start, try_end, "ContractFailure", true);
    }

    fn emit_entry_runtime_failure_handler(
        &self,
        code: &mut MethodCode,
        try_start: usize,
        try_end: usize,
    ) {
        self.emit_entry_failure_handler(code, try_start, try_end, "RuntimeFailure", false);
    }

    fn emit_entry_failure_handler(
        &self,
        code: &mut MethodCode,
        try_start: usize,
        try_end: usize,
        failure_class: &str,
        record_contract_failure: bool,
    ) {
        let handler = code.mark();
        code.astore(2);
        if record_contract_failure {
            code.aload(2);
            code.invokestatic(
                &self.options.runtime_class,
                "recordContractFailure",
                &format!("(L{}$ContractFailure;)V", self.options.runtime_class),
            );
        }
        code.aload(2);
        code.invokestatic(
            &self.options.runtime_class,
            "printFailure",
            "(Ljava/lang/Throwable;)V",
        );
        code.push_i32(1);
        code.invokestatic("java/lang/System", "exit", "(I)V");
        code.op(0xb1);
        code.exceptions.push(ExceptionHandler {
            start_pc: try_start,
            end_pc: try_end,
            handler_pc: handler,
            catch_type: self.runtime_nested(failure_class),
        });
    }

    fn emit_entry_host_failure_handler(
        &self,
        code: &mut MethodCode,
        try_start: usize,
        try_end: usize,
    ) {
        let handler = code.mark();
        // The caught exception is already on the stack. Keep the program
        // class load outside main, even when argument conversion fills it.
        code.invokestatic(VELN_ENTRY, REPORT_HOST_FAILURE, THROWABLE_REPORTER);
        code.push_i32(1);
        code.invokestatic("java/lang/System", "exit", "(I)V");
        code.op(0xb1);
        code.exceptions.push(ExceptionHandler {
            start_pc: try_start,
            end_pc: try_end,
            handler_pc: handler,
            catch_type: "java/lang/Throwable".to_string(),
        });
    }

    fn add_entry_host_failure_reporter(&self, class: &mut ClassBuilder) {
        let mut code = MethodCode::with_max_stack(Rc::clone(&class.constant_pool), 2);
        code.aload(0);
        code.ldc_string(&self.options.program_class);
        code.invokestatic(
            &self.options.runtime_class,
            "printHostFailure",
            "(Ljava/lang/Throwable;Ljava/lang/String;)V",
        );
        code.op(0xb1);
        class.add_method(MethodInfo {
            access_flags: 0x000a,
            name: REPORT_HOST_FAILURE.to_string(),
            descriptor: THROWABLE_REPORTER.to_string(),
            max_stack: code.max_stack,
            max_locals: code.max_locals,
            code: code.code,
            exceptions: code.exceptions,
        });
    }

    fn add_entry_main_method(&self, class: &mut ClassBuilder, code: MethodCode) {
        class.add_method(MethodInfo {
            access_flags: 0x0009,
            name: "main".to_string(),
            descriptor: "([Ljava/lang/String;)V".to_string(),
            max_stack: code.max_stack,
            max_locals: code.max_locals.max(3),
            code: code.code,
            exceptions: code.exceptions,
        });
    }
}
