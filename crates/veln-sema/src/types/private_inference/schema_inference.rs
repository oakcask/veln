use super::*;
use crate::types::schema_types::{
    schema_decode_step_function_name, schema_encode_function_name,
    schema_runtime_validation_function_name,
};

pub(super) fn infer_private_schema_type(
    expr: &Expr,
    expected: Option<&Type>,
    context: &mut PrivateSignatureInferContext<'_, '_>,
) -> Option<PrivateExprInference> {
    match &expr.kind {
        ExprKind::SchemaDecode {
            schema,
            input,
            base,
        } => Some(infer_schema_call(
            schema,
            schema_decode_step_function_name,
            &[input, base],
            true,
            context,
        )),
        ExprKind::SchemaEncode { schema, value } => Some(infer_schema_call(
            schema,
            schema_encode_function_name,
            &[value],
            false,
            context,
        )),
        ExprKind::SchemaValidate {
            schema,
            value,
            base,
            ..
        } => Some(infer_schema_call(
            schema,
            schema_runtime_validation_function_name,
            &[value, base],
            false,
            context,
        )),
        ExprKind::FieldAccess { base, field, .. } => {
            let base_outcome = context.infer_outcome(base, None);
            let constraints = base_outcome.signature_constraint_recovery().field(field);
            let base_type = base_outcome.ty;
            let projected = base_type.record_field(field);
            let missing = projected.is_none() && base_type != Type::Unknown;
            let projected = projected.unwrap_or(&Type::Unknown);
            let ty = context
                .bindings
                .match_refinements
                .inferred_field_refinement(expr, base, field)
                .map_or_else(
                    || projected.clone(),
                    |fact| private_refinement_presentation(projected, fact),
                );
            let mut outcome = if missing {
                PrivateExprInference::rejected(ty)
            } else {
                PrivateExprInference::successful(ty)
            };
            outcome.recovery_only = base_outcome.recovery_only.field(field);
            outcome.selected_constraints = Some(if missing {
                crate::semantic_model::ResultRecovery::whole(true)
            } else {
                constraints
            });
            Some(outcome)
        }
        ExprKind::Try { expr: inner, .. } => Some(infer_private_try(inner, expected, context)),
        _ => None,
    }
}

fn enclosing_result_error(context: &PrivateSignatureInferContext<'_, '_>) -> Option<Type> {
    let enclosing_return = context.bindings.return_context.as_ref().map(|ret| {
        ret.owner
            .as_ref()
            .and_then(|owner| context.signatures_by_path?.get(owner))
            .map(|signature| std::borrow::Cow::Borrowed(&signature.return_type))
            .unwrap_or_else(|| {
                std::borrow::Cow::Owned(
                    context
                        .canonicalize_annotation_type(parse_type_or_unknown(Some(&ret.annotation))),
                )
            })
    });
    enclosing_return
        .as_deref()
        .and_then(adt::propagation_result_parts)
        .map(|(_, error)| error.clone())
}

