use super::*;

#[derive(Clone)]
pub(super) struct RegisteredCleanup {
    block: IrDeferredBlock,
    captures: BTreeMap<String, u16>,
}

#[derive(Clone)]
pub(super) struct UnwindNode {
    label: usize,
    exception_entry_label: usize,
    exception_action_label: usize,
    parent: Option<usize>,
    action: UnwindAction,
}

#[derive(Clone)]
enum UnwindAction {
    Cleanup(RegisteredCleanup),
    PopHandler,
}

impl FunctionBytecodeEmitter<'_, '_> {
    pub(super) fn emit_region(
        &mut self,
        code: &mut MethodCode,
        body: &[IrStmt],
        function: bool,
    ) -> bool {
        let parent_unwind = self.active_unwind;
        self.active_cleanup_regions.push(Vec::new());
        let mut returns = false;
        for stmt in body {
            if code.load_search_complete() {
                break;
            }
            match &stmt.kind {
                IrStmtKind::Defer(block) => {
                    self.emit_defer_registration(code, block);
                }
                IrStmtKind::Return { value } => {
                    self.emit_region_return(code, value, function);
                    returns = true;
                    break;
                }
                _ => self.emit_protected_stmt(code, stmt),
            }
        }
        self.active_cleanup_regions
            .pop()
            .expect("active cleanup region");
        self.active_unwind = parent_unwind;
        returns
    }

    fn emit_defer_registration(&mut self, code: &mut MethodCode, block: &IrDeferredBlock) {
        let cleanup = self.register_cleanup(code, block);
        self.active_cleanup_regions
            .last_mut()
            .expect("active cleanup region")
            .push(cleanup.clone());
        self.push_unwind_node(code, UnwindAction::Cleanup(cleanup));
    }

    fn emit_region_return(&mut self, code: &mut MethodCode, value: &IrExpr, function: bool) {
        let exception_start = code.mark();
        let unwind = self.active_unwind;
        let cleanups = self
            .active_cleanup_regions
            .last()
            .expect("active cleanup region")
            .clone();
        let emitted_tail = function && cleanups.is_empty() && self.emit_tail_expr(code, value);
        if emitted_tail {
            let exception_end = code.mark();
            self.protect_exception_range(code, exception_start, exception_end, unwind);
            return;
        }
        if !function || !cleanups.is_empty() {
            self.emit_expr(code, value);
        }
        let exception_end = code.mark();
        self.protect_exception_range(code, exception_start, exception_end, unwind);
        let result = self.alloc_local();
        code.astore(result);
        self.emit_cleanup_sequence(code, cleanups.iter().rev());
        if function && self.has_ensure_contracts() {
            self.emit_ensure_checks_for_result(code, result);
        }
        code.aload(result);
        if function {
            code.op(0xb0);
        }
    }

    pub(super) fn emit_protected_stmt(&mut self, code: &mut MethodCode, stmt: &IrStmt) {
        let exception_start = code.mark();
        let unwind = self.active_unwind;
        self.emit_stmt(code, stmt);
        let exception_end = code.mark();
        self.protect_exception_range(code, exception_start, exception_end, unwind);
    }

    fn register_cleanup(
        &mut self,
        code: &mut MethodCode,
        block: &IrDeferredBlock,
    ) -> RegisteredCleanup {
        let mut captures = BTreeMap::new();
        for capture in &block.captures {
            self.emit_local(code, &capture.name);
            let slot = self.alloc_local();
            code.astore(slot);
            captures.insert(capture.name.clone(), slot);
        }
        RegisteredCleanup {
            block: block.clone(),
            captures,
        }
    }

    fn emit_registered_cleanup(&mut self, code: &mut MethodCode, cleanup: &RegisteredCleanup) {
        let locals_mark = self.locals.mark();
        let saved_next = self.next_local;
        for (name, slot) in &cleanup.captures {
            self.locals.insert(name.clone(), *slot);
        }
        for stmt in &cleanup.block.body {
            if code.load_search_complete() {
                break;
            }
            match &stmt.kind {
                IrStmtKind::Return { value } => {
                    self.emit_expr(code, value);
                    code.op(0x57);
                }
                IrStmtKind::Defer(_) => {
                    unreachable!("nested deferred registration is rejected before backend lowering")
                }
                _ => self.emit_stmt(code, stmt),
            }
        }
        self.locals.rollback(locals_mark);
        self.next_local = saved_next;
    }

