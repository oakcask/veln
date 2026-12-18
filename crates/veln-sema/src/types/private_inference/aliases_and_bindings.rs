use super::*;
use crate::types::TypeParameterIdentityContext;
use crate::types::symbols::imported_function_is_visible;
use std::ops::{Deref, DerefMut};

mod defer_captures;
use defer_captures::DeferCaptures;
pub(crate) use defer_captures::NumericShapeCaptures;

mod reference_dependencies;
pub(crate) use reference_dependencies::ReferenceDependencies;
pub(crate) use reference_dependencies::numeric_shape_requires_scoped_discovery;

mod match_refinements;
use match_refinements::MatchRefinements;
pub(in crate::types) use match_refinements::{PlaceKey, PlaceRootKey};

#[derive(PartialEq, Eq)]
pub(super) struct PrivateReturnContext {
    pub(super) owner: Option<FunctionKey>,
    pub(super) annotation: String,
}

// A numeric probe imports only paths reachable from its referenced roots.
// Binding indices are local to the captured subset, never body indices.
pub(crate) enum NumericShapeRoot<'a> {
    Binding(usize),
    ModuleValue(crate::types::ModuleValueIdentity, &'a Type),
}

pub(crate) struct NumericShapePlace<'a> {
    pub(crate) root: NumericShapeRoot<'a>,
    pub(crate) fields: Vec<String>,
}

// Each row contains only contextual writes visible to that argument, keyed
// by indices in the disposable capture (not in the enclosing function).
pub(crate) type ScopedArgumentCompletions = Vec<Vec<(usize, Type)>>;

pub(crate) struct PrivateBindings {
    // Immutable syntax summaries survive subset remapping and type rollback.
    pub(crate) reference_dependencies: std::rc::Rc<ReferenceDependencies>,
    numeric_session: crate::semantic_model::BindingIdentity,
    numeric_revision: usize,
    type_write_revision: usize,
    // Caller scope survives lexical subsets; it is not the invoked scheme owner.
    caller: Option<FunctionKey>,
    caller_type_parameters: Option<std::rc::Rc<TypeParameterIdentityContext<'static>>>,
    pub(crate) is_module_value_initializer: bool,
    pub(super) return_context: Option<std::sync::Arc<PrivateReturnContext>>,
    pub(in crate::types) match_refinements: MatchRefinements,
    values: Vec<Binding>,
    defer_captures: DeferCaptures,
    has_builtin_callsite: bool,
    alias_members: BTreeMap<usize, Vec<usize>>,
    inference_transactions: Vec<(usize, usize)>,
    inference_changes: Vec<(usize, Type)>,
}

impl PrivateBindings {
    pub(super) fn type_write_revision(&self) -> usize {
        self.type_write_revision
    }
    pub(super) fn has_builtin_callsite(&self) -> bool {
        self.has_builtin_callsite
    }

    pub(super) fn numeric_input_stamp(
        &self,
    ) -> (crate::semantic_model::BindingIdentity, usize, usize, usize) {
        (
            self.numeric_session.clone(),
            self.numeric_revision,
            self.match_refinements.numeric_revision(),
            self.defer_captures.revision.get(),
        )
    }

