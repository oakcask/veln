use super::*;

impl<'a> FunctionChecker<'a> {
    pub(in crate::analysis::body) fn infer_adt_constructor(
        &mut self,
        expr: &Expr,
        args: &[Expr],
        expected: Option<&ExpectedType>,
        constructor: AdtConstructor,
    ) -> Type {
        let diagnostic_count = self.diagnostics.len();
        let has_aggregate_context = expected.is_some()
            && Type::is_compiler_covariant_identity(&constructor.descriptor.identity());
        let expected = expected
            .filter(|expected| adt::type_matches_descriptor(&expected.ty, constructor.descriptor));
        let mut inferred_type_args =
            self.infer_constructor_type_args(expr, args, expected, constructor);
        fill_unknown_constructor_type_args(&mut inferred_type_args, expected, constructor);
        let expected_type_args = expected
            .and_then(|expected| unification::adt_args(&expected.ty, constructor.descriptor));
        let type_args = if self.diagnostics.len() != diagnostic_count {
            expected_type_args.unwrap_or(&inferred_type_args)
        } else {
            &inferred_type_args
        };
        let inferred_base = adt::constructed_type_from_args(constructor, type_args);
        if type_contains_unknown(&inferred_base) && expected.is_none() && !has_aggregate_context {
            self.push_ambiguous_constructor_type(
                expr.node_id,
                expr.span.clone(),
                &constructor.variant.name,
                &inferred_base,
            );
        }
        adt::refined_constructed_type_from_args(constructor, type_args)
    }

    fn infer_constructor_type_args(
        &mut self,
        expr: &Expr,
        args: &[Expr],
        expected: Option<&ExpectedType>,
        constructor: AdtConstructor,
    ) -> Vec<Type> {
        let diagnostic_count = self.diagnostics.len();
        self.begin_binding_inference_transaction();
        let mut type_args = ConstructorTypeArgInference::new(constructor);
        for (index, field) in constructor.variant.payload_fields.iter().enumerate() {
            let Some(arg) = args.get(index) else {
                continue;
            };
            self.infer_constructor_payload(
                expr,
                arg,
                field,
                index,
                expected,
                constructor,
                &mut type_args,
            );
        }
        for arg in args.iter().skip(constructor.variant.payload_fields.len()) {
            self.infer_expr(arg, None);
        }
        let result = type_args.finish(expected.map(|expected| &expected.ty), constructor);
        if self.diagnostics.len() == diagnostic_count {
            self.commit_binding_inference_transaction();
        } else {
            self.rollback_binding_inference_transaction();
        }
        result
    }

    #[allow(clippy::too_many_arguments)]
    fn infer_constructor_payload(
        &mut self,
        call: &Expr,
        arg: &Expr,
        field: &AdtPayloadField,
        index: usize,
        expected: Option<&ExpectedType>,
        constructor: AdtConstructor,
        type_args: &mut ConstructorTypeArgInference,
    ) {
        let arg_expected = self.constructor_payload_expected(
            call,
            arg,
            field,
            index,
            expected,
            constructor,
            type_args,
        );
        let diagnostic_count = self.diagnostics.len();
        let actual = self.infer_expr(arg, Some(&arg_expected));
        if self.diagnostics.len() != diagnostic_count {
            return;
        }
        let admitted_expected = expected.is_some_and(|expected| {
            matches!(expected.source, ExpectedTypeSource::AdmittedAggregate)
        });
        if admitted_expected
            && matches!(field.ty, AdtPayloadType::TypeParameter(_))
            && arg_expected.ty == Type::Unknown
            && let Some(expected_payload) = expected.map(|expected| {
                type_args.payload_expected(Some(expected), constructor, index, false)
            })
            && expected_payload != Type::Unknown
            && actual != expected_payload
            && !AggregateTypeJoin::new(&self.environment.adts, &expected_payload).is_some_and(
                |mut joined| {
                    joined.try_join(&self.environment.adts, &actual) && joined.has_resolved_result()
                },
            )
        {
            self.check_assignable_nested(
                arg,
                &expected_payload,
                &actual,
                &arg_expected,
                "call_argument",
            );
            return;
        }
        let has_context = (expected.is_some() && !admitted_expected)
            || (!matches!(field.ty, AdtPayloadType::TypeParameter(_))
                && !type_contains_unknown(&arg_expected.ty));
        let inferred = if has_context {
            inferred_aggregate_member_type_with_expected(
                actual,
                &arg_expected.ty,
                &self.environment.adts,
            )
        } else {
            actual
        };
        self.check_constructor_payload(
            arg,
            field,
            &arg_expected,
            &inferred,
            has_context,
            type_args,
        );
        self.commit_constructor_payload(
            arg,
            field,
            index,
            constructor,
            type_args,
            expected.map(|expected| &expected.ty),
            &arg_expected,
            &inferred,
            diagnostic_count,
        );
    }

