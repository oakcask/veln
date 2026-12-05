use super::*;
use crate::Token;

pub(super) fn lossless_text(tree: &SyntaxTree) -> String {
    tree.lossless_tokens()
        .filter(|token| token.kind != TokenKind::Eof)
        .map(|token| token.text.as_str())
        .collect()
}

pub(super) fn push_source_line(
    out: &mut String,
    comments: &LineComments,
    source_line: usize,
    indent: usize,
    content: String,
) {
    push_source_lines_through(out, comments, source_line, usize::MAX, indent, content);
}

pub(super) fn push_source_lines_through(
    out: &mut String,
    comments: &LineComments,
    source_line: usize,
    through_line: usize,
    indent: usize,
    content: String,
) {
    comments.emit_before(source_line, out, indent);
    push_indent(out, indent);
    out.push_str(&format_source_lines_through(
        comments,
        source_line,
        through_line,
        content,
    ));
    out.push('\n');
}

pub(super) fn format_source_lines_through(
    comments: &LineComments,
    source_line: usize,
    through_line: usize,
    content: String,
) -> String {
    let mut out = String::new();
    for (index, line) in content.split('\n').enumerate() {
        if index > 0 {
            out.push('\n');
        }
        out.push_str(line);
        let rendered_source_line = source_line.saturating_add(index);
        if rendered_source_line <= through_line {
            comments.emit_after(rendered_source_line, &mut out);
        }
    }
    out
}

pub(super) fn span_end_line(span: &veln_source::SourceSpan) -> usize {
    if span.end.column == 1 {
        span.end.line.saturating_sub(1)
    } else {
        span.end.line
    }
}

pub(super) fn push_indent(out: &mut String, level: usize) {
    out.push_str(&"\t".repeat(level));
}

#[derive(Default)]
pub(super) struct LineComments {
    before: std::cell::RefCell<std::collections::BTreeMap<usize, Vec<String>>>,
    after: std::cell::RefCell<TrailingComments>,
    owner_offsets: std::collections::BTreeSet<usize>,
    leading_owner_offsets: std::collections::BTreeSet<usize>,
    code_offsets: std::collections::BTreeMap<usize, TokenKind>,
    owner_start_by_end: std::collections::BTreeMap<usize, usize>,
    end_token_offsets: std::collections::BTreeSet<usize>,
    separator_owner_by_preceding_end: std::collections::BTreeMap<usize, usize>,
    grouping_open_by_close: std::collections::BTreeMap<usize, usize>,
    grouping_open_offsets: std::collections::BTreeSet<usize>,
    pub(super) requires_lossless_preservation: bool,
    force_lossless_preservation: std::cell::Cell<bool>,
}

struct OwnedTrailingComment {
    source_line: usize,
    text: String,
}

#[derive(Clone, Copy)]
struct LineCodeToken {
    kind: TokenKind,
    start: usize,
    end: usize,
    preceding_end: Option<usize>,
}

struct LineCommentCollector {
    comments: LineComments,
    line: usize,
    pending: Vec<String>,
    last_code: Option<LineCodeToken>,
    previous_code_end: Option<usize>,
}

impl Default for LineCommentCollector {
    fn default() -> Self {
        Self {
            comments: LineComments::default(),
            line: 1,
            pending: Vec::new(),
            last_code: None,
            previous_code_end: None,
        }
    }
}

impl LineCommentCollector {
    fn push(&mut self, token: &Token) {
        match token.kind {
            TokenKind::Newline => {
                self.line += 1;
                self.last_code = None;
            }
            TokenKind::Whitespace | TokenKind::Eof => {}
            TokenKind::Comment => self.push_comment(token),
            _ => self.push_code(token),
        }
    }

    fn push_comment(&mut self, token: &Token) {
        let text = token.text.trim_start().to_string();
        let Some(owner) = self.last_code else {
            self.pending.push(text);
            return;
        };

        let comments = &mut self.comments;
        comments.owner_offsets.insert(owner.start);
        comments.owner_start_by_end.insert(owner.end, owner.start);
        if owner.kind == TokenKind::Comma
            && let Some(preceding_end) = owner.preceding_end
        {
            comments
                .separator_owner_by_preceding_end
                .insert(preceding_end, owner.start);
        }
        comments
            .after
            .get_mut()
            .insert(self.line, owner.start, text);
    }

