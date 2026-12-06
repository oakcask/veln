use std::collections::{HashMap, HashSet};
use std::rc::Rc;

use veln_ast::{BodyLineKind, Expr, ExprKind, UseDecl};

use crate::adt::descriptors::{AdtConstructor, AdtPayloadType};
use crate::adt::registry::{AdtRegistry, ConstructorLookup};
use crate::adt::{type_operations as adt, unification};
use crate::semantic_model::Type;

mod instrumentation;
mod structural_merge;
#[cfg(test)]
mod tests;

use instrumentation::*;
#[cfg(test)]
pub(crate) use instrumentation::{
    ContextProjectionWork, reset_context_classification_work, take_context_classification_work,
};
use structural_merge::*;

use super::adt_type_parts;
#[cfg(test)]
use super::type_shape;

pub(crate) fn expression_is_immediately_context_free(
    expr: &Expr,
    adts: &AdtRegistry,
    current_module: Option<&str>,
    uses: &[UseDecl],
    local_context: &dyn Fn(&str) -> Option<LocalContext>,
) -> bool {
    match &expr.kind {
        ExprKind::StringLiteral(_)
        | ExprKind::IntLiteral(_)
        | ExprKind::FloatLiteral { .. }
        | ExprKind::BoolLiteral(_)
        | ExprKind::Unit => true,
        ExprKind::NamePath { segments, .. } => {
            if let [name] = segments.as_slice()
                && let Some(local) = local_context(name)
            {
                return matches!(local, LocalContext::Complete);
            }
            matches!(
                adts.constructor(segments, current_module, uses),
                ConstructorLookup::Found(constructor)
                    if constructor.descriptor.type_parameters.is_empty()
            )
        }
        ExprKind::Call { callee, .. } => {
            let ExprKind::NamePath { segments, .. } = &callee.kind else {
                return false;
            };
            matches!(
                adts.constructor(segments, current_module, uses),
                ConstructorLookup::Missing
            )
        }
        _ => false,
    }
}

pub(crate) fn expression_has_compiler_covariant_root(
    expr: &Expr,
    adts: &AdtRegistry,
    current_module: Option<&str>,
    uses: &[UseDecl],
) -> bool {
    let segments = match &expr.kind {
        ExprKind::BranchBody { body, .. } => return body.last().is_some_and(|line| {
            matches!(&line.kind, BodyLineKind::Expr { expr } if expression_has_compiler_covariant_root(expr, adts, current_module, uses))
        }),
        ExprKind::List(_) | ExprKind::Dict(_) => return true,
        ExprKind::NamePath { segments, .. } => segments,
        ExprKind::Call { callee, .. } => {
            let ExprKind::NamePath { segments, .. } = &callee.kind else {
                return false;
            };
            segments
        }
        _ => return false,
    };
    matches!(
        adts.constructor(segments, current_module, uses),
        ConstructorLookup::Found(constructor)
            if Type::is_compiler_covariant_identity(&constructor.descriptor.identity())
    )
}

pub(crate) fn expression_admitted_context(
    expr: &Expr,
    admitted_context: &Type,
    adts: &AdtRegistry,
    current_module: Option<&str>,
    uses: &[UseDecl],
    local_context: &dyn Fn(&str) -> Option<LocalContext>,
) -> Type {
    record_context_input_type(admitted_context);
    project_direct_type_parameter_path(
        expr,
        admitted_context,
        adts,
        current_module,
        uses,
        local_context,
    )
    .unwrap_or_else(|| {
        let admitted = Rc::new(clone_context_type(admitted_context));
        let (projected, _, ambiguous) = expression_admitted_context_fallback(
            expr,
            Rc::clone(&admitted),
            adts,
            current_module,
            uses,
            local_context,
            HashMap::new(),
        );
        if ambiguous {
            into_owned_type(admitted)
        } else {
            projected
        }
    })
}

#[derive(Default)]
pub(super) struct ProjectionCache {
    admitted: Option<Rc<Type>>,
    direct_argument_contexts: DirectArgumentContexts,
    input_recorded: bool,
}

impl ProjectionCache {
    pub(super) fn clear(&mut self) {
        self.admitted = None;
        self.direct_argument_contexts.clear();
        self.input_recorded = false;
    }
}

