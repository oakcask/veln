use std::ops::Range;

use super::division_outlining::{CallerSpace, DivisionOutliner, OutlinePolicy};
use super::division_sites::{ClassDivisionSites, DivisionSites};
use super::*;

const SHORT_BRANCH_LIMIT: JvmBackendError =
    JvmBackendError::new("JVM method branch exceeds the short branch limit");

const PREPARE_PROGRAM: &str = "prepareProgram";
const LINK_BODY_CLASS: &str = "linkBodyClass";

pub(super) struct ProgramClassGroup {
    functions: Range<usize>,
    owner: String,
}

impl ClassfileEmitter<'_> {
    pub(super) fn function_owner(&self, name: &str) -> &str {
        if !self.program_class_groups.is_empty()
            && let Some(symbol) = self.function_symbols.get(name)
        {
            let group = self
                .program_class_groups
                .partition_point(|group| group.functions.end <= symbol.index);
            return &self.program_class_groups[group].owner;
        }
        &self.options.program_class
    }

    pub(super) fn has_split_program_classes(&self) -> bool {
        self.program_class_groups.len() > 1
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
        self.program_class_groups.clear();
        let mut divisions = DivisionSites::default();
        let class = self.program_class();
        let shared_pool = Rc::clone(&class.constant_pool);
        match self.emit_combined_program_class(class, &mut divisions, classes) {
            Err(CONSTANT_POOL_LIMIT | METHOD_CODE_LIMIT | SHORT_BRANCH_LIMIT)
                if self.has_located_division() =>
            {
                let shared_loads = shared_pool.borrow().loads.preferred_keys().to_vec();
                drop(shared_pool);
                return self.emit_partitioned_program_classes(&shared_loads, classes);
            }
            result => result?,
        }
        drop(shared_pool);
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
        mut class: ClassBuilder,
        divisions: &mut DivisionSites,
        classes: &mut Vec<JvmClassFile>,
    ) -> Result<(), JvmBackendError> {
        let mut class_sites = divisions.for_class();
        let can_pack_divisions =
            self.add_program_methods(&mut class, &mut class_sites, &self.program.functions, None)?;
        let has_helpers = class_sites.has_helpers();
        match self.finish_program_class(class, class_sites, divisions, classes) {
            Err(CONSTANT_POOL_LIMIT) if has_helpers => {
                // Try the tighter encoding in place before bisecting every
                // group along the path to an isolated large caller.
                let result = try_division_outlines(can_pack_divisions, |policy| {
                    let mut class = self.program_class();
                    let mut class_sites = divisions.for_class();
                    self.add_program_methods(
                        &mut class,
                        &mut class_sites,
                        &self.program.functions,
                        Some(policy),
                    )?;
                    self.finish_program_class(class, class_sites, divisions, classes)
                });
                match result {
                    Err(METHOD_CODE_LIMIT | SHORT_BRANCH_LIMIT) => Err(CONSTANT_POOL_LIMIT),
                    result => result,
                }
            }
            result => result,
        }
    }

    fn emit_partitioned_program_classes(
        &mut self,
        shared_loads: &[CpKey],
        classes: &mut Vec<JvmClassFile>,
    ) -> Result<(), JvmBackendError> {
        // Split only groups that hit a limit. Small callees keep sharing an
        // owner, so a caller does not need a separate class constant per call.
        // Bisect failing groups to bound the number of emission passes, even
        // if the first overflow is close to the end of a group.
        let mut groups = Vec::new();
        self.bisect_program_group(0..self.program.functions.len(), &mut groups);
        loop {
            self.program_class_groups = groups;
            groups = Vec::new();
            let mut divisions = DivisionSites::default();
            let mut emitted = Vec::new();
            let mut retry = false;
            for group in &self.program_class_groups {
                match self.emit_program_class_group(
                    group,
                    shared_loads,
                    &mut divisions,
                    &mut emitted,
                ) {
                    Err(CONSTANT_POOL_LIMIT | METHOD_CODE_LIMIT | SHORT_BRANCH_LIMIT)
                        if group.functions.len() > 1 =>
                    {
                        self.bisect_program_group(group.functions.clone(), &mut groups);
                        retry = true;
                    }
                    result => {
                        result?;
                        groups.push(self.program_class_group(group.functions.clone()));
                    }
                }
            }
            // Changing owners can affect references from any group. Commit
            // only a whole layout that has passed final classfile validation.
            if !retry {
                divisions.emit(&self.options, &mut emitted)?;
                classes.extend(emitted);
                return Ok(());
            }
        }
    }

    fn bisect_program_group(&self, functions: Range<usize>, groups: &mut Vec<ProgramClassGroup>) {
        if functions.len() > 1 {
            let mid = functions.start + functions.len() / 2;
            groups.push(self.program_class_group(functions.start..mid));
            groups.push(self.program_class_group(mid..functions.end));
        } else {
            groups.push(self.program_class_group(functions));
        }
    }

    fn program_class_group(&self, functions: Range<usize>) -> ProgramClassGroup {
        let owner = if functions.start == 0 {
            self.options.program_class.clone()
        } else {
            // Keep filenames independent of the custom program name and use
            // a JVM-valid hyphen to avoid collisions with sanitized names.
            format!("VelnBody-{}", functions.start)
        };
        ProgramClassGroup { functions, owner }
    }

    fn emit_program_class_group(
        &self,
        group: &ProgramClassGroup,
        shared_loads: &[CpKey],
        divisions: &mut DivisionSites,
        classes: &mut Vec<JvmClassFile>,
    ) -> Result<(), JvmBackendError> {
        let class = ClassBuilder::new(&group.owner);
        let unseeded_pool = Rc::clone(&class.constant_pool);
        unseeded_pool.borrow_mut().loads = NarrowLoads::split(shared_loads);
        let new_seeded_class = || {
            let class = ClassBuilder::new(&group.owner);
            class
                .constant_pool
                .borrow_mut()
                .seed_shared_loads(shared_loads, &unseeded_pool.borrow().loads);
            class
        };
        let result = self.emit_split_program_class(class, group, divisions, classes, None);
        let needs_seed = unseeded_pool.borrow().loads.needs_seed();
        let result = match result {
            Err(CONSTANT_POOL_LIMIT | METHOD_CODE_LIMIT | SHORT_BRANCH_LIMIT) if needs_seed => {
                // Retry before bisecting. Widened loads can either exceed a
                // method limit directly or force division helpers whose refs
                // exceed the pool limit at class finish.
                self.emit_split_program_class(new_seeded_class(), group, divisions, classes, None)
            }
            result => result,
        };
        match result {
            Err(CONSTANT_POOL_LIMIT) if group.functions.len() == 1 => {
                // Another class partition cannot reduce this caller's pool.
                try_division_outlines(true, |policy| {
                    let class = if needs_seed {
                        new_seeded_class()
                    } else {
                        ClassBuilder::new(&group.owner)
                    };
                    self.emit_split_program_class(class, group, divisions, classes, Some(policy))
                })
            }
            result => result,
        }
    }

    fn emit_split_program_class(
        &self,
        mut class: ClassBuilder,
        group: &ProgramClassGroup,
        divisions: &mut DivisionSites,
        classes: &mut Vec<JvmClassFile>,
        outline_divisions: Option<OutlinePolicy>,
    ) -> Result<(), JvmBackendError> {
        class.access_flags = 0x0031;
        class.constant_pool.borrow_mut().defer_method_owners = true;
        if group.functions.start == 0 {
            class.add_default_constructor(0x0002);
        }
        let mut class_sites = divisions.for_class();
        self.add_program_methods(
            &mut class,
            &mut class_sites,
            &self.program.functions[group.functions.clone()],
            outline_divisions,
        )?;
        if group.functions.start == 0 {
            self.add_program_initialization(&mut class);
        } else {
            add_static_noop(&mut class, LINK_BODY_CLASS);
        }
        self.finish_program_class(class, class_sites, divisions, classes)
    }

    fn add_program_methods(
        &self,
        class: &mut ClassBuilder,
        divisions: &mut ClassDivisionSites,
        functions: &[IrFunction],
        outline_divisions: Option<OutlinePolicy>,
    ) -> Result<bool, JvmBackendError> {
        let mut can_pack_divisions = false;
        for (index, function) in functions.iter().enumerate() {
            let first_site = divisions.next_site();
            let method = self.layout_program_method(class, function, first_site, outline_divisions);
            let pool_error = class.constant_pool.borrow().error();
            let pool_failed = pool_error.is_some();
            let limit = pool_error.or_else(|| {
                if method.short_branch_overflow {
                    Some(SHORT_BRANCH_LIMIT)
                } else if method.code.len() > usize::from(u16::MAX) {
                    Some(METHOD_CODE_LIMIT)
                } else {
                    None
                }
            });
            if let Some(error) = limit {
                let retryable = matches!(
                    error,
                    CONSTANT_POOL_LIMIT | METHOD_CODE_LIMIT | SHORT_BRANCH_LIMIT
                );
                if retryable && self.has_located_division() {
                    drop(method);
                    self.probe_later_loads(class, &functions[index + 1..]);
                    return Err(error);
                }
                if pool_failed {
                    return Err(error);
                }
            }
            can_pack_divisions |= method.has_division_outline_candidate;
            let caller = class.methods.len();
            divisions.extend(method.division_sites, caller, method.division_helper_calls);
            class.add_method(MethodInfo {
                access_flags: 0x0008,
                name: self.function_name(&function.name),
                descriptor: object_method_descriptor(function.params.len()),
                max_stack: method.max_stack,
                max_locals: method.max_locals,
                code: method.code,
                exceptions: method.exceptions,
            });
            divisions.add_outlines(class, caller, method.division_outlines);
        }
        Ok(can_pack_divisions)
    }

    fn probe_later_loads(&self, class: &ClassBuilder, functions: &[IrFunction]) {
        if !class.constant_pool.borrow_mut().start_load_probe() {
            return;
        }
        for function in functions {
            if !class.constant_pool.borrow().loads.needs_more_keys() {
                break;
            }
            // Reuse the emitter's load order, but don't lay out helpers or
            // allocate site IDs in code that cannot be published.
            self.emit_program_method(class, function, 0, DivisionEncoding::Inline, None);
        }
    }

    fn program_class(&self) -> ClassBuilder {
        let mut class = ClassBuilder::new(&self.options.program_class);
        class.access_flags = 0x0031;
        class.constant_pool.borrow_mut().loads = NarrowLoads::shared();
        class.add_default_constructor(0x0002);
        self.add_program_initialization(&mut class);
        class
    }

    fn layout_program_method(
        &self,
        class: &ClassBuilder,
        function: &IrFunction,
        first_site: usize,
        outline_divisions: Option<OutlinePolicy>,
    ) -> MethodCode {
        let outline_divisions = match outline_divisions {
            Some(OutlinePolicy::RecoverCallerSpace) => {
                if division_sites::region_has_located_division(&function.body)
                    && let Some(method) = self.layout_with_caller_space(class, function, first_site)
                {
                    return method;
                }
                // Other methods in the class can still share the pool with
                // this method's site helpers if the recovered layouts fit.
                None
            }
            policy => policy,
        };
        let checkpoint = class.constant_pool.borrow().checkpoint();
        let encoding = if outline_divisions.is_some() {
            DivisionEncoding::Immediate
        } else {
            DivisionEncoding::Inline
        };
        let method = self.emit_program_method(
            class,
            function,
            first_site,
            encoding,
            outline_divisions.map(DivisionOutliner::divisions),
        );
        let use_helpers = !method.division_sites.is_empty()
            && class.constant_pool.borrow().allocates_entries()
            && (method.code.len() > usize::from(u16::MAX) || method.short_branch_overflow);
        if use_helpers {
            // Use two-operand calls where even a compact location operand
            // would push this method past its code or branch limits. On the
            // outlining retry, keep the cuts but use helpers in the caller
            // only; the moved sites have room for inline tokens.
            drop(method);
            class.constant_pool.borrow_mut().rollback(checkpoint);
            self.emit_program_method(
                class,
                function,
                first_site,
                DivisionEncoding::Helper,
                outline_divisions.map(DivisionOutliner::divisions),
            )
        } else {
            method
        }
    }

    fn layout_with_caller_space(
        &self,
        class: &ClassBuilder,
        function: &IrFunction,
        first_site: usize,
    ) -> Option<MethodCode> {
        let checkpoint = class.constant_pool.borrow().checkpoint();
        let mut probe = self.emit_program_method(
            class,
            function,
            first_site,
            DivisionEncoding::Immediate,
            Some(DivisionOutliner::measure_regions()),
        );
        let room = probe.caller_space.take().expect("caller space probe");
        if class.constant_pool.borrow().error().is_some() {
            class.constant_pool.borrow_mut().rollback(checkpoint);
            return None;
        }
        if !probe.short_branch_overflow && probe.code.len() <= usize::from(u16::MAX) {
            return Some(probe);
        }
        let selected = room.select(probe.code.len());
        drop(probe);
        class.constant_pool.borrow_mut().rollback(checkpoint);
        // A moved region still references the same callees. It pays a few
        // pool entries to make room for immediate tokens, not for a layout
        // that still needs site helpers. Verify the method and finish the pool
        // as usual; the measured cuts do not authorize publishing a class.
        Some(self.emit_program_method(
            class,
            function,
            first_site,
            DivisionEncoding::Immediate,
            Some(DivisionOutliner::move_regions(selected?)),
        ))
    }

    fn finish_program_class(
        &self,
        mut class: ClassBuilder,
        class_sites: ClassDivisionSites,
        divisions: &mut DivisionSites,
        classes: &mut Vec<JvmClassFile>,
    ) -> Result<(), JvmBackendError> {
        // Keep fallback helpers on the caller class so that division does
        // not have to load another generated class in a deep frame.
        let sites = class_sites.link_calls(&mut class, &self.options.runtime_class)?;
        // Finishing also charges declarations, headers, and stack-map types
        // to the same pool as the bytecode and helpers.
        classes.push(JvmClassFile {
            path: format!("{}.class", class.name),
            contents: class.finish()?,
        });
        divisions.extend(sites);
        Ok(())
    }

    fn emit_program_method(
        &self,
        class: &ClassBuilder,
        function: &IrFunction,
        first_division_site: usize,
        division_encoding: DivisionEncoding,
        outliner: Option<DivisionOutliner>,
    ) -> MethodCode {
        let mut method = MethodCode::new(Rc::clone(&class.constant_pool));
        method.first_division_site = first_division_site;
        let mut emitter = FunctionBytecodeEmitter::new(self, function);
        method.division_encoding = division_encoding;
        if outliner
            .as_ref()
            .is_some_and(DivisionOutliner::measures_regions)
        {
            method.caller_space = Some(CallerSpace::default());
        }
        emitter.division_outliner = outliner;
        emitter.emit(&mut method);
        method
    }

    fn add_program_initialization(&self, class: &mut ClassBuilder) {
        if !self.has_split_program_classes() && self.module_value_dependency_order.is_empty() {
            return;
        }
        let mut method = MethodCode::new(Rc::clone(&class.constant_pool));
        if self.has_split_program_classes() {
            // Link only the extra program body classes introduced by the
            // partition. The no-op calls give the JVM room to load/verify
            // them before a user call reaches them on a deep stack.
            for group in &self.program_class_groups[1..] {
                method.invokestatic(&group.owner, LINK_BODY_CLASS, "()V");
            }
            add_static_noop(class, PREPARE_PROGRAM);
        }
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

    pub(super) fn emit_program_preparation(&self, code: &mut MethodCode) {
        if self.has_split_program_classes() {
            code.invokestatic(&self.options.program_class, PREPARE_PROGRAM, "()V");
        }
    }
}

