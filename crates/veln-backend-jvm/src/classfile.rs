use std::cell::{OnceCell, RefCell};
use std::collections::{BTreeMap, HashMap};
use std::rc::Rc;

use veln_ast::{BinaryOp, ContractKind, PredicateRemainder, PrefixOp};
use veln_ir::{
    ContractObligationStatus, CoreContractCall, CoreModuleValueIdentity, CoreType, IrCallTarget,
    IrCallbackTarget, IrContract, IrDeferredBlock, IrDictEntry, IrExpr, IrExprKind, IrFunction,
    IrHandlerApplication, IrHandlerProvider, IrMatchArm, IrPattern, IrPatternField, IrPatternKind,
    IrRecordField, IrSchemaDecodeDispatchCase, IrSchemaDecodeSpec, IrStmt, IrStmtKind,
    TypedProgram,
};
use veln_literals::parse_integer_literal;

use crate::java::{JavaIdentifierAllocator, sanitize_identifier_text, veln_string_literal_value};
use crate::model::{EntryArgType, JvmBackendError, JvmClassFile, JvmProgram, SanitizedOptions};
use crate::runtime::{
    binary_method, concurrency_method, prelude_method, standard_library_method, stdio_method,
};

mod call_emission;
mod class_builder;
mod constant_pool;
mod contract_emission;
mod contract_value;
mod contracts_and_tail_recursion;
mod division_outlining;
mod division_sites;
mod entry_class;
mod function_flow;
mod local_bindings;
mod method_code;
mod modified_utf8;
mod module_value_class;
mod module_value_order;
mod pattern_and_value_emission;
mod program_class;
mod schema_invocation;
mod schema_metadata;
mod stack_map;

use class_builder::*;
use constant_pool::*;
#[cfg(test)]
pub(crate) use contract_value::split_contract_binary;
use contract_value::{
    ContractScalar, ContractValue, parse_contract_value, strip_contract_outer_parens,
};
pub(crate) use contracts_and_tail_recursion::classify_tail_recursion;
use contracts_and_tail_recursion::{ValueRef, object_method_descriptor, runtime_classes};
use division_sites::{DivisionEncoding, DivisionSite};
pub(crate) use function_flow::TailRecursionEligibility;
use function_flow::{ContractCheckPosition, FunctionBytecodeEmitter};
use method_code::*;
use modified_utf8::modified_utf8_chunks;
use module_value_order::module_values_in_dependency_order;

const PROGRAM_MAJOR_VERSION: u16 = 69;
const JAVA_LANG_OBJECT: &str = "java/lang/Object";
const MODULE_VALUE_DESCRIPTOR: &str = "Ljava/lang/Object;";
const MODULE_VALUES_PER_CLASS: usize = 1_000;
#[cfg(test)]
pub(crate) fn local_binding_retention(program: &TypedProgram, function_name: &str) -> usize {
    let options = SanitizedOptions {
        program_class: "VelnProgram".to_string(),
        runtime_class: "VelnRuntime".to_string(),
    };
    let emitter = ClassfileEmitter::new(program, options);
    let function = program
        .functions
        .iter()
        .find(|function| function.name == function_name)
        .expect("function for local binding retention");
    let class = ClassBuilder::new(&emitter.options.program_class);
    let mut code = MethodCode::new(Rc::clone(&class.constant_pool));
    let mut function_emitter = FunctionBytecodeEmitter::new(&emitter, function);
    function_emitter.emit(&mut code);
    function_emitter.locals.peak_retained_entry_count()
}

#[cfg(test)]
pub(crate) fn function_code_footprint(program: &TypedProgram, function_name: &str) -> usize {
    let options = SanitizedOptions {
        program_class: "VelnProgram".to_string(),
        runtime_class: "VelnRuntime".to_string(),
    };
    let emitter = ClassfileEmitter::new(program, options);
    let function = program
        .functions
        .iter()
        .find(|function| function.name == function_name)
        .expect("function for bytecode footprint");
    let class = ClassBuilder::new(&emitter.options.program_class);
    let mut code = MethodCode::new(Rc::clone(&class.constant_pool));
    let mut function_emitter = FunctionBytecodeEmitter::new(&emitter, function);
    function_emitter.emit(&mut code);
    code.code.len() + code.exceptions.len() * 8
}

#[cfg(test)]
pub(crate) fn function_max_stack(program: &TypedProgram, function_name: &str) -> usize {
    let options = SanitizedOptions {
        program_class: "VelnProgram".to_string(),
        runtime_class: "VelnRuntime".to_string(),
    };
    let emitter = ClassfileEmitter::new(program, options);
    let function = program
        .functions
        .iter()
        .find(|function| function.name == function_name)
        .expect("function for maximum JVM stack");
    let class = ClassBuilder::new(&emitter.options.program_class);
    let mut code = MethodCode::new(Rc::clone(&class.constant_pool));
    let mut function_emitter = FunctionBytecodeEmitter::new(&emitter, function);
    function_emitter.emit(&mut code);
    code.max_stack
}