    pub(crate) fn caller_type_parameters(
        &self,
    ) -> Option<std::rc::Rc<TypeParameterIdentityContext<'static>>> {
        self.caller_type_parameters.clone()
    }

    pub(crate) fn caller(&self) -> Option<&FunctionKey> {
        self.caller.as_ref()
    }

    pub(in crate::types) fn set_monomorphic_caller(&mut self, caller: FunctionKey) {
        self.numeric_revision += 1;
        self.caller = Some(caller);
        self.caller_type_parameters = None;
    }

    // Both full-body inference and numeric snapshots need the lexical caller's
    // scope. Keep this separate from preparing body-wide defer captures: a
    // numeric query imports only its referenced subset, not the whole body.
    fn initialize_function_context(&mut self, function: &Function) {
        self.caller = function_key(function);
        self.caller_type_parameters = (!function.type_binders.is_empty())
            .then(|| std::rc::Rc::new(TypeParameterIdentityContext::for_function(function)));
        self.return_context = function.return_type.as_deref().map(|annotation| {
            std::sync::Arc::new(PrivateReturnContext {
                owner: function_key(function),
                annotation: annotation.to_owned(),
            })
        });
        self.has_builtin_callsite = function.callsite.is_some();
    }

    pub(crate) fn for_function(function: &Function) -> Self {
        let mut bindings = Self::without_builtin(Vec::new());
        bindings.initialize_function_context(function);
        bindings.defer_captures.prepare_body(&function.body);
        bindings
    }

    pub(crate) fn for_numeric_shape(
        function: &Function,
        values: Vec<(usize, Binding, Option<usize>)>,
        defer_boundaries: Vec<usize>,
        captures: &mut NumericShapeCaptures,
    ) -> Self {
        let (values, captured) = values
            .into_iter()
            .map(|(_index, binding, at)| {
                let identity = binding.identity.clone();
                (binding, (identity, at))
            })
            .unzip::<_, _, Vec<_>, Vec<_>>();
        let mut bindings = Self::without_builtin(values);
        bindings.defer_captures =
            DeferCaptures::from_snapshot(captured, defer_boundaries, captures);
        bindings.initialize_function_context(function);
        bindings
    }

    pub(crate) fn capture_numeric_shape_places(
        &mut self,
        bindings: Vec<(usize, NumericShapePlace<'_>, bool)>,
        refinements: Vec<(NumericShapePlace<'_>, Type)>,
    ) {
        self.match_refinements
            .capture_numeric_shape_places(bindings, refinements);
        for (index, binding) in self.values.iter_mut().enumerate() {
            binding.stable_place = Some(self.match_refinements.binding_place(index));
        }
    }

    pub(crate) fn without_builtin(values: Vec<Binding>) -> Self {
        let mut bindings = Self {
            reference_dependencies: Default::default(),
            numeric_session: Default::default(),
            numeric_revision: 0,
            type_write_revision: 0,
            caller: None,
            caller_type_parameters: None,
            is_module_value_initializer: false,
            return_context: None,
            match_refinements: MatchRefinements::from_bindings(&values),
            defer_captures: DeferCaptures::default(),
            values,
            has_builtin_callsite: false,
            alias_members: BTreeMap::new(),
            inference_transactions: Vec::new(),
            inference_changes: Vec::new(),
        };
        for (index, binding) in bindings.values.iter_mut().enumerate() {
            bindings.defer_captures.push();
            binding.stable_place = Some(bindings.match_refinements.binding_place(index));
        }
        // Captured subsets have their own indices. Preserve equivalence, not
        // group numbers from the source environment.
        let mut groups = BTreeMap::new();
        for (index, binding) in bindings.values.iter_mut().enumerate() {
            if let Some(group) = binding.transparent_alias_group {
                let local = *groups.entry(group).or_insert(index);
                binding.transparent_alias_group = Some(local);
                bindings.alias_members.entry(local).or_default().push(index);
            }
        }
        bindings
    }

    pub(crate) fn push(&mut self, mut binding: Binding) {
        self.numeric_revision += 1;
        self.match_refinements.push(&binding);
        binding.stable_place = Some(self.match_refinements.binding_place(self.values.len()));
        self.values.push(binding);
        self.defer_captures.push();
    }

    pub(crate) fn extend(&mut self, bindings: impl IntoIterator<Item = Binding>) {
        for binding in bindings {
            self.push(binding);
        }
    }

    pub(crate) fn visible_index(&self, name: &str) -> Option<usize> {
        self.match_refinements.visible_index(name)
    }

    pub(crate) fn truncate(&mut self, len: usize) {
        if len == self.values.len() {
            return;
        }
        self.numeric_revision += 1;
        self.match_refinements.truncate(&self.values, len);
        for index in (len..self.values.len()).rev() {
            if let Some(group) = self.values[index].transparent_alias_group {
                let members = self
                    .alias_members
                    .get_mut(&group)
                    .expect("private alias group");
                assert_eq!(members.pop(), Some(index));
                if members.is_empty() {
                    self.alias_members.remove(&group);
                }
            }
        }
        self.values.truncate(len);
        self.defer_captures.truncate(len);
    }

    // Only transparent monotype aliases share completion. A selected scheme
    // value is a new monotype and must never complete its declaration scheme.
    pub(crate) fn link_monotype_alias(&mut self, index: usize, source: Option<usize>) {
        let Some(source) = source else { return };
        self.numeric_revision += 1;
        if self.values[source].generic_scheme.is_some() {
            return;
        }
        // Preserve stable identity through capture subsets too. This does not
        // expand completion groups to complete values (or their cache keys).
        if crate::type_relations::is_assignable(&self.values[index].ty, &self.values[source].ty) {
            let place = self.match_refinements.binding_place(source);
            self.link_match_refinement_alias(index, place);
        }
        if !monotype_needs_context(&self.values[source].ty) {
            return;
        }
        let group = self.values[source]
            .transparent_alias_group
            .unwrap_or_else(|| {
                self.values[source].transparent_alias_group = Some(source);
                self.alias_members.insert(source, vec![source]);
                source
            });
        self.values[index].transparent_alias_group = Some(group);
        self.alias_members.get_mut(&group).unwrap().push(index);
    }

    pub(in crate::types) fn link_match_refinement_alias(&mut self, index: usize, place: usize) {
        self.match_refinements.link(index, place);
        self.values[index].stable_place = Some(place);
    }

    pub(super) fn alias_group_members(&self, group: usize) -> &[usize] {
        &self.alias_members[&group]
    }

    pub(crate) fn transparent_local_index(&self, expr: &Expr) -> Option<usize> {
        match &expr.kind {
            ExprKind::NamePath { segments, .. } if segments.len() == 1 => {
                self.visible_index(&segments[0])
            }
            _ => None,
        }
    }

    pub(crate) fn begin_inference_transaction(&mut self) {
        self.inference_transactions
            .push((self.inference_changes.len(), self.values.len()));
    }

    pub(crate) fn inference_transaction_has_changes(&self) -> bool {
        self.inference_transactions
            .last()
            .is_some_and(|(start, _)| self.inference_changes.len() > *start)
    }

    pub(super) fn inference_change_count(&self) -> usize {
        self.inference_changes.len()
    }

    // Recover only the completed types read by each argument's last query.
    // The journal stores the old type at each write, so the first write at
    // or after the argument's start gives its type at that boundary. Retain
    // no full snapshots and do not replay a retry's writes in source order.
    pub(super) fn scoped_argument_completions(
        &mut self,
        arguments: &[&Expr],
        before: &[Option<usize>],
    ) -> ScopedArgumentCompletions {
        let (start, _) = *self
            .inference_transactions
            .last()
            .expect("argument transaction");
        let mut edits = BTreeMap::<usize, Vec<(usize, &Type)>>::new();
        for (offset, (index, old)) in self.inference_changes[start..].iter().enumerate() {
            edits.entry(*index).or_default().push((start + offset, old));
        }
        let result = if edits.is_empty() {
            Vec::new()
        } else {
            arguments
                .iter()
                .zip(before)
                .map(|(arg, before)| {
                    let Some(before) = before else {
                        return Vec::new();
                    };
                    referenced_binding_indices([*arg], self)
                        .filter_map(|index| {
                            let writes = edits.get(&index)?;
                            let next = writes.partition_point(|(position, _)| position < before);
                            (next > 0).then(|| {
                                let ty = writes.get(next).map_or(&self[index].ty, |(_, ty)| *ty);
                                (index, ty.clone())
                            })
                        })
                        .collect()
                })
                .collect()
        };
        self.rollback_inference_transaction();
        result
    }

    pub(crate) fn set_inferred_type(&mut self, index: usize, ty: Type) {
        if let Some(group) = self.values[index].transparent_alias_group {
            // Visit only this equivalence class, not all visible bindings.
            for member in 0..self.alias_members[&group].len() {
                let member = self.alias_members[&group][member];
                let mut completed = self.values[member].ty.clone();
                if empty_record_dictionary_context(&completed, Some(&ty)).is_some() {
                    completed = ty.clone();
                } else {
                    adt::merge_type_holes(&mut completed, &ty);
                }
                self.set_single_inferred_type(member, completed);
            }
        } else {
            self.set_single_inferred_type(index, ty);
        }
    }

    fn set_single_inferred_type(&mut self, index: usize, ty: Type) {
        if self.values[index].ty == ty {
            return;
        }
        if self
            .inference_transactions
            .last()
            .is_some_and(|(_, binding_count)| index < *binding_count)
        {
            self.inference_changes
                .push((index, self.values[index].ty.clone()));
        }
        self.numeric_revision += 1;
        self.type_write_revision += 1;
        self.values[index].ty = ty;
    }

    pub(crate) fn commit_inference_transaction(&mut self) {
        let (start, _) = self
            .inference_transactions
            .pop()
            .expect("private binding inference transaction");
        if let Some((_, parent_binding_count)) = self.inference_transactions.last() {
            let changes = self.inference_changes.split_off(start);
            self.inference_changes.extend(
                changes
                    .into_iter()
                    .filter(|(index, _)| index < parent_binding_count),
            );
        } else {
            self.inference_changes.clear();
        }
    }

    pub(crate) fn rollback_inference_transaction(&mut self) {
        let (start, _) = self
            .inference_transactions
            .pop()
            .expect("private binding inference transaction");
        let changes = self.inference_changes.split_off(start);
        if !changes.is_empty() {
            self.numeric_revision += 1;
        }
        for (index, ty) in changes.into_iter().rev() {
            self.type_write_revision += 1;
            self.values[index].ty = ty;
        }
    }
}

impl Deref for PrivateBindings {
    type Target = Vec<Binding>;

    fn deref(&self) -> &Self::Target {
        &self.values
    }
}

impl DerefMut for PrivateBindings {
    fn deref_mut(&mut self) -> &mut Self::Target {
        // Direct mutable binding access must invalidate prepared inputs too.
        self.numeric_revision += 1;
        self.type_write_revision += 1;
        &mut self.values
    }
}

pub(crate) fn function_body_param_type(param: &veln_ast::Param) -> Type {
    let ty = parse_type_or_unknown(param.ty.as_deref());
    if param.is_variadic {
        Type::list(ty)
    } else {
        ty
    }
}

pub(crate) fn function_parameter_bindings(function: &Function) -> PrivateBindings {
    let mut bindings = PrivateBindings::for_function(function);
    if function.callsite.is_some() {
        bindings.push(Binding::builtin_callsite());
    }
    bindings.extend(
        function
            .params
            .iter()
            .filter(|param| {
                valid_value_binding_name(&param.name)
                    && !(function.callsite.is_some() && param.name == "callsite")
            })
            .map(|param| Binding::new(param.name.clone(), function_body_param_type(param))),
    );
    bindings
}

pub(crate) fn function_signature_path<'a>(
    segments: &[String],
    uses: &[UseDecl],
    functions: &'a [FunctionSignature],
    current_module: Option<&str>,
    current_package: Option<&str>,
    companion_access_targets: &BTreeMap<String, String>,
) -> Option<&'a FunctionSignature> {
    match segments {
        [name] => functions.iter().find(|function| {
            function.name == *name
                && function.package_name.as_deref() == current_package
                && function.module_name.as_deref() == current_module
        }),
        [_, .., name] => {
            let use_decl = imported_use_for_path_in_owner(
                uses,
                &segments[..segments.len() - 1],
                current_module,
                current_package,
            )?;
            let module_name = use_decl.name.as_str();
            functions.iter().find(|function| {
                function.name == *name
                    && function.module_name.as_deref() == Some(module_name)
                    && imported_function_is_visible(
                        function,
                        use_decl,
                        current_module,
                        Some(companion_access_targets),
                    )
            })
        }
        _ => None,
    }
}

