use super::division_sites::DivisionSites;
use super::*;

impl ClassfileEmitter<'_> {
    pub(super) fn emit_program_class(
        &self,
        classes: &mut Vec<JvmClassFile>,
    ) -> Result<(), JvmBackendError> {
        let mut class = ClassBuilder::new(&self.options.program_class);
        let mut divisions = DivisionSites::default();
        class.access_flags = 0x0031;
        class.add_default_constructor(0x0002);
        self.add_module_initialization(&mut class);
        for function in &self.program.functions {
            let checkpoint = class.constant_pool.borrow().checkpoint();
            let mut method = self.emit_program_method(&class, function, divisions.len, false);
            if !method.division_sites.is_empty()
                && (method.code.len() > usize::from(u16::MAX) || method.short_branch_overflow)
            {
                // Use two-operand calls where even a compact location operand
                // would push this method past its code or branch limits.
                class.constant_pool.borrow_mut().rollback(checkpoint);
                method = self.emit_program_method(&class, function, divisions.len, true);
            }
            divisions.extend(method.division_sites, method.use_division_helpers);
            class.add_method(MethodInfo {
                access_flags: 0x0008,
                name: self.function_name(&function.name),
                descriptor: object_method_descriptor(function.params.len()),
                max_stack: method.max_stack,
                max_locals: method.max_locals,
                code: method.code,
                exceptions: method.exceptions,
            });
        }
        // Keep fallback helpers on the caller class so that the first
        // invocation does not have to load a separate helper class.
        divisions.add_helpers(&mut class, &self.options.runtime_class);
        classes.push(JvmClassFile {
            path: format!("{}.class", self.options.program_class),
            contents: class.finish()?,
        });
        divisions.emit(&self.options, classes)
    }

    fn emit_program_method(
        &self,
        class: &ClassBuilder,
        function: &IrFunction,
        first_division_site: usize,
        use_division_helpers: bool,
    ) -> MethodCode {
        let mut method = MethodCode::new(Rc::clone(&class.constant_pool));
        method.first_division_site = first_division_site;
        method.use_division_helpers = use_division_helpers;
        FunctionBytecodeEmitter::new(self, function).emit(&mut method);
        method
    }

    fn add_module_initialization(&self, class: &mut ClassBuilder) {
        if !self.module_value_dependency_order.is_empty() {
            let mut method = MethodCode::new(Rc::clone(&class.constant_pool));
            for class_index in 0..self
                .module_value_dependency_order
                .len()
                .div_ceil(MODULE_VALUES_PER_CLASS)
            {
                method.invokestatic(&self.module_value_class(class_index), "initialize", "()V");
            }
            method.op(0xb1);
            class.add_method(MethodInfo {
                access_flags: 0x0008,
                name: "<clinit>".to_string(),
                descriptor: "()V".to_string(),
                max_stack: method.max_stack,
                max_locals: 0,
                code: method.code,
                exceptions: method.exceptions,
            });
        }
    }
}
