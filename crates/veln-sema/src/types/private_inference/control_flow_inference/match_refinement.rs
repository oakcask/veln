use super::*;
use crate::adt::registry::VariantDeclarationOrder;
use std::collections::HashSet;
use std::sync::Arc;

// A missing stable place disables refinement, not pattern validation. Keep
// admission distinct from the optional arm-local read fact in every visitor.
pub(crate) struct PrivateMatchScope {
    ty: Type,
    place: Option<usize>,
    refinement: Option<MatchRefinement>,
    bool_coverage: Option<u8>,
    recovery: crate::semantic_model::ResultRecovery,
    selected_constraints: Option<crate::semantic_model::ResultRecovery>,
    awaiting_scrutinee: bool,
    tail_prerequisites: BodyTailPrerequisites,
    selection_prefix_refusal: crate::semantic_model::ResultRecovery,
}

struct MatchPatternContext<'a> {
    bindings: &'a PrivateBindings,
    current_module: Option<&'a str>,
    uses: &'a [UseDecl],
    adts: &'a AdtRegistry,
    strict_arity: bool,
    require_known_literals: bool,
    check_literal_type: bool,
    allow_literals: bool,
    allow_captured_shadow: bool,
}

impl PrivateMatchScope {
    pub(crate) fn new(
        scrutinee: &Expr,
        mut ty: Type,
        bindings: &mut PrivateBindings,
        current_module: Option<&str>,
        adts: &AdtRegistry,
    ) -> Self {
        let place = bindings.match_refinements.stable_place(scrutinee);
        if let Some(place) = place
            && bindings.match_refinements.for_expr(scrutinee).is_none()
            && let Some(feasible) = bindings.match_refinements.feasible_type(place, bindings)
        {
            ty = feasible.clone();
        }
        let context = MatchPatternContext {
            bindings,
            current_module,
            uses: &[],
            adts,
            strict_arity: true,
            require_known_literals: true,
            check_literal_type: true,
            allow_literals: true,
            allow_captured_shadow: false,
        };
        let refinement = MatchRefinement::new(&ty, &context, place.is_some());
        let bool_coverage = (ty == Type::bool()).then_some(0);
        Self {
            ty,
            place,
            refinement,
            bool_coverage,
            recovery: Default::default(),
            selected_constraints: None,
            awaiting_scrutinee: false,
            tail_prerequisites: Default::default(),
            selection_prefix_refusal: Default::default(),
        }
    }

    pub(in crate::types::private_inference) fn with_result_facts(
        mut self,
        recovery: crate::semantic_model::ResultRecovery,
        selected_constraints: Option<crate::semantic_model::ResultRecovery>,
        selection_prefix_refusal: crate::semantic_model::ResultRecovery,
    ) -> Self {
        self.recovery = recovery;
        self.selected_constraints = selected_constraints;
        self.selection_prefix_refusal = selection_prefix_refusal;
        self
    }

    pub(super) fn with_return_waits(
        mut self,
        awaiting_scrutinee: bool,
        tail_prerequisites: BodyTailPrerequisites,
    ) -> Self {
        self.awaiting_scrutinee = awaiting_scrutinee;
        self.tail_prerequisites = tail_prerequisites;
        self
    }

    pub(crate) fn is_exhaustive(&self) -> bool {
        self.bool_coverage.is_none_or(|covered| covered == 3)
            && self
                .refinement
                .as_ref()
                .is_none_or(|coverage| coverage.remaining == 0)
    }