impl super::AggregateTypeJoin {
    pub(crate) fn expression_admitted_context(
        &self,
        expr: &Expr,
        adts: &AdtRegistry,
        current_module: Option<&str>,
        uses: &[UseDecl],
        local_context: &dyn Fn(&str) -> Option<LocalContext>,
    ) -> Type {
        if self.bounded.is_some() {
            return self.inference_type();
        }
        if self.nodes[self.root].record_field_names.is_some() {
            return Type::Unknown;
        }
        let mut cache = self.projection_cache.borrow_mut();
        let admitted = Rc::clone(
            cache
                .admitted
                .get_or_insert_with(|| Rc::new(self.inference_type())),
        );
        if !cache.input_recorded {
            record_context_input_type(admitted.as_ref());
            cache.input_recorded = true;
        }
        if let Some(projected) = project_direct_type_parameter_path(
            expr,
            admitted.as_ref(),
            adts,
            current_module,
            uses,
            local_context,
        ) {
            return projected;
        }
        let direct_argument_contexts = std::mem::take(&mut cache.direct_argument_contexts);
        let (projected, direct_argument_contexts, ambiguous) = expression_admitted_context_fallback(
            expr,
            Rc::clone(&admitted),
            adts,
            current_module,
            uses,
            local_context,
            direct_argument_contexts,
        );
        cache.direct_argument_contexts = direct_argument_contexts;
        if ambiguous {
            clone_context_type(admitted.as_ref())
        } else {
            projected
        }
    }
}

#[derive(Clone, Copy)]
pub(crate) enum LocalContext {
    Complete,
    UnknownBearing,
    EmptyRecord,
}

fn project_direct_type_parameter_path(
    mut expr: &Expr,
    mut admitted: &Type,
    adts: &AdtRegistry,
    current_module: Option<&str>,
    uses: &[UseDecl],
    local_context: &dyn Fn(&str) -> Option<LocalContext>,
) -> Option<Type> {
    let mut frames = Vec::new();
    while let ExprKind::Call { callee, args } = &expr.kind {
        let Some((next_expr, next_admitted, type_index)) =
            direct_projection_step(callee, args, admitted, adts, current_module, uses)?
        else {
            break;
        };
        frames.push((admitted, type_index));
        expr = next_expr;
        admitted = next_admitted;
    }
    if frames.len() < 2 {
        return None;
    }
    record_context_retained(frames.len());
    let projected = expression_admitted_context_fallback(
        expr,
        Rc::new(clone_context_type(admitted)),
        adts,
        current_module,
        uses,
        local_context,
        HashMap::new(),
    )
    .0;
    rebuild_direct_projection(projected, frames)
}

fn direct_projection_step<'expr, 'ty>(
    callee: &'expr Expr,
    args: &'expr [Expr],
    admitted: &'ty Type,
    adts: &AdtRegistry,
    current_module: Option<&str>,
    uses: &[UseDecl],
) -> Option<Option<(&'expr Expr, &'ty Type, usize)>> {
    let ExprKind::NamePath { segments, .. } = &callee.kind else {
        return Some(None);
    };
    if args.len() != 1 {
        return Some(None);
    }
    let Some(constructor) = projection_constructor(adts, segments, current_module, uses) else {
        return Some(None);
    };
    let field = constructor.variant.payload_fields.first()?;
    let AdtPayloadType::TypeParameter(type_index) = field.ty else {
        return Some(None);
    };
    let admitted_args = unification::adt_args(admitted, constructor.descriptor)?;
    Some(Some((&args[0], admitted_args.get(type_index)?, type_index)))
}

fn projection_constructor<'registry>(
    adts: &'registry AdtRegistry,
    segments: &[String],
    current_module: Option<&str>,
    uses: &[UseDecl],
) -> Option<AdtConstructor<'registry>> {
    match adts.constructor(segments, current_module, uses) {
        ConstructorLookup::Found(constructor) => Some(constructor),
        ConstructorLookup::Ambiguous | ConstructorLookup::Missing => None,
    }
}

fn rebuild_direct_projection(mut projected: Type, frames: Vec<(&Type, usize)>) -> Option<Type> {
    for (admitted, projected_index) in frames.into_iter().rev() {
        let parts = adt_type_parts(admitted)?;
        let mut child = Some(projected);
        let args = parts
            .args
            .iter()
            .enumerate()
            .map(|(index, arg)| {
                if index == projected_index {
                    child.take().expect("one projected argument")
                } else {
                    clone_context_type(arg)
                }
            })
            .collect();
        projected = replace_adt_args(admitted, args);
    }
    Some(projected)
}

