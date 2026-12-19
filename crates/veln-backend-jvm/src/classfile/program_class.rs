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
            let mut method = MethodCode::new(Rc::clone(&class.constant_pool));
            let mut emitter = FunctionBytecodeEmitter::new(self, function);
            emitter.emit(&mut method);
            let name = self.function_name(&function.name);
            let descriptor = object_method_descriptor(function.params.len());
            divisions.add_method(&name, &descriptor, method.division_sites);
            class.add_method(MethodInfo {
                access_flags: 0x0008,
                name,
                descriptor,
                max_stack: method.max_stack,
                max_locals: method.max_locals,
                code: method.code,
                exceptions: method.exceptions,
            });
        }
        classes.push(JvmClassFile {
            path: format!("{}.class", self.options.program_class),
            contents: class.finish()?,
        });
        if let Some(metadata) = divisions.finish(&self.options.program_class)? {
            classes.push(metadata);
        }
        Ok(())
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
