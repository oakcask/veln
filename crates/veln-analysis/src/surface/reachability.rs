use std::cell::{OnceCell, RefCell};
use std::collections::{HashMap, HashSet};

use veln_ast::{
    BodyLine, BodyLineKind, Expr, ExprKind, Function, FunctionKind, Pattern, PatternKind,
    PublicAliasKind, SurfaceModule, UseDecl, Visibility,
};
use veln_project::{classify_companion_source, companion_access_target};
use veln_source::{SourceFile, SourceSpan};
use veln_syntax::{TokenKind, lex};

mod call_resolution;
mod callee_collection;
mod index;
mod recovery_collection;
mod recovery_index;
mod recovery_resolution;
mod targets;

use call_resolution::*;
use callee_collection::*;
pub(crate) use index::ReachabilityCache;
use index::{FunctionTargetIndex, ImportSelectionIndex, ReachabilityIndex, ReachabilityInputs};
use recovery_index::*;
use recovery_resolution::*;
use targets::*;

struct LocalNameBinding(String);

type ImportOwner = veln_ast::ResolvedImportOwner;
type BlockedImportAliases = HashSet<(ImportOwner, String)>;
type BlockedExactImportPaths = HashSet<(ImportOwner, String)>;

struct BlockedImports {
    aliases: BlockedImportAliases,
    exact_paths: BlockedExactImportPaths,
}

fn use_decl_key(use_decl: &UseDecl) -> usize {
    std::ptr::from_ref(use_decl) as usize
}

fn use_decl_exact_paths(use_decl: &UseDecl) -> Vec<String> {
    use_decl.exact_paths()
}

#[cfg(test)]
pub(crate) fn reachable_entry_module(
    module: &SurfaceModule,
    entry: &str,
    entry_kind: FunctionKind,
) -> SurfaceModule {
    reachable_entry_module_with_cache(module, entry, entry_kind, &ReachabilityCache::default())
}

#[cfg(test)]
pub(crate) fn reachable_entry_module_with_cache(
    module: &SurfaceModule,
    entry: &str,
    entry_kind: FunctionKind,
    cache: &ReachabilityCache,
) -> SurfaceModule {
    let inputs = ReachabilityInputs::combined(module);
    reachable_module_for_inputs(inputs, entry, entry_kind, &cache.function_targets, cache)
}

#[cfg(test)]
pub(crate) fn reachable_function_count(
    module: &SurfaceModule,
    entry: &str,
    entry_kind: FunctionKind,
) -> usize {
    let inputs = ReachabilityInputs::combined(module);
    let reachability_index = reachable_function_targets(&inputs);
    let companion_access_targets = companion_function_access_targets(&inputs);
    reachable_functions(
        &inputs,
        entry,
        entry_kind,
        &reachability_index,
        &companion_access_targets,
        &ReachabilityCache::default(),
    )
    .len()
}

pub(crate) fn reachable_entry_module_with_standard_cache(
    standard_module: &SurfaceModule,
    application_module: &SurfaceModule,
    entry: &str,
    entry_kind: FunctionKind,
    cache: &ReachabilityCache,
) -> SurfaceModule {
    let inputs = ReachabilityInputs::separated(standard_module, application_module);
    reachable_module_for_inputs(
        inputs,
        entry,
        entry_kind,
        &cache.separated_function_targets,
        cache,
    )
}

fn reachable_module_for_inputs(
    inputs: ReachabilityInputs<'_>,
    entry: &str,
    entry_kind: FunctionKind,
    target_cache: &OnceCell<ReachabilityIndex>,
    cache: &ReachabilityCache,
) -> SurfaceModule {
    let reachability_index = target_cache.get_or_init(|| reachable_function_targets(&inputs));
    let companion_access_targets = companion_function_access_targets(&inputs);
    let reachable = reachable_functions(
        &inputs,
        entry,
        entry_kind,
        reachability_index,
        &companion_access_targets,
        cache,
    );
    module_with_reachable_functions(&inputs, &reachable, reachability_index)
}

fn reachable_function_targets(inputs: &ReachabilityInputs<'_>) -> ReachabilityIndex {
    let mut function_targets = function_targets(inputs);
    let aliases = function_alias_targets(inputs, &function_targets);
    function_targets.extend(aliases.targets);
    ReachabilityIndex::new(inputs, function_targets, aliases.dependencies)
}