enum ProjectionTask<'expr, 'registry> {
    Evaluate(&'expr Expr, Rc<Type>),
    FinishList(Rc<Type>, usize),
    FinishDict(usize),
    FinishDirectCall {
        admitted: Rc<Type>,
        expected: Rc<Type>,
        type_index: usize,
    },
    FinishCall {
        admitted: Rc<Type>,
        constructor: AdtConstructor<'registry>,
        expected_args: Vec<Type>,
        affected: Vec<Vec<usize>>,
    },
}

type DirectArgumentContexts = HashMap<(*const Type, usize), (Rc<Type>, Rc<Type>)>;

struct ContextProjection<'expr, 'registry> {
    adts: &'registry AdtRegistry,
    current_module: Option<&'registry str>,
    uses: &'registry [UseDecl],
    local_context: &'registry dyn Fn(&str) -> Option<LocalContext>,
    local_contexts: HashMap<String, Option<LocalContext>>,
    direct_argument_contexts: DirectArgumentContexts,
    tasks: Vec<ProjectionTask<'expr, 'registry>>,
    results: Vec<Rc<Type>>,
    ambiguous_constructor: bool,
}

fn expression_admitted_context_fallback<'registry>(
    expr: &Expr,
    admitted_context: Rc<Type>,
    adts: &'registry AdtRegistry,
    current_module: Option<&'registry str>,
    uses: &'registry [UseDecl],
    local_context: &'registry dyn Fn(&str) -> Option<LocalContext>,
    direct_argument_contexts: DirectArgumentContexts,
) -> (Type, DirectArgumentContexts, bool) {
    ContextProjection {
        adts,
        current_module,
        uses,
        local_context,
        local_contexts: HashMap::new(),
        direct_argument_contexts,
        tasks: vec![ProjectionTask::Evaluate(expr, admitted_context)],
        results: Vec::new(),
        ambiguous_constructor: false,
    }
    .run()
}

impl<'expr, 'registry> ContextProjection<'expr, 'registry> {
    fn run(mut self) -> (Type, DirectArgumentContexts, bool) {
        while let Some(task) = self.tasks.pop() {
            self.record_retained_state(Some(&task));
            self.perform(task);
        }
        let projected = self
            .results
            .pop()
            .map(into_owned_type)
            .unwrap_or(Type::Unknown);
        (
            projected,
            self.direct_argument_contexts,
            self.ambiguous_constructor,
        )
    }

    fn perform(&mut self, task: ProjectionTask<'expr, 'registry>) {
        match task {
            ProjectionTask::Evaluate(expr, admitted) => self.evaluate(expr, admitted),
            ProjectionTask::FinishList(admitted, count) => self.finish_list(admitted, count),
            ProjectionTask::FinishDict(count) => self.finish_dict(count),
            ProjectionTask::FinishDirectCall {
                admitted,
                expected,
                type_index,
            } => self.finish_direct_call(admitted, expected, type_index),
            ProjectionTask::FinishCall {
                admitted,
                constructor,
                expected_args,
                affected,
            } => self.finish_call(admitted, constructor, expected_args, affected),
        }
    }

    fn evaluate(&mut self, expr: &'expr Expr, admitted: Rc<Type>) {
        record_context_classification_work(1);
        match &expr.kind {
            // Projection happens before branch-local bindings are introduced.
            // Pass the admitted context into the scope; its tail checker can
            // project against the actual local environment without confusing
            // a shadowing branch local with an outer binding of the same name.
            ExprKind::BranchBody { body, .. } => {
                if body
                    .iter()
                    .any(|line| matches!(line.kind, BodyLineKind::Let { .. }))
                {
                    self.results.push(admitted);
                } else if let Some(BodyLineKind::Expr { expr }) = body.last().map(|line| &line.kind)
                {
                    self.tasks.push(ProjectionTask::Evaluate(expr, admitted));
                } else {
                    self.results.push(Rc::new(Type::Unknown));
                }
            }
            ExprKind::List(items) => self.evaluate_list(items, admitted),
            ExprKind::Dict(entries) => self.evaluate_dict(entries, admitted),
            ExprKind::Record(fields) => self.results.push(if fields.is_empty() {
                admitted
            } else {
                Rc::new(Type::Unknown)
            }),
            ExprKind::NamePath { segments, .. } => self.evaluate_name(segments, admitted),
            ExprKind::Call { callee, args } => self.evaluate_call(callee, args, admitted),
            _ => self.results.push(Rc::new(Type::Unknown)),
        }
    }

