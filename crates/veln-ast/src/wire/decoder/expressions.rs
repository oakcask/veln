use super::*;

impl<'a> Reader<'a> {
    pub(super) fn expr(&mut self) -> Result<Expr, String> {
        Ok(Expr {
            node_id: self.node_id()?,
            kind: self.expr_kind()?,
            span: self.span()?,
        })
    }

    fn expr_kind(&mut self) -> Result<ExprKind, String> {
        let tag = self.u8()?;
        match tag {
            0..=7 => self.scalar_expr_kind(tag),
            8..=9 => self.invocation_expr_kind(tag),
            10..=11 => self.effect_expr_kind(tag),
            12..=13 | 24 => self.schema_expr_kind(tag),
            14..=15 => self.access_expr_kind(tag),
            16..=20 => self.aggregate_expr_kind(tag),
            21..=22 => self.operator_expr_kind(tag),
            23 => Ok(ExprKind::Begin {
                body: self.vec(Self::body_line)?,
                block_span: self.span()?,
            }),
            25 => Ok(ExprKind::BranchBody {
                body: self.vec(Self::body_line)?,
                block_span: self.span()?,
            }),
            value => Err(format!("invalid expr kind tag {value}")),
        }
    }

    fn scalar_expr_kind(&mut self, tag: u8) -> Result<ExprKind, String> {
        match tag {
            0 => Ok(ExprKind::Missing),
            1 => Ok(ExprKind::Hole {
                name: self.option(Self::string)?,
                satisfy: self.option(Self::satisfy)?,
            }),
            2 => Ok(ExprKind::NamePath {
                segments: self.vec(Self::string)?,
                segment_spans: self.vec(Self::span)?,
            }),
            3 => Ok(ExprKind::StringLiteral(self.string()?)),
            4 => Ok(ExprKind::IntLiteral(self.string()?)),
            5 => Ok(ExprKind::FloatLiteral {
                spelling: self.string()?,
                bits: self.float_literal_result()?,
            }),
            6 => Ok(ExprKind::BoolLiteral(self.bool()?)),
            7 => Ok(ExprKind::Unit),
            _ => unreachable!("non-scalar tag passed to scalar wire decoder"),
        }
    }

    fn invocation_expr_kind(&mut self, tag: u8) -> Result<ExprKind, String> {
        match tag {
            8 => Ok(ExprKind::TypeApply {
                callee: Box::new(self.expr()?),
                type_args: self.vec(Self::string)?,
                type_arg_effect_labels: self
                    .vec(|reader| reader.vec(|reader| Ok((reader.string()?, reader.span()?))))?,
                type_arg_paths: self.vec(|reader| reader.vec(Self::type_path_segments))?,
                type_arg_refinements: self.vec(|reader| reader.vec(Self::variant_refinement))?,
            }),
            9 => Ok(ExprKind::Call {
                callee: Box::new(self.expr()?),
                args: self.vec(Self::expr)?,
            }),
            _ => unreachable!("non-invocation tag passed to invocation wire decoder"),
        }
    }

    fn effect_expr_kind(&mut self, tag: u8) -> Result<ExprKind, String> {
        match tag {
            10 => Ok(ExprKind::Perform {
                effect: self.vec(Self::string)?,
                effect_span: self.span()?,
                operation: self.string()?,
                operation_span: self.span()?,
                args: self.vec(Self::expr)?,
            }),
            11 => Ok(ExprKind::Handle {
                body: Box::new(self.expr()?),
                entries: self.vec(|reader| {
                    Ok(crate::HandlerApplication {
                        handler: reader.vec(Self::string)?,
                        handler_span: reader.span()?,
                        args: reader.vec(Self::expr)?,
                    })
                })?,
            }),
            _ => unreachable!("non-effect tag passed to effect wire decoder"),
        }
    }

    fn schema_expr_kind(&mut self, tag: u8) -> Result<ExprKind, String> {
        match tag {
            12 => Ok(ExprKind::SchemaDecode {
                schema: self.vec(Self::string)?,
                input: Box::new(self.expr()?),
                base: Box::new(self.expr()?),
            }),
            13 => Ok(ExprKind::SchemaEncode {
                schema: self.vec(Self::string)?,
                value: Box::new(self.expr()?),
            }),
            24 => Ok(ExprKind::SchemaValidate {
                schema: self.vec(Self::string)?,
                schema_spans: self.vec(Self::span)?,
                value: Box::new(self.expr()?),
                base: Box::new(self.expr()?),
            }),
            _ => unreachable!("non-schema tag passed to schema wire decoder"),
        }
    }

    fn access_expr_kind(&mut self, tag: u8) -> Result<ExprKind, String> {
        match tag {
            14 => Ok(ExprKind::FieldAccess {
                base: Box::new(self.expr()?),
                field: self.string()?,
                field_span: self.span()?,
            }),
            15 => Ok(ExprKind::Try {
                expr: Box::new(self.expr()?),
                question_span: self.span()?,
            }),
            _ => unreachable!("non-access tag passed to access wire decoder"),
        }
    }

