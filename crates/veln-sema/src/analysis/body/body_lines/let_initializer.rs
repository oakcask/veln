use super::*;

type LetInitializer = (
    Type,
    Option<TypeOrigin>,
    bool,
    bool,
    Option<usize>,
    Option<std::sync::Arc<name_and_declared_calls::PendingGenericCall>>,
);

fn let_initializer_type_origin(expected: &ExpectedType) -> Option<TypeOrigin> {
    expected.origin_span.as_ref().map(|span| TypeOrigin {
        node_id: expected.origin_node_id,
        span: span.clone(),
        declaration_span: expected.declaration_span.clone(),
        source: expected.source,
        message: expected.origin_message,
    })
}

impl FunctionChecker<'_> {
    pub(super) fn infer_let_initializer(
        &mut self,
        line: &BodyLine,
        single_binding: bool,
        annotation: Option<&str>,
        annotation_refinements: &[veln_ast::VariantRefinementType],
        annotation_paths: &[veln_ast::TypePathSegments],
        expr: &Expr,
    ) -> LetInitializer {
        let enclosing_annotations_accepted = self.begin_annotation_query();
        #[cfg(feature = "typing-oracle")]
        let annotation_diagnostic_count = self.diagnostics.len();
        let expected = annotation.and_then(|annotation| {
            self.parse_let_annotation(line, annotation, annotation_refinements, annotation_paths)
        });
        #[cfg(feature = "typing-oracle")]
        self.observe_let_annotation(expr, expected.as_ref(), annotation_diagnostic_count);
        let initializer_diagnostic_count = self.diagnostics.len();
        let rejected_before = self.rejected_call_applications;
        let (actual, pending_generic_call) = if single_binding && annotation.is_none() {
            self.infer_unannotated_local_initializer(expr)
                .unwrap_or_else(|| (self.infer_expr(expr, expected.as_ref()), None))
        } else {
            (self.infer_expr(expr, expected.as_ref()), None)
        };
        let diagnosed_unknown =
            self.let_initializer_is_diagnosed_unknown(expr, &actual, initializer_diagnostic_count);
        let deferred_diagnostic = annotation
            .is_none()
            .then(|| {
                self.deferred_ambiguous_initializer_diagnostic(
                    initializer_diagnostic_count,
                    expr,
                    &actual,
                )
            })
            .flatten();
        if let Some(expected) = &expected {
            self.check_assignable(expr, &expected.ty, &actual, expected, "assignable");
        }
        let annotations_accepted = self.end_annotation_query(enclosing_annotations_accepted);
        let initializer_failed = self.diagnostics.len() != initializer_diagnostic_count
            || self.rejected_call_applications != rejected_before
            || !annotations_accepted;
        let binding_type = expected
            .as_ref()
            .map_or_else(|| actual.clone(), |expected| expected.ty.clone());
        (
            binding_type,
            expected.as_ref().and_then(let_initializer_type_origin),
            initializer_failed,
            diagnosed_unknown,
            deferred_diagnostic,
            pending_generic_call,
        )
    }

    #[cfg(feature = "typing-oracle")]
    fn observe_let_annotation(
        &mut self,
        expr: &Expr,
        expected: Option<&ExpectedType>,
        annotation_diagnostic_count: usize,
    ) {
        if self.annotations_accepted
            && self.diagnostics.len() == annotation_diagnostic_count
            && !self.declaration_types_are_quarantined
            && let Some(body) = &mut self.observations
            && let Some(ty) = expected.and_then(|expected| {
                crate::typing_oracle::observations::ObservedType::ground(&expected.ty)
            })
        {
            body.resolved_local_annotations.insert(expr.node_id, ty);
        }
    }

    fn parse_let_annotation(
        &mut self,
        line: &BodyLine,
        annotation: &str,
        annotation_refinements: &[veln_ast::VariantRefinementType],
        annotation_paths: &[veln_ast::TypePathSegments],
    ) -> Option<ExpectedType> {
        let BodyLineKind::Let {
            annotation_structure,
            ..
        } = &line.kind
        else {
            unreachable!()
        };
        self.diagnostics
            .extend(super::super::super::check_local_type_effect_labels(
                annotation,
                &line.span,
                &annotation_structure.effect_labels,
                self.function,
                self.environment,
            ));
        self.parse_annotation(
            annotation,
            (annotation_refinements, annotation_paths),
            line.node_id,
            &line.span,
            ExpectedTypeSource::LocalAnnotation,
            "Type annotation declared here.",
        )
    }

    fn let_initializer_is_diagnosed_unknown(
        &self,
        expr: &Expr,
        actual: &Type,
        diagnostic_start: usize,
    ) -> bool {
        actual.contains_unknown()
            && (self.diagnostics[diagnostic_start..]
                .iter()
                .any(|diagnostic| diagnostic.id == "name.callsite_requires_modifier")
                || self.expr_is_diagnosed_unknown_reference(expr))
    }

    fn infer_unannotated_local_initializer(
        &mut self,
        expr: &Expr,
    ) -> Option<(
        Type,
        Option<std::sync::Arc<name_and_declared_calls::PendingGenericCall>>,
    )> {
        if let Some(scheme) = self.transparent_generic_scheme(expr) {
            if let Some([name]) = expr.callee_name_path()
                && let Some(index) = self.visible_binding_index(name)
            {
                self.record_defer_capture(index, name, expr.span.start.offset);
            }
            #[cfg(feature = "typing-oracle")]
            self.observe_scheme_initializer(expr, &scheme);
            Some((scheme.ty(), None))
        } else {
            self.infer_local_generic_initializer(expr)
        }
    }

    #[cfg(feature = "typing-oracle")]
    fn observe_scheme_initializer(&mut self, expr: &Expr, scheme: &FunctionSignature) {
        use crate::typing_oracle::observations::{SchemeAliasSource, SchemeAliasTarget};

        let local = expr
            .callee_name_path()
            .and_then(|names| match names {
                [name] => self.local_names.get(name),
                _ => None,
            })
            .map(|(key, _)| SchemeAliasSource::Local(key.clone()));
        let source = local.or_else(|| {
            scheme
                .alias_declaration
                .as_ref()
                .map(|_| SchemeAliasSource::Public(scheme.name.clone()))
        });
        if let Some(source) = source
            && let Some(body) = &mut self.observations
            && let Some(declaration) = body.scheme_declaration(scheme)
        {
            body.scheme_alias_initializers.insert(
                expr.node_id,
                SchemeAliasTarget {
                    declaration,
                    source,
                },
            );
        }
    }
}
