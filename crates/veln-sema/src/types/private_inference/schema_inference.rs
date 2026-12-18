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
            Some(infer_private_field_access(expr, base, field, context))
        }
        ExprKind::Try { expr: inner, .. } => Some(infer_private_try(inner, expected, context)),
        _ => None,
    }
}

fn infer_private_field_access(
    expr: &Expr,
    base: &Expr,
    field: &str,
    context: &mut PrivateSignatureInferContext<'_, '_>,
) -> PrivateExprInference {
    let base_outcome = context.infer_field_base(base);
    let constraints = if base_outcome.awaiting_private_return {
        // A pending projection must not turn its missing field type
        // into refusal, or borrow it as a return seed.
        base_outcome
            .selected_constraints
            .as_ref()
            .map(|fact| fact.field(field))
    } else {
        Some(base_outcome.signature_constraint_recovery().field(field))
    };
    let base_type = base_outcome.ty;
    let (ty, missing) = private_field_projection(expr, base, field, &base_type, context);
    let mut outcome = if missing {
        PrivateExprInference::rejected(ty)
    } else {
        PrivateExprInference::successful(ty)
    };
    outcome.recovery_only = base_outcome.recovery_only.field(field);
    outcome.selection_prefix_refusal = base_outcome.selection_prefix_refusal.field(field);
    outcome.selected_constraints = if missing {
        Some(crate::semantic_model::ResultRecovery::whole(true))
    } else {
        constraints
    };
    if base_outcome.awaiting_private_return && !missing {
        outcome.accepted = false;
        outcome.awaiting_private_return = true;
        outcome.may_contribute = outcome
            .selected_constraints
            .as_ref()
            .is_some_and(|fact| !fact.has_recovery());
        outcome.selected_constraints = outcome.selected_constraints.filter(|fact| !fact.is_whole());
    }
    outcome.accepted &=
        !outcome.has_rejected_value() && !outcome.selection_prefix_refusal.has_recovery();
    outcome
}

fn private_field_projection(
    expr: &Expr,
    base: &Expr,
    field: &str,
    base_type: &Type,
    context: &mut PrivateSignatureInferContext<'_, '_>,
) -> (Type, bool) {
    let projected = base_type.record_field(field);
    let missing = projected.is_none() && base_type != &Type::Unknown;
    let projected = projected.unwrap_or(&Type::Unknown);
    let ty = context
        .bindings
        .match_refinements
        .inferred_field_refinement(expr, base, field)
        .map_or_else(
            || projected.clone(),
            |fact| private_refinement_presentation(projected, fact),
        );
    (ty, missing)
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
    let inner_type = &inner_outcome.ty;
    context.accepted &= !context.in_defer;
    match adt::propagation_result_parts(inner_type) {
        Some((value, error)) => PrivateExprInference {
            ty: value.clone(),
            contextual_type: inner_outcome.contextual_type,
            may_contribute: true,
            accepted: expected_error.as_ref().is_none_or(|expected_error| {
                crate::type_relations::is_assignable_with_registry(
                    expected_error,
                    error,
                    context.adts,
                )
            }),
            recovery_only: private_payload_constraints(&inner_outcome.recovery_only, 0),
            selected_constraints: inner_outcome
                .selected_constraints
                .as_ref()
                .map(|constraints| private_payload_constraints(constraints, 0)),
            divisor_refused: false,
            selection_prefix_refusal: private_payload_constraints(
                &inner_outcome.selection_prefix_refusal,
                0,
            ),
            awaiting_private_return: false,
            needs_constructor_context: false,
        },
        // Without a Result shape there is no payload to project. Keep the
        // unresolved shape and, independently, any refused input provenance.
        None if *inner_type == Type::Unknown => PrivateExprInference::successful(Type::Unknown)
            .with_required_input_refusal(inner_outcome.value_refusal()),
        None => PrivateExprInference::rejected(Type::Unknown)
            .with_rejected_result(inner_outcome.value_refusal()),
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
        let refused = infer_recovery_schema_arguments(args, is_decode, context);
        return PrivateExprInference::successful(Type::Unknown)
            .with_required_input_refusal(refused);
    };
    // Resolve the declaration independently of the surrounding expected type.
    // In particular, validate returns a refined record but accepts its erased
    // record, and encode checks the schema-local visible record.
    let signature = declarations.functions.schema_helper(schema, helper);
    context.bindings.begin_inference_transaction();
    let mut accepted = signature.is_some_and(|signature| signature.params.len() == args.len());
    let mut rejected_argument = ValueRefusal::None;
    for (index, arg) in args.iter().enumerate() {
        let param = signature.and_then(|signature| signature.params.get(index));
        let outcome = if let Some(param) = param {
            context.infer_expected_outcome(arg, param)
        } else {
            context.infer_outcome(arg, None)
        };
        rejected_argument |= outcome.argument_refusal();
        accepted &= outcome.is_complete_argument() && !outcome.ty.contains_unknown();
    }
    if accepted && rejected_argument == ValueRefusal::None {
        context.bindings.commit_inference_transaction();
        PrivateExprInference::successful(signature.unwrap().return_type.clone())
    } else {
        context.bindings.rollback_inference_transaction();
        *context.failures += 1;
        context.accepted = false;
        PrivateExprInference::rejected(Type::Unknown).with_rejected_result(rejected_argument)
    }
}

// Ordinary private-signature inference keeps its recovery contexts without
// treating unavailable declaration results as accepted effect-call evidence.
fn infer_recovery_schema_arguments(
    args: &[&Expr],
    is_decode: bool,
    context: &mut PrivateSignatureInferContext<'_, '_>,
) -> ValueRefusal {
    let mut rejected_argument = ValueRefusal::None;
    for (index, arg) in args.iter().enumerate() {
        let expected = if is_decode && index == 0 {
            Some(Type::named("ByteView", Vec::new()))
        } else if index == 1 {
            Some(Type::named("ByteOffset", Vec::new()))
        } else {
            None
        };
        rejected_argument |= context
            .infer_outcome(arg, expected.as_ref())
            .argument_refusal();
    }
    rejected_argument
}
