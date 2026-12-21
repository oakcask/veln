use super::*;

impl DivisorTypeEvidence {
    pub(super) fn record_result(&self, fields: &[veln_ast::RecordField]) -> Evidence {
        Evidence::record(
            fields
                .iter()
                .map(|field| (field.name.clone(), self.get(&field.expr))),
        )
    }

    pub(super) fn vector_result(
        &self,
        items: &[Expr],
        ty: &Type,
        refused: bool,
        adts: &AdtRegistry,
    ) -> Evidence {
        if items.is_empty() {
            return if refused {
                Evidence::Missing
            } else if ty.vec_part() == Some(&Type::Unknown) {
                Evidence::EmptyVector
            } else {
                Evidence::from_type(ty)
            };
        }
        self.collection_member_type(items.iter(), adts)
            .map_or(Evidence::Missing, |item| Evidence::Typed(Type::vec(item)))
    }

    pub(super) fn dictionary_result(
        &self,
        entries: &[veln_ast::DictEntry],
        adts: &AdtRegistry,
    ) -> Evidence {
        let keys = self.collection_member_type(entries.iter().map(|entry| &entry.key), adts);
        let values = self.collection_member_type(entries.iter().map(|entry| &entry.value), adts);
        keys.zip(values).map_or(Evidence::Missing, |(key, value)| {
            Evidence::Typed(Type::dict(key, value))
        })
    }

    fn collection_member_type<'a>(
        &self,
        members: impl IntoIterator<Item = &'a Expr>,
        adts: &AdtRegistry,
    ) -> Option<Type> {
        // The checker's ordinary collection inference discards refused members.
        // For type evidence, use every member whose type is established even
        // when its evaluation is refused. Unlike a branch, a collection needs
        // a compatible type for *each* member.
        let mut types = members.into_iter().map(|member| {
            let ty = self.expressions.get(&member.node_id)?.established_type()?;
            (crate::semantic_model::type_is_ground(&ty) || unconstrained_none(&ty)).then_some(ty)
        });
        let first = types.next()??;
        let mut joined = None::<AggregateTypeJoin>;
        for ty in types {
            let ty = ty?;
            if joined.is_none() && ty == first {
                continue;
            }
            let join = match &mut joined {
                Some(join) => join,
                slot => slot.insert(AggregateTypeJoin::new(adts, &first)?),
            };
            if !join.try_join(adts, &ty) {
                return None;
            }
        }
        let result = match joined {
            Some(joined) => joined.resolved_result_type()?,
            None => first.into_owned(),
        };
        crate::semantic_model::type_is_ground(&result).then_some(result)
    }

    pub(super) fn operator_result(
        &self,
        op: BinaryOp,
        left: &Expr,
        right: &Expr,
        adts: &AdtRegistry,
    ) -> Evidence {
        let left = self.get(left);
        let right = self.get(right);
        if matches!(op, BinaryOp::Equal | BinaryOp::NotEqual) {
            let (Some(lhs), Some(rhs)) = (left.established_type(), right.established_type()) else {
                return Evidence::Missing;
            };
            return if crate::semantic_model::types_are_ground([lhs.as_ref(), rhs.as_ref()])
                && crate::type_relations::equality_operands_compatible(&lhs, &rhs, adts)
            {
                Evidence::from_type(&Type::bool())
            } else {
                Evidence::Missing
            };
        }
        let (Some(lhs), Some(rhs)) = (left.ty(), right.ty()) else {
            // Neither a missing input nor an input conflict is a result conflict.
            return Evidence::Missing;
        };
        if lhs != rhs {
            return Evidence::Missing;
        }
        let result = match op {
            BinaryOp::And | BinaryOp::Or if *lhs == Type::bool() => Type::bool(),
            BinaryOp::Less | BinaryOp::LessEqual | BinaryOp::Greater | BinaryOp::GreaterEqual
                if *lhs == Type::int() || *lhs == Type::float() =>
            {
                Type::bool()
            }
            BinaryOp::Add | BinaryOp::Subtract | BinaryOp::Multiply | BinaryOp::Divide
                if *lhs == Type::int() || *lhs == Type::float() =>
            {
                lhs.clone()
            }
            BinaryOp::Remainder
            | BinaryOp::BitwiseOr
            | BinaryOp::BitwiseXor
            | BinaryOp::BitwiseAnd
            | BinaryOp::ShiftLeft
            | BinaryOp::ShiftRight
            | BinaryOp::ShiftRightLogical
                if *lhs == Type::int() =>
            {
                Type::int()
            }
            _ => return Evidence::Missing,
        };
        Evidence::Typed(result)
    }
}
