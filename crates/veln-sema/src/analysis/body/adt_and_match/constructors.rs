use super::*;
use crate::adt::descriptors::AdtVariantKind;
use crate::aggregate_type_join::ConstructorTypeArgConstraints;
use crate::analysis::body::divisor_operand_types::IntBranchEvidence;

impl<'a> FunctionChecker<'a> {
    pub(in crate::analysis::body) fn infer_adt_constructor(
        &mut self,
        expr: &Expr,
        args: &[Expr],
        expected: Option<&ExpectedType>,
        constructor: AdtConstructor,
    ) -> Type {
        let has_aggregate_context = expected.is_some()
            && Type::is_compiler_covariant_identity(&constructor.descriptor.identity());
        let expected = expected
            .filter(|expected| adt::type_matches_descriptor(&expected.ty, constructor.descriptor));
        #[cfg(feature = "typing-oracle")]
        self.observe_adt_constructor(expr.node_id, constructor, expected);
        let diagnostic_count = self.diagnostics.len();
        let rejected_before = self.rejected_call_applications;
        let is_ok = constructor.variant.kind == AdtVariantKind::ResultOk;
        let mut success_evidence = IntBranchEvidence::default();
        let mut inferred_type_args = self.infer_constructor_type_args(
            expr,
            args,
            expected,
            constructor,
            is_ok.then_some(&mut success_evidence),
        );
        fill_unknown_constructor_type_args(&mut inferred_type_args, expected, constructor);
        let type_args = self.select_constructor_type_args(
            expected,
            constructor,
            &inferred_type_args,
            has_aggregate_context,
            self.diagnostics.len() != diagnostic_count,
        );
        if expected.is_none()
            && !has_aggregate_context
            && inferred_type_args.iter().any(Type::contains_unknown)
        {
            let inferred_base = adt::constructed_type_from_args(constructor, &inferred_type_args);
            self.push_ambiguous_constructor_type(
                expr.node_id,
                expr.span.clone(),
                &constructor.variant.name,
                &inferred_base,
            );
        }
        let inferred = adt::refined_constructed_type_from_args(constructor, type_args);
        self.retain_constructor_divisor_evidence(
            expr.node_id,
            &inferred,
            is_ok,
            self.diagnostics.len() != diagnostic_count
                || self.rejected_call_applications != rejected_before
                || args.len() != constructor.variant.payload_fields.len(),
            &success_evidence,
        );
        self.retain_expression_type(expr, &inferred, diagnostic_count, rejected_before);
        inferred
    }

    #[cfg(feature = "typing-oracle")]
    fn observe_adt_constructor(
        &mut self,
        node: NodeId,
        constructor: AdtConstructor,
        expected: Option<&ExpectedType>,
    ) {
        if let Some(body) = self.observations.as_mut() {
            body.constructor(
                node,
                constructor,
                &self.environment.adts,
                expected.is_some_and(|expected| {
                    matches!(expected.source, ExpectedTypeSource::AdmittedAggregate)
                }),
            );
        }
    }

