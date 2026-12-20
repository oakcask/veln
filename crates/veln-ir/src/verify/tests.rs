use super::*;
use veln_ast::{Visibility, lower_surface_ast};
use veln_source::SourceFile;

fn unit() -> IrExpr {
    let source = SourceFile::new("verify.veln", "fn main() -> ()\n  ()\nend\n");
    let module = lower_surface_ast(&veln_syntax::parse(&source).tree);
    IrExpr {
        node_id: module.functions[0].node_id,
        ty: CoreType::unit(),
        kind: IrExprKind::Unit,
        span: source.span(veln_source::TextRange::new(0, 0)),
    }
}
fn expr(kind: IrExprKind) -> IrExpr {
    IrExpr { kind, ..unit() }
}
fn statement(kind: IrStmtKind) -> IrStmt {
    IrStmt {
        node_id: unit().node_id,
        kind,
    }
}
fn program(value: IrExpr) -> TypedProgram {
    TypedProgram {
        functions: vec![IrFunction {
            node_id: value.node_id,
            name: "main".into(),
            visibility: Visibility::Public,
            params: vec![],
            return_binding: None,
            return_type: CoreType::unit(),
            effects: vec![],
            callsite: false,
            contracts: vec![],
            body: IrCleanupRegion::new(vec![statement(IrStmtKind::Return { value })]),
        }],
        module_values: vec![],
        schema_decoders: vec![],
        schema_refinement_validators: vec![],
    }
}
fn kinds(program: &TypedProgram) -> Vec<IrViolationKind> {
    verify(program)
        .unwrap_err()
        .into_iter()
        .map(|error| error.kind)
        .collect()
}
fn local(name: &str) -> IrExpr {
    expr(IrExprKind::Local(name.into()))
}
fn call(name: &str, args: Vec<IrExpr>) -> IrExpr {
    expr(IrExprKind::Call {
        target: IrCallTarget::Function(name.into()),
        args,
    })
}
fn identity() -> CoreModuleValueIdentity {
    CoreModuleValueIdentity {
        package: None,
        module: Some("config".into()),
        name: "answer".into(),
    }
}

