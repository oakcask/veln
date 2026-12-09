use super::*;
use crate::types::schema_types::{
    schema_decode_step_function_name, schema_encode_function_name,
    schema_runtime_validation_function_name,
};

pub(super) fn infer_private_schema_type(
    expr: &Expr,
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
            let base_type = context.infer(base, None);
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
            Some(if missing {
                PrivateExprInference::rejected(ty)
            } else {
                PrivateExprInference::successful(ty)
            })
        }
        ExprKind::Try { expr: inner, .. } => {
            let inner_type = context.infer(inner, None);
            // Keep the recovered Result value type, but never use propagation
            // from a deferred computation as argument-admission evidence.
            context.accepted &= !context.in_defer;
            Some(match adt::result_parts(&inner_type) {
                Some((value, _)) => PrivateExprInference::successful(value.clone()),
                None if inner_type == Type::Unknown => {
                    PrivateExprInference::successful(Type::Unknown)
                }
                None => PrivateExprInference::rejected(Type::Unknown),
            })
        }
        _ => None,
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
