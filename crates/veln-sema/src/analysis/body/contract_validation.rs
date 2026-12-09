use super::*;

type ContractCallSignature = (Vec<Type>, Option<Type>, Type, Vec<String>, bool);

impl<'a> FunctionChecker<'a> {
    pub(super) fn validate_contract_predicate(&self, contract: &Contract) -> ContractValidation {
        self.validate_predicate_with_bindings(
            &contract.text,
            &contract.remainder_spans,
            &self.contract_bindings(contract.kind),
        )
    }

    pub(in crate::analysis) fn validate_predicate_with_bindings(
        &self,
        predicate: &str,
        remainders: &[PredicateRemainder],
        bindings: &[Binding],
    ) -> ContractValidation {
        let trimmed = predicate.trim();
        if let Some(validation) = invalid_predicate_surface(trimmed) {
            return validation;
        }
        let calls = contract_calls(predicate)
            .into_iter()
            .filter(|call| !is_contract_keyword(&call.callee))
            .collect::<Vec<_>>();
        let remainder_typing = (!remainders.is_empty())
            .then(|| PredicateRemainderTypingContext::new(predicate, remainders));
        if let Some(validation) = self.validate_contract_call_structures(&calls) {
            return validation;
        }
        if remainders.is_empty()
            && let Some(validation) = self.validate_contract_call_results(predicate, &calls)
        {
            return validation;
        }
        if let Some(validation) = self.validate_contract_referenced_names(trimmed, bindings, &calls)
        {
            return validation;
        }
        if let Some(validation) = self.validate_missing_contract_field(trimmed, bindings) {
            return validation;
        }
        if predicate_has_invalid_remainder_operands(predicate, remainders, bindings, &|callee| {
            self.contract_call_signature(callee)
                .map(|(_, _, return_type, _, _)| return_type)
        }) {
            return ContractValidation::InvalidRemainderOperands;
        }
        if let Some(validation) = self.validate_contract_call_arguments(
            predicate,
            remainder_typing.as_ref(),
            bindings,
            &calls,
        ) {
            return validation;
        }
        if !remainders.is_empty()
            && let Some(validation) = self.validate_contract_call_results(predicate, &calls)
        {
            return validation;
        }
        if let Some(validation) = self.validate_whole_contract_call(predicate, &calls) {
            return validation;
        }
        self.validate_boolean_contract_predicate(trimmed, remainder_typing.as_ref(), bindings)
    }

    pub(super) fn validate_contract_call_structures(
        &self,
        calls: &[ContractCall],
    ) -> Option<ContractValidation> {
        for call in calls {
            if let Some(validation) = self.validate_contract_call_structure(call) {
                return Some(validation);
            }
        }
        None
    }

    pub(super) fn validate_contract_call_structure(
        &self,
        call: &ContractCall,
    ) -> Option<ContractValidation> {
        let Some((params, variadic, _, effects, callsite)) =
            self.contract_call_signature(&call.callee)
        else {
            return Some(ContractValidation::UnresolvedName {
                name: call.callee.clone(),
            });
        };
        if !effects.is_empty() {
            return Some(ContractValidation::UnsupportedConstruct {
                reason: "effectful_operation",
            });
        }
        if variadic.is_some() && !callsite {
            return Some(ContractValidation::UnsupportedConstruct {
                reason: "call_arity",
            });
        }
        if !contract_call_arity_matches(params.len(), variadic.is_some(), call.args.len()) {
            return Some(ContractValidation::UnsupportedConstruct {
                reason: "call_arity",
            });
        }
        None
    }

    pub(super) fn validate_contract_call_arguments(
        &self,
        predicate: &str,
        remainder_typing: Option<&PredicateRemainderTypingContext<'_>>,
        bindings: &[Binding],
        calls: &[ContractCall],
    ) -> Option<ContractValidation> {
        for call in calls {
            let Some((params, variadic, _, _, _)) = self.contract_call_signature(&call.callee)
            else {
                continue;
            };
            if !contract_call_arity_matches(params.len(), variadic.is_some(), call.args.len()) {
                continue;
            }
            for (index, arg_range) in call.arg_ranges.iter().enumerate() {
                let arg = &predicate[arg_range.clone()];
                let expected = params
                    .get(index)
                    .or(variadic.as_ref())
                    .expect("validated contract call arity provides an argument type");
                if let Some(validation) =
                    self.validate_contract_call_argument(arg, expected, remainder_typing, bindings)
                {
                    return Some(validation);
                }
            }
        }
        None
    }

