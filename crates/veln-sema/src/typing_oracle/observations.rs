//! Observations belong to one final body check. They are never lowering inputs.
use crate::semantic_model::{CallOrigin, FunctionCallTypes, GroundType, Type};
use crate::types::{TypeEnvironment, admission::Admission};
use std::{collections::HashMap, sync::Arc};
use veln_ast::{Expr, NodeId, SurfaceModule};

#[derive(Clone, Debug)]
pub struct ObservedType(pub(crate) GroundType);
impl ObservedType {
    pub(crate) fn ground(ty: &Type) -> Option<Self> {
        GroundType::try_from(ty.clone()).ok().map(Self)
    }
    pub fn display_name(&self) -> String {
        self.0.render()
    }
}

#[derive(Debug)]
pub struct Expression {
    pub expected: Option<ObservedType>,
    pub synthesized: Option<ObservedType>,
}

#[derive(Debug, PartialEq, Eq)]
pub enum Evidence {
    Accepted,
    Rejected,
    Recovery,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Declaration {
    Local(NodeId),
    Prelude,
}

#[derive(Debug)]
pub struct Decision {
    pub target: String,
    /// Selected declaration, never the expression ID of a local callee.
    pub declaration: Option<Declaration>,
    pub arity_matches: bool,
    pub admitted: bool,
    pub arguments: Vec<(NodeId, Evidence)>,
}

#[derive(Debug)]
pub struct Instance {
    pub types: Vec<ObservedType>,
    pub rows: Vec<(String, Vec<String>)>,
    pub result: ObservedType,
}

#[derive(Default)]
pub struct Body {
    pub expressions: HashMap<NodeId, Expression>,
    /// Local value reads keyed by expression ID. The declaration key belongs
    /// to this module, not to a particular checker allocation or scope index.
    pub local_references: HashMap<NodeId, String>,
    pub prelude_helpers: HashMap<NodeId, String>,
    pub function_references: HashMap<NodeId, NodeId>,
    pub value_instances: HashMap<NodeId, (Vec<ObservedType>, ObservedType)>,
    pub decisions: HashMap<NodeId, Decision>,
    pub instances: HashMap<NodeId, Instance>,
    pub effects: HashMap<NodeId, Vec<String>>,
    pub parameters: Vec<Option<ObservedType>>,
    pub result: Option<ObservedType>,
    pub signature_effects: Vec<String>,
    pub failed: bool,
    declarations: Arc<HashMap<NodeId, veln_source::SourceSpan>>,
    pub(crate) current_call: Option<NodeId>,
}

impl Body {
    pub(crate) fn expression(&mut self, expr: &Expr, expected: Option<&Type>, actual: &Type) {
        self.expressions.insert(
            expr.node_id,
            Expression {
                expected: expected.and_then(ObservedType::ground),
                synthesized: ObservedType::ground(actual),
            },
        );
    }

    fn declaration(&self, origin: &CallOrigin) -> Option<Declaration> {
        let span = origin.declaration_span.as_ref()?;
        // Numeric IDs alone cannot distinguish two syntax trees.
        if self.declarations.get(&origin.node_id) == Some(span) {
            return Some(Declaration::Local(origin.node_id));
        }
        let scheme =
            crate::prelude::source_less_scheme(std::slice::from_ref(&origin.symbol), None)?;
        (scheme.node_id == origin.node_id && &scheme.span == span).then_some(Declaration::Prelude)
    }

    pub(crate) fn decision<'a>(
        &mut self,
        origin: &CallOrigin,
        arity_matches: bool,
        admission: Option<&Admission>,
        arguments: impl Iterator<Item = (&'a Expr, &'a Type, bool)>,
    ) {
        let Some(id) = self.current_call else { return };
        let arguments = arguments
            .map(|(arg, actual, valid)| {
                let status = if !crate::semantic_model::type_is_ground(actual) {
                    Evidence::Recovery
                } else if valid {
                    Evidence::Accepted
                } else {
                    Evidence::Rejected
                };
                (arg.node_id, status)
            })
            .collect();
        self.decisions.insert(
            id,
            Decision {
                target: origin.symbol.clone(),
                declaration: self.declaration(origin),
                arity_matches,
                admitted: admission.is_some(),
                arguments,
            },
        );
    }

