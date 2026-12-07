use super::*;

impl<'a, 'program> FunctionBytecodeEmitter<'a, 'program> {
    pub(super) fn emit_schema_refinement_validate_call(
        &mut self,
        code: &mut MethodCode,
        name: &str,
        args: &[IrExpr],
    ) {
        let schema = self
            .program
            .program
            .schema_refinement_validators
            .iter()
            .find(|schema| schema.schema_name == name)
            .unwrap_or_else(|| panic!("missing schema refinement validation spec `{name}`"));
        let validation_schema = self
            .program
            .program
            .schema_decoders
            .iter()
            .find(|candidate| candidate.schema_name == name)
            .unwrap_or_else(|| panic!("missing schema predicate validation spec `{name}`"));
        let [value, base_offset] = args else {
            panic!("schema refinement validation should receive a value and offset");
        };
        self.emit_expr(code, value);
        self.emit_expr(code, base_offset);
        code.ldc_string(&schema.declaration_name);
        self.emit_schema_refinement_plan(code, &schema.plan);
        self.emit_schema_validation_metadata(code, validation_schema);
        code.invokestatic(
            &self.program.options.runtime_class,
            "validateSchemaRefinementAndPredicates",
            &object_method_descriptor(5),
        );
    }

    fn emit_schema_refinement_plan(
        &mut self,
        code: &mut MethodCode,
        plan: &veln_ir::IrSchemaRefinementPlan,
    ) {
        self.emit_object_array(code, 2, |this, code, part| match part {
            0 => this.emit_schema_refinement_node_id(code, plan.root),
            1 => {
                this.emit_object_array(code, plan.nodes.len(), |this, code, index| {
                    this.emit_schema_refinement_node(code, &plan.nodes[index]);
                });
                code.invokestatic(
                    &this.program.options.runtime_class,
                    "list",
                    "([Ljava/lang/Object;)Ljava/util/List;",
                );
            }
            _ => unreachable!("schema refinement graph part"),
        });
        code.invokestatic(
            &self.program.options.runtime_class,
            "list",
            "([Ljava/lang/Object;)Ljava/util/List;",
        );
    }

    fn emit_schema_refinement_node(
        &mut self,
        code: &mut MethodCode,
        node: &veln_ir::IrSchemaRefinementPlanNode,
    ) {
        use veln_ir::IrSchemaRefinementPlanNode;

        match node {
            IrSchemaRefinementPlanNode::Variant(refinement) => {
                self.emit_schema_variant_refinement_plan(code, refinement)
            }
            IrSchemaRefinementPlanNode::Adt {
                expected_variants,
                variants,
            } => self.emit_schema_adt_refinement_plan(code, expected_variants, variants),
            IrSchemaRefinementPlanNode::Record(fields) => {
                self.emit_schema_record_refinement_plan(code, fields)
            }
            IrSchemaRefinementPlanNode::Option(payload) => {
                self.emit_single_payload_schema_refinement_plan(code, "option", *payload)
            }
            IrSchemaRefinementPlanNode::Result { ok, err } => {
                self.emit_schema_result_refinement_plan(code, *ok, *err)
            }
            IrSchemaRefinementPlanNode::List(payload) => {
                self.emit_single_payload_schema_refinement_plan(code, "list", *payload)
            }
            IrSchemaRefinementPlanNode::Vec(payload) => {
                self.emit_single_payload_schema_refinement_plan(code, "vec", *payload)
            }
            IrSchemaRefinementPlanNode::Dict(payload) => {
                self.emit_single_payload_schema_refinement_plan(code, "dict", *payload)
            }
        }
        code.invokestatic(
            &self.program.options.runtime_class,
            "list",
            "([Ljava/lang/Object;)Ljava/util/List;",
        );
    }

