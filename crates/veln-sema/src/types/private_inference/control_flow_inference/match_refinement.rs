use super::*;
use crate::adt::registry::VariantDeclarationOrder;
use std::collections::HashSet;
use std::sync::Arc;

// The body checker plans constructor arms against the original feasible domain,
// and catch-alls against its remaining variants. Keep that distinction here:
// duplicate constructors still have their singleton type; impossible ones do not.
pub(super) struct MatchRefinement {
    pub(super) place: usize,
    order: Arc<VariantDeclarationOrder>,
    domain: Option<HashSet<usize>>,
    covered: HashSet<usize>,
    domain_len: usize,
    remaining: usize,
}

impl MatchRefinement {
    pub(super) fn new(
        place: usize,
        ty: &Type,
        context: &PrivateSignatureInferContext<'_, '_>,
    ) -> Option<Self> {
        let descriptor = context
            .adts
            .descriptor_for_type_prefer_module(ty, context.current_module)?;
        let order = context
            .adts
            .variant_declaration_order_for_descriptor(descriptor)?;
        let domain = match ty {
            Type::Named { .. } => None,
            Type::VariantRefinement { variants, .. } => Some(
                variants
                    .iter()
                    .map(|name| order.rank(name))
                    .collect::<Option<HashSet<_>>>()?,
            ),
            _ => return None,
        };
        let domain_len = domain.as_ref().map_or(order.len(), HashSet::len);
        Some(Self {
            place,
            order,
            domain,
            covered: HashSet::new(),
            domain_len,
            remaining: domain_len,
        })
    }

    pub(super) fn arm_type(
        &mut self,
        pattern: &Pattern,
        ty: &Type,
        context: &PrivateSignatureInferContext<'_, '_>,
    ) -> Option<Type> {
        if !valid_pattern(pattern, ty, context, &mut BTreeSet::new()) {
            return None;
        }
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

    // Constructor feasibility uses the original domain, even after coverage.
    fn constructor_variants(
        &mut self,
        name: &[String],
        ty: &Type,
        context: &PrivateSignatureInferContext<'_, '_>,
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
            return Some(None);
        }
        if self.covered.insert(rank) && self.remaining != 0 {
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
    context: &PrivateSignatureInferContext<'_, '_>,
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
                && context.bindings.visible_index(name).is_none()
                && !is_rejected_callsite_binding(name, context.bindings)
                && names.insert(name.clone())
        }
        PatternKind::Wildcard => true,
        _ => infer_pattern_type_from_constructor_patterns(
            pattern,
            context.current_module,
            context.uses,
            context.adts,
        )
        .is_some_and(|actual| {
            ty != &Type::Unknown
                && crate::type_relations::is_assignable_with_registry(ty, &actual, context.adts)
        }),
    }
}

fn valid_constructor_pattern(
    name: &[String],
    args: &[Pattern],
    ty: &Type,
    context: &PrivateSignatureInferContext<'_, '_>,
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
    args.len() == constructor.variant.payload_fields.len()
        && args.iter().enumerate().all(|(index, pattern)| {
            adt::payload_type(ty, constructor, index)
                .is_some_and(|payload| valid_pattern(pattern, &payload, context, names))
        })
}