    fn select_constructor_type_args<'args>(
        &self,
        expected: Option<&'args ExpectedType>,
        constructor: AdtConstructor,
        inferred: &'args [Type],
        has_aggregate_context: bool,
        payload_diagnostic: bool,
    ) -> &'args [Type] {
        expected
            .and_then(|expected| unification::adt_args(&expected.ty, constructor.descriptor))
            .filter(|context| {
                payload_diagnostic
                    || (has_aggregate_context
                        && *context != inferred
                        && context.len() == inferred.len()
                        && context.iter().zip(inferred).all(|(context, inferred)| {
                            !context.contains_unknown()
                                && is_assignable_nested_with_registry(
                                    context,
                                    inferred,
                                    &self.environment.adts,
                                )
                        }))
            })
            .unwrap_or(inferred)
    }

    fn retain_constructor_divisor_evidence(
        &mut self,
        node: NodeId,
        inferred: &Type,
        is_ok: bool,
        refused: bool,
        payload: &IntBranchEvidence,
    ) {
        let Some((success, _)) = adt::propagation_result_parts(inferred) else {
            return;
        };
        // A failed constructor can borrow the expected type arguments for
        // recovery. Only the original Ok payload can establish the success
        // type in that case. An admitted Err can still use normal context.
        let evidence = &mut self.divisor_admission.operand_types;
        if is_ok || refused {
            evidence.record_result_success(node, success, payload);
        } else {
            evidence.record_expression_recovery(node, Default::default());
        }
    }

    fn infer_constructor_type_args(
        &mut self,
        expr: &Expr,
        args: &[Expr],
        expected: Option<&ExpectedType>,
        constructor: AdtConstructor,
        mut success_evidence: Option<&mut IntBranchEvidence>,
    ) -> Vec<Type> {
        let diagnostic_count = self.diagnostics.len();
        self.begin_binding_inference_transaction();
        let mut type_args = ConstructorTypeArgConstraints::new(constructor);
        let mut payloads_admitted = true;
        for (index, field) in constructor.variant.payload_fields.iter().enumerate() {
            let Some(arg) = args.get(index) else {
                continue;
            };
            payloads_admitted &= self.infer_constructor_payload(
                expr,
                arg,
                field,
                index,
                expected,
                constructor,
                &mut type_args,
                success_evidence.take(),
            );
        }
        for arg in args.iter().skip(constructor.variant.payload_fields.len()) {
            self.infer_expr(arg, None);
        }
        let result = type_args.finish(expected.map(|expected| &expected.ty), constructor);
        if self.diagnostics.len() != diagnostic_count || !payloads_admitted {
            self.rollback_binding_inference_transaction();
            // The recovery carrier is not a checked result, even when the
            // refused payload read did not produce another diagnostic.
            self.rejected_call_applications += 1;
        } else {
            self.commit_binding_inference_transaction();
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
        type_args: &mut ConstructorTypeArgConstraints,
        success_evidence: Option<&mut IntBranchEvidence>,
    ) -> bool {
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
        if let Some(evidence) = success_evidence {
            let recovery = self
                .divisor_admission
                .operand_types
                .expression_recovery(arg.node_id);
            evidence.observe(&actual, &recovery);
        }
        if self.diagnostics.len() != diagnostic_count {
            return false;
        }
        // A read of a refused binding may add no diagnostics here. Track
        // its evaluation separately from the selected payload type.
        let refusal = self.expression_argument_refusal(arg, Some(&arg_expected.ty));
        if refusal.whole_value {
            return false;
        }
        let admitted_expected = expected.is_some_and(|expected| {
            matches!(expected.source, ExpectedTypeSource::AdmittedAggregate)
        });
        if admitted_expected
            && matches!(field.ty, AdtPayloadType::TypeParameter(_))
            && arg_expected.ty == Type::Unknown
            && let Some(required) = expected
                .map(|expected| type_args.payload_expected(Some(&expected.ty), constructor, index))
            && self.reject_incompatible_payload_join(arg, &required, &actual, &arg_expected)
        {
            return false;
        }
        let has_context = (expected.is_some() && !admitted_expected)
            || (!matches!(field.ty, AdtPayloadType::TypeParameter(_))
                && !arg_expected.ty.contains_unknown());
        let inferred = if has_context {
            inferred_aggregate_member_type_with_expected(
                actual,
                &arg_expected.ty,
                &self.environment.adts,
            )
        } else {
            actual
        };
        self.check_constructor_payload(arg, field, &arg_expected, &inferred, has_context);
        self.commit_constructor_payload(
            arg,
            index,
            constructor,
            type_args,
            expected.map(|expected| &expected.ty),
            &arg_expected,
            &inferred,
            diagnostic_count,
        );
        !refusal.evaluation
    }

    fn reject_incompatible_payload_join(
        &mut self,
        arg: &Expr,
        required: &Type,
        actual: &Type,
        origin: &ExpectedType,
    ) -> bool {
        if *required == Type::Unknown
            || actual == required
            || AggregateTypeJoin::new(&self.environment.adts, required).is_some_and(|mut joined| {
                joined.try_join(&self.environment.adts, actual) && joined.has_resolved_result()
            })
        {
            return false;
        }
        self.check_assignable_nested(arg, required, actual, origin, "call_argument");
        true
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
        type_args: &ConstructorTypeArgConstraints,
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
            expected.map(|expected| &expected.ty),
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
        index: usize,
        constructor: AdtConstructor,
        type_args: &mut ConstructorTypeArgConstraints,
        expected: Option<&Type>,
        arg_expected: &ExpectedType,
        inferred: &Type,
        diagnostic_count: usize,
    ) {
        if self.diagnostics.len() == diagnostic_count
            && let Err(conflict) = type_args.contribute_payload(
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

    fn check_constructor_payload(
        &mut self,
        arg: &Expr,
        field: &AdtPayloadField,
        expected: &ExpectedType,
        actual: &Type,
        has_context: bool,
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
        self.check_contextual_assignable_nested(
            arg,
            &expected.ty,
            actual,
            expected,
            "call_argument",
        );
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
    type_args: &ConstructorTypeArgConstraints,
    constructor: AdtConstructor<'_>,
    index: usize,
    expected: Option<&Type>,
    immediately_independent: bool,
    admitted_expected: bool,
) -> Type {
    if immediately_independent {
        Type::Unknown
    } else if admitted_expected {
        let mut local = type_args.payload_expected(None, constructor, index);
        if local.contains_unknown() {
            let admitted = type_args.payload_expected(expected, constructor, index);
            adt::merge_type_holes(&mut local, &admitted);
        }
        local
    } else {
        type_args.payload_expected(expected, constructor, index)
    }
}