    fn emit_schema_variant_refinement_plan(
        &mut self,
        code: &mut MethodCode,
        refinement: &veln_ir::IrSchemaVariantRefinement,
    ) {
        self.emit_object_array(code, 2, |this, code, part| match part {
            0 => code.ldc_string("variant"),
            1 => {
                this.emit_object_array(
                    code,
                    refinement.expected_variants.len(),
                    |_, code, index| code.ldc_string(&refinement.expected_variants[index]),
                );
                code.invokestatic(
                    &this.program.options.runtime_class,
                    "list",
                    "([Ljava/lang/Object;)Ljava/util/List;",
                );
            }
            _ => unreachable!("variant refinement plan part"),
        });
    }

    fn emit_schema_adt_refinement_plan(
        &mut self,
        code: &mut MethodCode,
        expected_variants: &[String],
        variants: &[veln_ir::IrSchemaRefinementVariant],
    ) {
        self.emit_object_array(code, 3, |this, code, part| match part {
            0 => code.ldc_string("adt"),
            1 => {
                this.emit_object_array(code, expected_variants.len(), |_, code, index| {
                    code.ldc_string(&expected_variants[index]);
                });
                code.invokestatic(
                    &this.program.options.runtime_class,
                    "list",
                    "([Ljava/lang/Object;)Ljava/util/List;",
                );
            }
            2 => {
                this.emit_object_array(code, variants.len(), |this, code, index| {
                    let variant = &variants[index];
                    this.emit_object_array(
                        code,
                        2,
                        |this, code, variant_part| match variant_part {
                            0 => code.ldc_string(&variant.name),
                            1 => {
                                this.emit_object_array(
                                    code,
                                    variant.payloads.len(),
                                    |this, code, payload_index| {
                                        let payload = &variant.payloads[payload_index];
                                        this.emit_object_array(
                                            code,
                                            3,
                                            |this, code, payload_part| match payload_part {
                                                0 => {
                                                    code.push_i32(payload.index as i32);
                                                    code.invokestatic(
                                                        "java/lang/Integer",
                                                        "valueOf",
                                                        "(I)Ljava/lang/Integer;",
                                                    );
                                                }
                                                1 => code.ldc_string(&payload.path_segment),
                                                2 => this.emit_schema_refinement_node_id(
                                                    code,
                                                    payload.plan,
                                                ),
                                                _ => unreachable!("ADT payload plan part"),
                                            },
                                        );
                                        code.invokestatic(
                                            &this.program.options.runtime_class,
                                            "list",
                                            "([Ljava/lang/Object;)Ljava/util/List;",
                                        );
                                    },
                                );
                                code.invokestatic(
                                    &this.program.options.runtime_class,
                                    "list",
                                    "([Ljava/lang/Object;)Ljava/util/List;",
                                );
                            }
                            _ => unreachable!("ADT variant plan part"),
                        },
                    );
                    code.invokestatic(
                        &this.program.options.runtime_class,
                        "list",
                        "([Ljava/lang/Object;)Ljava/util/List;",
                    );
                });
                code.invokestatic(
                    &this.program.options.runtime_class,
                    "list",
                    "([Ljava/lang/Object;)Ljava/util/List;",
                );
            }
            _ => unreachable!("ADT refinement plan part"),
        });
    }

    fn emit_schema_record_refinement_plan(
        &mut self,
        code: &mut MethodCode,
        fields: &[veln_ir::IrSchemaRefinementField],
    ) {
        self.emit_object_array(code, 2, |this, code, part| match part {
            0 => code.ldc_string("record"),
            1 => {
                this.emit_object_array(code, fields.len(), |this, code, index| {
                    this.emit_object_array(code, 2, |this, code, field_part| match field_part {
                        0 => code.ldc_string(&fields[index].name),
                        1 => this.emit_schema_refinement_node_id(code, fields[index].plan),
                        _ => unreachable!("record refinement field part"),
                    });
                    code.invokestatic(
                        &this.program.options.runtime_class,
                        "list",
                        "([Ljava/lang/Object;)Ljava/util/List;",
                    );
                });
                code.invokestatic(
                    &this.program.options.runtime_class,
                    "list",
                    "([Ljava/lang/Object;)Ljava/util/List;",
                );
            }
            _ => unreachable!("record refinement plan part"),
        });
    }