#[test]
fn unknown_is_rejected_at_nested_types_but_erasure_and_rigid_names_are_legal() {
    for leaf in [
        CoreType::Unknown,
        CoreType::Erased,
        CoreType::named("T", vec![]),
    ] {
        let ty = CoreType::Function {
            params: vec![],
            variadic: Some(Box::new(leaf.clone())),
            return_type: Box::new(CoreType::vec(leaf.clone())),
            effects: vec!["e".into()],
        };
        let mut p = program(IrExpr {
            ty: ty.clone(),
            ..unit()
        });
        p.functions[0].params.push(IrParam {
            node_id: unit().node_id,
            name: "f".into(),
            ty: ty.clone(),
        });
        p.functions[0].return_type = ty;
        if leaf == CoreType::Unknown {
            assert!(
                kinds(&p)
                    .iter()
                    .all(|kind| *kind == IrViolationKind::UnknownType)
            );
        } else {
            verify(&p).unwrap();
        }
    }
}
#[test]
fn all_retained_statement_capture_and_module_value_types_are_checked() {
    let mut p = program(unit());
    p.functions[0].body.statements.insert(
        0,
        statement(IrStmtKind::Let {
            name: "x".into(),
            ty: CoreType::Unknown,
            value: unit(),
        }),
    );
    p.functions[0]
        .body
        .statements
        .push(statement(IrStmtKind::Defer(IrDeferredBlock {
            captures: vec![IrDeferredCapture {
                name: "x".into(),
                ty: CoreType::Unknown,
            }],
            body: vec![],
        })));
    p.module_values.push(IrModuleValueDecl {
        node_id: unit().node_id,
        identity: identity(),
        annotation: "()".into(),
        ty: CoreType::Unknown,
        visibility: Visibility::Private,
        initializer: unit(),
        span: unit().span,
    });
    assert_eq!(kinds(&p), vec![IrViolationKind::UnknownType; 3]);
}
#[test]
fn duplicate_declarations_are_rejected_not_shared_ids_or_parameter_shadowing() {
    let mut p = program(unit());
    p.functions[0].params = vec![
        IrParam {
            node_id: unit().node_id,
            name: "x".into(),
            ty: CoreType::unit()
        };
        2
    ];
    verify(&p).unwrap(); // Flattened handler context/operation parameters may shadow.
    p.functions[0].params.pop();
    p.functions.push(p.functions[0].clone());
    assert_eq!(
        kinds(&p),
        vec![IrViolationKind::DuplicateFunction("main".into())]
    );
    p.functions[1].name = "other".into();
    verify(&p).unwrap(); // IDs from independent sources/synthetic expressions can coincide.
    for _ in 0..2 {
        p.module_values.push(IrModuleValueDecl {
            node_id: unit().node_id,
            identity: identity(),
            annotation: "()".into(),
            ty: CoreType::unit(),
            visibility: Visibility::Private,
            initializer: unit(),
            span: unit().span,
        });
    }
    assert_eq!(
        kinds(&p),
        vec![IrViolationKind::DuplicateModuleValue(identity())]
    );
}
#[test]
fn external_declarations_are_explicit_and_do_not_override_internal_arity() {
    let p = program(call("missing", vec![unit()]));
    assert_eq!(
        kinds(&p),
        vec![IrViolationKind::UnknownFunction("missing".into())]
    );
    let mut external = KnownSymbols::default();
    external.insert_function("missing".into(), 1, false);
    verify_with_symbols(&p, &external).unwrap();
    external.insert_function("missing".into(), 2, true);
    assert!(matches!(
        verify_with_symbols(&p, &external).unwrap_err()[0].kind,
        IrViolationKind::Arity {
            expected: 2,
            actual: 1,
            variadic: true,
            ..
        }
    ));
    let p = program(call("main", vec![unit()]));
    external.insert_function("main".into(), 1, false);
    assert!(matches!(
        verify_with_symbols(&p, &external).unwrap_err()[0].kind,
        IrViolationKind::Arity {
            expected: 0,
            actual: 1,
            ..
        }
    ));
}
#[test]
fn function_values_callback_targets_handler_providers_and_values_resolve() {
    let expressions = [
        expr(IrExprKind::FunctionValue {
            name: "missing".into(),
            callsite: false,
        }),
        expr(IrExprKind::Call {
            target: IrCallTarget::CallbackBoundary {
                target: IrCallbackTarget::Function("missing".into()),
                callsite: Box::new(unit()),
            },
            args: vec![],
        }),
        expr(IrExprKind::Handle {
            entries: vec![IrHandlerApplication {
                effect: "io".into(),
                providers: vec![IrHandlerProvider {
                    operation: "read".into(),
                    function: "missing".into(),
                }],
                context_args: vec![],
            }],
            body: Box::new(unit()),
        }),
    ];
    for value in expressions {
        assert_eq!(
            kinds(&program(value)),
            vec![IrViolationKind::UnknownFunction("missing".into())]
        );
    }
    let p = program(expr(IrExprKind::ModuleValue(identity())));
    assert_eq!(
        kinds(&p),
        vec![IrViolationKind::UnknownModuleValue(identity())]
    );
    let mut external = KnownSymbols::default();
    external.insert_module_value(identity());
    verify_with_symbols(&p, &external).unwrap();
}
#[test]
fn let_initializer_cannot_see_its_new_binding_and_nested_names_do_not_escape() {
    let mut p = program(local("x"));
    p.functions[0].body.statements.insert(
        0,
        statement(IrStmtKind::Let {
            name: "x".into(),
            ty: CoreType::unit(),
            value: local("x"),
        }),
    );
    assert_eq!(kinds(&p), vec![IrViolationKind::UnboundLocal("x".into())]);
    let nested = expr(IrExprKind::CleanupRegion {
        region: IrCleanupRegion::new(vec![statement(IrStmtKind::Let {
            name: "x".into(),
            ty: CoreType::unit(),
            value: unit(),
        })]),
    });
    p.functions[0].body.statements[0] = statement(IrStmtKind::Expr { value: nested });
    assert_eq!(kinds(&p), vec![IrViolationKind::UnboundLocal("x".into())]);
}
#[test]
fn match_bindings_are_arm_local_and_duplicates_are_rejected() {
    let binding = || IrPattern {
        node_id: unit().node_id,
        kind: IrPatternKind::Binding("x".into()),
    };
    let arm = |pattern, value| IrMatchArm {
        node_id: unit().node_id,
        pattern,
        value,
    };
    let value = expr(IrExprKind::Match {
        scrutinee: Box::new(unit()),
        arms: vec![
            arm(binding(), local("x")),
            arm(
                IrPattern {
                    node_id: unit().node_id,
                    kind: IrPatternKind::Wildcard,
                },
                local("x"),
            ),
        ],
    });
    assert_eq!(
        kinds(&program(value)),
        vec![IrViolationKind::UnboundLocal("x".into())]
    );
    let value = expr(IrExprKind::Match {
        scrutinee: Box::new(unit()),
        arms: vec![arm(
            IrPattern {
                node_id: unit().node_id,
                kind: IrPatternKind::Constructor {
                    name: vec!["Pair".into()],
                    args: vec![binding(), binding()],
                },
            },
            local("x"),
        )],
    });
    assert_eq!(
        kinds(&program(value)),
        vec![IrViolationKind::DuplicateBinding("x".into())]
    );
}
#[test]
fn deferred_bodies_see_only_declared_captures_and_callsite_is_implicit() {
    let mut p = program(local("callsite"));
    p.functions[0].callsite = true;
    p.functions[0].params.push(IrParam {
        node_id: unit().node_id,
        name: "callsite".into(),
        ty: CoreType::named("SourceLocation", vec![]),
    });
    p.functions[0].params.push(IrParam {
        node_id: unit().node_id,
        name: "x".into(),
        ty: CoreType::unit(),
    });
    p.functions[0]
        .body
        .statements
        .push(statement(IrStmtKind::Defer(IrDeferredBlock {
            captures: vec![],
            body: vec![statement(IrStmtKind::Expr { value: local("x") })],
        })));
    assert_eq!(kinds(&p), vec![IrViolationKind::UnboundLocal("x".into())]);
    let IrStmtKind::Defer(deferred) = &mut p.functions[0].body.statements[1].kind else {
        unreachable!()
    };
    deferred.captures.push(IrDeferredCapture {
        name: "x".into(),
        ty: CoreType::unit(),
    });
    verify(&p).unwrap();
    deferred_capture_missing(&mut p);
    assert_eq!(
        kinds(&p),
        vec![IrViolationKind::UnboundLocal("absent".into())]
    );
}
fn deferred_capture_missing(p: &mut TypedProgram) {
    let IrStmtKind::Defer(deferred) = &mut p.functions[0].body.statements[1].kind else {
        unreachable!()
    };
    deferred.captures.push(IrDeferredCapture {
        name: "absent".into(),
        ty: CoreType::unit(),
    });
}
#[test]
fn contextual_callsite_expressions_are_visited() {
    let value = expr(IrExprKind::Call {
        target: IrCallTarget::CallsiteValue {
            name: "f".into(),
            callsite: Box::new(local("missing")),
        },
        args: vec![],
    });
    let mut p = program(value);
    p.functions[0].params.push(IrParam {
        node_id: unit().node_id,
        name: "f".into(),
        ty: CoreType::Function {
            params: vec![],
            variadic: None,
            return_type: Box::new(CoreType::unit()),
            effects: vec![],
        },
    });
    assert_eq!(
        kinds(&p),
        vec![IrViolationKind::UnboundLocal("missing".into())]
    );
}
#[test]
fn contextual_call_reports_callee_then_arguments_then_callsite() {
    let source = SourceFile::new(
        "markers.veln",
        "fn target() -> ()\n  ()\nend\nfn arg_one() -> ()\n  ()\nend\nfn arg_two() -> ()\n  ()\nend\nfn site() -> ()\n  ()\nend\n",
    );
    let syntax = veln_syntax::parse(&source);
    let module = lower_surface_ast(&syntax.tree);
    let [target, one, two, site] = module.functions.as_slice() else {
        panic!("expected four source-local node IDs");
    };
    let missing = |node_id, name| IrExpr {
        node_id,
        ..local(name)
    };
    let value = IrExpr {
        node_id: target.node_id,
        kind: IrExprKind::Call {
            target: IrCallTarget::CallsiteValue {
                name: "target".into(),
                callsite: Box::new(missing(site.node_id, "site")),
            },
            args: vec![
                missing(one.node_id, "arg_one"),
                missing(two.node_id, "arg_two"),
            ],
        },
        ..unit()
    };
    let expected = [
        (target.node_id, "target"),
        (one.node_id, "arg_one"),
        (two.node_id, "arg_two"),
        (site.node_id, "site"),
    ]
    .map(|(node_id, name)| IrViolation {
        node_id: Some(node_id),
        kind: IrViolationKind::UnboundLocal(name.into()),
    });
    assert_eq!(verify(&program(value)).unwrap_err(), expected);
}

