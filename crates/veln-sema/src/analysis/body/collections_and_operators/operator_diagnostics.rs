use super::super::remainder_diagnostics::zero_divisor_diagnostic;
use super::*;
use crate::operator_rules::{invalid_literal_shift_count, shift_operator_text};

impl<'a> FunctionChecker<'a> {
    pub(super) fn report_incompatible_equality_operand(
        &mut self,
        operand: &Expr,
        actual: &Type,
        peer: &Expr,
        peer_type: &Type,
    ) {
        let mut diagnostic = Diagnostic::new(
            "type.mismatch",
            Severity::Error,
            DiagnosticKind::Type,
            format!(
                "incompatible equality operand of type `{}`",
                actual.render()
            ),
            Some(operand.span.clone()),
            equality_operand_details(operand),
        );
        diagnostic.related.push(JsonValue::object([
            ("kind", JsonValue::string("other_operand")),
            (
                "message",
                JsonValue::string(format!("Other operand has type `{}`.", peer_type.render())),
            ),
            ("span", span_json(&peer.span)),
        ]));
        self.diagnostics.push(diagnostic);
    }

    pub(super) fn report_equality_function_operand(&mut self, operand: &Expr) {
        self.diagnostics.push(Diagnostic::new(
            "type.equality_function_operand",
            Severity::Error,
            DiagnosticKind::Type,
            "function value is not an equality operand",
            Some(operand.span.clone()),
            equality_operand_details(operand),
        ));
    }

    pub(super) fn check_constant_divisor(
        &mut self,
        node_id: NodeId,
        op: BinaryOp,
        left: &Expr,
        right: &Expr,
    ) {
        if self.is_module_value_initializer
            || !self.divisor_admission.constants.is_zero_divisor(op, right)
        {
            return;
        }
        self.divisor_admission.rejected_results.insert(node_id);
        self.report_zero_divisor(op, left, right);
    }

    pub(super) fn report_initializer_literal_zero_remainder(
        &mut self,
        op: BinaryOp,
        left: &Expr,
        right: &Expr,
    ) {
        if self.is_module_value_initializer
            && crate::operator_rules::is_literal_zero_remainder(op, right)
        {
            self.report_zero_divisor(op, left, right);
        }
    }

    fn report_zero_divisor(&mut self, op: BinaryOp, left: &Expr, right: &Expr) {
        let mut operation_span = left.span.clone();
        operation_span.end = right.span.end;
        self.diagnostics.push(zero_divisor_diagnostic(
            op,
            right.span.clone(),
            &operation_span,
        ));
    }

    pub(super) fn report_invalid_literal_shift_count(&mut self, op: BinaryOp, right: &Expr) {
        let Some(count) = invalid_literal_shift_count(op, right) else {
            return;
        };
        let operator = shift_operator_text(op).expect("shift operator should have text");
        self.diagnostics.push(Diagnostic::new(
            "type.invalid_shift_count",
            Severity::Error,
            DiagnosticKind::Type,
            format!("shift count {count} is outside the permitted range 0 through 63"),
            Some(right.span.clone()),
            JsonValue::object([
                ("operator", JsonValue::string(operator)),
                ("actual_count", JsonValue::Number(count)),
                ("minimum_count", JsonValue::Number(0)),
                ("maximum_count", JsonValue::Number(63)),
            ]),
        ));
    }
}

fn equality_operand_details(operand: &Expr) -> JsonValue {
    JsonValue::object([
        ("constraint", JsonValue::string("operator_operand")),
        (
            "node_id",
            JsonValue::string(operand.node_id.display("expr")),
        ),
    ])
}