// A read-only expression probe needs only the lexical values it can reference.
// Capture the nearest binding once per name, not the entire visible environment.
// Nested declarations still shadow these captures in the normal scoped checker.
pub(crate) fn referenced_private_bindings(
    expr: &Expr,
    bindings: &PrivateBindings,
) -> PrivateBindings {
    capture_private_bindings([expr], bindings)
}

// Copy only referenced lexical values, but retain their scoped read facts.
// Completion still belongs to the captured monotypes, not these refinements.
pub(crate) fn capture_private_bindings<'e>(
    exprs: impl IntoIterator<Item = &'e Expr>,
    bindings: &PrivateBindings,
) -> PrivateBindings {
    let mut indices = referenced_binding_indices(exprs, bindings).collect::<Vec<_>>();
    // Preserve lexical order so every active defer boundary remains a prefix
    // after subset remapping (referenced names are discovered in name order).
    indices.sort_unstable();
    let mut captured = PrivateBindings::without_builtin(
        indices
            .iter()
            .map(|&index| {
                #[cfg(test)]
                crate::operator_rules::record_numeric_capture_work();
                bindings[index].clone()
            })
            .collect(),
    );
    captured.reference_dependencies = bindings.reference_dependencies.clone();
    captured.has_builtin_callsite = bindings.has_builtin_callsite;
    captured.defer_captures = bindings.defer_captures.capture(&indices);
    captured.return_context = bindings.return_context.clone();
    captured.caller = bindings.caller.clone();
    captured.caller_type_parameters = bindings.caller_type_parameters.clone();
    captured.is_module_value_initializer = bindings.is_module_value_initializer;
    bindings
        .match_refinements
        .capture_into(&indices, &mut captured.match_refinements);
    for (index, binding) in captured.values.iter_mut().enumerate() {
        binding.stable_place = Some(captured.match_refinements.binding_place(index));
    }
    captured
}