    pub(crate) fn bind_arm(
        &mut self,
        pattern: &Pattern,
        bindings: &mut PrivateBindings,
        current_module: Option<&str>,
        uses: &[UseDecl],
        adts: &AdtRegistry,
    ) -> bool {
        let (accepted, arm_type) =
            self.select_arm_pattern(pattern, bindings, current_module, uses, adts);
        let binding_count = bindings.len();
        record_scoped_binding_count(bindings);
        collect_typed_pattern_bindings(
            pattern,
            arm_type.as_ref().unwrap_or(&self.ty),
            current_module,
            uses,
            adts,
            bindings,
        );
        apply_result_recovery_to_pattern(
            pattern,
            Some(&self.ty),
            &self.recovery,
            &mut bindings[binding_count..],
        );
        apply_selected_constraints_to_pattern(
            pattern,
            Some(&self.ty),
            self.selected_constraints.as_ref(),
            &mut bindings[binding_count..],
        );
        apply_selection_prefix_refusal_to_pattern(
            pattern,
            Some(&self.ty),
            &self.selection_prefix_refusal,
            &mut bindings[binding_count..],
        );
        if accepted {
            // Arm bindings read the scrutinee. They cannot turn its
            // provisional shape into an independently inferred arm result.
            for binding in &mut bindings[binding_count..] {
                binding.awaiting_private_return = self.awaiting_scrutinee;
            }
            self.tail_prerequisites
                .bind(pattern, &self.ty, &mut bindings[binding_count..]);
            self.link_arm_refinements(pattern, arm_type, binding_count, bindings);
        }
        accepted
    }

    fn select_arm_pattern(
        &mut self,
        pattern: &Pattern,
        bindings: &PrivateBindings,
        current_module: Option<&str>,
        uses: &[UseDecl],
        adts: &AdtRegistry,
    ) -> (bool, Option<Type>) {
        let strict_arity =
            self.place.is_some() && matches!(self.ty, Type::VariantRefinement { .. });
        let mut context = MatchPatternContext {
            bindings,
            current_module,
            uses,
            adts,
            strict_arity,
            require_known_literals: false,
            // A known type mismatch cannot seed a pending selection.
            check_literal_type: self.awaiting_scrutinee,
            allow_literals: true,
            allow_captured_shadow: false,
        };
        let mut accepted = valid_pattern(pattern, &self.ty, &context, &mut BTreeSet::new());
        // Base-domain pattern checking does not diagnose omitted payloads.
        // Such a pattern can admit its result, but cannot supply refinement.
        context.strict_arity = true;
        context.require_known_literals = true;
        context.check_literal_type = true;
        let refinable =
            accepted && valid_pattern(pattern, &self.ty, &context, &mut BTreeSet::new());
        let arm_type = self.refinement.as_mut().and_then(|refinement| {
            refinement.arm_rejected = false;
            let arm_type = if refinable {
                refinement.arm_type(pattern, &self.ty, &context)
            } else {
                // Base-domain coverage counts a constructor even when its
                // recovery payload cannot establish a scoped read fact.
                if !refinement.reports_refined_diagnostics {
                    refinement.cover_base_pattern(pattern, &self.ty, &context);
                }
                None
            };
            accepted &= !refinement.arm_rejected;
            self.place.and(arm_type)
        });
        if let Some(covered) = &mut self.bool_coverage {
            match pattern.kind {
                PatternKind::Wildcard | PatternKind::Binding(_) => *covered = 3,
                PatternKind::BoolLiteral(value) => *covered |= if value { 2 } else { 1 },
                _ => {}
            }
        }
        (accepted, arm_type)
    }

    // Typed locals can be collected for recovery. Stable-place links, however,
    // are published only after the arm's pattern and coverage are admitted.
    fn link_arm_refinements(
        &self,
        pattern: &Pattern,
        arm_type: Option<Type>,
        binding_count: usize,
        bindings: &mut PrivateBindings,
    ) {
        let Some(place) = self.place else {
            return;
        };
        // ADT bindings share refinement identity. Non-ADT catch-alls share
        // field identity only for a stable field-backed place, not a plain
        // record root (which the body checker keeps separate).
        if matches!(pattern.kind, PatternKind::Binding(_))
            && bindings.len() > binding_count
            && (self.refinement.is_some() || bindings.match_refinements.is_field_backed(place))
        {
            bindings.link_match_refinement_alias(binding_count, place);
        }
        if let Some(arm_type) = arm_type {
            bindings.match_refinements.push_refinement(place, arm_type);
        }
    }
}

// The body checker plans constructor arms against the original feasible domain,
// and catch-alls against its remaining variants. Keep that distinction here:
// duplicate constructors still have their singleton type; impossible ones do not.
struct MatchRefinement {
    order: Arc<VariantDeclarationOrder>,
    domain: Option<HashSet<usize>>,
    covered: HashSet<usize>,
    domain_len: usize,
    remaining: usize,
    reports_refined_diagnostics: bool,
    arm_rejected: bool,
}

