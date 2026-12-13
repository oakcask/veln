use super::*;
use crate::*;
use veln_ast::{BodyLineKind, Visibility, lower_surface_ast};
use veln_source::{SourceFile, SourceSpan};

struct Fixture {
    function: NodeId,
    value: NodeId,
    span: SourceSpan,
}

impl Fixture {
    fn new() -> Self {
        let source = SourceFile::new("main.veln", "fn main() -> ()\n ()\nend\n");
        let module = lower_surface_ast(&veln_syntax::parse(&source).tree);
        let function = &module.functions[0];
        let BodyLineKind::Expr { expr } = &function.body[0].kind else {
            panic!()
        };
        Self {
            function: function.node_id,
            value: expr.node_id,
            span: function.span.clone(),
        }
    }

    fn expr(&self, ty: CoreType, kind: CoreExprKind) -> CoreExpr {
        CoreExpr {
            node_id: self.value,
            ty,
            kind,
            span: self.span.clone(),
        }
    }

    fn unit(&self) -> CoreExpr {
        self.expr(CoreType::unit(), CoreExprKind::Unit)
    }
    fn unknown(&self) -> CoreExpr {
        self.expr(CoreType::Unknown, CoreExprKind::Unit)
    }
    fn stmt(&self, kind: CoreStmtKind) -> CoreStmt {
        CoreStmt {
            node_id: self.value,
            kind,
            span: self.span.clone(),
        }
    }

    fn program(&self) -> CheckedProgram {
        CheckedProgram::new(CheckedProgramParts {
            functions: vec![CoreFunction {
                node_id: self.function,
                name: "main".into(),
                visibility: Visibility::Private,
                params: vec![],
                return_binding: None,
                return_type: CoreType::unit(),
                effects: vec![],
                callsite: false,
                contracts: vec![],
                body: CoreCleanupRegion::new(vec![]),
                span: self.span.clone(),
            }],
            effects: vec![],
            module_values: vec![],
            schema_refinement_validators: vec![],
            readiness: CoreReadiness::Complete,
        })
    }

    fn rejects(&self, program: &CheckedProgram, node_id: NodeId) {
        assert!(
            matches!(CompleteProgram::try_from(program), Err(CoreCompletionError::UnknownType { node_id: actual, span }) if actual == node_id && span == self.span)
        );
    }
}

#[test]
fn completion_rejects_blocked_even_with_an_empty_blocker_list() {
    let fixture = Fixture::new();
    for blockers in [
        vec![],
        vec![CoreBlocker::Hole {
            node_id: fixture.value,
        }],
    ] {
        let mut program = fixture.program();
        program.parts.readiness = CoreReadiness::Blocked(blockers.clone());
        assert!(
            matches!(CompleteProgram::try_from(&program), Err(CoreCompletionError::Blocked(actual)) if actual == blockers)
        );
    }
}

#[test]
fn completion_accepts_ground_and_erased_types_but_rejects_nested_recovery() {
    let fixture = Fixture::new();
    let mut program = fixture.program();
    program.parts.functions[0].return_type = CoreType::vec(CoreType::Erased);
    let complete = CompleteProgram::try_from(&program).unwrap();
    assert!(std::ptr::eq(complete.as_checked(), &program));
    for ty in [
        CoreType::Unknown,
        CoreType::vec(CoreType::Unknown),
        CoreType::Record(vec![("field".into(), CoreType::Unknown)]),
        CoreType::Function {
            params: vec![CoreType::Unknown],
            variadic: None,
            return_type: Box::new(CoreType::unit()),
            effects: vec![],
        },
        CoreType::Function {
            params: vec![],
            variadic: Some(Box::new(CoreType::Unknown)),
            return_type: Box::new(CoreType::unit()),
            effects: vec![],
        },
        CoreType::Function {
            params: vec![],
            variadic: None,
            return_type: Box::new(CoreType::Unknown),
            effects: vec![],
        },
    ] {
        program.parts.functions[0].return_type = ty;
        fixture.rejects(&program, fixture.function);
    }
}