// Capture once for the whole call, but only if lexical completion is needed.
// Rebuild group indices together so two argument names retain their identity.
pub(crate) fn incomplete_effect_call_bindings(
    args: &[&Expr],
    bindings: &PrivateBindings,
) -> Option<PrivateBindings> {
    effect_call_needs_local_completion(args, bindings)
        .then(|| capture_private_bindings(args.iter().copied(), bindings))
}

// Testing eligibility must not construct the disposable binding graph. The
// private checker already owns a journal and only needs this predicate.
pub(super) fn effect_call_needs_local_completion(
    args: &[&Expr],
    bindings: &PrivateBindings,
) -> bool {
    !bindings.is_empty()
        && referenced_binding_indices(args.iter().copied(), bindings).any(|index| {
            let binding = &bindings[index];
            binding.generic_scheme.is_none() && monotype_needs_context(&binding.ty)
        })
}

pub(super) fn referenced_binding_indices<'e>(
    exprs: impl IntoIterator<Item = &'e Expr>,
    bindings: &PrivateBindings,
) -> impl Iterator<Item = usize> {
    let names = exprs
        .into_iter()
        .flat_map(|expr| {
            bindings
                .reference_dependencies
                .capture_names(expr)
                .iter()
                .cloned()
                .collect::<Vec<_>>()
        })
        .collect::<BTreeSet<_>>();
    names
        .into_iter()
        .filter_map(|name| bindings.visible_index(&name))
}