impl MatchRefinement {
    fn new(ty: &Type, context: &MatchPatternContext<'_>, stable: bool) -> Option<Self> {
        let descriptor = context
            .adts
            .descriptor_for_type_prefer_module(ty, context.current_module)?;
        let order = context
            .adts
            .variant_declaration_order_for_descriptor(descriptor)?;
        let domain = match ty {
            Type::Named { .. } => None,
            Type::VariantRefinement { variants, .. } if stable => Some(
                variants
                    .iter()
                    .map(|name| order.rank(name))
                    .collect::<Option<HashSet<_>>>()?,
            ),
            Type::VariantRefinement { .. } => None,
            _ => return None,
        };
        let reports_refined_diagnostics = domain.is_some();
        let domain_len = domain.as_ref().map_or(order.len(), HashSet::len);
        Some(Self {
            order,
            domain,
            covered: HashSet::new(),
            domain_len,
            remaining: domain_len,
            reports_refined_diagnostics,
            arm_rejected: false,
        })
    }

    fn arm_type(
        &mut self,
        pattern: &Pattern,
        ty: &Type,
        context: &MatchPatternContext<'_>,
    ) -> Option<Type> {
        let (name, identity, args) = match ty {
            Type::Named {
                name,
                identity,
                args,
            }
            | Type::VariantRefinement {
                name,
                identity,
                args,
                ..
            } => (name, identity, args),
            _ => return None,
        };
        let variants = match &pattern.kind {
            PatternKind::Constructor { name, .. } => {
                let Some(variants) = self.constructor_variants(name, ty, context)? else {
                    return Some(ty.clone());
                };
                variants
            }
            PatternKind::Wildcard | PatternKind::Binding(_) => {
                self.arm_rejected = self.reports_refined_diagnostics && self.remaining == 0;
                let variants = self.catch_all_variants(ty);
                self.remaining = 0;
                let Some(variants) = variants else {
                    return Some(ty.clone());
                };
                variants
            }
            _ => return None,
        };
        Some(Type::resolved_variant_refinement(
            name.clone(),
            identity.clone(),
            args.to_vec(),
            variants,
        ))
    }

    fn cover_base_pattern(
        &mut self,
        pattern: &Pattern,
        ty: &Type,
        context: &MatchPatternContext<'_>,
    ) {
        match &pattern.kind {
            PatternKind::Constructor { name, .. }
                if !invalid_qualified_constructor_pattern(name) =>
            {
                self.constructor_variants(name, ty, context);
            }
            PatternKind::Wildcard | PatternKind::Binding(_) => self.remaining = 0,
            _ => {}
        }
    }

    // Constructor feasibility uses the original domain, even after coverage.
    fn constructor_variants(
        &mut self,
        name: &[String],
        ty: &Type,
        context: &MatchPatternContext<'_>,
    ) -> Option<Option<Vec<String>>> {
        let descriptor = context
            .adts
            .descriptor_for_type_prefer_module(ty, context.current_module)?;
        let constructor = context.adts.constructor_for_descriptor(
            name,
            descriptor,
            context.current_module,
            context.uses,
        )?;
        let rank = self.order.rank(&constructor.variant.name)?;
        if !self.in_domain(rank) {
            self.arm_rejected = self.reports_refined_diagnostics;
            return Some(None);
        }
        let newly_covered = self.covered.insert(rank);
        self.arm_rejected =
            self.reports_refined_diagnostics && (!newly_covered || self.remaining == 0);
        if newly_covered && self.remaining != 0 {
            self.remaining -= 1;
        }
        Some(Some(vec![constructor.variant.name.clone()]))
    }