    fn push_code(&mut self, token: &Token) {
        let comments = &mut self.comments;
        comments.code_offsets.insert(token.range.start, token.kind);
        if token.kind == TokenKind::End {
            comments.end_token_offsets.insert(token.range.start);
        }
        if self.last_code.is_none() && !self.pending.is_empty() {
            comments.owner_offsets.insert(token.range.start);
            comments.leading_owner_offsets.insert(token.range.start);
            comments
                .before
                .get_mut()
                .entry(self.line)
                .or_default()
                .append(&mut self.pending);
        }
        self.last_code = Some(LineCodeToken {
            kind: token.kind,
            start: token.range.start,
            end: token.range.end,
            preceding_end: self.previous_code_end,
        });
        self.previous_code_end = Some(token.range.end);
    }

    fn finish(mut self) -> LineComments {
        self.comments.requires_lossless_preservation = !self.pending.is_empty();
        self.comments
    }
}

#[derive(Default)]
struct TrailingComments {
    by_owner: std::collections::BTreeMap<usize, Vec<OwnedTrailingComment>>,
    owners_by_line: std::collections::BTreeMap<usize, std::collections::BTreeSet<usize>>,
}

impl TrailingComments {
    fn insert(&mut self, source_line: usize, owner_offset: usize, text: String) {
        self.by_owner
            .entry(owner_offset)
            .or_default()
            .push(OwnedTrailingComment { source_line, text });
        self.owners_by_line
            .entry(source_line)
            .or_default()
            .insert(owner_offset);
    }

    fn take_line(&mut self, source_line: usize) -> Vec<String> {
        let Some(owner_offsets) = self.owners_by_line.remove(&source_line) else {
            return Vec::new();
        };
        self.take_owner_offsets(owner_offsets)
    }

    fn take_range(&mut self, start_offset: usize, end_offset: usize) -> Vec<String> {
        let owner_offsets = self
            .by_owner
            .range(start_offset..end_offset)
            .map(|(owner_offset, _comments)| {
                #[cfg(test)]
                super::record_trailing_comment_entries_inspected(_comments.len());
                *owner_offset
            })
            .collect::<Vec<_>>();
        self.take_owner_offsets(owner_offsets)
    }

    fn take_owner(&mut self, owner_offset: usize) -> Vec<String> {
        self.take_owner_offsets(std::iter::once(owner_offset))
    }

    fn take_owner_offsets(
        &mut self,
        owner_offsets: impl IntoIterator<Item = usize>,
    ) -> Vec<String> {
        let mut taken = Vec::new();
        for owner_offset in owner_offsets {
            let Some(comments) = self.by_owner.remove(&owner_offset) else {
                continue;
            };
            for comment in comments {
                let remove_line =
                    if let Some(line_owners) = self.owners_by_line.get_mut(&comment.source_line) {
                        line_owners.remove(&owner_offset);
                        line_owners.is_empty()
                    } else {
                        false
                    };
                if remove_line {
                    self.owners_by_line.remove(&comment.source_line);
                }
                taken.push(comment.text);
            }
        }
        taken
    }

    fn is_empty(&self) -> bool {
        self.by_owner.is_empty()
    }
}

impl LineComments {
    pub(super) fn from_tree(tree: &SyntaxTree) -> Self {
        let mut collector = LineCommentCollector::default();
        for token in tree.lossless_tokens() {
            collector.push(token);
        }
        let mut comments = collector.finish();
        comments.grouping_open_by_close = tree.grouping_open_by_close.clone();
        comments.grouping_open_offsets = tree.grouping_open_by_close.values().copied().collect();
        comments
    }

    pub(super) fn emit_before(&self, source_line: usize, out: &mut String, indent: usize) {
        let Some(comments) = self.before.borrow_mut().remove(&source_line) else {
            return;
        };
        for comment in comments {
            push_indent(out, indent);
            out.push_str(&comment);
            out.push('\n');
        }
    }

    pub(super) fn emit_before_first_after(
        &self,
        after_line: usize,
        through_line: usize,
        out: &mut String,
        indent: usize,
    ) {
        let Some(line) = self
            .before
            .borrow()
            .keys()
            .copied()
            .find(|line| *line > after_line && *line <= through_line)
        else {
            return;
        };
        self.emit_before(line, out, indent);
    }

    pub(super) fn emit_after(&self, source_line: usize, out: &mut String) {
        for comment in self.after.borrow_mut().take_line(source_line) {
            out.push_str("  ");
            out.push_str(&comment);
        }
    }

    pub(super) fn take_after(&self, source_line: usize) -> Vec<String> {
        self.after.borrow_mut().take_line(source_line)
    }