pub(crate) fn collect_pattern_bindings(
    pattern: &Pattern,
    ty: &Type,
    bindings: &mut PrivateBindings,
) {
    collect_let_pattern_bindings(pattern, ty, None, bindings);
}

pub(crate) fn collect_let_pattern_bindings(
    pattern: &Pattern,
    ty: &Type,
    private_function_value: Option<FunctionKey>,
    bindings: &mut PrivateBindings,
) {
    match &pattern.kind {
        PatternKind::Binding(name) => {
            if valid_value_binding_name(name) && !is_rejected_callsite_binding(name, bindings) {
                bindings.push(match private_function_value {
                    Some(target) => {
                        Binding::private_function_value(name.clone(), ty.clone(), target)
                    }
                    None => Binding::new(name.clone(), ty.clone()),
                });
            }
        }
        PatternKind::Record(fields) => {
            for field in fields {
                let field_ty = ty.record_field(&field.name).unwrap_or(&Type::Unknown);
                collect_let_pattern_bindings(&field.pattern, field_ty, None, bindings);
            }
        }
        PatternKind::Wildcard
        | PatternKind::StringLiteral(_)
        | PatternKind::IntLiteral(_)
        | PatternKind::FloatLiteral { .. }
        | PatternKind::BoolLiteral(_)
        | PatternKind::Unit
        | PatternKind::Constructor { .. } => {}
    }
}

pub(crate) fn is_rejected_callsite_binding(name: &str, bindings: &PrivateBindings) -> bool {
    if name != "callsite" {
        return false;
    }
    #[cfg(test)]
    private_inference_counters::record_callsite_builtin_presence_step();
    bindings.has_builtin_callsite
}