// Result propagation retains its recovery success type independently of whether
// the enclosing return and defer context accept that propagation.
fn infer_private_try(
    inner: &Expr,
    expected: Option<&Type>,
    context: &mut PrivateSignatureInferContext<'_, '_>,
) -> PrivateExprInference {
    let expected_error = enclosing_result_error(context);
    // As in body checking, supply both the surrounding value context and the
    // enclosing error context to inline constructors, including Ok(1)?.
    let inner_expected = adt::result_type(
        expected.cloned().unwrap_or(Type::Unknown),
        expected_error.clone().unwrap_or(Type::Unknown),
    );
    let inner_outcome = context.infer_outcome(inner, Some(&inner_expected));
    // Propagation requires the operand computation to reach its Result. A
    // block can separately establish the tail's type even if its prefix did
    // not run to completion. Keep that refusal separate from payload facts:
    // a refused Err payload does not, by itself, taint an independent Ok.
    let refused_block_computation = matches!(
        inner.kind,
        ExprKind::Begin { .. } | ExprKind::BranchBody { .. }
    ) && inner_outcome.contains_divisor_refusal
        && !inner_outcome.accepted
        && !inner_outcome.has_rejected_value();
    let inner_type = inner_outcome.ty;
    context.accepted &= !context.in_defer;
    // Propagation reads only the successful payload of the resolved compiler Result.
    let success_payload = |fact: &crate::semantic_model::ResultRecovery| {
        private_payload_constraints(fact, Type::COMPILER_RESULT_IDENTITY, "Ok", 0)
    };
    match adt::propagation_result_parts(&inner_type) {
        Some((value, error)) => {
            let compatible = expected_error.as_ref().is_none_or(|expected_error| {
                crate::type_relations::is_assignable_with_registry(
                    expected_error,
                    error,
                    context.adts,
                )
            });
            let mut outcome = PrivateExprInference {
                ty: value.clone(),
                accepted: compatible,
                operator_type_evidence: Some(
                    compatible
                        && expected_error
                            .as_ref()
                            .is_none_or(|_| crate::semantic_model::type_is_ground(error))
                        && !context.in_defer
                        && inner_outcome.may_contribute,
                ),
                recovery_only: success_payload(&inner_outcome.recovery_only),
                selected_constraints: inner_outcome
                    .selected_constraints
                    .as_ref()
                    .map(success_payload),
                ..PrivateExprInference::successful(Type::Unknown)
            };
            if refused_block_computation {
                outcome.selected_constraints = None;
                outcome = outcome.with_rejected_result(true);
            }
            outcome
        }
        None if inner_type == Type::Unknown => PrivateExprInference::successful(Type::Unknown),
        None => PrivateExprInference::rejected(Type::Unknown),
    }
}

fn infer_schema_call(
    schema: &[String],
    helper: fn(&str) -> String,
    args: &[&Expr],
    is_decode: bool,
    context: &mut PrivateSignatureInferContext<'_, '_>,
) -> PrivateExprInference {
    let Some(declarations) = context.effect_declarations else {
        infer_recovery_schema_arguments(args, is_decode, context);
        return PrivateExprInference::successful(Type::Unknown);
    };
    // Resolve the declaration independently of the surrounding expected type.
    // In particular, validate returns a refined record but accepts its erased
    // record, and encode checks the schema-local visible record.
    let signature = declarations.functions.schema_helper(schema, helper);
    context.bindings.begin_inference_transaction();
    let mut accepted = signature.is_some_and(|signature| signature.params.len() == args.len());
    for (index, arg) in args.iter().enumerate() {
        let param = signature.and_then(|signature| signature.params.get(index));
        let outcome = if let Some(param) = param {
            context.infer_expected_outcome(arg, param)
        } else {
            context.infer_outcome(arg, None)
        };
        accepted &= outcome.accepted && outcome.may_contribute && !outcome.ty.contains_unknown();
    }
    if accepted {
        context.bindings.commit_inference_transaction();
        PrivateExprInference::successful(signature.unwrap().return_type.clone())
    } else {
        context.bindings.rollback_inference_transaction();
        *context.failures += 1;
        context.accepted = false;
        PrivateExprInference {
            ty: Type::Unknown,
            may_contribute: false,
            accepted: false,
            operator_type_evidence: None,
            contains_divisor_refusal: false,
            recovery_only: Default::default(),
            selected_constraints: None,
            needs_constructor_context: false,
        }
    }
}

// Ordinary private-signature inference keeps its recovery contexts without
// treating unavailable declaration results as accepted effect-call evidence.
fn infer_recovery_schema_arguments(
    args: &[&Expr],
    is_decode: bool,
    context: &mut PrivateSignatureInferContext<'_, '_>,
) {
    for (index, arg) in args.iter().enumerate() {
        let expected = if is_decode && index == 0 {
            Some(Type::named("ByteView", Vec::new()))
        } else if index == 1 {
            Some(Type::named("ByteOffset", Vec::new()))
        } else {
            None
        };
        context.infer(arg, expected.as_ref());
    }
}