#[cfg(test)]
pub(crate) fn contract_call_metadata_work(program: &TypedProgram, function_name: &str) -> usize {
    let options = SanitizedOptions {
        program_class: "VelnProgram".to_string(),
        runtime_class: "VelnRuntime".to_string(),
    };
    let emitter = ClassfileEmitter::new(program, options);
    let function = program
        .functions
        .iter()
        .find(|function| function.name == function_name)
        .expect("function for contract call metadata work");
    let class = ClassBuilder::new(&emitter.options.program_class);
    let mut code = MethodCode::new(Rc::clone(&class.constant_pool));
    let mut function_emitter = FunctionBytecodeEmitter::new(&emitter, function);
    function_emitter.emit(&mut code);
    code.contract_call_metadata_work
}

#[cfg(test)]
pub(crate) fn contract_remainder_emission_work(
    program: &TypedProgram,
    function_name: &str,
) -> usize {
    let options = SanitizedOptions {
        program_class: "VelnProgram".to_string(),
        runtime_class: "VelnRuntime".to_string(),
    };
    let emitter = ClassfileEmitter::new(program, options);
    let function = program
        .functions
        .iter()
        .find(|function| function.name == function_name)
        .expect("function for contract remainder emission work");
    let class = ClassBuilder::new(&emitter.options.program_class);
    let mut code = MethodCode::new(Rc::clone(&class.constant_pool));
    let mut function_emitter = FunctionBytecodeEmitter::new(&emitter, function);
    function_emitter.emit(&mut code);
    code.contract_remainder_emission_work
}

#[cfg(test)]
pub(crate) fn contract_remainder_scan_work(program: &TypedProgram, function_name: &str) -> usize {
    let options = SanitizedOptions {
        program_class: "VelnProgram".to_string(),
        runtime_class: "VelnRuntime".to_string(),
    };
    let emitter = ClassfileEmitter::new(program, options);
    let function = program
        .functions
        .iter()
        .find(|function| function.name == function_name)
        .expect("function for contract remainder scan work");
    let class = ClassBuilder::new(&emitter.options.program_class);
    let mut code = MethodCode::new(Rc::clone(&class.constant_pool));
    let mut function_emitter = FunctionBytecodeEmitter::new(&emitter, function);
    function_emitter.emit(&mut code);
    code.contract_remainder_scan_work
}

#[cfg(test)]
pub(crate) fn module_value_identifier_allocation(program: &TypedProgram) -> (Vec<String>, usize) {
    let options = SanitizedOptions {
        program_class: "VelnProgram".to_string(),
        runtime_class: "VelnRuntime".to_string(),
    };
    let emitter = ClassfileEmitter::new(program, options);
    (
        emitter.module_value_names.values().cloned().collect(),
        emitter.identifier_allocation_work,
    )
}

#[cfg(test)]
pub(crate) fn module_value_dependency_order_builds(
    program: &TypedProgram,
    entry_function: &str,
) -> usize {
    let options = SanitizedOptions {
        program_class: "VelnProgram".to_string(),
        runtime_class: "VelnRuntime".to_string(),
    };
    let mut emitter = ClassfileEmitter::new(program, options);
    emitter
        .emit(entry_function, &[])
        .expect("module value dependency order test emission");
    emitter.module_value_dependency_order_builds
}

struct FunctionSymbol {
    method: String,
    index: usize,
}

pub(crate) struct ClassfileEmitter<'a> {
    program: &'a TypedProgram,
    options: SanitizedOptions,
    function_symbols: BTreeMap<String, FunctionSymbol>,
    program_class_groups: Vec<program_class::ProgramClassGroup>,
    has_located_division: OnceCell<bool>,
    module_value_names: BTreeMap<CoreModuleValueIdentity, String>,
    module_value_owners: BTreeMap<CoreModuleValueIdentity, String>,
    module_value_dependency_order: Vec<usize>,
    #[cfg(test)]
    identifier_allocation_work: usize,
    #[cfg(test)]
    module_value_dependency_order_builds: usize,
}