    pub(super) fn validate_contract_call_argument(
        &self,
        arg: &str,
        expected: &Type,
        remainder_typing: Option<&PredicateRemainderTypingContext<'_>>,
        bindings: &[Binding],
    ) -> Option<ContractValidation> {
        let arg_calls = contract_calls(arg);
        if let Some(name) = referenced_names(arg)
            .into_iter()
            .find(|name| !self.contract_reference_is_resolved(name, bindings, &arg_calls))
        {
            return Some(ContractValidation::UnresolvedName { name });
        }
        let actual_type = self.predicate_arg_type(arg, remainder_typing, bindings);
        (!is_assignable_with_registry(expected, &actual_type, &self.environment.adts)).then_some(
            ContractValidation::UnsupportedConstruct {
                reason: "call_argument_type",
            },
        )
    }

    pub(super) fn validate_contract_call_results(
        &self,
        predicate: &str,
        calls: &[ContractCall],
    ) -> Option<ContractValidation> {
        for (call_index, call) in calls.iter().enumerate() {
            let return_type = self
                .contract_call_signature(&call.callee)
                .map(|(_, _, return_type, _, _)| return_type)
                .unwrap_or(Type::Unknown);
            if contract_call_result_requires_boolean(
                predicate,
                calls,
                call_index,
                call,
                &return_type,
            ) {
                return Some(ContractValidation::NonBoolean {
                    actual_type: return_type.render(),
                });
            }
        }
        None
    }

    pub(super) fn validate_contract_referenced_names(
        &self,
        predicate: &str,
        bindings: &[Binding],
        calls: &[ContractCall],
    ) -> Option<ContractValidation> {
        referenced_names(predicate)
            .into_iter()
            .find(|name| !self.contract_reference_is_resolved(name, bindings, calls))
            .map(|name| ContractValidation::UnresolvedName { name })
    }

    pub(super) fn contract_reference_is_resolved(
        &self,
        name: &str,
        bindings: &[Binding],
        calls: &[ContractCall],
    ) -> bool {
        is_contract_keyword(name)
            || name == "true"
            || name == "false"
            || calls.iter().any(|call| call.callee == name)
            || bindings.iter().any(|binding| binding.name == name)
            || matches!(
                self.environment.unqualified_function_in_owner(
                    name,
                    self.function.module_name.as_deref(),
                    self.function.package_name.as_deref(),
                ),
                FunctionLookup::Found(_)
            )
    }

    pub(super) fn validate_whole_contract_call(
        &self,
        predicate: &str,
        calls: &[ContractCall],
    ) -> Option<ContractValidation> {
        let trimmed = predicate.trim();
        let start = predicate.len() - predicate.trim_start().len();
        let end = start + trimmed.len();
        let call = calls
            .iter()
            .find(|call| call.start == start && call.end == end)?;
        let return_type = self
            .contract_call_signature(&call.callee)
            .map(|(_, _, return_type, _, _)| return_type)
            .unwrap_or(Type::Unknown);
        Some(if return_type == Type::bool() {
            ContractValidation::Valid
        } else {
            ContractValidation::NonBoolean {
                actual_type: return_type.render(),
            }
        })
    }

    pub(super) fn validate_missing_contract_field(
        &self,
        predicate: &str,
        bindings: &[Binding],
    ) -> Option<ContractValidation> {
        missing_contract_field(predicate, bindings, &|callee| {
            self.contract_call_signature(callee)
                .map(|(_, _, return_type, _, _)| return_type)
        })
        .map(|(base_type, field)| ContractValidation::MissingField { base_type, field })
    }