fn function_targets(inputs: &ReachabilityInputs<'_>) -> Vec<FunctionTarget> {
    inputs
        .functions()
        .filter(|function| function.kind == FunctionKind::Function)
        .filter_map(function_target)
        .collect()
}

fn function_target(function: &Function) -> Option<FunctionTarget> {
    let name = function.name.clone()?;
    let recovery = !name.as_bytes().first().is_some_and(u8::is_ascii_lowercase);
    Some(FunctionTarget {
        name: name.clone(),
        module_name: function.module_name.clone(),
        package_name: function.package_name.clone(),
        target_name: name,
        target_module_name: function.module_name.clone(),
        target_package_name: function.package_name.clone(),
        target_node_id: function.node_id,
        visibility: function.visibility,
        shape: function_shape(function),
        bare_importable: true,
        requires_public_import: false,
        recovery,
        alias: None,
    })
}

fn function_shape(function: &Function) -> FunctionShape {
    let mut fixed_arity = 0usize;
    let mut variadic = None;
    for param in &function.params {
        if param.is_variadic {
            variadic = param.ty.clone();
        } else {
            fixed_arity += 1;
        }
    }
    FunctionShape {
        fixed_arity,
        variadic,
    }
}

fn reachable_functions(
    inputs: &ReachabilityInputs<'_>,
    entry: &str,
    entry_kind: FunctionKind,
    reachability_index: &ReachabilityIndex,
    companion_access_targets: &HashMap<String, String>,
    cache: &ReachabilityCache,
) -> HashSet<ReachableFunction> {
    let callee_inputs = CalleeCollectionInputs::new(inputs);
    let mut reachable = HashSet::<ReachableFunction>::new();
    let mut stack = vec![ReachableFunction {
        kind: entry_kind,
        name: entry.to_string(),
        module_name: None,
        package_name: None,
        node_id: None,
        alias: None,
    }];

    while let Some(key) = stack.pop() {
        #[cfg(test)]
        reachability_counters::record_callee_membership();
        if !reachable.insert(key.clone()) {
            continue;
        }
        let cached_callees = cache.direct_callees.borrow().get(&key).cloned();
        let callees = cached_callees.unwrap_or_else(|| {
            let callees = reachability_index
                .function_refs(&key)
                .iter()
                .map(|function_ref| {
                    #[cfg(test)]
                    reachability_counters::record_function_lookup_scan();
                    inputs.function(*function_ref)
                })
                .filter(|function| {
                    key.node_id
                        .is_none_or(|node_id| function.node_id == node_id)
                })
                .flat_map(|function| {
                    direct_function_callees(
                        function,
                        &callee_inputs,
                        &reachability_index.function_targets,
                        companion_access_targets,
                    )
                })
                .collect::<Vec<_>>();
            cache
                .direct_callees
                .borrow_mut()
                .insert(key.clone(), callees.clone());
            callees
        });
        for callee in callees {
            #[cfg(test)]
            reachability_counters::record_callee_membership();
            if !reachable.contains(&callee) {
                stack.push(callee);
            }
        }
    }
    reachable
}

fn module_with_reachable_functions(
    inputs: &ReachabilityInputs<'_>,
    reachable: &HashSet<ReachableFunction>,
    index: &ReachabilityIndex,
) -> SurfaceModule {
    let mut functions = materialize_reachable_functions(inputs, reachable);
    let reachable_aliases = reachable_alias_closure(reachable, index);
    let reachable_invalid_name_spans = reachable_invalid_name_spans(inputs, &functions);
    functions.extend(materialize_quarantined_import_proof_functions(
        inputs,
        &functions,
        &reachable_invalid_name_spans,
    ));
    let uses = inputs.cloned_uses();
    SurfaceModule {
        module: inputs.module_header(),
        uses,
        aliases: materialize_reachable_aliases(
            inputs,
            &reachable_aliases,
            &reachable_invalid_name_spans,
        ),
        effects: inputs.cloned_declarations(|module| &module.effects),
        handlers: inputs
            .cloned_declarations(|module| &module.handlers)
            .into_iter()
            .filter(|handler| {
                reachable_invalid_name_spans
                    .iter()
                    .any(|span| span.is_handler_declaration(handler))
            })
            .collect(),
        types: inputs.cloned_declarations(|module| &module.types),
        schemas: inputs.cloned_declarations(|module| &module.schemas),
        module_values: inputs.cloned_declarations(|module| &module.module_values),
        functions,
        invalid_names: materialize_reachable_invalid_names(inputs, &reachable_invalid_name_spans),
    }
}