    fn aggregate_expr_kind(&mut self, tag: u8) -> Result<ExprKind, String> {
        match tag {
            16 => Ok(ExprKind::Record(self.vec(Self::record_field)?)),
            17 => Ok(ExprKind::Dict(self.vec(Self::dict_entry)?)),
            18 => Ok(ExprKind::List(self.vec(Self::expr)?)),
            19 => Ok(ExprKind::Match {
                scrutinee: Box::new(self.expr()?),
                arms: self.vec(Self::match_arm)?,
            }),
            20 => Ok(ExprKind::If {
                condition: Box::new(self.expr()?),
                then_branch: Box::new(self.expr()?),
                else_if_branches: self.vec(Self::if_branch)?,
                else_branch: self.option(|reader| reader.expr().map(Box::new))?,
            }),
            _ => unreachable!("non-aggregate tag passed to aggregate wire decoder"),
        }
    }

    fn operator_expr_kind(&mut self, tag: u8) -> Result<ExprKind, String> {
        match tag {
            21 => Ok(ExprKind::Prefix {
                op: self.prefix_op()?,
                expr: Box::new(self.expr()?),
            }),
            22 => Ok(ExprKind::Binary {
                op: self.binary_op()?,
                left: Box::new(self.expr()?),
                right: Box::new(self.expr()?),
            }),
            _ => unreachable!("non-operator tag passed to operator wire decoder"),
        }
    }

    fn satisfy(&mut self) -> Result<SatisfyClause, String> {
        Ok(SatisfyClause {
            candidate: self.option(Self::string)?,
            candidate_span: self.option(Self::span)?,
            predicate: self.string()?,
            predicate_tokens: self.vec(Self::predicate_token_span)?,
            remainder_spans: self.vec(Self::predicate_remainder)?,
            span: self.span()?,
        })
    }

    fn record_field(&mut self) -> Result<RecordField, String> {
        Ok(RecordField {
            node_id: self.node_id()?,
            name: self.string()?,
            expr: self.expr()?,
            span: self.span()?,
        })
    }

    fn dict_entry(&mut self) -> Result<DictEntry, String> {
        Ok(DictEntry {
            node_id: self.node_id()?,
            key: self.expr()?,
            value: self.expr()?,
            span: self.span()?,
        })
    }

    fn match_arm(&mut self) -> Result<MatchArm, String> {
        Ok(MatchArm {
            node_id: self.node_id()?,
            pattern: self.pattern()?,
            expr: self.expr()?,
            span: self.span()?,
        })
    }

    fn if_branch(&mut self) -> Result<IfBranch, String> {
        Ok(IfBranch {
            node_id: self.node_id()?,
            condition: self.expr()?,
            expr: self.expr()?,
            span: self.span()?,
        })
    }

    fn prefix_op(&mut self) -> Result<PrefixOp, String> {
        match self.u8()? {
            0 => Ok(PrefixOp::Not),
            1 => Ok(PrefixOp::Negate),
            2 => Ok(PrefixOp::BitwiseNot),
            value => Err(format!("invalid prefix op tag {value}")),
        }
    }

    fn binary_op(&mut self) -> Result<BinaryOp, String> {
        const OPERATORS: [BinaryOp; 20] = [
            BinaryOp::PipeGreater,
            BinaryOp::Or,
            BinaryOp::And,
            BinaryOp::BitwiseOr,
            BinaryOp::BitwiseXor,
            BinaryOp::BitwiseAnd,
            BinaryOp::Equal,
            BinaryOp::NotEqual,
            BinaryOp::Less,
            BinaryOp::LessEqual,
            BinaryOp::Greater,
            BinaryOp::GreaterEqual,
            BinaryOp::ShiftLeft,
            BinaryOp::ShiftRight,
            BinaryOp::ShiftRightLogical,
            BinaryOp::Add,
            BinaryOp::Subtract,
            BinaryOp::Multiply,
            BinaryOp::Divide,
            BinaryOp::Remainder,
        ];
        let tag = self.u8()?;
        OPERATORS
            .get(usize::from(tag))
            .copied()
            .ok_or_else(|| format!("invalid binary op tag {tag}"))
    }

    pub(super) fn pattern(&mut self) -> Result<Pattern, String> {
        Ok(Pattern {
            node_id: self.node_id()?,
            kind: self.pattern_kind()?,
            span: self.span()?,
        })
    }

    fn pattern_kind(&mut self) -> Result<PatternKind, String> {
        let tag = self.u8()?;
        match tag {
            0 => Ok(PatternKind::Wildcard),
            1 => Ok(PatternKind::Binding(self.string()?)),
            2..=6 => self.literal_pattern_kind(tag),
            7 => Ok(PatternKind::Record(self.vec(Self::pattern_field)?)),
            8 => Ok(PatternKind::Constructor {
                name: self.vec(Self::string)?,
                name_spans: self.vec(Self::span)?,
                args: self.vec(Self::pattern)?,
            }),
            value => Err(format!("invalid pattern kind tag {value}")),
        }
    }

    fn literal_pattern_kind(&mut self, tag: u8) -> Result<PatternKind, String> {
        match tag {
            2 => Ok(PatternKind::StringLiteral(self.string()?)),
            3 => Ok(PatternKind::IntLiteral(self.string()?)),
            4 => Ok(PatternKind::FloatLiteral {
                spelling: self.string()?,
                bits: self.float_literal_result()?,
            }),
            5 => Ok(PatternKind::BoolLiteral(self.bool()?)),
            6 => Ok(PatternKind::Unit),
            _ => unreachable!("non-literal tag passed to literal pattern wire decoder"),
        }
    }

    fn pattern_field(&mut self) -> Result<PatternField, String> {
        Ok(PatternField {
            node_id: self.node_id()?,
            name: self.string()?,
            pattern: self.pattern()?,
            span: self.span()?,
        })
    }
}