fn try_division_outlines(
    can_pack_divisions: bool,
    mut emit: impl FnMut(OutlinePolicy) -> Result<(), JvmBackendError>,
) -> Result<(), JvmBackendError> {
    // Prefer large cuts to limit the number of new calls. If they do not
    // fit, consider smaller cuts that save helper references. Finally, move
    // straight-line regions to let the caller dispense with helpers.
    if !can_pack_divisions {
        return emit(OutlinePolicy::RecoverCallerSpace);
    }
    let result = match emit(OutlinePolicy::LargeRegions) {
        Err(CONSTANT_POOL_LIMIT | METHOD_CODE_LIMIT | SHORT_BRANCH_LIMIT) => {
            emit(OutlinePolicy::SavePoolSlots)
        }
        result => return result,
    };
    match result {
        Err(CONSTANT_POOL_LIMIT | METHOD_CODE_LIMIT | SHORT_BRANCH_LIMIT) => {
            match emit(OutlinePolicy::RecoverCallerSpace) {
                Err(CONSTANT_POOL_LIMIT | METHOD_CODE_LIMIT | SHORT_BRANCH_LIMIT) => result,
                other => other,
            }
        }
        _ => result,
    }
}

fn add_static_noop(class: &mut ClassBuilder, name: &str) {
    class.add_method(MethodInfo {
        access_flags: 0x0008,
        name: name.to_string(),
        descriptor: "()V".to_string(),
        max_stack: 0,
        max_locals: 0,
        code: vec![0xb1],
        exceptions: Vec::new(),
    });
}