fn alias_is_needed_for_reachable_module(
    alias: &veln_ast::PublicAlias,
    reachable_aliases: &HashSet<ReachableFunctionAlias>,
) -> bool {
    alias.kind != PublicAliasKind::Function
        || alias.name.as_ref().is_some_and(|name| {
            reachable_aliases.contains(&ReachableFunctionAlias {
                name: name.clone(),
                module_name: alias.module_name.clone(),
                package_name: alias.package_name.clone(),
                node_id: alias.node_id,
            })
        })
}

fn reachable_function_aliases(
    reachable: &HashSet<ReachableFunction>,
) -> HashSet<ReachableFunctionAlias> {
    reachable
        .iter()
        .filter_map(|function| function.alias.clone())
        .collect()
}

fn declaration_contains_invalid_name(
    declaration: &SourceSpan,
    invalid_names: &[veln_ast::InvalidName],
) -> bool {
    invalid_names
        .iter()
        .any(|invalid| span_contains(declaration, &invalid.span))
}

fn invalid_name_is_reachable(
    invalid: &veln_ast::InvalidName,
    reachable_spans: &[ReachableInvalidNameSpan],
) -> bool {
    if invalid.occurrence == veln_ast::NameOccurrence::PathSegment {
        return reachable_spans.iter().any(|reachable| {
            matches!(reachable, ReachableInvalidNameSpan::Name(span) if span == &invalid.span)
        });
    }
    if let Some(span) = &invalid.enclosing_function_span {
        return reachable_spans
            .iter()
            .any(|reachable| reachable.is_declaration(span));
    }
    reachable_spans.iter().any(|reachable| match reachable {
        ReachableInvalidNameSpan::Declaration(span)
        | ReachableInvalidNameSpan::HandlerDeclaration { span, .. } => {
            span_contains(span, &invalid.span)
        }
        ReachableInvalidNameSpan::Name(span) => span == &invalid.span,
    })
}

fn reachable_invalid_name_spans(
    inputs: &ReachabilityInputs<'_>,
    functions: &[Function],
) -> Vec<ReachableInvalidNameSpan> {
    let mut selector = ReachableInvalidNameSelector::new(inputs);
    let mut spans = Vec::new();
    spans.extend(
        functions
            .iter()
            .map(|function| function.span.clone())
            .map(ReachableInvalidNameSpan::Declaration),
    );
    for function in functions {
        selector.collect_function(function, &mut spans);
    }
    dedup_reachable_invalid_name_spans(&mut spans);
    spans
}

fn materialize_reachable_functions(
    inputs: &ReachabilityInputs<'_>,
    reachable: &HashSet<ReachableFunction>,
) -> Vec<Function> {
    let aliased_targets = reachable
        .iter()
        .filter(|function| function.alias.is_some())
        .map(|function| {
            (
                function.kind,
                function.package_name.as_deref(),
                function.module_name.as_deref(),
                function.name.as_str(),
                function.node_id,
            )
        })
        .collect::<HashSet<_>>();
    inputs
        .functions()
        .filter(|function| {
            function.name.as_ref().is_some_and(|name| {
                directly_reachable_function(function, name, reachable)
                    || aliased_targets.contains(&(
                        function.kind,
                        function.package_name.as_deref(),
                        function.module_name.as_deref(),
                        name.as_str(),
                        Some(function.node_id),
                    ))
            })
        })
        .inspect(|_function| {
            #[cfg(test)]
            if !_function.body.is_empty() {
                reachability_counters::record_materialized_function_body();
            }
        })
        .cloned()
        .collect()
}