    fn emit_single_payload_schema_refinement_plan(
        &mut self,
        code: &mut MethodCode,
        kind: &str,
        payload: usize,
    ) {
        self.emit_object_array(code, 2, |this, code, part| match part {
            0 => code.ldc_string(kind),
            1 => this.emit_schema_refinement_node_id(code, payload),
            _ => unreachable!("single payload refinement plan part"),
        });
    }

    fn emit_schema_result_refinement_plan(
        &mut self,
        code: &mut MethodCode,
        ok: Option<usize>,
        err: Option<usize>,
    ) {
        self.emit_object_array(code, 3, |this, code, part| match part {
            0 => code.ldc_string("result"),
            1 => this.emit_optional_schema_refinement_plan(code, ok),
            2 => this.emit_optional_schema_refinement_plan(code, err),
            _ => unreachable!("result refinement plan part"),
        });
    }

    fn emit_optional_schema_refinement_plan(&mut self, code: &mut MethodCode, plan: Option<usize>) {
        if let Some(plan) = plan {
            self.emit_schema_refinement_node_id(code, plan);
        } else {
            self.emit_object_array(code, 0, |_, _, _| {});
            code.invokestatic(
                &self.program.options.runtime_class,
                "list",
                "([Ljava/lang/Object;)Ljava/util/List;",
            );
        }
    }

    fn emit_schema_refinement_node_id(&mut self, code: &mut MethodCode, node: usize) {
        code.push_i32(node as i32);
        code.invokestatic("java/lang/Integer", "valueOf", "(I)Ljava/lang/Integer;");
    }

    fn emit_schema_field_list(
        &mut self,
        code: &mut MethodCode,
        schema: &IrSchemaDecodeSpec,
        emit_field: impl FnMut(&mut Self, &mut MethodCode, usize),
    ) {
        self.emit_object_array(code, schema.fields.len(), emit_field);
        code.invokestatic(
            &self.program.options.runtime_class,
            "list",
            "([Ljava/lang/Object;)Ljava/util/List;",
        );
    }

    pub(super) fn emit_schema_validate_call(
        &mut self,
        code: &mut MethodCode,
        name: &str,
        args: &[IrExpr],
    ) {
        let schema = self
            .program
            .program
            .schema_decoders
            .iter()
            .find(|schema| schema.schema_name == name)
            .unwrap_or_else(|| panic!("missing schema validation spec `{name}`"));
        let [value] = args else {
            panic!("schema validation call should receive one record argument");
        };
        self.emit_expr(code, value);
        code.ldc_string(&schema.schema_name);
        self.emit_schema_field_names(code, schema);
        self.emit_schema_field_predicates(code, schema);
        self.emit_schema_validation(code, schema);
        code.invokestatic(
            &self.program.options.runtime_class,
            "validateDeclaredSchemaValue",
            &object_method_descriptor(5),
        );
    }

    pub(super) fn emit_schema_field_names(
        &mut self,
        code: &mut MethodCode,
        schema: &IrSchemaDecodeSpec,
    ) {
        self.emit_object_array(code, schema.fields.len(), |_, code, index| {
            code.ldc_string(&schema.fields[index].name);
        });
        code.invokestatic(
            &self.program.options.runtime_class,
            "list",
            "([Ljava/lang/Object;)Ljava/util/List;",
        );
    }

    pub(super) fn emit_schema_field_widths(
        &mut self,
        code: &mut MethodCode,
        schema: &IrSchemaDecodeSpec,
    ) {
        self.emit_object_array(code, schema.fields.len(), |_, code, index| {
            code.ldc_long(schema.fields[index].width as i64);
            code.invokestatic("java/lang/Long", "valueOf", "(J)Ljava/lang/Long;");
        });
        code.invokestatic(
            &self.program.options.runtime_class,
            "list",
            "([Ljava/lang/Object;)Ljava/util/List;",
        );
    }