    #[allow(clippy::too_many_arguments)]
    fn constructor_payload_expected(
        &self,
        call: &Expr,
        arg: &Expr,
        field: &AdtPayloadField,
        index: usize,
        expected: Option<&ExpectedType>,
        constructor: AdtConstructor,
        type_args: &ConstructorTypeArgInference,
    ) -> ExpectedType {
        let mut arg_expected = expected.cloned().unwrap_or_else(|| ExpectedType {
            ty: Type::Unknown,
            source: ExpectedTypeSource::Inferred,
            origin_node_id: call.node_id,
            origin_span: Some(call.span.clone()),
            declaration_span: None,
            origin_message: "Constructor payload inferred here.",
        });
        let admitted_expected = expected.is_some_and(|expected| {
            matches!(expected.source, ExpectedTypeSource::AdmittedAggregate)
        });
        let payload_infers_without_context =
            type_args.payload_can_infer_without_context(constructor, index, &self.environment.adts);
        let immediately_independent = (expected.is_none() || admitted_expected)
            && payload_infers_without_context
            && crate::aggregate_type_join::expression_is_immediately_context_free(
                arg,
                &self.environment.adts,
                self.function.module_name.as_deref(),
                &self.resolution_uses,
                &|name| self.projection_local_context(name),
            );
        let admitted_payload_context = constructor_payload_context(
            type_args,
            constructor,
            index,
            expected,
            immediately_independent,
            admitted_expected,
        );
        let sole_direct_payload = index == 0
            && constructor.variant.payload_fields.len() == 1
            && matches!(field.ty, AdtPayloadType::TypeParameter(_));
        let projected_payload_context =
            if expected.is_some() && (!admitted_expected || sole_direct_payload) {
                admitted_payload_context.clone()
            } else {
                crate::aggregate_type_join::expression_admitted_context(
                    arg,
                    &admitted_payload_context,
                    &self.environment.adts,
                    self.function.module_name.as_deref(),
                    &self.resolution_uses,
                    &|name| self.projection_local_context(name),
                )
            };
        let direct_payload_joins_independently = immediately_independent
            || (payload_infers_without_context && projected_payload_context == Type::Unknown);
        if expected.is_none() && projected_payload_context != Type::Unknown {
            arg_expected.source = ExpectedTypeSource::AdmittedAggregate;
            arg_expected.declaration_span = None;
        }
        arg_expected.ty = if direct_payload_joins_independently {
            Type::Unknown
        } else if projected_payload_context == Type::Unknown {
            admitted_payload_context
        } else {
            projected_payload_context
        };
        if arg_expected.ty != Type::Unknown
            && matches!(
                field.ty,
                AdtPayloadType::SelfType | AdtPayloadType::Concrete(_)
            )
        {
            arg_expected.declaration_span = field.declaration_span.clone();
        }
        arg_expected
    }