    pub(crate) fn finish(&mut self, checked: &FunctionCallTypes) {
        for (id, ty) in &checked.completed_expressions {
            self.expressions
                .entry(*id)
                .or_insert(Expression {
                    expected: None,
                    synthesized: None,
                })
                .synthesized = Some(ObservedType(ty.clone()));
        }
        for (&id, instance) in &checked.generic_values {
            let arguments = instance
                .ordinary_arguments
                .iter()
                .map(|t| ObservedType::ground(t).expect("committed argument"))
                .collect();
            self.value_instances
                .insert(id, (arguments, ObservedType(instance.ty.clone())));
        }
        for (&callee, instance) in &checked.row_calls {
            self.instances.insert(
                callee,
                Instance {
                    types: vec![],
                    rows: instance.substitutions().clone(),
                    result: ObservedType(instance.result.clone()),
                },
            );
        }
        for (&callee, instance) in &checked.generic {
            self.instances.insert(
                callee,
                Instance {
                    types: instance
                        .ordinary_arguments
                        .iter()
                        .map(|t| ObservedType::ground(t).expect("committed argument"))
                        .collect(),
                    rows: instance.substitutions().clone(),
                    result: ObservedType(instance.result.clone()),
                },
            );
        }
    }
}

/// Keep bodies in declaration order, including anonymous and duplicate declarations.
pub fn observe(module: &SurfaceModule) -> Vec<Body> {
    crate::name_recovery::with_import_classification(module, || {
        let environment = TypeEnvironment::from_module(module);
        let declarations = Arc::new(
            module
                .functions
                .iter()
                .map(|function| (function.node_id, function.span.clone()))
                .collect::<HashMap<_, _>>(),
        );
        let mut interner = crate::analysis::VariantDiagnosticInterner::default();
        module
            .functions
            .iter()
            .map(|function| {
                let mut body = crate::analysis::observe_body(
                    function,
                    &environment,
                    &mut interner,
                    Body {
                        declarations: Arc::clone(&declarations),
                        ..Body::default()
                    },
                );
                if let Some(signature) = environment.function_for(function) {
                    // Recovery keeps every fixed type but only the last variadic
                    // element. Keep each observation at its source position.
                    let mut fixed = signature.params.iter();
                    let last_rest = function.params.iter().rposition(|p| p.is_variadic);
                    body.parameters = function
                        .params
                        .iter()
                        .enumerate()
                        .map(|(i, param)| {
                            let ty = if !param.is_variadic {
                                fixed.next()
                            } else if Some(i) == last_rest {
                                signature.variadic.as_ref()
                            } else {
                                None
                            };
                            ty.and_then(ObservedType::ground)
                        })
                        .collect();
                    body.result = ObservedType::ground(&signature.return_type);
                    body.signature_effects = signature.effects.clone();
                }
                body
            })
            .collect()
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use veln_ast::{BodyLineKind, ExprKind};

    #[test]
    fn local_reads_keep_the_declaration_visible_at_registration() {
        let source = veln_source::SourceFile::new(
            "main.veln",
            "fn read(x: Int) -> String\n let y = x\n defer\n  let before = y\n  let unknown = later\n  ()\n end\n let y = \"new\"\n let later = 1\n y\nend\n",
        );
        let parsed = veln_syntax::parse(&source);
        assert!(parsed.diagnostics.is_empty(), "{:?}", parsed.diagnostics);
        let module = veln_ast::lower_surface_ast(&parsed.tree);
        let observed = observe(&module);
        let function = &module.functions[0];
        let lines = &function.body;
        let BodyLineKind::Let {
            pattern: old,
            expr: parameter,
            ..
        } = &lines[0].kind
        else {
            panic!()
        };
        let BodyLineKind::Defer { body, .. } = &lines[1].kind else {
            panic!()
        };
        let BodyLineKind::Let { expr: captured, .. } = &body[0].kind else {
            panic!()
        };
        let BodyLineKind::Let { expr: missing, .. } = &body[1].kind else {
            panic!()
        };
        let BodyLineKind::Let { pattern: new, .. } = &lines[2].kind else {
            panic!()
        };
        let BodyLineKind::Expr { expr: tail } = &lines[4].kind else {
            panic!()
        };
        for (class, read, expected) in [
            (
                "parameter",
                parameter,
                Some(function.params[0].node_id.display("param")),
            ),
            ("captured", captured, Some(old.node_id.display("pattern"))),
            ("not yet declared", missing, None),
            ("replacement", tail, Some(new.node_id.display("pattern"))),
        ] {
            assert_eq!(
                observed[0].local_references.get(&read.node_id),
                expected.as_ref(),
                "{class}"
            );
        }
    }

    #[test]
    fn prelude_calls_retain_instances_without_module_local_declarations() {
        let source = veln_source::SourceFile::new(
            "main.veln",
            "fn main() -> List<Int>\n list_cons(42, list_nil())\nend\n",
        );
        let parsed = veln_syntax::parse(&source);
        assert!(parsed.diagnostics.is_empty(), "{:?}", parsed.diagnostics);
        let module = veln_ast::lower_surface_ast(&parsed.tree);
        let bodies = observe(&module);
        let body = &bodies[0];
        assert_eq!(body.decisions.len(), 2);
        assert_eq!(body.instances.len(), 2);
        for decision in body.decisions.values() {
            assert!(decision.admitted, "{decision:?}");
            assert_eq!(
                decision.declaration,
                Some(Declaration::Prelude),
                "{decision:?}"
            );
        }
    }

    #[test]
    fn local_callable_does_not_claim_a_same_named_declaration() {
        let source = veln_source::SourceFile::new(
            "main.veln",
            "fn make() -> String\n \"shadowed\"\nend\nfn run(make: fn() -> Int) -> Int\n make()\nend\n",
        );
        let parsed = veln_syntax::parse(&source);
        assert!(parsed.diagnostics.is_empty(), "{:?}", parsed.diagnostics);
        let module = veln_ast::lower_surface_ast(&parsed.tree);
        let bodies = observe(&module);
        let BodyLineKind::Expr { expr } = &module.functions[1].body[0].kind else {
            panic!("expected a call through the parameter")
        };
        let decision = &bodies[1].decisions[&expr.node_id];
        assert!(decision.admitted);
        assert_eq!(decision.target, "make");
        assert_eq!(decision.declaration, None);
    }

    #[test]
    fn body_observations_separate_argument_evidence_from_committed_instances() {
        let source = veln_source::SourceFile::new(
            "main.veln",
            "fn id<T>(x: T) -> T\n x\nend\nfn consume(x: Int) -> Int\n x\nend\nfn caller() -> Int\n let good = consume(id<Int>(1))\n let wrong = consume(id<String>(\"bad\"))\n let missing = consume(absent)\n good\nend\n",
        );
        let parsed = veln_syntax::parse(&source);
        assert!(parsed.diagnostics.is_empty(), "{:?}", parsed.diagnostics);
        let module = veln_ast::lower_surface_ast(&parsed.tree);
        let bodies = observe(&module);
        let body = &bodies[2];
        assert!(body.failed);
        assert_eq!(body.instances.len(), 1);
        for (index, (class, admitted, ty)) in [
            ("committed", true, Some(Type::int())),
            ("rolled back", false, Some(Type::string())),
            ("recovery", false, None),
        ]
        .into_iter()
        .enumerate()
        {
            let BodyLineKind::Let { expr, .. } = &module.functions[2].body[index].kind else {
                panic!("{class}")
            };
            let ExprKind::Call { args, .. } = &expr.kind else {
                panic!("{class}")
            };
            let decision = &body.decisions[&expr.node_id];
            assert_eq!(decision.admitted, admitted, "{class}: {decision:?}");
            assert_eq!(
                decision.declaration,
                Some(Declaration::Local(module.functions[1].node_id)),
                "{class}"
            );
            let arg = &args[0];
            let value = &body.expressions[&arg.node_id];
            assert_eq!(
                value.expected.as_ref().map(|t| t.0.as_type()),
                Some(&Type::int()),
                "{class}"
            );
            assert_eq!(
                value.synthesized.as_ref().map(|t| t.0.as_type()),
                ty.as_ref(),
                "{class}"
            );
            if let ExprKind::Call { callee, .. } = &arg.kind {
                assert_eq!(
                    body.decisions[&arg.node_id].declaration,
                    Some(Declaration::Local(module.functions[0].node_id)),
                    "{class}"
                );
                assert_eq!(
                    decision.arguments,
                    [(arg.node_id, Evidence::Accepted)],
                    "{class}"
                );
                assert_eq!(
                    body.instances.contains_key(&callee.node_id),
                    admitted,
                    "{class}"
                );
            } else {
                assert_eq!(
                    decision.arguments,
                    [(arg.node_id, Evidence::Recovery)],
                    "{class}"
                );
            }
        }
    }
}
