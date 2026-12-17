use veln_ast::BinaryOp;

/// Evaluate a binary operation with an executable `Int` result. Return `None`
/// for other operators, zero divisors, and shift counts outside 0 through 63.
pub fn evaluate_binary(op: BinaryOp, left: i64, right: i64) -> Option<i64> {
    let value = match op {
        BinaryOp::Add => left.wrapping_add(right),
        BinaryOp::Subtract => left.wrapping_sub(right),
        BinaryOp::Multiply => left.wrapping_mul(right),
        BinaryOp::Divide if right != 0 => left.wrapping_div(right),
        BinaryOp::Remainder if right != 0 => left.wrapping_rem(right),
        BinaryOp::BitwiseAnd => left & right,
        BinaryOp::BitwiseOr => left | right,
        BinaryOp::BitwiseXor => left ^ right,
        BinaryOp::ShiftLeft | BinaryOp::ShiftRight | BinaryOp::ShiftRightLogical => {
            return evaluate_shift(op, left, right);
        }
        _ => return None,
    };
    Some(value)
}

fn evaluate_shift(op: BinaryOp, left: i64, right: i64) -> Option<i64> {
    if !(0..64).contains(&right) {
        return None;
    }
    Some(match op {
        BinaryOp::ShiftLeft => left << right,
        BinaryOp::ShiftRight => left >> right,
        BinaryOp::ShiftRightLogical => ((left as u64) >> right) as i64,
        _ => unreachable!("only shift operators use a shift count"),
    })
}