impl<'a> ClassfileEmitter<'a> {
    pub(crate) fn new(program: &'a TypedProgram, options: SanitizedOptions) -> Self {
        let mut function_symbols = BTreeMap::new();
        let mut identifier_allocator = JavaIdentifierAllocator::new();
        for (index, function) in program.functions.iter().enumerate() {
            let method = identifier_allocator
                .allocate(&format!("fn_{}", sanitize_identifier_text(&function.name)));
            function_symbols.insert(function.name.clone(), FunctionSymbol { method, index });
        }
        let mut module_value_names = BTreeMap::new();
        for declaration in &program.module_values {
            let identity = &declaration.identity;
            let name = identifier_allocator.allocate(&format!(
                "value_{}_{}_{}",
                sanitize_identifier_text(identity.package.as_deref().unwrap_or("current")),
                sanitize_identifier_text(identity.module.as_deref().unwrap_or("module")),
                sanitize_identifier_text(&identity.name),
            ));
            module_value_names.insert(identity.clone(), name);
        }
        let module_value_dependency_order = module_values_in_dependency_order(program);
        let mut emitter = Self {
            program,
            options,
            function_symbols,
            program_class_groups: Vec::new(),
            has_located_division: OnceCell::new(),
            module_value_names,
            module_value_owners: BTreeMap::new(),
            module_value_dependency_order,
            #[cfg(test)]
            identifier_allocation_work: identifier_allocator.allocation_work(),
            #[cfg(test)]
            module_value_dependency_order_builds: 1,
        };
        for (position, declaration_index) in emitter
            .module_value_dependency_order
            .iter()
            .copied()
            .enumerate()
        {
            let identity = emitter.program.module_values[declaration_index]
                .identity
                .clone();
            let owner = emitter.module_value_class(position / MODULE_VALUES_PER_CLASS);
            emitter.module_value_owners.insert(identity, owner);
        }
        emitter
    }

    fn module_value_name(&self, identity: &CoreModuleValueIdentity) -> &str {
        self.module_value_names
            .get(identity)
            .unwrap_or_else(|| panic!("missing module value declaration for {identity:?}"))
    }

    fn module_value_owner(&self, identity: &CoreModuleValueIdentity) -> &str {
        self.module_value_owners
            .get(identity)
            .unwrap_or_else(|| panic!("missing module value declaration for {identity:?}"))
    }

    fn module_value_class(&self, class_index: usize) -> String {
        format!("{}$ModuleValues{class_index}", self.options.program_class)
    }

    pub(crate) fn emit(
        &mut self,
        entry_function: &str,
        entry_arg_types: &[EntryArgType],
    ) -> Result<JvmProgram, JvmBackendError> {
        self.emit_with_entry_class(|emitter| {
            emitter.emit_entry_class(entry_function, entry_arg_types)
        })
    }

    pub(crate) fn emit_test_entries(
        &mut self,
        entry_functions: &[String],
    ) -> Result<JvmProgram, JvmBackendError> {
        self.emit_with_entry_class(|emitter| emitter.emit_test_entry_class(entry_functions))
    }

    fn emit_with_entry_class(
        &mut self,
        entry_class: impl FnOnce(&Self) -> Result<Vec<u8>, JvmBackendError>,
    ) -> Result<JvmProgram, JvmBackendError> {
        let mut classes = runtime_classes();
        self.emit_program_classes(&mut classes)?;
        classes.push(JvmClassFile {
            path: "VelnEntry.class".to_string(),
            contents: entry_class(self)?,
        });
        for (class_index, declarations) in self
            .module_value_dependency_order
            .chunks(MODULE_VALUES_PER_CLASS)
            .enumerate()
        {
            let class_name = self.module_value_class(class_index);
            classes.extend(self.emit_module_value_class(&class_name, declarations)?);
        }
        for function in &self.program.functions {
            classes.push(JvmClassFile {
                path: format!(
                    "{}${}.class",
                    self.options.program_class,
                    self.function_name(&function.name)
                ),
                contents: self.emit_function_adapter(function)?,
            });
        }
        Ok(JvmProgram { classes })
    }

    fn emit_function_adapter(&self, function: &IrFunction) -> Result<Vec<u8>, JvmBackendError> {
        let adapter = format!(
            "{}${}",
            self.options.program_class,
            self.function_name(&function.name)
        );
        let mut class = ClassBuilder::new(&adapter);
        class.access_flags = 0x0031;
        class
            .interfaces
            .push(self.runtime_nested(if function.callsite {
                "CallsiteFn"
            } else {
                "Fn"
            }));
        class.add_default_constructor(0x0001);

        let mut code = MethodCode::new(Rc::clone(&class.constant_pool));
        let source_param_count = function.params.len() - usize::from(function.callsite);
        for index in 0..source_param_count {
            code.aload(1);
            code.push_i32(index as i32);
            code.op(0x32);
        }
        if function.callsite {
            code.aload(2);
        }
        code.invokestatic(
            self.function_owner(&function.name),
            &self.function_name(&function.name),
            &object_method_descriptor(function.params.len()),
        );
        code.op(0xb0);
        class.add_method(MethodInfo {
            access_flags: 0x0081,
            name: "call".to_string(),
            descriptor: if function.callsite {
                "([Ljava/lang/Object;Ljava/lang/Object;)Ljava/lang/Object;".to_string()
            } else {
                "([Ljava/lang/Object;)Ljava/lang/Object;".to_string()
            },
            max_stack: code.max_stack,
            max_locals: if function.callsite { 3 } else { 2 },
            code: code.code,
            exceptions: Vec::new(),
        });
        class.finish()
    }

    fn runtime_nested(&self, nested: &str) -> String {
        format!("{}${nested}", self.options.runtime_class)
    }
}