    pub(super) fn take_after_in_span_or_separator(
        &self,
        span: &veln_source::SourceSpan,
    ) -> Vec<String> {
        let mut taken = self.take_after_owner_ending_at(span.end.offset);
        taken.extend(self.take_after_separator(span));
        taken
    }

    pub(super) fn take_after_separator(&self, span: &veln_source::SourceSpan) -> Vec<String> {
        if let Some(owner_offset) = self
            .separator_owner_by_preceding_end
            .get(&span.end.offset)
            .copied()
        {
            return self.after.borrow_mut().take_owner(owner_offset);
        }
        Vec::new()
    }

    pub(super) fn take_after_owner_ending_at(&self, end_offset: usize) -> Vec<String> {
        let Some(owner_offset) = self.owner_start_by_end.get(&end_offset).copied() else {
            return Vec::new();
        };
        self.after.borrow_mut().take_owner(owner_offset)
    }

    pub(super) fn take_after_last_end_in_span(
        &self,
        span: &veln_source::SourceSpan,
    ) -> Vec<String> {
        let Some(owner_offset) = self
            .end_token_offsets
            .range(span.start.offset..span.end.offset)
            .next_back()
            .copied()
        else {
            return Vec::new();
        };
        self.after.borrow_mut().take_owner(owner_offset)
    }

    pub(super) fn take_after_in_range(
        &self,
        start_offset: usize,
        end_offset: usize,
    ) -> Vec<String> {
        if start_offset >= end_offset {
            return Vec::new();
        }

        self.after.borrow_mut().take_range(start_offset, end_offset)
    }

    pub(super) fn has_comment_in_span(&self, span: &veln_source::SourceSpan) -> bool {
        set_has_key_in_range(&self.owner_offsets, span.start.offset, span.end.offset)
    }

    pub(super) fn has_comment_in_span_or_separator(&self, span: &veln_source::SourceSpan) -> bool {
        self.has_comment_in_span(span)
            || self
                .separator_owner_by_preceding_end
                .contains_key(&span.end.offset)
    }

    pub(super) fn separator_owns_comment_after_span(&self, span: &veln_source::SourceSpan) -> bool {
        self.separator_owner_by_preceding_end
            .contains_key(&span.end.offset)
    }

    pub(super) fn comments_in_span_are_owned_by_subjects(
        &self,
        span: &veln_source::SourceSpan,
        subjects: impl IntoIterator<Item = veln_source::SourceSpan>,
    ) -> bool {
        let allowed = subjects
            .into_iter()
            .flat_map(|subject| {
                // A terminated handler entry's comma keeps the entry's comment.
                // Separators outside the candidate span are not checked below.
                self.semantic_subject_owner(&subject).into_iter().chain(
                    self.separator_owner_by_preceding_end
                        .get(&subject.end.offset)
                        .copied(),
                )
            })
            .collect::<std::collections::BTreeSet<_>>();
        self.leading_owner_offsets
            .range(span.start.offset..span.end.offset)
            .next()
            .is_none()
            && self
                .owner_offsets
                .range(span.start.offset..span.end.offset)
                .all(|owner| allowed.contains(owner))
    }