    fn emit_cleanup_sequence<'cleanup>(
        &mut self,
        code: &mut MethodCode,
        cleanups: impl Iterator<Item = &'cleanup RegisteredCleanup>,
    ) {
        let mut cleanups = cleanups.peekable();
        if cleanups.peek().is_none() {
            return;
        }
        let primary_failure = self.alloc_local();
        let cleanup_failure = self.alloc_local();
        code.op(0x01);
        code.astore(primary_failure);
        for cleanup in cleanups {
            self.emit_cleanup_attempt(code, cleanup, primary_failure, cleanup_failure);
        }
        code.aload(primary_failure);
        let completed = code.branch(0xc6);
        code.aload(primary_failure);
        code.op(0xbf);
        code.bind(completed);
    }

    fn emit_cleanup_attempt(
        &mut self,
        code: &mut MethodCode,
        cleanup: &RegisteredCleanup,
        primary_failure: u16,
        cleanup_failure: u16,
    ) {
        let cleanup_start = code.mark();
        self.emit_registered_cleanup(code, cleanup);
        let cleanup_end = code.mark();
        let next_cleanup = code.new_label();
        let failure_handler = code.new_label();
        code.branch_wide_to(next_cleanup);
        code.bind(failure_handler);
        code.astore(cleanup_failure);
        code.aload(primary_failure);
        let has_primary_failure = code.branch(0xc7);
        code.aload(cleanup_failure);
        code.astore(primary_failure);
        code.branch_wide_to(next_cleanup);
        code.bind(has_primary_failure);
        self.emit_attach_cleanup_failure(code, primary_failure, cleanup_failure);
        code.bind(next_cleanup);
        code.add_exception_handler_to_label(cleanup_start, cleanup_end, failure_handler);
    }

    pub(in super::super) fn emit_attach_cleanup_failure(
        &self,
        code: &mut MethodCode,
        primary_failure: u16,
        cleanup_failure: u16,
    ) {
        code.aload(primary_failure);
        code.aload(cleanup_failure);
        code.invokestatic(
            &self.program.options.runtime_class,
            "attachCleanupFailure",
            "(Ljava/lang/Throwable;Ljava/lang/Throwable;)V",
        );
    }

    pub(in super::super) fn push_handler_unwind(&mut self, code: &mut MethodCode) -> Option<usize> {
        let parent = self.active_unwind;
        self.push_unwind_node(code, UnwindAction::PopHandler);
        parent
    }

    pub(in super::super) fn restore_unwind(&mut self, unwind: Option<usize>) {
        self.active_unwind = unwind;
    }

    pub(in super::super) fn emit_try_unwind(&mut self, code: &mut MethodCode, result: u16) {
        let unwind_result = self.unwind_result;
        code.aload(result);
        code.astore(unwind_result);
        self.exception_unwind_used = true;
        self.unwind_return_label(code);
        let target = match self.active_unwind {
            Some(node) => self.unwind_nodes[node].label,
            None => self.unwind_return_label.expect("unwind return label"),
        };
        code.branch_wide_from_any_stack_to(target);
    }

    fn push_unwind_node(&mut self, code: &mut MethodCode, action: UnwindAction) {
        let node = UnwindNode {
            label: code.new_label(),
            exception_entry_label: code.new_label(),
            exception_action_label: code.new_label(),
            parent: self.active_unwind,
            action,
        };
        self.active_unwind = Some(self.unwind_nodes.len());
        self.unwind_nodes.push(node);
    }

    fn protect_exception_range(
        &mut self,
        code: &mut MethodCode,
        start_pc: usize,
        end_pc: usize,
        unwind: Option<usize>,
    ) {
        let Some(unwind) = unwind else {
            return;
        };
        if start_pc == end_pc {
            return;
        }
        self.exception_unwind_used = true;
        code.add_exception_handler_to_label(
            start_pc,
            end_pc,
            self.unwind_nodes[unwind].exception_entry_label,
        );
    }

    fn unwind_return_label(&mut self, code: &mut MethodCode) -> usize {
        match self.unwind_return_label {
            Some(label) => label,
            None => {
                let label = code.new_label();
                self.unwind_return_label = Some(label);
                label
            }
        }
    }

    pub(super) fn emit_unwind_blocks(&mut self, code: &mut MethodCode) {
        if code.load_search_complete()
            || (self.unwind_return_label.is_none() && !self.exception_unwind_used)
        {
            return;
        }
        let scratch_base = self.max_local;
        let throw_label = self.exception_unwind_used.then(|| code.new_label());
        if let Some(return_label) = self.unwind_return_label {
            self.emit_return_unwind_blocks(code, return_label, throw_label, scratch_base);
        }
        if let Some(throw_label) = throw_label {
            self.emit_exception_unwind_blocks(code, throw_label, scratch_base);
        }
        self.active_unwind = None;
    }

    fn emit_return_unwind_blocks(
        &mut self,
        code: &mut MethodCode,
        return_label: usize,
        throw_label: Option<usize>,
        scratch_base: u16,
    ) {
        for index in 0..self.unwind_nodes.len() {
            if code.load_search_complete() {
                return;
            }
            let node = self.unwind_nodes[index].clone();
            code.bind(node.label);
            self.prepare_unwind_node(node.parent, scratch_base);
            let target = self.return_unwind_target(node.parent, return_label);
            match node.action {
                UnwindAction::Cleanup(cleanup) => {
                    let cleanup_failure_handler =
                        self.emit_cleanup_with_failure_handler(code, &cleanup);
                    code.branch_wide_to(target);
                    code.bind(cleanup_failure_handler);
                    code.astore(self.unwind_result);
                    let failure_target = self.exception_unwind_target(
                        node.parent,
                        throw_label.expect("exception unwind label"),
                    );
                    code.branch_wide_to(failure_target);
                }
                UnwindAction::PopHandler => {
                    let cleanup_start = code.mark();
                    self.emit_pop_handler(code);
                    let cleanup_end = code.mark();
                    code.branch_wide_to(target);
                    let cleanup_failure_handler = code.new_label();
                    code.add_exception_handler_to_label(
                        cleanup_start,
                        cleanup_end,
                        cleanup_failure_handler,
                    );
                    code.bind(cleanup_failure_handler);
                    code.astore(self.unwind_result);
                    let failure_target = self.exception_unwind_target(
                        node.parent,
                        throw_label.expect("exception unwind label"),
                    );
                    code.branch_wide_to(failure_target);
                }
            }
        }
        code.bind(return_label);
        let result = self.unwind_result;
        self.emit_ensure_checks_for_result(code, result);
        code.aload(result);
        code.op(0xb0);
    }

    fn emit_exception_unwind_blocks(
        &mut self,
        code: &mut MethodCode,
        throw_label: usize,
        scratch_base: u16,
    ) {
        for index in 0..self.unwind_nodes.len() {
            if code.load_search_complete() {
                return;
            }
            let node = self.unwind_nodes[index].clone();
            code.bind(node.exception_entry_label);
            code.astore(self.unwind_result);
            code.bind(node.exception_action_label);
            self.prepare_unwind_node(node.parent, scratch_base);
            let target = self.exception_unwind_target(node.parent, throw_label);
            match node.action {
                UnwindAction::Cleanup(cleanup) => {
                    let cleanup_failure_handler =
                        self.emit_cleanup_with_failure_handler(code, &cleanup);
                    code.branch_wide_to(target);
                    code.bind(cleanup_failure_handler);
                    let cleanup_failure = self.alloc_local();
                    code.astore(cleanup_failure);
                    self.emit_attach_cleanup_failure(code, self.unwind_result, cleanup_failure);
                    code.branch_wide_to(target);
                }
                UnwindAction::PopHandler => {
                    let cleanup_start = code.mark();
                    self.emit_pop_handler(code);
                    let cleanup_end = code.mark();
                    code.branch_wide_to(target);
                    let cleanup_failure_handler = code.new_label();
                    code.add_exception_handler_to_label(
                        cleanup_start,
                        cleanup_end,
                        cleanup_failure_handler,
                    );
                    code.bind(cleanup_failure_handler);
                    let cleanup_failure = self.alloc_local();
                    code.astore(cleanup_failure);
                    self.emit_attach_cleanup_failure(code, self.unwind_result, cleanup_failure);
                    code.branch_wide_to(target);
                }
            }
        }
        code.bind(throw_label);
        code.aload(self.unwind_result);
        code.op(0xbf);
    }

    fn prepare_unwind_node(&mut self, parent: Option<usize>, scratch_base: u16) {
        self.active_unwind = parent;
        self.next_local = scratch_base;
    }

    fn emit_cleanup_with_failure_handler(
        &mut self,
        code: &mut MethodCode,
        cleanup: &RegisteredCleanup,
    ) -> usize {
        let cleanup_start = code.mark();
        self.emit_registered_cleanup(code, cleanup);
        let cleanup_end = code.mark();
        let cleanup_failure_handler = code.new_label();
        code.add_exception_handler_to_label(cleanup_start, cleanup_end, cleanup_failure_handler);
        cleanup_failure_handler
    }

    fn return_unwind_target(&self, parent: Option<usize>, return_label: usize) -> usize {
        match parent {
            Some(parent) => self.unwind_nodes[parent].label,
            None => return_label,
        }
    }

    fn exception_unwind_target(&self, parent: Option<usize>, throw_label: usize) -> usize {
        match parent {
            Some(parent) => self.unwind_nodes[parent].exception_action_label,
            None => throw_label,
        }
    }

    pub(super) fn emit_cleanup_region(&mut self, code: &mut MethodCode, body: &[IrStmt]) {
        let locals_mark = self.locals.mark();
        let saved_next = self.next_local;
        if !self.emit_region(code, body, false) {
            self.emit_unit(code);
        }
        self.locals.rollback(locals_mark);
        self.next_local = saved_next;
    }
}