fn materialize_quarantined_import_proof_functions(
    inputs: &ReachabilityInputs<'_>,
    reachable_functions: &[Function],
    reachable_invalid_name_spans: &[ReachableInvalidNameSpan],
) -> Vec<Function> {
    let quarantined_modules = inputs
        .invalid_uses_with_segments()
        .filter(|(_, invalid_segments)| {
            invalid_segments.iter().any(|invalid| {
                let span = ReachableInvalidNameSpan::Name(invalid.span.clone());
                reachable_invalid_name_spans
                    .iter()
                    .any(|reachable| reachable == &span)
            })
        })
        .map(|(use_decl, _)| use_decl.name.as_str())
        .collect::<HashSet<_>>();
    if quarantined_modules.is_empty() {
        return Vec::new();
    }
    inputs
        .functions()
        .filter(|function| {
            function.kind == FunctionKind::Function
                && function.visibility == Visibility::Public
                && function.module_name.as_deref().is_some_and(|module_name| {
                    quarantined_modules.contains(module_name)
                        && !reachable_functions.iter().any(|reachable| {
                            reachable.module_name.as_deref() == Some(module_name)
                                && reachable.name == function.name
                                && reachable.node_id == function.node_id
                        })
                })
        })
        .map(quarantined_import_proof_function)
        .collect()
}

fn quarantined_import_proof_function(function: &Function) -> Function {
    let mut proof = function.clone();
    proof.contracts.clear();
    proof.return_type = Some("()".to_string());
    for param in &mut proof.params {
        param.ty = Some("()".to_string());
    }
    proof.body = vec![BodyLine {
        node_id: function.node_id,
        kind: BodyLineKind::Expr {
            expr: Expr {
                node_id: function.node_id,
                kind: ExprKind::Unit,
                span: function.span.clone(),
            },
        },
        span: function.span.clone(),
    }]
    .into();
    proof
}

fn reachable_alias_closure(
    reachable: &HashSet<ReachableFunction>,
    index: &ReachabilityIndex,
) -> HashSet<ReachableFunctionAlias> {
    let mut reachable_aliases = reachable_function_aliases(reachable);
    let mut pending = reachable_aliases.iter().cloned().collect::<Vec<_>>();
    while let Some(alias) = pending.pop() {
        if let Some(dependency) = index.alias_dependencies.get(&alias)
            && reachable_aliases.insert(dependency.clone())
        {
            pending.push(dependency.clone());
        }
    }
    reachable_aliases
}

fn materialize_reachable_invalid_names(
    inputs: &ReachabilityInputs<'_>,
    reachable_invalid_name_spans: &[ReachableInvalidNameSpan],
) -> Vec<veln_ast::InvalidName> {
    inputs
        .cloned_declarations(|module| &module.invalid_names)
        .into_iter()
        .filter(|invalid| {
            invalid_name_is_reachable(invalid, reachable_invalid_name_spans)
                || inputs.corrected_duplicate_import_contains(&invalid.span)
        })
        .collect()
}

fn materialize_reachable_aliases(
    inputs: &ReachabilityInputs<'_>,
    reachable_aliases: &HashSet<ReachableFunctionAlias>,
    reachable_invalid_name_spans: &[ReachableInvalidNameSpan],
) -> Vec<veln_ast::PublicAlias> {
    let invalid_names_by_declaration = inputs.cloned_declarations(|module| &module.invalid_names);
    inputs
        .cloned_declarations(|module| &module.aliases)
        .into_iter()
        .filter(|alias| {
            alias_is_needed_for_reachable_module(alias, reachable_aliases)
                && !declaration_contains_invalid_name(&alias.span, &invalid_names_by_declaration)
                || reachable_invalid_name_spans
                    .iter()
                    .any(|span| span.is_declaration(&alias.span))
        })
        .collect()
}

fn directly_reachable_function(
    function: &Function,
    name: &str,
    reachable: &HashSet<ReachableFunction>,
) -> bool {
    let mut key = ReachableFunction {
        kind: function.kind,
        name: name.to_string(),
        package_name: None,
        module_name: None,
        node_id: None,
        alias: None,
    };
    if reachable.contains(&key) {
        return true;
    }
    key.package_name.clone_from(&function.package_name);
    key.module_name.clone_from(&function.module_name);
    if reachable.contains(&key) {
        return true;
    }
    key.node_id = Some(function.node_id);
    reachable.contains(&key)
}

#[cfg(test)]
pub(crate) mod reachability_counters {
    use std::cell::Cell;