    pub(super) fn block_chain_comments_have_retained_owners<'a>(
        &self,
        chain: &veln_source::SourceSpan,
        block: &veln_source::SourceSpan,
        terminal_handler: &veln_source::SourceSpan,
        entries: impl Iterator<Item = &'a veln_source::SourceSpan>,
    ) -> bool {
        // Body lines and entry internals stay intact. Entries move as units,
        // including their leading comments and comments on their commas.
        let mut regions = std::collections::BTreeMap::new();
        regions.insert(block.start.offset, block.end.offset);
        let mut separators = std::collections::BTreeSet::new();
        for entry in entries {
            regions.insert(entry.start.offset, entry.end.offset);
            separators.extend(
                self.separator_owner_by_preceding_end
                    .get(&entry.end.offset)
                    .copied(),
            );
        }
        let retained_region = |owner: &usize| {
            regions
                .range(..=*owner)
                .next_back()
                .is_some_and(|(_, end)| owner < end)
        };
        let terminal_end = self
            .end_token_offsets
            .range(terminal_handler.start.offset..terminal_handler.end.offset)
            .next_back();
        let leading_boundary =
            |owner: &usize| *owner == block.end.offset || Some(owner) == terminal_end;
        // Delimiter-owned comments are not reassigned to a body or context
        // expression. Retention is lossless even for nested grouping pairs.
        !self.grouping_delimiter_owns_comment_in_span(chain)
            && self
                .leading_owner_offsets
                .range(chain.start.offset..chain.end.offset)
                .all(|owner| retained_region(owner) || leading_boundary(owner))
            && self
                .owner_offsets
                .range(chain.start.offset..chain.end.offset)
                .all(|owner| {
                    retained_region(owner)
                        || separators.contains(owner)
                        || (self.leading_owner_offsets.contains(owner) && leading_boundary(owner))
                })
    }

    pub(super) fn removed_grouping_delimiter_owns_comment(
        &self,
        span: &veln_source::SourceSpan,
        formatted_body: &str,
    ) -> bool {
        let mut code = self.code_offsets.range(span.start.offset..span.end.offset);
        let Some((first_offset, _)) = code.next() else {
            return false;
        };
        let Some((last_offset, _)) = code.next_back() else {
            return false;
        };
        if self.grouping_open_by_close.get(last_offset) != Some(first_offset) {
            if self.owner_offsets.contains(last_offset)
                && self.grouping_open_by_close.contains_key(last_offset)
            {
                let formatted_trailing_closers = formatted_body
                    .trim_end()
                    .chars()
                    .rev()
                    .take_while(|character| *character == ')')
                    .count();
                let source_trailing_closers = trailing_closing_parentheses_before(
                    &self.code_offsets,
                    span.start.offset,
                    span.end.offset,
                );
                if source_trailing_closers <= formatted_trailing_closers {
                    return false;
                }
            }
            return true;
        }
        let Some((effective_last_offset, _)) = self
            .code_offsets
            .range(span.start.offset..*last_offset)
            .next_back()
        else {
            return true;
        };
        if !self
            .owner_offsets
            .range(span.start.offset..span.end.offset)
            .all(|owner| owner == effective_last_offset)
            || !self
                .grouping_open_by_close
                .contains_key(effective_last_offset)
        {
            return true;
        }
        let formatted_trailing_closers = formatted_body
            .trim_end()
            .chars()
            .rev()
            .take_while(|character| *character == ')')
            .count();
        let source_trailing_closers = trailing_closing_parentheses_before(
            &self.code_offsets,
            span.start.offset,
            *last_offset,
        );
        source_trailing_closers > formatted_trailing_closers
    }

    pub(super) fn grouping_delimiter_owns_comment_in_span(
        &self,
        span: &veln_source::SourceSpan,
    ) -> bool {
        self.owner_offsets
            .range(span.start.offset..span.end.offset)
            .any(|owner| {
                self.grouping_open_by_close.contains_key(owner)
                    || self.grouping_open_offsets.contains(owner)
            })
    }

    pub(super) fn take_before_closing_group_comments(
        &self,
        span: &veln_source::SourceSpan,
        formatted_body: &str,
    ) -> Vec<String> {
        let Some((first_offset, first_kind)) = self
            .code_offsets
            .range(span.start.offset..span.end.offset)
            .next()
        else {
            return Vec::new();
        };
        let mut tail = self
            .code_offsets
            .range(span.start.offset..span.end.offset)
            .rev();
        let Some((last_offset, last_kind)) = tail.next() else {
            return Vec::new();
        };
        if let Some(comments) = self.take_trailing_inner_group_comments(
            span,
            formatted_body,
            (first_offset, first_kind),
            (last_offset, last_kind),
        ) {
            return comments;
        }

        self.take_outer_group_inner_comments(
            span,
            formatted_body,
            (first_offset, first_kind),
            (last_offset, last_kind),
            tail.next(),
        )
    }

    fn take_trailing_inner_group_comments(
        &self,
        span: &veln_source::SourceSpan,
        formatted_body: &str,
        (first_offset, first_kind): (&usize, &TokenKind),
        (last_offset, last_kind): (&usize, &TokenKind),
    ) -> Option<Vec<String>> {
        let outer_group_wraps_span = *first_kind == TokenKind::LParen
            && self.grouping_open_by_close.get(last_offset) == Some(first_offset);
        if outer_group_wraps_span
            || *last_kind != TokenKind::RParen
            || !self.grouping_open_by_close.contains_key(last_offset)
            || !self
                .owner_offsets
                .range(span.start.offset..span.end.offset)
                .all(|owner| owner == last_offset)
            || self.removed_grouping_delimiter_owns_comment(span, formatted_body)
        {
            return None;
        }

        Some(self.after.borrow_mut().take_owner(*last_offset))
    }

    fn take_outer_group_inner_comments(
        &self,
        span: &veln_source::SourceSpan,
        formatted_body: &str,
        (first_offset, first_kind): (&usize, &TokenKind),
        (last_offset, last_kind): (&usize, &TokenKind),
        preceding: Option<(&usize, &TokenKind)>,
    ) -> Vec<String> {
        if *first_kind != TokenKind::LParen {
            return Vec::new();
        }
        let Some((preceding_offset, preceding_kind)) = preceding else {
            return Vec::new();
        };
        if *last_kind != TokenKind::RParen {
            return Vec::new();
        }
        if self.grouping_open_by_close.get(last_offset) != Some(first_offset) {
            return Vec::new();
        }
        if self.owner_offsets.contains(preceding_offset)
            && *preceding_kind == TokenKind::RParen
            && self.grouping_open_by_close.contains_key(preceding_offset)
            && trailing_closing_parentheses_before(
                &self.code_offsets,
                span.start.offset,
                *last_offset,
            ) > formatted_body
                .trim_end()
                .chars()
                .rev()
                .take_while(|character| *character == ')')
                .count()
        {
            self.force_lossless_preservation();
            return Vec::new();
        }
        if !self
            .owner_offsets
            .range(span.start.offset..span.end.offset)
            .all(|owner| owner == preceding_offset)
        {
            return Vec::new();
        }
        self.after.borrow_mut().take_owner(*preceding_offset)
    }

    pub(super) fn take_after_subject_end(&self, span: &veln_source::SourceSpan) -> Vec<String> {
        let Some(owner) = self.semantic_subject_owner(span) else {
            return Vec::new();
        };
        self.after.borrow_mut().take_owner(owner)
    }

    fn semantic_subject_owner(&self, span: &veln_source::SourceSpan) -> Option<usize> {
        let mut start = span.start.offset;
        let mut end = span.end.offset;
        loop {
            let first = self.code_offsets.range(start..end).next()?.0;
            let last = self.code_offsets.range(start..end).next_back()?.0;
            if self.grouping_open_by_close.get(last) != Some(first) {
                return Some(*last);
            }
            start = first.saturating_add(1);
            end = *last;
        }
    }

    pub(super) fn force_lossless_preservation(&self) {
        self.force_lossless_preservation.set(true);
    }

    pub(super) fn all_emitted(&self) -> bool {
        !self.force_lossless_preservation.get()
            && self.before.borrow().is_empty()
            && self.after.borrow().is_empty()
    }
}