    pub(super) fn validate_boolean_contract_predicate(
        &self,
        predicate: &str,
        remainder_typing: Option<&PredicateRemainderTypingContext<'_>>,
        bindings: &[Binding],
    ) -> ContractValidation {
        let call_type = |callee: &str| {
            self.contract_call_signature(callee)
                .map(|(_, _, return_type, _, _)| return_type)
        };
        let is_boolean = remainder_typing.map_or_else(
            || predicate_is_boolean_with_calls(predicate, bindings, &call_type),
            |context| {
                predicate_type_with_remainder_context(predicate, context, bindings, &call_type)
                    == Some(Type::bool())
            },
        );
        if is_boolean {
            ContractValidation::Valid
        } else {
            ContractValidation::NonBoolean {
                actual_type: predicate_rendered_type_with_calls(predicate, bindings, &|callee| {
                    self.contract_call_signature(callee)
                        .map(|(_, _, return_type, _, _)| return_type)
                }),
            }
        }
    }

    pub(super) fn contract_call_signature(&self, callee: &str) -> Option<ContractCallSignature> {
        let segments = contract_callee_segments(callee);
        let signature = match segments.as_slice() {
            [name] => self
                .environment
                .unqualified_function_in_owner(
                    name,
                    self.function.module_name.as_deref(),
                    self.function.package_name.as_deref(),
                )
                .found(),
            _ => self.environment.function_path_in_owner(
                &segments,
                self.function.module_name.as_deref(),
                self.function.package_name.as_deref(),
            ),
        };
        signature
            .map(|signature| {
                if signature.module_name.as_deref() == Some("std::prelude")
                    && let Some((params, return_type)) = prelude_signature(&signature.name, None)
                {
                    return (params, None, return_type, signature.effects.clone(), false);
                }
                (
                    signature.params.to_vec(),
                    signature.variadic.clone(),
                    signature.return_type.clone(),
                    signature.effects.clone(),
                    signature.callsite,
                )
            })
            .or_else(|| match segments.as_slice() {
                [name] if !self.bare_prelude_import_is_ambiguous(name) => {
                    prelude_signature(name, None)
                        .map(|(params, return_type)| (params, None, return_type, Vec::new(), false))
                }
                _ => qualified_prelude_signature(&segments, None)
                    .map(|(_, params, return_type)| (params, None, return_type, Vec::new(), false)),
            })
    }

    pub(super) fn predicate_arg_type(
        &self,
        arg: &str,
        remainder_typing: Option<&PredicateRemainderTypingContext<'_>>,
        bindings: &[Binding],
    ) -> Type {
        let trimmed = arg.trim();
        if trimmed.starts_with('"') {
            return Type::string();
        }
        if veln_literals::parse_integer_literal(trimmed).is_ok() {
            return Type::int();
        }
        if matches!(trimmed, "true" | "false") {
            return Type::bool();
        }
        if let [call] = contract_calls(trimmed).as_slice()
            && call.start == 0
            && call.end == trimmed.len()
        {
            return self
                .contract_call_signature(&call.callee)
                .map(|(_, _, return_type, _, _)| return_type)
                .unwrap_or(Type::Unknown);
        }
        if let Some(ty) = remainder_typing.and_then(|context| {
            predicate_type_with_remainder_context(trimmed, context, bindings, &|callee| {
                self.contract_call_signature(callee)
                    .map(|(_, _, return_type, _, _)| return_type)
            })
        }) {
            return ty;
        }
        if let Some(ty) = self.contract_function_value_type(trimmed) {
            return ty;
        }
        contract_binding_field_type(trimmed, bindings)
    }

    fn contract_function_value_type(&self, value: &str) -> Option<Type> {
        let segments = contract_callee_segments(value);
        match segments.as_slice() {
            [name] => {
                if let FunctionLookup::Found(function) =
                    self.environment.unqualified_function_in_owner(
                        name,
                        self.function.module_name.as_deref(),
                        self.function.package_name.as_deref(),
                    )
                {
                    return Some(function.ty());
                }
            }
            _ => {
                if let Some(function) = self.environment.function_path_for_value_in_owner(
                    &segments,
                    self.function.module_name.as_deref(),
                    self.function.package_name.as_deref(),
                ) {
                    return Some(function.ty());
                }
            }
        }
        None
    }