#[test]
fn completion_checks_parameters_effects_module_values_and_deferred_captures() {
    let fixture = Fixture::new();
    let mut program = fixture.program();
    program.parts.functions[0].params.push(CoreParam {
        node_id: fixture.value,
        name: "param".into(),
        ty: CoreType::Unknown,
        span: fixture.span.clone(),
    });
    fixture.rejects(&program, fixture.value);
    program.parts.functions[0].params.clear();
    for (params, return_type) in [
        (vec![CoreType::Unknown], CoreType::unit()),
        (vec![], CoreType::Unknown),
    ] {
        program.parts.effects = vec![CoreEffectDecl {
            node_id: fixture.function,
            name: "effect".into(),
            visibility: Visibility::Private,
            span: fixture.span.clone(),
            operations: vec![CoreEffectOperationDecl {
                node_id: fixture.value,
                name: "operation".into(),
                params,
                return_type,
                span: fixture.span.clone(),
            }],
        }];
        fixture.rejects(&program, fixture.value);
    }
    program.parts.effects.clear();
    for (ty, initializer) in [
        (CoreType::Unknown, fixture.unit()),
        (CoreType::unit(), fixture.unknown()),
    ] {
        program.parts.module_values = vec![CoreModuleValueDecl {
            node_id: fixture.value,
            identity: CoreModuleValueIdentity {
                package: None,
                module: None,
                name: "value".into(),
            },
            annotation: "()".into(),
            ty,
            visibility: Visibility::Private,
            initializer,
            span: fixture.span.clone(),
        }];
        fixture.rejects(&program, fixture.value);
    }
    program.parts.module_values.clear();
    for kind in [
        CoreStmtKind::Let {
            name: "local".into(),
            ty: CoreType::Unknown,
            expr: fixture.unit(),
        },
        CoreStmtKind::Let {
            name: "local".into(),
            ty: CoreType::unit(),
            expr: fixture.unknown(),
        },
        CoreStmtKind::Defer(CoreDeferredBlock {
            captures: vec![CoreDeferredCapture {
                name: "captured".into(),
                ty: CoreType::Unknown,
            }],
            body: vec![],
        }),
        CoreStmtKind::Defer(CoreDeferredBlock {
            captures: vec![],
            body: vec![fixture.stmt(CoreStmtKind::Expr {
                expr: fixture.unknown(),
            })],
        }),
    ] {
        program.parts.functions[0].body = CoreCleanupRegion::new(vec![fixture.stmt(kind)]);
        fixture.rejects(&program, fixture.value);
    }
}

#[test]
fn completion_checks_hidden_callsite_and_handler_argument_types() {
    let fixture = Fixture::new();
    for kind in [
        CoreExprKind::Call {
            target: CoreCallTarget::CallbackBoundary {
                target: CoreCallbackTarget::Function("call".into()),
                callsite: Box::new(fixture.unknown()),
            },
            args: vec![],
        },
        CoreExprKind::Call {
            target: CoreCallTarget::CallsiteValue {
                name: "callback".into(),
                callsite: Box::new(fixture.unknown()),
            },
            args: vec![],
        },
        CoreExprKind::Handle {
            entries: vec![CoreHandlerApplication {
                effect: "effect".into(),
                providers: vec![],
                context_args: vec![fixture.unknown()],
            }],
            body: Box::new(fixture.unit()),
        },
        CoreExprKind::Handle {
            entries: vec![],
            body: Box::new(fixture.unknown()),
        },
        CoreExprKind::Record(vec![CoreRecordField {
            node_id: fixture.value,
            name: "field".into(),
            expr: fixture.unknown(),
            span: fixture.span.clone(),
        }]),
        CoreExprKind::Dict(vec![CoreDictEntry {
            node_id: fixture.value,
            key: fixture.unknown(),
            value: fixture.unit(),
            span: fixture.span.clone(),
        }]),
        CoreExprKind::List(vec![fixture.unknown()]),
    ] {
        let mut program = fixture.program();
        let expr = fixture.expr(CoreType::unit(), kind);
        program.parts.functions[0].body =
            CoreCleanupRegion::new(vec![fixture.stmt(CoreStmtKind::Expr { expr })]);
        fixture.rejects(&program, fixture.value);
    }
}

#[test]
fn completion_work_is_linear_in_retained_nodes() {
    let fixture = Fixture::new();
    for width in [32, 64, 128, 1024, 2048, 4096] {
        let mut program = fixture.program();
        program.parts.functions[0].body = CoreCleanupRegion::new(
            (0..width)
                .map(|_| {
                    fixture.stmt(CoreStmtKind::Expr {
                        expr: fixture.unit(),
                    })
                })
                .collect(),
        );
        let started = std::time::Instant::now();
        CompleteProgram::try_from(&program).unwrap();
        eprintln!(
            "core completion: statements={width}, validation={:?}, visits={}",
            started.elapsed(),
            VALIDATION_WORK.get()
        );
        assert_eq!(
            VALIDATION_WORK.get(),
            1 + 3 * width,
            "Inspect repeated core traversals: completion must visit each retained node once"
        );
    }
}