fn trailing_closing_parentheses_before(
    code_offsets: &std::collections::BTreeMap<usize, TokenKind>,
    start_offset: usize,
    end_offset: usize,
) -> usize {
    code_offsets
        .range(start_offset..end_offset)
        .rev()
        .take_while(|(_, kind)| **kind == TokenKind::RParen)
        .count()
}

fn set_has_key_in_range(set: &std::collections::BTreeSet<usize>, start: usize, end: usize) -> bool {
    if start >= end {
        return false;
    }
    #[cfg(test)]
    super::record_comment_range_query();
    let found = set.range(start..end).next().is_some();
    #[cfg(test)]
    if found {
        super::record_comment_range_key_inspected();
    }
    found
}

pub(super) fn function_body_end_line(function: &FunctionDecl) -> usize {
    function
        .body
        .last()
        .map(|line| match line {
            BodyLine::Let { span, .. }
            | BodyLine::Expr { span, .. }
            | BodyLine::Defer { span, .. } => span.start.line,
        })
        .or_else(|| {
            function
                .contracts
                .last()
                .map(|contract| contract.span.start.line)
        })
        .unwrap_or(function.span.start.line)
}

pub(super) fn function_end_line(function: &FunctionDecl) -> usize {
    if function.end_present && function.span.end.column == 1 {
        function.span.end.line.saturating_sub(1)
    } else {
        function.span.end.line
    }
}

pub(super) fn type_body_end_line(type_decl: &TypeDecl) -> usize {
    type_decl
        .variants
        .last()
        .map(|variant| variant.span.start.line)
        .unwrap_or(type_decl.span.start.line)
}

pub(super) fn type_end_line(type_decl: &TypeDecl) -> usize {
    if type_decl.end_present && type_decl.span.end.column == 1 {
        type_decl.span.end.line.saturating_sub(1)
    } else {
        type_decl.span.end.line
    }
}
