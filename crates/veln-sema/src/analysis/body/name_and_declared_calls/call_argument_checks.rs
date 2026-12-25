use super::*;
use crate::effect_rows::EffectRowSubstitutions;

impl FunctionChecker<'_> {
    pub(super) fn reject_incomplete_call_fact(&mut self, callee: &Expr) {
        let mut diagnostic = Diagnostic::new(
            "type.call_inference_incomplete",
            Severity::Error,
            DiagnosticKind::Type,
            "call instance contains an unresolved type",
            Some(callee.span.clone()),
            JsonValue::object([("phase", JsonValue::string("type_check"))]),
        );
        diagnostic.related.push(JsonValue::object([
            ("kind", JsonValue::string("repair")),
            (
                "message",
                JsonValue::string("Supply complete argument or result type context."),
            ),
        ]));
        self.diagnostics.push(diagnostic);
        self.rejected_call_applications += 1;
    }

    pub(in crate::analysis::body) fn infer_unconstrained_arguments(&mut self, args: &[Expr]) {
        for arg in args {
            self.infer_expr(arg, None);
        }
    }

    // This call is already rejected. Keep operand diagnostics and effects,
    // but discard completions and lowering facts before the next operand.
    pub(in crate::analysis::body) fn infer_independent_rejected_arguments(
        &mut self,
        args: &[Expr],
    ) {
        for arg in args {
            let previous = std::mem::take(&mut self.checked_call_types);
            self.begin_binding_inference_transaction();
            self.infer_expr(arg, None);
            self.rollback_binding_inference_transaction();
            self.finish_ordinary_checked_calls(previous, false);
        }
    }

    // Preserve accepted row instances for lowering. Reconstructing a declared
    // signature there would reintroduce its bound row into concrete callbacks.
    // The enclosing call transaction owns publication and rollback of this fact.
    pub(super) fn instantiate_checked_row_call(
        &mut self,
        callee: &Expr,
        params: &[Type],
        variadic: Option<&Type>,
        return_type: &Type,
        substitutions: &crate::types::admission::Admission,
    ) -> Type {
        let result = instantiate_effect_rows_in_type(return_type, substitutions);
        if !substitutions.is_empty() {
            let params = params
                .iter()
                .map(|param| instantiate_effect_rows_in_type(param, substitutions))
                .collect();
            let variadic =
                variadic.map(|param| instantiate_effect_rows_in_type(param, substitutions));
            let Ok(instance) = crate::semantic_model::RowCallInstance::try_new(
                substitutions,
                params,
                variadic,
                result.clone(),
            ) else {
                self.reject_incomplete_call_fact(callee);
                return Type::Unknown;
            };
            self.checked_call_types
                .row_calls
                .insert(callee.node_id, instance);
        }
        result
    }

    pub(super) fn record_call_effects(
        &mut self,
        expr: &Expr,
        origin: &CallOrigin,
        instantiated_effects: &crate::types::admission::Admission,
    ) {
        for effect in &instantiate_effect_rows(&origin.effects, instantiated_effects) {
            self.inferred_effects.push(EffectUse {
                effect: effect.clone(),
                node_id: expr.node_id,
                span: expr.span.clone(),
                kind: "direct_call",
                symbol: origin.symbol.clone(),
            });
        }
    }

    pub(in crate::analysis::body) fn check_call_arguments(
        &mut self,
        args: &[Expr],
        params: &[Type],
        variadic: Option<&Type>,
        origin: &CallOrigin,
    ) -> Option<crate::types::admission::Admission> {
        let row = call_bound_effect_row(params, variadic, &Type::Unknown, &origin.effects);
        self.check_call_arguments_with_origin(args, params, variadic, origin, None, row.as_deref())
    }

    pub(super) fn check_call_arguments_with_origin(
        &mut self,
        args: &[Expr],
        params: &[Type],
        variadic: Option<&Type>,
        origin: &CallOrigin,
        type_origin: Option<&TypeOrigin>,
        call_bound_row: Option<&str>,
    ) -> Option<crate::types::admission::Admission> {
        self.check_call_arguments_with_provenance(
            args,
            params,
            variadic,
            origin,
            type_origin,
            call_bound_row,
            false,
        )
        .0
    }

    #[allow(clippy::too_many_arguments)]
    pub(super) fn check_call_arguments_with_provenance(
        &mut self,
        args: &[Expr],
        params: &[Type],
        variadic: Option<&Type>,
        origin: &CallOrigin,
        type_origin: Option<&TypeOrigin>,
        call_bound_row: Option<&str>,
        callee_refused: bool,
    ) -> (Option<crate::types::admission::Admission>, bool) {
        let checked_before = std::mem::take(&mut self.checked_call_types);
        self.begin_binding_inference_transaction();
        let valid_arity = variadic.is_some_and(|_| args.len() >= params.len())
            || (variadic.is_none() && args.len() == params.len());
        if !valid_arity {
            self.rejected_call_applications += 1;
        }
        let (inferred, divisor_refused) =
            self.infer_call_arguments(args, params, variadic, origin, type_origin, call_bound_row);
        let row_substitutions = solve_call_bound_effect_row(
            call_bound_row,
            inferred
                .iter()
                .map(|(_, expected, actual, _)| (&expected.ty, actual)),
        );
        let diagnostics_admit = self.check_call_argument_diagnostics(
            &inferred,
            origin,
            &row_substitutions,
            call_bound_row,
            divisor_refused,
        );
        let admission = crate::types::admission::admit(
            valid_arity,
            !callee_refused && inferred.iter().all(|(_, _, _, valid)| *valid),
            inferred
                .iter()
                .map(|(_, expected, actual, _)| (&expected.ty, actual)),
            &row_substitutions,
            &self.environment.adts,
        );
        #[cfg(test)]
        crate::types::admission::assert_agreement(
            "body",
            valid_arity && !callee_refused && diagnostics_admit,
            &admission,
        );
        #[cfg(not(test))]
        let _ = diagnostics_admit;
        #[cfg(feature = "typing-oracle")]
        if let Some(body) = self.observations.as_mut() {
            body.decision(
                origin,
                valid_arity,
                admission.as_ref(),
                inferred
                    .iter()
                    .map(|(arg, _, actual, valid)| (*arg, actual, *valid)),
            );
        }
        self.finish_call_argument_transaction(checked_before, admission.is_some());
        (admission, divisor_refused)
    }

    pub(in crate::analysis::body) fn finish_call_argument_transaction(
        &mut self,
        checked_before: crate::semantic_model::FunctionCallTypes,
        accepted: bool,
    ) {
        if accepted {
            self.commit_binding_inference_transaction();
        } else {
            self.rejected_call_applications += 1;
            self.rollback_binding_inference_transaction();
        }
        self.finish_ordinary_checked_calls(checked_before, accepted);
    }

    fn check_call_argument_diagnostics(
        &mut self,
        inferred: &[InferredCallArgument<'_>],
        origin: &CallOrigin,
        row_substitutions: &EffectRowSubstitutions,
        call_bound_row: Option<&str>,
        divisor_refused: bool,
    ) -> bool {
        // Retain the actual lower-bound sources for joint-call diagnostics. This
        // is failure-only work; successful calls need just the single shared solve.
        let diagnostic_start = self.diagnostics.len();
        // A refused application did not contribute to inferred private
        // parameters. Do not compare its siblings with those bounds from
        // other calls. Written parameter checks are independent and remain.
        let skip_inferred_parameters = divisor_refused
            .then(|| {
                origin
                    .declaration_span
                    .as_ref()
                    .and_then(|span| self.environment.omitted_private_parameters(span))
            })
            .flatten();
        let valid_arguments = self.check_inferred_call_arguments(
            inferred,
            origin,
            row_substitutions,
            skip_inferred_parameters,
        );
        if !valid_arguments {
            self.annotate_explicit_row_conflict(diagnostic_start, inferred, call_bound_row);
        }
        valid_arguments
    }

    // Only failed joint calls need provenance beyond the shared row solution.
    fn annotate_explicit_row_conflict(
        &mut self,
        diagnostic_start: usize,
        inferred: &[InferredCallArgument<'_>],
        call_bound_row: Option<&str>,
    ) {
        if call_bound_row != Some(crate::call_resolution::generic::EXPLICIT_CALL_ROW) {
            return;
        }
        let recursive = inferred.first().is_some_and(|(first, _, _, _)| {
            if !self
                .environment
                .has_cyclic_row_comparison(first, call_bound_row, self.function)
            {
                return false;
            }
            let mut comparisons = inferred
                .iter()
                .map(|(_, expected, actual, _)| (&expected.ty, actual.clone()))
                .collect::<Vec<_>>();
            self.environment.replay_row_comparisons(
                first,
                call_bound_row,
                &mut comparisons,
                self.function,
            )
        });
        let evidence = explicit_row_bound_evidence(inferred, call_bound_row, recursive);
        for diagnostic in &mut self.diagnostics[diagnostic_start..] {
            if diagnostic.id == "type.mismatch" {
                diagnostic.related.extend(evidence.iter().cloned());
            }
        }
    }

    fn infer_call_arguments<'b>(
        &mut self,
        args: &'b [Expr],
        params: &[Type],
        variadic: Option<&Type>,
        origin: &CallOrigin,
        type_origin: Option<&TypeOrigin>,
        call_bound_row: Option<&str>,
    ) -> (Vec<InferredCallArgument<'b>>, bool) {
        let mut inferred = Vec::new();
        let mut divisor_refused = false;
        for (index, arg) in args.iter().enumerate() {
            let param_type = params.get(index).or(variadic);
            let Some(param_type) = param_type else {
                self.infer_expr(arg, None);
                continue;
            };
            let expected = call_argument_expected(param_type, origin, type_origin);
            let inference_expected = inference_expected_type(&expected, call_bound_row);
            let diagnostics_before = self.diagnostics.len();
            let rejected_before = self.rejected_call_applications;
            let refusals_before = self.divisor_refusals.evaluations;
            let enclosing_annotations_accepted = self.begin_annotation_query();
            let actual = self.infer_expr(arg, Some(&inference_expected));
            let annotations_accepted = self.end_annotation_query(enclosing_annotations_accepted);
            let computation_valid = self.diagnostics.len() == diagnostics_before
                && self.rejected_call_applications == rejected_before
                && annotations_accepted;
            let checked_divisor_refused = self.divisor_refusals.evaluations != refusals_before;
            let (value_refused, lexical_divisor_refused) =
                if computation_valid || (!divisor_refused && !checked_divisor_refused) {
                    self.lexical_argument_refusal(arg, &inference_expected.ty)
                } else {
                    (false, false)
                };
            divisor_refused |= lexical_divisor_refused || checked_divisor_refused;
            let argument_valid = computation_valid && !checked_divisor_refused && !value_refused;
            inferred.push((arg, expected, actual, argument_valid));
        }
        self.replay_row_call_arguments(args, call_bound_row, &mut inferred);
        (inferred, divisor_refused)
    }

    // Keep row-witness buffers off the recursive argument-inference frame.
    #[inline(never)]
    fn replay_row_call_arguments(
        &self,
        args: &[Expr],
        row: Option<&str>,
        inferred: &mut [InferredCallArgument<'_>],
    ) {
        let Some(first) = args.first() else { return };
        if !self
            .environment
            .has_cyclic_row_comparison(first, row, self.function)
        {
            return;
        }
        let mut comparisons = inferred
            .iter()
            .map(|(_, expected, actual, _)| (&expected.ty, actual.clone()))
            .collect::<Vec<_>>();
        self.environment
            .replay_row_comparisons(first, row, &mut comparisons, self.function);
        let actuals = comparisons
            .into_iter()
            .map(|(_, actual)| actual)
            .collect::<Vec<_>>();
        for ((_, _, actual, _), witnessed) in inferred.iter_mut().zip(actuals) {
            *actual = witnessed;
        }
    }

    pub(super) fn check_inferred_call_arguments(
        &mut self,
        inferred: &[InferredCallArgument<'_>],
        origin: &CallOrigin,
        row_substitutions: &EffectRowSubstitutions,
        skip_inferred_parameters: Option<&[bool]>,
    ) -> bool {
        let mut valid = true;
        for (index, (arg, expected, actual, argument_valid)) in inferred.iter().enumerate() {
            let ty = instantiate_effect_rows_in_type(&expected.ty, row_substitutions);
            valid &=
                *argument_valid && is_assignable_with_registry(&ty, actual, &self.environment.adts);
            if skip_inferred_parameters.is_some_and(|omitted| {
                omitted
                    .get(index)
                    .or_else(|| omitted.last())
                    .copied()
                    .unwrap_or(false)
            }) {
                continue;
            }
            if origin.schema_encode {
                self.check_schema_encode_assignable(arg, &ty, actual, expected, "call_argument");
            } else {
                self.check_assignable(arg, &ty, actual, expected, "call_argument");
            }
        }
        valid
    }
}

fn explicit_row_bound_evidence(
    inferred: &[InferredCallArgument<'_>],
    call_bound_row: Option<&str>,
    recursive: bool,
) -> Vec<JsonValue> {
    inferred
        .iter()
        .filter_map(|(arg, expected, actual, _)| {
            let bound = solve_call_bound_effect_row(call_bound_row, [(&expected.ty, actual)]);
            let (_, effects) = bound.first()?;
            (!effects.is_empty()).then(|| {
                JsonValue::object([
                    ("kind", JsonValue::string("effect_row_bound")),
                    (
                        "message",
                        JsonValue::string(if recursive {
                            format!("This argument supplied row effects [{}] in the retained recursive comparison, not a published callback requirement.", effects.join(", "))
                        } else {
                            format!("This argument requires row effects [{}].", effects.join(", "))
                        }),
                    ),
                    ("span", span_json(&arg.span)),
                ])
            })
        })
        .collect()
}

pub(super) fn call_argument_expected(
    param_type: &Type,
    origin: &CallOrigin,
    type_origin: Option<&TypeOrigin>,
) -> ExpectedType {
    type_origin.map_or_else(
        || ExpectedType {
            ty: param_type.clone(),
            source: if origin.schema_encode {
                ExpectedTypeSource::SchemaEncodeParameter
            } else {
                ExpectedTypeSource::DeclaredParameter
            },
            origin_node_id: origin.node_id,
            origin_span: Some(origin.span.clone()),
            declaration_span: (!origin.schema_encode)
                .then(|| origin.declaration_span.clone())
                .flatten(),
            origin_message: "Callee parameter type declared here.",
        },
        |type_origin| ExpectedType {
            ty: param_type.clone(),
            source: type_origin.source,
            origin_node_id: type_origin.node_id,
            origin_span: Some(type_origin.span.clone()),
            declaration_span: type_origin.declaration_span.clone(),
            origin_message: type_origin.message,
        },
    )
}

pub(super) fn inference_expected_type(
    expected: &ExpectedType,
    call_bound_row: Option<&str>,
) -> ExpectedType {
    call_bound_row.map_or_else(
        || expected.clone(),
        |row| ExpectedType {
            ty: mask_call_bound_effect_row(&expected.ty, row),
            ..expected.clone()
        },
    )
}