    // Catch-alls use the uncovered domain, unlike constructor arms.
    fn catch_all_variants(&self, ty: &Type) -> Option<Vec<String>> {
        if self.remaining == 0 || self.remaining == self.domain_len {
            return None;
        }
        Some(match ty {
            Type::VariantRefinement { variants, .. } => variants
                .iter()
                .filter(|variant| {
                    self.order
                        .rank(variant)
                        .is_some_and(|rank| !self.covered.contains(&rank))
                })
                .cloned()
                .collect(),
            _ => (0..self.order.len())
                .filter(|rank| !self.covered.contains(rank))
                .map(|rank| self.order.name(rank).expect("ADT variant rank").to_string())
                .collect(),
        })
    }

    fn in_domain(&self, rank: usize) -> bool {
        self.domain
            .as_ref()
            .is_none_or(|domain| domain.contains(&rank))
    }
}

// Refine only admitted patterns: owner, arity, recursively typed payloads,
// distinct record fields and binding names, and the reserved callsite binding.
fn valid_pattern(
    pattern: &Pattern,
    ty: &Type,
    context: &MatchPatternContext<'_>,
    names: &mut BTreeSet<String>,
) -> bool {
    match &pattern.kind {
        PatternKind::Constructor { name, args, .. } => {
            valid_constructor_pattern(name, args, ty, context, names)
        }
        PatternKind::Record(fields) => {
            let Type::Record(expected) = ty else {
                return false;
            };
            let expected = expected
                .iter()
                .map(|(name, ty)| (name.as_str(), ty))
                .collect::<BTreeMap<_, _>>();
            let mut seen = BTreeSet::new();
            fields.iter().all(|field| {
                seen.insert(field.name.as_str())
                    && expected
                        .get(field.name.as_str())
                        .is_some_and(|ty| valid_pattern(&field.pattern, ty, context, names))
            })
        }
        PatternKind::Binding(name) => {
            valid_value_binding_name(name)
                && (context.bindings.visible_index(name).is_none()
                    || (context.allow_captured_shadow
                        && context.bindings.can_bind_let_pattern(name, pattern)))
                && !is_rejected_callsite_binding(name, context.bindings)
                && names.insert(name.clone())
        }
        PatternKind::Wildcard => true,
        _ if !context.allow_literals => false,
        _ if !context.check_literal_type => true,
        _ => infer_pattern_type_from_constructor_patterns(
            pattern,
            context.current_module,
            context.uses,
            context.adts,
        )
        .is_some_and(|actual| {
            if ty == &Type::Unknown {
                !context.require_known_literals
            } else {
                crate::type_relations::is_assignable_with_registry(ty, &actual, context.adts)
            }
        }),
    }
}

fn valid_constructor_pattern(
    name: &[String],
    args: &[Pattern],
    ty: &Type,
    context: &MatchPatternContext<'_>,
    names: &mut BTreeSet<String>,
) -> bool {
    if invalid_qualified_constructor_pattern(name) {
        return false;
    }
    let Some(descriptor) = context
        .adts
        .descriptor_for_type_prefer_module(ty, context.current_module)
    else {
        return false;
    };
    let Some(constructor) = context.adts.constructor_for_descriptor(
        name,
        descriptor,
        context.current_module,
        context.uses,
    ) else {
        return false;
    };
    (!context.strict_arity || args.len() == constructor.variant.payload_fields.len())
        && args.iter().enumerate().all(|(index, pattern)| {
            let payload = adt::payload_type(ty, constructor, index).unwrap_or(Type::Unknown);
            valid_pattern(
                pattern,
                &payload,
                &MatchPatternContext {
                    check_literal_type: true,
                    ..*context
                },
                names,
            )
        })
}

// Let decomposition shares owner and payload validation with match, but
// literals (including nested ones) are never supported in let patterns.
// Match literal recovery must not broaden the supported let pattern set.
pub(in crate::types::private_inference) fn private_let_pattern_accepted(
    pattern: &Pattern,
    ty: &Type,
    bindings: &PrivateBindings,
    current_module: Option<&str>,
    uses: &[UseDecl],
    adts: &AdtRegistry,
) -> bool {
    valid_pattern(
        pattern,
        ty,
        &MatchPatternContext {
            bindings,
            current_module,
            uses,
            adts,
            strict_arity: false,
            require_known_literals: false,
            check_literal_type: false,
            allow_literals: false,
            allow_captured_shadow: true,
        },
        &mut BTreeSet::new(),
    )
}