    #[allow(clippy::too_many_arguments)]
    fn commit_constructor_payload(
        &mut self,
        arg: &Expr,
        field: &AdtPayloadField,
        index: usize,
        constructor: AdtConstructor,
        type_args: &mut ConstructorTypeArgInference,
        expected: Option<&Type>,
        arg_expected: &ExpectedType,
        inferred: &Type,
        diagnostic_count: usize,
    ) {
        if self.diagnostics.len() == diagnostic_count
            && let Err(conflict) = type_args.commit(
                field,
                constructor,
                index,
                inferred,
                expected,
                &self.environment.adts,
            )
        {
            self.push_inferred_type_mismatch(
                arg,
                &conflict.expected,
                &conflict.actual,
                arg_expected,
                "call_argument",
            );
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn check_constructor_payload(
        &mut self,
        arg: &Expr,
        field: &AdtPayloadField,
        expected: &ExpectedType,
        actual: &Type,
        has_context: bool,
        type_args: &ConstructorTypeArgInference,
    ) {
        if matches!(
            field.ty,
            AdtPayloadType::SelfType | AdtPayloadType::Concrete(_)
        ) {
            if matches!(field.ty, AdtPayloadType::Concrete(_))
                && unification::is_direct_variant_carrier(&expected.ty, actual)
            {
                return;
            }
            self.check_contextual_assignable_nested(
                arg,
                &expected.ty,
                actual,
                expected,
                "call_argument",
            );
            return;
        }
        if !has_context
            || is_assignable_nested_with_registry(&expected.ty, actual, &self.environment.adts)
        {
            return;
        }
        let mismatch_context = ExpectedType {
            ty: type_args.mismatch_expected(field, expected),
            ..expected.clone()
        };
        self.check_contextual_assignable_nested(
            arg,
            &mismatch_context.ty,
            actual,
            &mismatch_context,
            "call_argument",
        );
    }
}

struct ConstructorTypeArgInference {
    constraints: crate::aggregate_type_join::ConstructorTypeArgConstraints,
}

impl ConstructorTypeArgInference {
    fn new(constructor: AdtConstructor<'_>) -> Self {
        Self {
            constraints: crate::aggregate_type_join::ConstructorTypeArgConstraints::new(
                constructor,
            ),
        }
    }

    fn payload_expected(
        &self,
        expected: Option<&ExpectedType>,
        constructor: AdtConstructor<'_>,
        index: usize,
        _direct_payload_joins_independently: bool,
    ) -> Type {
        self.constraints
            .payload_expected(expected.map(|expected| &expected.ty), constructor, index)
    }

    fn payload_can_infer_without_context(
        &self,
        constructor: AdtConstructor<'_>,
        index: usize,
        adts: &AdtRegistry,
    ) -> bool {
        self.constraints
            .payload_can_infer_without_context(constructor, index, adts)
    }

    fn mismatch_expected(&self, field: &AdtPayloadField, fallback: &ExpectedType) -> Type {
        let AdtPayloadType::TypeParameter(_) = field.ty else {
            return fallback.ty.clone();
        };
        fallback.ty.clone()
    }

    #[allow(clippy::too_many_arguments)]
    fn commit(
        &mut self,
        field: &AdtPayloadField,
        constructor: AdtConstructor<'_>,
        index: usize,
        actual: &Type,
        expected: Option<&Type>,
        adts: &AdtRegistry,
    ) -> Result<(), unification::TypeParameterContributionConflict> {
        let _ = field;
        self.constraints
            .contribute_payload(constructor, index, actual, expected, adts)
    }

    fn finish(self, expected: Option<&Type>, constructor: AdtConstructor<'_>) -> Vec<Type> {
        self.constraints.finish(expected, constructor)
    }
}

fn fill_unknown_constructor_type_args(
    inferred_type_args: &mut [Type],
    expected: Option<&ExpectedType>,
    constructor: AdtConstructor<'_>,
) {
    let Some(expected_args) =
        expected.and_then(|expected| unification::adt_args(&expected.ty, constructor.descriptor))
    else {
        return;
    };
    for (inferred, expected) in inferred_type_args.iter_mut().zip(expected_args) {
        if *inferred == Type::Unknown {
            *inferred = expected.clone();
        }
    }
}

fn constructor_payload_context(
    type_args: &ConstructorTypeArgInference,
    constructor: AdtConstructor<'_>,
    index: usize,
    expected: Option<&ExpectedType>,
    immediately_independent: bool,
    admitted_expected: bool,
) -> Type {
    if immediately_independent {
        Type::Unknown
    } else if admitted_expected {
        let mut local = type_args.payload_expected(None, constructor, index, false);
        if type_contains_unknown(&local) {
            let admitted = type_args.payload_expected(expected, constructor, index, false);
            adt::merge_type_holes(&mut local, &admitted);
        }
        local
    } else {
        type_args.payload_expected(expected, constructor, index, false)
    }
}