    pub(super) fn contract_referenced_bindings(
        &self,
        kind: ContractKind,
        predicate: &str,
    ) -> Vec<JsonValue> {
        referenced_names(predicate)
            .into_iter()
            .filter_map(|name| {
                if kind == ContractKind::Ensure
                    && self
                        .function
                        .return_binding
                        .as_ref()
                        .is_some_and(|binding| {
                            binding.name == name
                                && self.contract_result_binding_is_admitted(binding)
                        })
                {
                    return Some(JsonValue::object([
                        ("name", JsonValue::string(name)),
                        ("kind", JsonValue::string("result")),
                    ]));
                }
                self.bindings
                    .iter()
                    .any(|binding| binding.name == name)
                    .then(|| {
                        JsonValue::object([
                            ("name", JsonValue::string(name)),
                            ("kind", JsonValue::string("local")),
                        ])
                    })
            })
            .collect()
    }

    pub(super) fn contract_bindings(&self, kind: ContractKind) -> Vec<Binding> {
        let mut bindings = self.bindings.clone();
        if kind == ContractKind::Ensure
            && let Some(result_binding) = &self.function.return_binding
            && self.contract_result_binding_is_admitted(result_binding)
        {
            bindings.push(Binding::new(
                result_binding.name.clone(),
                self.function
                    .return_type
                    .as_deref()
                    .filter(|_| !self.declaration_types_are_quarantined)
                    .and_then(|return_type| parse_type_annotation(return_type).ok())
                    .map(|ty| self.canonicalize_annotation(ty))
                    .unwrap_or(Type::Unknown),
            ));
        }
        bindings
    }

    fn contract_result_binding_is_admitted(
        &self,
        result_binding: &veln_ast::ResultBinding,
    ) -> bool {
        valid_value_binding_name(&result_binding.name)
            && !(self.function.callsite.is_some() && result_binding.name == "callsite")
    }

    // Each argument/initializer checks its own annotation acceptance while
    // retaining any refusal for the enclosing query. This is independent of
    // both recovery types and whether a phase issued a new diagnostic.
    pub(super) fn begin_annotation_query(&mut self) -> bool {
        std::mem::replace(&mut self.annotations_accepted, true)
    }

    pub(super) fn end_annotation_query(&mut self, enclosing_accepted: bool) -> bool {
        let accepted = self.annotations_accepted;
        self.annotations_accepted &= enclosing_accepted;
        accepted
    }

    fn local_annotation_is_accepted(
        &self,
        parsed: Option<&Type>,
        refinements: &[veln_ast::VariantRefinementType],
        paths: &[veln_ast::TypePathSegments],
        origin_span: &SourceSpan,
    ) -> bool {
        self.environment
            .local_annotation_acceptance
            .get(
                origin_span,
                self.function.module_name.as_deref(),
                self.function.package_name.as_deref(),
            )
            .unwrap_or_else(|| {
                parsed.is_some_and(|ty| {
                    self.environment.annotation_is_accepted(
                        ty,
                        refinements,
                        paths,
                        self.function.module_name.as_deref(),
                        self.function.package_name.as_deref(),
                        &self.type_parameter_context,
                    )
                })
            })
    }