    fn evaluate_list(&mut self, items: &'expr [Expr], admitted: Rc<Type>) {
        let Some(item_context) = adt_type_parts(admitted.as_ref())
            .and_then(|parts| parts.args.first())
            .map(|item| Rc::new(clone_context_type(item)))
        else {
            self.results.push(Rc::new(Type::Unknown));
            return;
        };
        if items.is_empty() {
            self.results.push(admitted);
            return;
        }
        self.tasks
            .push(ProjectionTask::FinishList(admitted, items.len()));
        for item in items.iter().rev() {
            self.tasks
                .push(ProjectionTask::Evaluate(item, Rc::clone(&item_context)));
        }
    }

    fn evaluate_dict(&mut self, entries: &'expr [veln_ast::DictEntry], admitted: Rc<Type>) {
        let Some((key_context, value_context)) = admitted.dict_parts() else {
            self.results.push(Rc::new(Type::Unknown));
            return;
        };
        let key_context = Rc::new(clone_context_type(key_context));
        let value_context = Rc::new(clone_context_type(value_context));
        if entries.is_empty() {
            self.results.push(admitted);
            return;
        }
        self.tasks.push(ProjectionTask::FinishDict(entries.len()));
        for entry in entries.iter().rev() {
            self.tasks.push(ProjectionTask::Evaluate(
                &entry.value,
                Rc::clone(&value_context),
            ));
            self.tasks.push(ProjectionTask::Evaluate(
                &entry.key,
                Rc::clone(&key_context),
            ));
        }
    }

    fn evaluate_name(&mut self, segments: &[String], admitted: Rc<Type>) {
        if let [name] = segments {
            let local = match self.local_contexts.get(name) {
                Some(local) => *local,
                None => {
                    let local = (self.local_context)(name);
                    self.local_contexts.insert(name.clone(), local);
                    local
                }
            };
            if let Some(local) = local {
                let requires = match local {
                    LocalContext::Complete => false,
                    LocalContext::UnknownBearing => true,
                    LocalContext::EmptyRecord => {
                        admitted.dict_parts().is_some()
                            && !crate::types::type_has_unknown(admitted.as_ref())
                    }
                };
                self.results.push(if requires {
                    admitted
                } else {
                    Rc::new(Type::Unknown)
                });
                return;
            }
        }
        let requires = match self
            .adts
            .constructor(segments, self.current_module, self.uses)
        {
            ConstructorLookup::Found(constructor) => {
                constructor.variant.payload_fields.is_empty()
                    && !constructor.descriptor.type_parameters.is_empty()
            }
            ConstructorLookup::Ambiguous => {
                self.ambiguous_constructor = true;
                false
            }
            ConstructorLookup::Missing => false,
        };
        self.results.push(if requires {
            admitted
        } else {
            Rc::new(Type::Unknown)
        });
    }

    fn evaluate_call(&mut self, callee: &Expr, args: &'expr [Expr], admitted: Rc<Type>) {
        let Some(constructor) = self.call_constructor(callee) else {
            self.results.push(Rc::new(Type::Unknown));
            return;
        };
        if let Some(type_index) = direct_payload_type_parameter(constructor, args.len())
            && let Some(expected) = self.direct_argument_context(&admitted, constructor, type_index)
        {
            self.tasks.push(ProjectionTask::FinishDirectCall {
                admitted,
                expected: Rc::clone(&expected),
                type_index,
            });
            self.tasks
                .push(ProjectionTask::Evaluate(&args[0], expected));
            return;
        }
        let Some(expected_args) = unification::adt_args(admitted.as_ref(), constructor.descriptor)
            .map(|args| args.iter().map(clone_context_type).collect::<Vec<_>>())
        else {
            self.results.push(Rc::new(Type::Unknown));
            return;
        };
        let (affected, payload_contexts) =
            payload_projection_contexts(constructor, args.len(), &expected_args);
        self.tasks.push(ProjectionTask::FinishCall {
            admitted,
            constructor,
            expected_args,
            affected,
        });
        for (arg, context) in args.iter().zip(payload_contexts).rev() {
            self.tasks
                .push(ProjectionTask::Evaluate(arg, Rc::new(context)));
        }
    }