    pub(super) fn emit_schema_field_max_values(
        &mut self,
        code: &mut MethodCode,
        schema: &IrSchemaDecodeSpec,
    ) {
        self.emit_object_array(code, schema.fields.len(), |_, code, index| {
            code.ldc_long(schema.fields[index].max_value);
            code.invokestatic("java/lang/Long", "valueOf", "(J)Ljava/lang/Long;");
        });
        code.invokestatic(
            &self.program.options.runtime_class,
            "list",
            "([Ljava/lang/Object;)Ljava/util/List;",
        );
    }

    pub(super) fn emit_schema_field_little_endian_values(
        &mut self,
        code: &mut MethodCode,
        schema: &IrSchemaDecodeSpec,
    ) {
        self.emit_schema_field_list(code, schema, |_, code, index| {
            if schema.fields[index].little_endian {
                code.getstatic("java/lang/Boolean", "TRUE", "Ljava/lang/Boolean;");
            } else {
                code.getstatic("java/lang/Boolean", "FALSE", "Ljava/lang/Boolean;");
            }
        });
    }

    pub(super) fn emit_schema_repeat_count_fields(
        &mut self,
        code: &mut MethodCode,
        schema: &IrSchemaDecodeSpec,
    ) {
        self.emit_schema_repeat_string_values(code, schema, |repeat| {
            Some(repeat.count_field.as_str())
        });
    }

    pub(super) fn emit_schema_repeat_widths(
        &mut self,
        code: &mut MethodCode,
        schema: &IrSchemaDecodeSpec,
    ) {
        self.emit_schema_repeat_long_values(code, schema, 0, |repeat| Some(repeat.width as i64));
    }

    pub(super) fn emit_schema_repeat_max_values(
        &mut self,
        code: &mut MethodCode,
        schema: &IrSchemaDecodeSpec,
    ) {
        self.emit_schema_repeat_long_values(code, schema, 0, |repeat| Some(repeat.max_value));
    }

    pub(super) fn emit_schema_repeat_little_endian_values(
        &mut self,
        code: &mut MethodCode,
        schema: &IrSchemaDecodeSpec,
    ) {
        self.emit_schema_field_list(code, schema, |_, code, index| {
            if schema.fields[index]
                .repeat
                .as_ref()
                .is_some_and(|repeat| repeat.little_endian)
            {
                code.getstatic("java/lang/Boolean", "TRUE", "Ljava/lang/Boolean;");
            } else {
                code.getstatic("java/lang/Boolean", "FALSE", "Ljava/lang/Boolean;");
            }
        });
    }

    pub(super) fn emit_schema_repeat_reserved_values(
        &mut self,
        code: &mut MethodCode,
        schema: &IrSchemaDecodeSpec,
    ) {
        self.emit_schema_repeat_long_values(code, schema, -1, |repeat| {
            repeat
                .reserved_bits
                .as_ref()
                .map(|reserved| reserved.expected_value)
        });
    }

    fn emit_schema_repeat_long_values(
        &mut self,
        code: &mut MethodCode,
        schema: &IrSchemaDecodeSpec,
        default: i64,
        value: impl Fn(&veln_ir::IrSchemaRepeat) -> Option<i64>,
    ) {
        self.emit_object_array(code, schema.fields.len(), |_, code, index| {
            let value = schema.fields[index]
                .repeat
                .as_ref()
                .and_then(&value)
                .unwrap_or(default);
            code.ldc_long(value);
            code.invokestatic("java/lang/Long", "valueOf", "(J)Ljava/lang/Long;");
        });
        code.invokestatic(
            &self.program.options.runtime_class,
            "list",
            "([Ljava/lang/Object;)Ljava/util/List;",
        );
    }

    pub(super) fn emit_schema_repeat_byte_view_length_fields(
        &mut self,
        code: &mut MethodCode,
        schema: &IrSchemaDecodeSpec,
    ) {
        self.emit_schema_repeat_string_values(code, schema, |repeat| {
            repeat.byte_view_length_field.as_deref()
        });
    }