    pub(super) fn parse_annotation(
        &mut self,
        annotation: &str,
        structure: (
            &[veln_ast::VariantRefinementType],
            &[veln_ast::TypePathSegments],
        ),
        origin_node_id: NodeId,
        origin_span: &SourceSpan,
        source: ExpectedTypeSource,
        origin_message: &'static str,
    ) -> Option<ExpectedType> {
        let (refinements, paths) = structure;
        let parsed = parse_type_annotation(annotation);
        self.annotations_accepted &= self.local_annotation_is_accepted(
            parsed.as_ref().ok(),
            refinements,
            paths,
            origin_span,
        );
        let invalid_refinement = !self.annotation_owner_prevalidated
            && super::super::annotation_has_unavailable_refinement_identity_with_context(
                refinements,
                paths,
                self.function.module_name.as_deref(),
                self.environment,
                &self.type_parameter_context,
            );
        if invalid_refinement {
            for (failed_annotation, error, failure_span) in
                super::super::independent_annotation_errors(
                    refinements,
                    paths,
                    self.function.module_name.as_deref(),
                    self.environment,
                )
            {
                self.push_invalid_type_annotation(
                    &failed_annotation,
                    &error,
                    origin_node_id,
                    failure_span,
                );
            }
            return None;
        }
        if !self.annotation_owner_prevalidated
            && let Some(error) = self
                .environment
                .recovered_variant_refinement_annotation_error(
                    paths,
                    self.function.module_name.as_deref(),
                )
        {
            self.push_invalid_type_annotation(
                annotation,
                &error,
                origin_node_id,
                origin_span.clone(),
            );
            return None;
        }
        match parsed {
            Ok(ty) => {
                if !self.annotation_owner_prevalidated
                    && let Some(error) = self.environment.variant_refinement_annotation_error(
                        &ty,
                        self.function.module_name.as_deref(),
                    )
                {
                    self.push_invalid_type_annotation(
                        annotation,
                        &error,
                        origin_node_id,
                        origin_span.clone(),
                    );
                    return None;
                }
                Some(ExpectedType {
                    ty: self.canonicalize_annotation(ty),
                    source,
                    origin_node_id,
                    origin_span: Some(origin_span.clone()),
                    declaration_span: Some(origin_span.clone()),
                    origin_message,
                })
            }
            Err(error) => {
                self.push_invalid_type_annotation(
                    annotation,
                    &error,
                    origin_node_id,
                    origin_span.clone(),
                );
                None
            }
        }
    }

    pub(super) fn return_expected(&self, origin_node_id: NodeId) -> Option<ExpectedType> {
        if self.declaration_types_are_quarantined {
            return None;
        }
        self.function
            .return_type
            .as_deref()
            .and_then(|return_type| parse_type_annotation(return_type).ok())
            .map(|ty| self.canonicalize_annotation(ty))
            .map(|ty| ExpectedType {
                ty,
                source: ExpectedTypeSource::DeclaredReturn,
                origin_node_id,
                origin_span: Some(self.function.span.clone()),
                declaration_span: Some(self.function.span.clone()),
                origin_message: "Return type declared here.",
            })
            .or_else(|| {
                (self.function.visibility == Visibility::Private
                    && self.function.kind == FunctionKind::Function)
                    .then(|| {
                        self.environment
                            .function_for(self.function)
                            .map(|function| function.return_type.clone())
                    })
                    .flatten()
                    .filter(|ty| !ty.contains_unknown())
                    .map(|ty| ExpectedType {
                        ty,
                        source: ExpectedTypeSource::Inferred,
                        origin_node_id,
                        origin_span: Some(self.function.span.clone()),
                        declaration_span: None,
                        origin_message: "Private return type inferred here.",
                    })
            })
    }
}

fn invalid_predicate_surface(predicate: &str) -> Option<ContractValidation> {
    if predicate.is_empty() {
        return Some(ContractValidation::UnsupportedConstruct {
            reason: "empty_predicate",
        });
    }
    (predicate.contains("stdio::") || predicate.contains("perform ")).then_some(
        ContractValidation::UnsupportedConstruct {
            reason: "effectful_operation",
        },
    )
}

fn contract_call_result_requires_boolean(
    predicate: &str,
    calls: &[ContractCall],
    call_index: usize,
    call: &ContractCall,
    return_type: &Type,
) -> bool {
    return_type != &Type::bool()
        && !contract_call_result_is_compared(predicate, call.start, call.end)
        && !contract_call_result_feeds_boolean_predicate(predicate, call.start, call.end)
        && !contract_call_result_has_field_access(predicate, call.end)
        && !contract_call_is_argument(calls, call_index)
}

fn contract_binding_field_type(value: &str, bindings: &[Binding]) -> Type {
    let mut parts = value.split('.');
    let Some(base) = parts.next() else {
        return Type::Unknown;
    };
    let Some(binding) = bindings.iter().find(|binding| binding.name == base) else {
        return Type::Unknown;
    };
    let mut current = binding.ty.clone();
    for field in parts {
        let Some(next) = current.record_field(field) else {
            return Type::Unknown;
        };
        current = next.clone();
    }
    current
}

fn contract_call_arity_matches(fixed: usize, variadic: bool, actual: usize) -> bool {
    if variadic {
        actual >= fixed
    } else {
        actual == fixed
    }
}