// Scheme eligibility is a declaration fact, not a type-shape heuristic. A
// monotype local or parameter with the same callable shape never regains binders.
pub(crate) fn private_transparent_generic_scheme(
    expr: &Expr,
    bindings: &PrivateBindings,
    current_module: Option<&str>,
    current_package: Option<&str>,
    uses: &[UseDecl],
    signatures: Option<&FunctionSignatureMap>,
) -> Option<std::sync::Arc<FunctionSignature>> {
    bindings.record_defer_reference(expr);
    let ExprKind::NamePath { segments, .. } = &expr.kind else {
        return None;
    };
    if let [name] = segments.as_slice()
        && let Some(binding) = bindings.iter().rev().find(|binding| binding.name == *name)
    {
        return binding.generic_scheme.clone();
    }
    let signatures = signatures?;
    let function = private_call_site_declared_signature(
        segments,
        current_module,
        current_package,
        uses,
        signatures,
    )?;
    signatures
        .explicit_calls
        .supports_scheme(function)
        .then(|| std::sync::Arc::new(function.clone()))
}

// An empty record has no unknown holes, but a concrete dictionary context can
// still choose its collection shape. Do not equate hole-free with completed.
pub(crate) fn monotype_needs_context(ty: &Type) -> bool {
    ty.contains_unknown() || matches!(ty, Type::Record(fields) if fields.is_empty())
}

pub(crate) fn empty_record_dictionary_context<'a>(
    current: &Type,
    expected: Option<&'a Type>,
) -> Option<&'a Type> {
    expected.filter(|expected| {
        matches!(current, Type::Record(fields) if fields.is_empty())
            && expected.dict_parts().is_some()
            && !expected.contains_unknown()
    })
}

pub(super) fn infer_private_local_name_type(
    index: usize,
    expected: Option<&Type>,
    bindings: &mut PrivateBindings,
    adts: &AdtRegistry,
    explicit: Option<&crate::call_resolution::generic::ExplicitCallTypes>,
) -> Type {
    if let Some(function) = &bindings[index].generic_scheme {
        // A retained joint scheme is callable only with explicit ordinary types.
        if !explicit.is_some_and(|explicit| explicit.supports_inference(function)) {
            return Type::Unknown;
        }
        return crate::call_resolution::generic::function_value_inference_type(
            function, expected, adts,
        )
        .unwrap_or(Type::Unknown);
    }
    if let Some(refinement) = bindings.match_refinements.for_binding(index) {
        return private_refinement_presentation(&bindings[index].ty, refinement);
    }
    let current = bindings[index].ty.clone();
    if let Some(expected) = empty_record_dictionary_context(&current, expected) {
        bindings.set_inferred_type(index, expected.clone());
        return expected.clone();
    }
    if current.contains_unknown()
        && let Some(expected) = expected
        && !expected.contains_unknown()
    {
        let mut constrained = current;
        adt::merge_type_holes(&mut constrained, expected);
        bindings.set_inferred_type(index, constrained.clone());
        return constrained;
    }
    current
}

// Preserve a narrower written presentation, just as body-checker alias reads
// do. A shared arm fact must never widen an already refined member.
pub(in crate::types) fn private_refinement_presentation(presentation: &Type, fact: &Type) -> Type {
    let Type::VariantRefinement {
        identity,
        args,
        variants,
        ..
    } = fact
    else {
        return presentation.clone();
    };
    match presentation {
        Type::Named {
            name,
            identity: own_identity,
            args: own_args,
        }
        | Type::VariantRefinement {
            name,
            identity: own_identity,
            args: own_args,
            ..
        } if own_identity == identity && own_args == args => {
            if let Type::VariantRefinement {
                variants: own_variants,
                ..
            } = presentation
                && own_variants.len() <= variants.len()
            {
                return presentation.clone();
            }
            Type::resolved_variant_refinement_shared(
                name.clone(),
                identity.clone(),
                args.to_vec(),
                std::sync::Arc::clone(variants),
            )
        }
        _ => presentation.clone(),
    }
}

#[cfg(test)]
pub(crate) mod private_inference_counters;