    thread_local! {
        static FUNCTION_LOOKUP_SCANS: Cell<usize> = const { Cell::new(0) };
        static TARGET_RESOLUTION_SCANS: Cell<usize> = const { Cell::new(0) };
        static MATERIALIZED_FUNCTION_BODIES: Cell<usize> = const { Cell::new(0) };
        static RECOVERY_SELECTOR_CANDIDATE_SCANS: Cell<usize> = const { Cell::new(0) };
        static CALLEE_CONTEXT_PREPARATIONS: Cell<usize> = const { Cell::new(0) };
        static INVALID_IMPORT_CANDIDATE_SCANS: Cell<usize> = const { Cell::new(0) };
        static IMPORT_SELECTION_WORK: Cell<usize> = const { Cell::new(0) };
        static CALLEE_MEMBERSHIP_WORK: Cell<usize> = const { Cell::new(0) };
    }

    pub(crate) fn reset() {
        FUNCTION_LOOKUP_SCANS.set(0);
        TARGET_RESOLUTION_SCANS.set(0);
        MATERIALIZED_FUNCTION_BODIES.set(0);
        RECOVERY_SELECTOR_CANDIDATE_SCANS.set(0);
        CALLEE_CONTEXT_PREPARATIONS.set(0);
        INVALID_IMPORT_CANDIDATE_SCANS.set(0);
        IMPORT_SELECTION_WORK.set(0);
        CALLEE_MEMBERSHIP_WORK.set(0);
    }

    pub(crate) fn record_function_lookup_scan() {
        FUNCTION_LOOKUP_SCANS.set(FUNCTION_LOOKUP_SCANS.get() + 1);
    }

    pub(crate) fn record_target_resolution_scan() {
        TARGET_RESOLUTION_SCANS.set(TARGET_RESOLUTION_SCANS.get() + 1);
    }

    pub(crate) fn record_materialized_function_body() {
        MATERIALIZED_FUNCTION_BODIES.set(MATERIALIZED_FUNCTION_BODIES.get() + 1);
    }

    pub(crate) fn record_recovery_selector_candidate_scan() {
        RECOVERY_SELECTOR_CANDIDATE_SCANS.set(RECOVERY_SELECTOR_CANDIDATE_SCANS.get() + 1);
    }

    pub(crate) fn record_callee_context_preparation() {
        CALLEE_CONTEXT_PREPARATIONS.set(CALLEE_CONTEXT_PREPARATIONS.get() + 1);
    }

    pub(crate) fn record_invalid_import_candidate_scan() {
        INVALID_IMPORT_CANDIDATE_SCANS.set(INVALID_IMPORT_CANDIDATE_SCANS.get() + 1);
    }

    pub(crate) fn record_import_selection_index_build() {
        IMPORT_SELECTION_WORK.set(IMPORT_SELECTION_WORK.get() + 1);
    }

    pub(crate) fn record_import_selection_source_visit() {
        IMPORT_SELECTION_WORK.set(IMPORT_SELECTION_WORK.get() + 1);
    }

    pub(crate) fn record_import_selection_exact_entry() {
        IMPORT_SELECTION_WORK.set(IMPORT_SELECTION_WORK.get() + 1);
    }

    pub(crate) fn record_import_selection_qualifier_entry() {
        IMPORT_SELECTION_WORK.set(IMPORT_SELECTION_WORK.get() + 1);
    }

    pub(crate) fn record_import_selection_lookup(_recovery: bool) {
        IMPORT_SELECTION_WORK.set(IMPORT_SELECTION_WORK.get() + 1);
    }

    pub(crate) fn record_import_selection_probe() {
        IMPORT_SELECTION_WORK.set(IMPORT_SELECTION_WORK.get() + 1);
    }

    pub(crate) fn callee_context_preparations() -> usize {
        CALLEE_CONTEXT_PREPARATIONS.get()
    }

    pub(crate) fn invalid_import_candidate_scans() -> usize {
        INVALID_IMPORT_CANDIDATE_SCANS.get()
    }

    pub(crate) fn import_selection_work() -> usize {
        IMPORT_SELECTION_WORK.get()
    }

    pub(crate) fn record_callee_membership() {
        CALLEE_MEMBERSHIP_WORK.set(CALLEE_MEMBERSHIP_WORK.get() + 1);
    }

    pub(crate) fn callee_membership_work() -> usize {
        CALLEE_MEMBERSHIP_WORK.get()
    }

    pub(crate) fn snapshot() -> (usize, usize, usize, usize) {
        (
            FUNCTION_LOOKUP_SCANS.get(),
            TARGET_RESOLUTION_SCANS.get(),
            MATERIALIZED_FUNCTION_BODIES.get(),
            RECOVERY_SELECTOR_CANDIDATE_SCANS.get(),
        )
    }
}
