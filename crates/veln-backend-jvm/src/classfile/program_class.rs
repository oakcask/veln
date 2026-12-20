use std::borrow::Cow;

use super::division_sites::DivisionSites;
use super::*;

const SHORT_BRANCH_LIMIT: JvmBackendError =
    JvmBackendError::new("JVM method branch exceeds the short branch limit");

const INITIALIZE_MODULES: &str = "initializeModules";

impl ClassfileEmitter<'_> {
    pub(super) fn function_owner(&self, name: &str) -> Cow<'_, str> {
        if self.split_program
            && let Some(symbol) = self.function_symbols.get(name)
        {
            // The owner filename has a bounded suffix independent of
            // the source identifier, which may already be long.
            return Cow::Owned(format!(
                "{}$Body${}",
                self.options.program_class, symbol.index
            ));
        }
        Cow::Borrowed(&self.options.program_class)
    }

    pub(super) fn function_name(&self, name: &str) -> String {
        self.function_symbols
            .get(name)
            .map(|symbol| symbol.method.clone())
            .unwrap_or_else(|| format!("fn_{}", sanitize_identifier_text(name)))
    }

    pub(super) fn emit_program_classes(
        &mut self,
        classes: &mut Vec<JvmClassFile>,
    ) -> Result<(), JvmBackendError> {
        self.split_program = false;
        let mut divisions = DivisionSites::default();
        match self.emit_combined_program_class(&mut divisions, classes) {
            Err(CONSTANT_POOL_LIMIT | METHOD_CODE_LIMIT | SHORT_BRANCH_LIMIT)
                if self.has_located_division() =>
            {
                // The shared pool can fill (or widen literal loads)
                // before emission reaches the first division.
                // Fix owners before re-emitting calls, without forwarders.
                self.split_program = true;
                divisions = DivisionSites::default();
                self.emit_split_program_classes(&mut divisions, classes)?;
            }
            result => result?,
        }
        divisions.emit(&self.options, classes)
    }

    fn has_located_division(&self) -> bool {
        *self.has_located_division.get_or_init(|| {
            self.program
                .functions
                .iter()
                .any(|function| division_sites::region_has_located_division(&function.body))
        })
    }

    fn emit_combined_program_class(
        &self,
        divisions: &mut DivisionSites,
        classes: &mut Vec<JvmClassFile>,
    ) -> Result<(), JvmBackendError> {
        let mut class = self.program_class();
        for function in &self.program.functions {
            self.add_program_method(&mut class, divisions, function)?;
        }
        self.finish_program_class(class, divisions, classes)
    }

    fn emit_split_program_classes(
        &self,
        divisions: &mut DivisionSites,
        classes: &mut Vec<JvmClassFile>,
    ) -> Result<(), JvmBackendError> {
        self.finish_program_class(self.program_class(), divisions, classes)?;
        for function in &self.program.functions {
            let mut class = ClassBuilder::new(&self.function_owner(&function.name));
            class.access_flags = 0x0031;
            class.constant_pool.borrow_mut().defer_method_owners = true;
            self.add_program_method(&mut class, divisions, function)?;
            self.finish_program_class(class, divisions, classes)?;
        }
        Ok(())
    }

    fn program_class(&self) -> ClassBuilder {
        let mut class = ClassBuilder::new(&self.options.program_class);
        class.access_flags = 0x0031;
        class.add_default_constructor(0x0002);
        self.add_module_initialization(&mut class);
        class
    }

    fn add_program_method(
        &self,
        class: &mut ClassBuilder,
        divisions: &mut DivisionSites,
        function: &IrFunction,
    ) -> Result<(), JvmBackendError> {
        let checkpoint = class.constant_pool.borrow().checkpoint();
        let mut method = self.emit_program_method(class, function, divisions.len, false);
        let use_helpers = !method.division_sites.is_empty()
            && (method.code.len() > usize::from(u16::MAX) || method.short_branch_overflow);
        if use_helpers {
            // Use two-operand calls where even a compact location operand
            // would push this method past its code or branch limits.
            class.constant_pool.borrow_mut().rollback(checkpoint);
            method = self.emit_program_method(class, function, divisions.len, true);
        }
        if let Some(error) = class.constant_pool.borrow().error() {
            return Err(error);
        }
        if method.short_branch_overflow && (self.split_program || self.has_located_division()) {
            return Err(SHORT_BRANCH_LIMIT);
        }
        divisions.extend(
            method.division_sites,
            class.methods.len(),
            method.division_helper_calls,
        );
        class.add_method(MethodInfo {
            access_flags: 0x0008,
            name: self.function_name(&function.name),
            descriptor: object_method_descriptor(function.params.len()),
            max_stack: method.max_stack,
            max_locals: method.max_locals,
            code: method.code,
            exceptions: method.exceptions,
        });
        Ok(())
    }

    fn finish_program_class(
        &self,
        mut class: ClassBuilder,
        divisions: &mut DivisionSites,
        classes: &mut Vec<JvmClassFile>,
    ) -> Result<(), JvmBackendError> {
        // Keep fallback helpers on the caller class so that division does
        // not have to load another generated class in a deep frame.
        divisions.add_helpers(&mut class, &self.options.runtime_class)?;
        // Finishing also charges declarations, headers, and stack-map types
        // to the same pool as the bytecode and helpers.
        classes.push(JvmClassFile {
            path: format!("{}.class", class.name),
            contents: class.finish()?,
        });
        Ok(())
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
        let mut emitter = FunctionBytecodeEmitter::new(self, function);
        emitter.use_division_helpers = use_division_helpers;
        emitter.emit(&mut method);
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
            if self.split_program {
                // Calling the entry's body class will no longer trigger
                // this <clinit>. The entry explicitly calls this anchor.
                class.add_method(MethodInfo {
                    access_flags: 0x0008,
                    name: INITIALIZE_MODULES.to_string(),
                    descriptor: "()V".to_string(),
                    max_stack: 0,
                    max_locals: 0,
                    code: vec![0xb1],
                    exceptions: Vec::new(),
                });
            }
        }
    }

    pub(super) fn emit_module_initialization_anchor(&self, code: &mut MethodCode) {
        if self.split_program && !self.module_value_dependency_order.is_empty() {
            code.invokestatic(&self.options.program_class, INITIALIZE_MODULES, "()V");
        }
    }
}