#[test]
fn schema_plan_roots_and_edges_are_checked_in_nested_decoder_metadata() {
    let mut p = program(unit());
    let mut field = IrSchemaDecodeField::new("field".into());
    field.refinement_plan = Some(Box::new(IrSchemaRefinementPlan {
        root: 1,
        nodes: vec![IrSchemaRefinementPlanNode::Option(2)],
    }));
    p.schema_decoders.push(IrSchemaDecodeSpec {
        schema_name: "S".into(),
        declaration_name: "S".into(),
        function_name: "decode".into(),
        fields: vec![field],
        validation: None,
    });
    assert_eq!(
        kinds(&p),
        vec![
            IrViolationKind::InvalidRefinementIndex { index: 1, nodes: 1 },
            IrViolationKind::InvalidRefinementIndex { index: 2, nodes: 1 }
        ]
    );
}
#[test]
fn verification_work_scales_with_retained_ir_not_nested_scope_cross_products() {
    let anchor = unit();
    let mut previous = 0;
    for size in [32, 64, 128, 256] {
        let mut value = anchor.clone();
        for index in 0..size {
            value = IrExpr {
                kind: IrExprKind::CleanupRegion {
                    region: IrCleanupRegion::new(vec![
                        IrStmt {
                            node_id: anchor.node_id,
                            kind: IrStmtKind::Let {
                                name: format!("x{index}"),
                                ty: CoreType::unit(),
                                value: anchor.clone(),
                            },
                        },
                        IrStmt {
                            node_id: anchor.node_id,
                            kind: IrStmtKind::Return { value },
                        },
                    ]),
                },
                ..anchor.clone()
            };
        }
        let p = program(value);
        VISITS.set(0);
        let start = std::time::Instant::now();
        for _ in 0..16 {
            verify(&p).unwrap();
        }
        let elapsed = start.elapsed();
        let work = VISITS.get();
        eprintln!("verify size={size} visits={work} elapsed={elapsed:?}");
        if previous != 0 {
            assert!(work <= previous * 2);
        }
        previous = work;
    }
}

