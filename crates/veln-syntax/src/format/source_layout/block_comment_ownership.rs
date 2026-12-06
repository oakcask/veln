use super::LineComments;

#[derive(Default)]
struct RetainedCommentOwners {
    leading_boundaries: std::collections::BTreeSet<usize>,
    trailing_owners: std::collections::BTreeSet<usize>,
    continued_context_owners: std::collections::BTreeSet<usize>,
}

impl RetainedCommentOwners {
    fn exclude_context_continuations(&mut self) {
        self.trailing_owners
            .retain(|owner| !self.continued_context_owners.contains(owner));
    }
}

impl LineComments {
    pub(in super::super) fn record_commented_block_migration(&self) {
        self.migrated_commented_block.set(true);
    }

    pub(in super::super) fn has_commented_block_migration(&self) -> bool {
        self.migrated_commented_block.get()
    }

    pub(in super::super) fn block_chain_comments_have_retained_owners<'a>(
        &self,
        chain: &veln_source::SourceSpan,
        block: &veln_source::SourceSpan,
        body: &[crate::BodyLine],
        terminal_handler: Option<&veln_source::SourceSpan>,
        entries: impl Iterator<Item = &'a crate::HandlerEntry>,
    ) -> bool {
        let terminal_if = terminal_handler.is_some()
            && matches!(body, [crate::BodyLine::Expr { expr, .. }]
                if matches!(expr.kind, crate::ExprKind::If { .. }));
        let mut retained = RetainedCommentOwners::default();
        self.collect_retained_body_comments(body, &mut retained);
        for entry in entries {
            // A merged block renders outer entries as well as the entries
            // already in its destination. Neither set belongs to the sole
            // conditional's child subtree.
            if terminal_if && !self.if_entry_contexts_have_scoped_line_comments(entry) {
                return false;
            }
            self.collect_retained_entry_comments(entry, &mut retained);
        }
        if terminal_handler.is_some()
            && let [crate::BodyLine::Expr { expr, .. }] = body
            && matches!(
                expr.kind,
                crate::ExprKind::Match { .. } | crate::ExprKind::If { .. }
            )
        {
            // The inner terminal-block gate proves only its own entries. Apply
            // the same context-continuation exclusion to every entry merged
            // into that block, after all collectors have authorized owners.
            // Keep the general block's body and boundary eligibility unchanged.
            retained.exclude_context_continuations();
        }
        let terminal_end = terminal_handler.and_then(|handler| {
            self.end_token_offsets
                .range(handler.start.offset..handler.end.offset)
                .next_back()
        });
        // An existing block retains its with/end boundaries. A terminal
        // begin loses both delimiters: even leading comments on its end
        // must not become comments on the new handler's with.
        let leading_boundary = |owner: &usize| {
            terminal_handler.is_some()
                && (*owner == block.end.offset || Some(owner) == terminal_end)
        };
        self.comments_have_retained_owners(chain, &retained, leading_boundary)
    }

    pub(in super::super) fn match_block_comments_have_retained_owners(
        &self,
        handler: &crate::Expr,
    ) -> bool {
        let crate::ExprKind::Handle {
            body: crate::HandleBody::Block { body, block_span },
            entries,
            ..
        } = &handler.kind
        else {
            return true;
        };
        let [crate::BodyLine::Expr { expr, .. }] = body.as_slice() else {
            return true;
        };
        if !matches!(expr.kind, crate::ExprKind::Match { .. })
            || !self.has_comment_in_span(&handler.span)
        {
            return true;
        }
        // Unlike a migration, an existing block keeps its with/end. Validate
        // the entire handler, including entries and their context expressions,
        // before relaxing retention for its sole match body.
        let mut retained = self.retained_match_chain_owners(expr, entries.iter());
        // The enclosing expression renderer consumes the completed handler's
        // trailing comment; unlike migration, its closing end does not vanish.
        self.collect_completed_expression_owners(handler.span.end.offset, &mut retained);
        let terminal_end = self
            .end_token_offsets
            .range(handler.span.start.offset..handler.span.end.offset)
            .next_back();
        self.comments_have_retained_owners(&handler.span, &retained, |owner| {
            *owner == handler.span.start.offset
                || *owner == block_span.end.offset
                || Some(owner) == terminal_end
        })
    }

    pub(in super::super) fn match_chain_comments_have_retained_owners<'a>(
        &self,
        chain: &veln_source::SourceSpan,
        body: &crate::Expr,
        entries: impl Iterator<Item = &'a crate::HandlerEntry>,
    ) -> bool {
        if !matches!(body.kind, crate::ExprKind::Match { .. }) {
            return false;
        }
        let retained = self.retained_match_chain_owners(body, entries);
        self.comments_have_retained_owners(chain, &retained, |_| false)
    }

    fn retained_match_chain_owners<'a>(
        &self,
        body: &crate::Expr,
        entries: impl Iterator<Item = &'a crate::HandlerEntry>,
    ) -> RetainedCommentOwners {
        let crate::ExprKind::Match { scrutinee, arms } = &body.kind else {
            unreachable!("retained match owners require a match");
        };
        let mut retained = RetainedCommentOwners::default();
        // Unlike ordinary match formatting, this renderer retains the match
        // and arm delimiters. Authorize only its explicit consumption sites.
        if let Some((start, _)) = self
            .code_offsets
            .range(body.span.start.offset..body.span.end.offset)
            .find(|(_, kind)| **kind == crate::TokenKind::Match)
        {
            retained.leading_boundaries.insert(*start);
        }
        if self.body_continuations_have_retained_owners(scrutinee, &scrutinee.span) {
            self.collect_retained_expression_comments(scrutinee, &mut retained);
        }
        self.collect_completed_expression_owners(scrutinee.span.end.offset, &mut retained);
        for arm in arms {
            retained
                .leading_boundaries
                .insert(arm.pattern.span.start.offset);
            if self.body_continuations_have_retained_owners(&arm.expr, &arm.expr.span) {
                self.collect_retained_expression_comments(&arm.expr, &mut retained);
            }
            self.collect_completed_expression_owners(arm.expr.span.end.offset, &mut retained);
        }
        if let Some(end) = self
            .end_token_offsets
            .range(body.span.start.offset..body.span.end.offset)
            .next_back()
        {
            retained.leading_boundaries.insert(*end);
            retained.trailing_owners.insert(*end);
        }
        for entry in entries {
            self.collect_retained_entry_comments(entry, &mut retained);
        }
        // Entry continuation collection precedes context rendering. A begin's
        // actual closing end can therefore escape to the entry even though the
        // cleanup renderer could retain it. Remove these owners only after all
        // collection: completed arguments/call children can authorize them too.
        // This guarantee covers migrated and existing terminal-match blocks;
        // the older general block migration keeps its continuation behavior.
        retained.exclude_context_continuations();
        retained
    }

    pub(in super::super) fn if_chain_comments_have_retained_owners<'a>(
        &self,
        chain: &veln_source::SourceSpan,
        body: &crate::Expr,
        entries: impl Iterator<Item = &'a crate::HandlerEntry>,
    ) -> bool {
        self.retained_if_chain_owners(body, entries)
            .is_some_and(|retained| self.comments_have_retained_owners(chain, &retained, |_| false))
    }

    pub(in super::super) fn if_block_comments_have_retained_owners(
        &self,
        handler: &crate::Expr,
    ) -> bool {
        let crate::ExprKind::Handle {
            body: crate::HandleBody::Block { body, block_span },
            entries,
            ..
        } = &handler.kind
        else {
            return true;
        };
        let [crate::BodyLine::Expr { expr, .. }] = body.as_slice() else {
            return true;
        };
        if !matches!(expr.kind, crate::ExprKind::If { .. })
            || !self.has_comment_in_span(&handler.span)
        {
            return true;
        }
        // The destination must keep these owners on subsequent passes too.
        // This does not authorize conditionals inside arbitrary block lines.
        let Some(mut retained) = self.retained_if_chain_owners(expr, entries.iter()) else {
            return false;
        };
        self.collect_completed_expression_owners(handler.span.end.offset, &mut retained);
        let terminal_end = self
            .end_token_offsets
            .range(handler.span.start.offset..handler.span.end.offset)
            .next_back();
        self.comments_have_retained_owners(&handler.span, &retained, |owner| {
            *owner == handler.span.start.offset
                || *owner == block_span.end.offset
                || Some(owner) == terminal_end
        })
    }

    fn retained_if_chain_owners<'a>(
        &self,
        body: &crate::Expr,
        entries: impl Iterator<Item = &'a crate::HandlerEntry>,
    ) -> Option<RetainedCommentOwners> {
        let crate::ExprKind::If {
            condition,
            then_branch,
            else_if_branches,
            else_branch,
        } = &body.kind
        else {
            unreachable!("retained conditional owners require an if");
        };
        if !self.if_children_have_scoped_line_comments(body) {
            return None;
        }
        let mut retained = RetainedCommentOwners::default();
        let mut preceding_end = body.span.start.offset;
        for (condition, branch) in std::iter::once((condition.as_ref(), then_branch.as_ref()))
            .chain(
                else_if_branches
                    .iter()
                    .map(|branch| (&branch.condition, &branch.expr)),
            )
        {
            // The renderer emits leading if/else-if boundaries separately from
            // branch values, and takes only completed condition/value owners.
            for (offset, kind) in self
                .code_offsets
                .range(preceding_end..condition.span.start.offset)
            {
                if matches!(kind, crate::TokenKind::If | crate::TokenKind::Else) {
                    retained.leading_boundaries.insert(*offset);
                }
            }
            for child in [condition, branch] {
                self.collect_retained_if_child_comments(child, &mut retained);
            }
            retained.leading_boundaries.insert(branch.span.start.offset);
            preceding_end = branch.span.end.offset;
        }
        for (offset, kind) in self
            .code_offsets
            .range(preceding_end..else_branch.span.start.offset)
        {
            if *kind == crate::TokenKind::Else {
                retained.leading_boundaries.insert(*offset);
                retained.trailing_owners.insert(*offset);
            }
        }
        retained
            .leading_boundaries
            .insert(else_branch.span.start.offset);
        self.collect_retained_if_child_comments(else_branch, &mut retained);
        if let Some(end) = self
            .end_token_offsets
            .range(else_branch.span.end.offset..body.span.end.offset)
            .next_back()
        {
            retained.leading_boundaries.insert(*end);
            retained.trailing_owners.insert(*end);
        }
        for entry in entries {
            if !self.if_entry_contexts_have_scoped_line_comments(entry) {
                return None;
            }
            self.collect_retained_entry_comments(entry, &mut retained);
        }
        retained.exclude_context_continuations();
        Some(retained)
    }

    fn collect_retained_if_child_comments(
        &self,
        child: &crate::Expr,
        retained: &mut RetainedCommentOwners,
    ) {
        if self.body_continuations_have_retained_owners(child, &child.span) {
            self.collect_retained_expression_comments(child, retained);
        }
        self.collect_completed_expression_owners(child.span.end.offset, retained);
    }

    fn comments_have_retained_owners(
        &self,
        chain: &veln_source::SourceSpan,
        retained: &RetainedCommentOwners,
        leading_boundary: impl Fn(&usize) -> bool,
    ) -> bool {
        // Delimiter-owned comments are not reassigned to a body or context
        // expression. Retention is lossless even for nested grouping pairs.
        !self.grouping_delimiter_owns_comment_in_span(chain)
            && self
                .leading_owner_offsets
                .range(chain.start.offset..chain.end.offset)
                .all(|owner| {
                    retained.leading_boundaries.contains(owner)
                        || leading_boundary(owner)
                })
            // A token may own both a leading and a trailing comment. Check
            // trailing owners independently so an allowed leading comment
            // cannot authorize an unsupported trailing name/delimiter comment.
            && self
                .owner_start_by_end
                .range(chain.start.offset..=chain.end.offset)
                .all(|(_, owner)| {
                    retained.trailing_owners.contains(owner)
                })
    }

    fn collect_retained_body_comments(
        &self,
        body: &[crate::BodyLine],
        retained: &mut RetainedCommentOwners,
    ) {
        for line in body {
            let span = match line {
                crate::BodyLine::Let { expr, span, .. } | crate::BodyLine::Expr { expr, span } => {
                    if !self.has_comment_in_span(&expr.span)
                        || self.body_continuations_have_retained_owners(expr, &expr.span)
                    {
                        self.collect_retained_expression_comments(expr, retained);
                    }
                    // The body-line renderer consumes the completed expression,
                    // not arbitrary comments on its internal syntax.
                    self.collect_completed_expression_owners(expr.span.end.offset, retained);
                    span
                }
                crate::BodyLine::Defer { body, span, .. } => {
                    self.collect_retained_cleanup_comments(body, span, retained);
                    span
                }
            };
            if self.leading_owner_offsets.contains(&span.start.offset) {
                retained.leading_boundaries.insert(span.start.offset);
            }
        }
    }

    fn body_continuations_have_retained_owners(
        &self,
        expr: &crate::Expr,
        subject: &veln_source::SourceSpan,
    ) -> bool {
        match &expr.kind {
            crate::ExprKind::Begin { .. } => {
                // The ordinary body continuation prepass takes a source line
                // inside the entire subject, before dedicated renderers run.
                // Until that prepass is owner-scoped, do not authorize later
                // internal trailing owners: they might be taken as comments
                // on this begin and appended to the completed subject instead.
                // The subject's own final token is already the right owner.
                expr.span.end.offset >= subject.end.offset
                    || self
                        .owner_start_by_end
                        .range((
                            std::ops::Bound::Excluded(expr.span.end.offset),
                            std::ops::Bound::Excluded(subject.end.offset),
                        ))
                        .next()
                        .is_none()
            }
            crate::ExprKind::Handle {
                terminated: true, ..
            } => true,
            _ => !expr.any_child(&mut |child| {
                !self.body_continuations_have_retained_owners(child, subject)
            }),
        }
    }

    fn collect_retained_cleanup_comments(
        &self,
        body: &[crate::BodyLine],
        span: &veln_source::SourceSpan,
        retained: &mut RetainedCommentOwners,
    ) {
        self.collect_retained_body_comments(body, retained);
        retained.trailing_owners.insert(span.start.offset);
        self.collect_completed_expression_owners(span.end.offset, retained);
        if let Some(end) = self
            .end_token_offsets
            .range(span.start.offset..span.end.offset)
            .next_back()
        {
            retained.leading_boundaries.insert(*end);
        }
    }

    fn collect_retained_expression_comments(
        &self,
        expr: &crate::Expr,
        retained: &mut RetainedCommentOwners,
    ) {
        if !self.has_comment_in_span(&expr.span) {
            return;
        }
        // Only dedicated renderer consumption sites authorize owners. A child
        // visitor alone says nothing about parent syntax (patterns, operators,
        // names, argument delimiters, etc.). Unlisted owners fail closed.
        match &expr.kind {
            crate::ExprKind::Begin { body, .. } => {
                if self.code_offsets.get(&expr.span.start.offset) == Some(&crate::TokenKind::Begin)
                {
                    self.collect_retained_cleanup_comments(body, &expr.span, retained);
                }
            }
            crate::ExprKind::Handle {
                body,
                entries,
                terminated,
                ..
            } => {
                self.collect_retained_handler_comments(
                    &expr.span,
                    body,
                    entries,
                    *terminated,
                    retained,
                );
            }
            // These renderers can rewrite syntax and do not consume comments
            // at arm/branch subjects. Do not authorize their child regions.
            crate::ExprKind::Match { .. } | crate::ExprKind::If { .. } => {}
            crate::ExprKind::Call { args, .. }
            | crate::ExprKind::Perform { args, .. }
            | crate::ExprKind::List(args) => {
                for arg in args {
                    self.collect_completed_expression_owners(arg.span.end.offset, retained);
                }
                expr.for_each_child(&mut |child| {
                    self.collect_retained_expression_comments(child, retained)
                });
            }
            crate::ExprKind::Record(fields) => {
                for field in fields {
                    self.collect_completed_expression_owners(field.span.end.offset, retained);
                    self.collect_retained_expression_comments(&field.expr, retained);
                }
            }
            crate::ExprKind::Dict(entries) => {
                for entry in entries {
                    self.collect_completed_expression_owners(entry.span.end.offset, retained);
                    self.collect_retained_expression_comments(&entry.key, retained);
                    self.collect_retained_expression_comments(&entry.value, retained);
                }
            }
            // For all other forms, recursion can discover dedicated nested
            // renderers, but never grants ownership to the parent itself.
            _ => expr.for_each_child(&mut |child| {
                self.collect_retained_expression_comments(child, retained)
            }),
        }
    }

    fn collect_retained_handler_comments(
        &self,
        span: &veln_source::SourceSpan,
        body: &crate::HandleBody,
        entries: &[crate::HandlerEntry],
        terminated: bool,
        retained: &mut RetainedCommentOwners,
    ) {
        match body {
            crate::HandleBody::Block { body, block_span } => {
                self.collect_retained_body_comments(body, retained);
                retained.leading_boundaries.insert(block_span.end.offset);
            }
            crate::HandleBody::Expression(body) => {
                self.collect_retained_expression_comments(body, retained);
            }
        }
        if terminated {
            // Closing comments are consumed at expr_end_line, which
            // grouping may move away from the actual end token.
            if self.code_offsets.get(&span.start.offset) == Some(&crate::TokenKind::Handle)
                && let Some(end) = self
                    .end_token_offsets
                    .range(span.start.offset..span.end.offset)
                    .next_back()
            {
                retained.leading_boundaries.insert(*end);
            }
            for entry in entries {
                self.collect_retained_entry_comments(entry, retained);
            }
        } else {
            for entry in entries {
                for arg in &entry.args {
                    self.collect_retained_context_regions(arg, retained);
                    self.collect_completed_expression_owners(arg.span.end.offset, retained);
                }
            }
        }
    }

    fn collect_retained_entry_comments(
        &self,
        entry: &crate::HandlerEntry,
        retained: &mut RetainedCommentOwners,
    ) {
        // Entry names and argument delimiters are reconstructed, not copied:
        // only entry-leading and entry-end/comma comments have dedicated
        // rendering paths outside the context expressions.
        retained.leading_boundaries.insert(entry.span.start.offset);
        self.collect_completed_expression_owners(entry.span.end.offset, retained);
        for arg in &entry.args {
            self.collect_retained_context_regions(arg, retained);
            self.collect_completed_expression_owners(arg.span.end.offset, retained);
        }
    }

    fn collect_completed_expression_owners(
        &self,
        end: usize,
        retained: &mut RetainedCommentOwners,
    ) {
        retained
            .trailing_owners
            .extend(self.owner_start_by_end.get(&end).copied());
        retained
            .trailing_owners
            .extend(self.separator_owner_by_preceding_end.get(&end).copied());
    }

    fn collect_retained_context_regions(
        &self,
        expr: &crate::Expr,
        retained: &mut RetainedCommentOwners,
    ) {
        if !self.has_comment_in_span(&expr.span) {
            return;
        }
        // Context continuation collection stops at terminated handlers. Their
        // dedicated body/entry renderers can therefore consume internal owners
        // without those comments escaping to the enclosing entry. Keep this
        // separate from ordinary expression traversal: argument rendering alone
        // does not authorize arbitrary internal names or delimiters.
        match &expr.kind {
            crate::ExprKind::Begin { body, .. } => {
                // Cleanup rendering uses the expression's start/end lines for
                // boundary comments. Grouping can move those lines away from the
                // actual begin/end; do not let argument fallback reassign them.
                if self.code_offsets.get(&expr.span.start.offset) != Some(&crate::TokenKind::Begin)
                {
                    return;
                }
                // Match take_continued_handler_context_comments: a begin
                // stops traversal and contributes only its actual closing end.
                // A terminated handler instead shields its body from that
                // prepass, but its own entries still collect continuations.
                if let Some(end) = self
                    .end_token_offsets
                    .range(expr.span.start.offset..expr.span.end.offset)
                    .next_back()
                {
                    retained.continued_context_owners.insert(*end);
                }
                self.collect_retained_cleanup_comments(body, &expr.span, retained);
            }
            crate::ExprKind::Handle {
                body,
                entries,
                terminated: true,
                ..
            } => self.collect_retained_handler_comments(&expr.span, body, entries, true, retained),
            _ => expr.for_each_child(&mut |child| {
                self.collect_retained_context_regions(child, retained);
            }),
        }
    }
}