    fn call_constructor(&mut self, callee: &Expr) -> Option<AdtConstructor<'registry>> {
        let ExprKind::NamePath { segments, .. } = &callee.kind else {
            return None;
        };
        match self
            .adts
            .constructor(segments, self.current_module, self.uses)
        {
            ConstructorLookup::Found(constructor) => Some(constructor),
            ConstructorLookup::Ambiguous => {
                self.ambiguous_constructor = true;
                None
            }
            ConstructorLookup::Missing => None,
        }
    }

    fn direct_argument_context(
        &mut self,
        admitted: &Rc<Type>,
        constructor: AdtConstructor<'_>,
        type_index: usize,
    ) -> Option<Rc<Type>> {
        let key = (Rc::as_ptr(admitted), type_index);
        if let Some((_, context)) = self.direct_argument_contexts.get(&key) {
            record_shared_context_reuse();
            return Some(Rc::clone(context));
        }
        let argument =
            unification::adt_args(admitted.as_ref(), constructor.descriptor)?.get(type_index)?;
        let context = Rc::new(clone_context_type(argument));
        self.direct_argument_contexts
            .insert(key, (Rc::clone(admitted), Rc::clone(&context)));
        Some(context)
    }

    fn finish_list(&mut self, admitted: Rc<Type>, count: usize) {
        let projected = self.results.split_off(self.results.len() - count);
        let mut required = Rc::new(Type::Unknown);
        for projected in projected {
            merge_projected_type_holes(&mut required, &projected);
        }
        self.results.push(if required.as_ref() != &Type::Unknown {
            Rc::new(replace_adt_args(
                admitted.as_ref(),
                vec![into_owned_type(required)],
            ))
        } else {
            Rc::new(Type::Unknown)
        });
    }

    fn finish_dict(&mut self, count: usize) {
        let projected = self.results.split_off(self.results.len() - count * 2);
        let mut required_key = Rc::new(Type::Unknown);
        let mut required_value = Rc::new(Type::Unknown);
        for pair in projected.as_chunks::<2>().0 {
            merge_projected_type_holes(&mut required_key, &pair[0]);
            merge_projected_type_holes(&mut required_value, &pair[1]);
        }
        self.results.push(
            if required_key.as_ref() != &Type::Unknown || required_value.as_ref() != &Type::Unknown
            {
                record_context_materialization(1);
                Rc::new(Type::dict(
                    into_owned_type(required_key),
                    into_owned_type(required_value),
                ))
            } else {
                Rc::new(Type::Unknown)
            },
        );
    }

    fn finish_call(
        &mut self,
        admitted: Rc<Type>,
        constructor: AdtConstructor<'registry>,
        expected_args: Vec<Type>,
        affected: Vec<Vec<usize>>,
    ) {
        let projected = self.results.split_off(self.results.len() - affected.len());
        let mut required_args = vec![Type::Unknown; expected_args.len()];
        let mut provided = vec![false; expected_args.len()];
        for (index, (projected, affected)) in projected.into_iter().zip(affected).enumerate() {
            mark_provided(&mut provided, &affected);
            if projected.as_ref() != &Type::Unknown {
                merge_payload_projection(constructor, index, &projected, &mut required_args);
            }
        }
        restore_unprovided(&mut required_args, &expected_args, provided);
        self.results
            .push(Rc::new(replace_adt_args(admitted.as_ref(), required_args)));
    }

    fn finish_direct_call(&mut self, admitted: Rc<Type>, expected: Rc<Type>, type_index: usize) {
        let projected = self.results.pop().expect("one direct payload projection");
        if Rc::ptr_eq(&projected, &expected) {
            record_shared_context_reuse();
            self.results.push(admitted);
            return;
        }
        let Some(parts) = adt_type_parts(admitted.as_ref()) else {
            self.results.push(Rc::new(Type::Unknown));
            return;
        };
        let mut projected = Some(into_owned_type(projected));
        let args = parts
            .args
            .iter()
            .enumerate()
            .map(|(index, argument)| {
                if index == type_index {
                    projected.take().expect("one direct projected argument")
                } else {
                    clone_context_type(argument)
                }
            })
            .collect();
        self.results
            .push(Rc::new(replace_adt_args(admitted.as_ref(), args)));
    }
}

fn direct_payload_type_parameter(
    constructor: AdtConstructor<'_>,
    payload_count: usize,
) -> Option<usize> {
    if payload_count != 1 || constructor.variant.payload_fields.len() != 1 {
        return None;
    }
    match constructor.variant.payload_fields[0].ty {
        AdtPayloadType::TypeParameter(type_index) => Some(type_index),
        AdtPayloadType::SelfType | AdtPayloadType::Concrete(_) => None,
    }
}

fn clone_context_type(ty: &Type) -> Type {
    #[cfg(test)]
    {
        let (cloned, owned_nodes) = crate::semantic_model::measure_type_clone_nodes(|| ty.clone());
        record_context_clone(owned_nodes);
        cloned
    }
    #[cfg(not(test))]
    {
        ty.clone()
    }
}