    fn emit_schema_repeat_string_values(
        &mut self,
        code: &mut MethodCode,
        schema: &IrSchemaDecodeSpec,
        value: impl for<'repeat> Fn(&'repeat veln_ir::IrSchemaRepeat) -> Option<&'repeat str>,
    ) {
        self.emit_schema_field_list(code, schema, |_, code, index| {
            code.ldc_string(
                schema.fields[index]
                    .repeat
                    .as_ref()
                    .and_then(&value)
                    .unwrap_or(""),
            );
        });
    }

    pub(super) fn emit_schema_repeat_schema_specs(
        &mut self,
        code: &mut MethodCode,
        schema: &IrSchemaDecodeSpec,
    ) {
        self.emit_object_array(code, schema.fields.len(), |this, code, index| {
            if let Some(payload_schema) = schema.fields[index]
                .repeat
                .as_ref()
                .and_then(|repeat| repeat.payload_schema.as_ref())
                .or(schema.fields[index].payload_schema.as_ref())
            {
                this.emit_schema_metadata(code, payload_schema);
            } else {
                code.ldc_string("");
            }
        });
        code.invokestatic(
            &self.program.options.runtime_class,
            "list",
            "([Ljava/lang/Object;)Ljava/util/List;",
        );
    }

    pub(super) fn emit_schema_reserved_bit_widths(
        &mut self,
        code: &mut MethodCode,
        schema: &IrSchemaDecodeSpec,
    ) {
        self.emit_object_array(code, schema.fields.len(), |_, code, index| {
            let bit_width = schema.fields[index]
                .reserved_bits
                .as_ref()
                .map(|reserved| reserved.bit_width as i64)
                .unwrap_or(0);
            code.ldc_long(bit_width);
            code.invokestatic("java/lang/Long", "valueOf", "(J)Ljava/lang/Long;");
        });
        code.invokestatic(
            &self.program.options.runtime_class,
            "list",
            "([Ljava/lang/Object;)Ljava/util/List;",
        );
    }

    pub(super) fn emit_schema_reserved_values(
        &mut self,
        code: &mut MethodCode,
        schema: &IrSchemaDecodeSpec,
    ) {
        self.emit_object_array(code, schema.fields.len(), |_, code, index| {
            let expected_value = schema.fields[index]
                .reserved_bits
                .as_ref()
                .map(|reserved| reserved.expected_value)
                .unwrap_or(0);
            code.ldc_long(expected_value);
            code.invokestatic("java/lang/Long", "valueOf", "(J)Ljava/lang/Long;");
        });
        code.invokestatic(
            &self.program.options.runtime_class,
            "list",
            "([Ljava/lang/Object;)Ljava/util/List;",
        );
    }

    pub(super) fn emit_schema_field_predicates(
        &mut self,
        code: &mut MethodCode,
        schema: &IrSchemaDecodeSpec,
    ) {
        self.emit_object_array(code, schema.fields.len(), |_, code, index| {
            code.ldc_string(schema.fields[index].predicate.as_deref().unwrap_or(""));
        });
        code.invokestatic(
            &self.program.options.runtime_class,
            "list",
            "([Ljava/lang/Object;)Ljava/util/List;",
        );
    }

    pub(super) fn emit_schema_byte_view_multiples(
        &mut self,
        code: &mut MethodCode,
        schema: &IrSchemaDecodeSpec,
    ) {
        self.emit_object_array(code, schema.fields.len(), |_, code, index| {
            code.ldc_string(
                schema.fields[index]
                    .length_multiple
                    .as_deref()
                    .unwrap_or(""),
            );
        });
        code.invokestatic(
            &self.program.options.runtime_class,
            "list",
            "([Ljava/lang/Object;)Ljava/util/List;",
        );
    }

    pub(super) fn emit_schema_validation(
        &mut self,
        code: &mut MethodCode,
        schema: &IrSchemaDecodeSpec,
    ) {
        code.ldc_string(schema.validation.as_deref().unwrap_or(""));
    }

    pub(super) fn emit_schema_dispatch_tag_fields(
        &mut self,
        code: &mut MethodCode,
        schema: &IrSchemaDecodeSpec,
    ) {
        self.emit_object_array(code, schema.fields.len(), |_, code, index| {
            code.ldc_string(
                schema.fields[index]
                    .dispatch
                    .as_ref()
                    .map(|dispatch| dispatch.tag_field.as_str())
                    .unwrap_or(""),
            );
        });
        code.invokestatic(
            &self.program.options.runtime_class,
            "list",
            "([Ljava/lang/Object;)Ljava/util/List;",
        );
    }

    pub(super) fn emit_schema_dispatch_case_tags(
        &mut self,
        code: &mut MethodCode,
        schema: &IrSchemaDecodeSpec,
    ) {
        self.emit_schema_dispatch_case_values(code, schema, |_, code, case| {
            code.ldc_long(case.tag);
            code.invokestatic("java/lang/Long", "valueOf", "(J)Ljava/lang/Long;");
        });
    }

    pub(super) fn emit_schema_dispatch_length_fields(
        &mut self,
        code: &mut MethodCode,
        schema: &IrSchemaDecodeSpec,
    ) {
        self.emit_object_array(code, schema.fields.len(), |_, code, index| {
            let length_field = schema.fields[index]
                .dispatch
                .as_ref()
                .and_then(|dispatch| {
                    dispatch.length_field.as_ref().map(|length_field| {
                        if dispatch.preserves_unknown {
                            length_field.clone()
                        } else {
                            format!("closed:{length_field}")
                        }
                    })
                })
                .or_else(|| schema.fields[index].length_field.clone())
                .unwrap_or_default();
            code.ldc_string(&length_field);
        });
        code.invokestatic(
            &self.program.options.runtime_class,
            "list",
            "([Ljava/lang/Object;)Ljava/util/List;",
        );
    }

    pub(super) fn emit_schema_dispatch_case_widths(
        &mut self,
        code: &mut MethodCode,
        schema: &IrSchemaDecodeSpec,
    ) {
        self.emit_schema_dispatch_case_values(code, schema, |_, code, case| {
            code.ldc_long(case.width as i64);
            code.invokestatic("java/lang/Long", "valueOf", "(J)Ljava/lang/Long;");
        });
    }

    pub(super) fn emit_schema_dispatch_case_little_endian_values(
        &mut self,
        code: &mut MethodCode,
        schema: &IrSchemaDecodeSpec,
    ) {
        self.emit_schema_dispatch_case_values(code, schema, |_, code, case| {
            if case.little_endian {
                code.getstatic("java/lang/Boolean", "TRUE", "Ljava/lang/Boolean;");
            } else {
                code.getstatic("java/lang/Boolean", "FALSE", "Ljava/lang/Boolean;");
            }
        });
    }

    pub(super) fn emit_schema_dispatch_case_schema_specs(
        &mut self,
        code: &mut MethodCode,
        schema: &IrSchemaDecodeSpec,
    ) {
        self.emit_schema_dispatch_case_values(code, schema, |this, code, case| {
            if let Some(payload_schema) = case.payload_schema.as_ref() {
                this.emit_schema_metadata(code, payload_schema);
            } else if let Some(reserved_bits) = case.reserved_bits.as_ref() {
                code.ldc_string(&format!("reserved:{}", reserved_bits.expected_value));
            } else if let Some(payload_schema_name) = case.payload_schema_name.as_ref() {
                code.ldc_string(payload_schema_name);
            } else {
                code.ldc_string("");
            }
        });
    }

    fn emit_schema_dispatch_case_values(
        &mut self,
        code: &mut MethodCode,
        schema: &IrSchemaDecodeSpec,
        mut emit_case: impl FnMut(&mut Self, &mut MethodCode, &IrSchemaDecodeDispatchCase),
    ) {
        self.emit_object_array(code, schema.fields.len(), |this, code, index| {
            let cases = schema.fields[index]
                .dispatch
                .as_ref()
                .map(|dispatch| dispatch.cases.as_slice())
                .unwrap_or(&[]);
            this.emit_object_array(code, cases.len(), |this, code, case_index| {
                emit_case(this, code, &cases[case_index]);
            });
            code.invokestatic(
                &this.program.options.runtime_class,
                "list",
                "([Ljava/lang/Object;)Ljava/util/List;",
            );
        });
        code.invokestatic(
            &self.program.options.runtime_class,
            "list",
            "([Ljava/lang/Object;)Ljava/util/List;",
        );
    }

    // Runtime ABI order, shared by flat codec arguments and nested schema lists.
    // Encoding omits only the schema-level validation slot.
    pub(super) const SCHEMA_VALIDATION_INDEX: usize = 16;
    pub(super) const SCHEMA_METADATA_PARTS: [fn(&mut Self, &mut MethodCode, &IrSchemaDecodeSpec);
        23] = [
        Self::emit_schema_name,
        Self::emit_schema_field_names,
        Self::emit_schema_field_widths,
        Self::emit_schema_field_max_values,
        Self::emit_schema_field_little_endian_values,
        Self::emit_schema_repeat_count_fields,
        Self::emit_schema_repeat_widths,
        Self::emit_schema_repeat_max_values,
        Self::emit_schema_repeat_little_endian_values,
        Self::emit_schema_repeat_reserved_values,
        Self::emit_schema_repeat_byte_view_length_fields,
        Self::emit_schema_repeat_schema_specs,
        Self::emit_schema_reserved_bit_widths,
        Self::emit_schema_reserved_values,
        Self::emit_schema_field_predicates,
        Self::emit_schema_byte_view_multiples,
        Self::emit_schema_validation,
        Self::emit_schema_dispatch_tag_fields,
        Self::emit_schema_dispatch_length_fields,
        Self::emit_schema_dispatch_case_tags,
        Self::emit_schema_dispatch_case_widths,
        Self::emit_schema_dispatch_case_little_endian_values,
        Self::emit_schema_dispatch_case_schema_specs,
    ];

    fn emit_schema_name(&mut self, code: &mut MethodCode, schema: &IrSchemaDecodeSpec) {
        code.ldc_string(&schema.schema_name);
    }

    pub(super) fn emit_schema_metadata(
        &mut self,
        code: &mut MethodCode,
        schema: &IrSchemaDecodeSpec,
    ) {
        self.emit_object_array(
            code,
            Self::SCHEMA_METADATA_PARTS.len(),
            |this, code, index| {
                Self::SCHEMA_METADATA_PARTS[index](this, code, schema);
            },
        );
        code.invokestatic(
            &self.program.options.runtime_class,
            "list",
            "([Ljava/lang/Object;)Ljava/util/List;",
        );
    }

    pub(super) fn emit_schema_validation_metadata(
        &mut self,
        code: &mut MethodCode,
        schema: &IrSchemaDecodeSpec,
    ) {
        self.emit_object_array(code, 5, |this, code, index| match index {
            0 => code.ldc_string(&schema.schema_name),
            1 => this.emit_schema_field_names(code, schema),
            2 => this.emit_schema_field_predicates(code, schema),
            3 => this.emit_schema_validation(code, schema),
            4 => {
                this.emit_object_array(code, schema.fields.len(), |this, code, field_index| {
                    if let Some(payload_schema) = schema.fields[field_index].payload_schema.as_ref()
                    {
                        this.emit_schema_validation_metadata(code, payload_schema);
                    } else {
                        code.ldc_string("");
                    }
                });
                code.invokestatic(
                    &this.program.options.runtime_class,
                    "list",
                    "([Ljava/lang/Object;)Ljava/util/List;",
                );
            }
            _ => unreachable!(),
        });
        code.invokestatic(
            &self.program.options.runtime_class,
            "list",
            "([Ljava/lang/Object;)Ljava/util/List;",
        );
    }
}