#[test]
fn shadowing_restores_enclosing_binding_after_region_and_defer() {
    let mut p = program(local("x"));
    p.functions[0].params.push(IrParam {
        node_id: unit().node_id,
        name: "x".into(),
        ty: CoreType::unit(),
    });
    p.functions[0].body.statements.insert(
        0,
        statement(IrStmtKind::Expr {
            value: expr(IrExprKind::CleanupRegion {
                region: IrCleanupRegion::new(vec![
                    statement(IrStmtKind::Let {
                        name: "x".into(),
                        ty: CoreType::unit(),
                        value: local("x"),
                    }),
                    statement(IrStmtKind::Defer(IrDeferredBlock {
                        captures: vec![IrDeferredCapture {
                            name: "x".into(),
                            ty: CoreType::unit(),
                        }],
                        body: vec![statement(IrStmtKind::Expr { value: local("x") })],
                    })),
                    statement(IrStmtKind::Expr { value: local("x") }),
                ]),
            }),
        }),
    );
    verify(&p).unwrap();
}

#[test]
fn every_refinement_edge_shape_is_bounds_checked() {
    let bad = 2;
    for node in [
        IrSchemaRefinementPlanNode::List(bad),
        IrSchemaRefinementPlanNode::Vec(bad),
        IrSchemaRefinementPlanNode::Dict(bad),
        IrSchemaRefinementPlanNode::Result {
            ok: Some(bad),
            err: None,
        },
        IrSchemaRefinementPlanNode::Result {
            ok: None,
            err: Some(bad),
        },
        IrSchemaRefinementPlanNode::Record(vec![IrSchemaRefinementField {
            name: "field".into(),
            plan: bad,
        }]),
        IrSchemaRefinementPlanNode::Adt {
            expected_variants: vec![],
            variants: vec![IrSchemaRefinementVariant {
                name: "V".into(),
                payloads: vec![IrSchemaRefinementPayload {
                    index: 0,
                    path_segment: "value".into(),
                    plan: bad,
                }],
            }],
        },
    ] {
        let mut p = program(unit());
        p.schema_refinement_validators
            .push(IrSchemaRefinementValidationSpec {
                schema_name: "S".into(),
                declaration_name: "S".into(),
                plan: IrSchemaRefinementPlan {
                    root: 0,
                    nodes: vec![node],
                },
            });
        assert_eq!(
            kinds(&p),
            vec![IrViolationKind::InvalidRefinementIndex {
                index: bad,
                nodes: 1
            }]
        );
    }
}

#[test]
fn ir_parameter_lists_already_include_the_implicit_callsite_argument() {
    let mut p = program(call("main", vec![unit()]));
    p.functions[0].callsite = true;
    p.functions[0].params.push(IrParam {
        node_id: unit().node_id,
        name: "callsite".into(),
        ty: CoreType::named("SourceLocation", vec![]),
    });
    verify(&p).unwrap();
    let mut p = program(expr(IrExprKind::Call {
        target: IrCallTarget::CallbackBoundary {
            target: IrCallbackTarget::Function("main".into()),
            callsite: Box::new(unit()),
        },
        args: vec![unit()],
    }));
    p.functions[0].callsite = true;
    p.functions[0].params.push(IrParam {
        node_id: unit().node_id,
        name: "callsite".into(),
        ty: CoreType::named("SourceLocation", vec![]),
    });
    verify(&p).unwrap();
    p.functions[0].callsite = false;
    p.functions[0].params.clear();
    assert!(matches!(
        kinds(&p).as_slice(),
        [IrViolationKind::Arity {
            expected: 0,
            actual: 1,
            ..
        }]
    ));
}
