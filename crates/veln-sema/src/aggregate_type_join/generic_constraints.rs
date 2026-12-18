// Ordinary call instances use the same structural traversal and bounded solver
// as constructor payloads. Keep every contribution until the complete call is
// known: an unresolved prefix is not evidence that later bounds cannot help.
pub(crate) struct GenericConstraintFailure {
    pub(crate) argument: Option<usize>,
    pub(crate) conflict: unification::TypeParameterContributionConflict,
}

#[derive(Clone)]
pub(crate) struct GenericTypeConstraints {
    parameters: Vec<GenericParameterBounds>,
}

#[derive(Clone, Default)]
struct GenericParameterBounds {
    lower: Vec<GenericBound>,
    upper: Vec<GenericBound>,
    equality: Vec<GenericBound>,
    context: Vec<Type>,
}

#[derive(Clone)]
struct GenericBound {
    ty: Type,
    argument: usize,
}

impl GenericTypeConstraints {
    pub(crate) fn new(count: usize) -> Self {
        Self {
            parameters: (0..count)
                .map(|_| GenericParameterBounds::default())
                .collect(),
        }
    }

    pub(crate) fn contribute(
        &mut self,
        template: &Type,
        actual: &Type,
        argument: Option<usize>,
        adts: &AdtRegistry,
    ) {
        let mut contributions = Vec::new();
        collect_template_constraints(
            template,
            actual,
            if argument.is_none() {
                Variance::Contravariant
            } else {
                Variance::Covariant
            },
            adts,
            &mut contributions,
        );
        for contribution in contributions {
            if contribution.ty == Type::Unknown {
                continue;
            }
            let parameter = &mut self.parameters[contribution.parameter];
            let bound = GenericBound {
                ty: contribution.ty,
                argument: argument.unwrap_or(usize::MAX),
            };
            match contribution.polarity {
                Variance::Covariant => parameter.lower.push(bound),
                Variance::Contravariant => parameter.upper.push(bound),
                Variance::Invariant => parameter.equality.push(bound),
                Variance::Irrelevant => {}
            }
        }
        if argument.is_none() && !actual.contains_unknown() {
            self.project(template, actual, adts);
        }
    }

    fn project(&mut self, template: &Type, expected: &Type, adts: &AdtRegistry) {
        if let Type::InferenceSlot(index) = template {
            self.parameters[*index].context.push(expected.clone());
            return;
        }
        if let Type::Named { name, args, .. } = template
            && args.is_empty()
            && let Some(index) = name
                .strip_prefix("$param")
                .and_then(|s| s.parse::<usize>().ok())
        {
            self.parameters[index].context.push(expected.clone());
            return;
        }
        match (template, expected) {
            (Type::Record(fields), Type::Record(expected)) => {
                let expected = expected
                    .iter()
                    .map(|(name, ty)| (name, ty))
                    .collect::<HashMap<_, _>>();
                for (name, ty) in fields {
                    if let Some(expected) = expected.get(name) {
                        self.project(ty, expected, adts);
                    }
                }
            }
            _ => {
                if let (
                    Some((name, identity, args)),
                    Some((other_name, other_identity, other_args)),
                ) = (
                    named_constraint_parts(template),
                    named_constraint_parts(expected),
                ) && same_type_identity(name, identity, other_name, other_identity)
                    && args.len() == other_args.len()
                {
                    // Only checked variances support contextual inversion.
                    let known = Type::is_compiler_covariant_identity(identity)
                        || adts
                            .parameter_variances_for_identity(identity, args.len())
                            .is_some();
                    if known {
                        for (arg, expected) in args.iter().zip(other_args) {
                            self.project(arg, expected, adts);
                        }
                    }
                }
            }
        }
    }

    pub(crate) fn solve(&self, adts: &AdtRegistry) -> Result<Vec<Type>, GenericConstraintFailure> {
        self.parameters.iter().map(|bounds| bounds.solve(adts)).collect()
    }

    // This is argument-checking context only: a conflicting binder is still
    // unsolved, but unrelated binders do not depend on it.
    pub(crate) fn solve_independent(&self, adts: &AdtRegistry) -> Vec<Type> {
        self.parameters
            .iter()
            .map(|bounds| bounds.solve(adts).unwrap_or(Type::Unknown))
            .collect()
    }

    pub(crate) fn discard_argument_bounds(&mut self, arguments: &HashSet<usize>) {
        if arguments.is_empty() {
            return;
        }
        let retain_bound = |bound: &GenericBound| !arguments.contains(&bound.argument);
        for parameter in &mut self.parameters {
            parameter.lower.retain(retain_bound);
            parameter.upper.retain(retain_bound);
            parameter.equality.retain(retain_bound);
        }
    }
}

impl GenericParameterBounds {
    fn solve(&self, adts: &AdtRegistry) -> Result<Type, GenericConstraintFailure> {
        let context = exact_generic_bounds(self.context.iter().map(|ty| (ty, None)))?;
        let equality = exact_generic_bounds(self.equality.iter().map(|bound| (&bound.ty, bound.source())))?;
        let selected = context.or(equality).or_else(|| self.directional_candidate(adts));
        let Some(selected) = selected else {
            return self.unresolved(adts);
        };
        self.validate(&selected, adts)?;
        // Retain partial bounds for later joins, but do not feed a hole-bearing
        // candidate back as a newly fixed argument context. That supplies no
        // complete instance and repeatedly revisits nested ambiguous calls.
        Ok(if selected.contains_unknown() { Type::Unknown } else { selected })
    }

    fn directional_candidate(&self, adts: &AdtRegistry) -> Option<Type> {
        if !self.lower.is_empty() {
            bounded_generic_join_refs(adts, &self.lower.iter().map(|bound| &bound.ty).collect::<Vec<_>>())
        } else if !self.upper.is_empty() {
            bounded_meet_refs(adts, &self.upper.iter().map(|bound| &bound.ty).collect::<Vec<_>>())
        } else {
            None
        }
    }

    fn unresolved(&self, adts: &AdtRegistry) -> Result<Type, GenericConstraintFailure> {
        if let Some(first) = self.lower.first()
            && let Some(witness) = self.lower.iter().find(|bound| {
                !is_assignable_nested_with_registry(&first.ty, &bound.ty, adts)
            })
        {
            return Err(witness.conflict(&first.ty, &witness.ty));
        }
        Ok(Type::Unknown)
    }

    fn validate(&self, selected: &Type, adts: &AdtRegistry) -> Result<(), GenericConstraintFailure> {
        for lower in &self.lower {
            if !is_assignable_nested_with_registry(selected, &lower.ty, adts) {
                return Err(lower.conflict(selected, &lower.ty));
            }
        }
        for upper in &self.upper {
            if !is_assignable_nested_with_registry(&upper.ty, selected, adts) {
                return Err(upper.conflict(&upper.ty, selected));
            }
        }
        for equal in &self.equality {
            if !invariant_args_match(std::slice::from_ref(selected), std::slice::from_ref(&equal.ty)) {
                return Err(equal.conflict(&equal.ty, selected));
            }
        }
        Ok(())
    }
}

fn exact_generic_bounds<'a>(
    mut types: impl Iterator<Item = (&'a Type, Option<usize>)>,
) -> Result<Option<Type>, GenericConstraintFailure> {
    let Some((first, _)) = types.next() else {
        return Ok(None);
    };
    let mut selected = first.clone();
    for (other, argument) in types {
        if !invariant_args_match(std::slice::from_ref(&selected), std::slice::from_ref(other)) {
            return Err(GenericConstraintFailure {
                argument,
                conflict: type_parameter_constraint_conflict(&selected, other),
            });
        }
        // Equality checks compatibility; merging separately completes the holes.
        // Check against the accumulated structure so complementary partial bounds
        // cannot hide a later concrete conflict.
        adt::merge_type_holes(&mut selected, other);
    }
    Ok(Some(selected))
}

impl GenericBound {
    fn source(&self) -> Option<usize> {
        (self.argument != usize::MAX).then_some(self.argument)
    }

    fn conflict(&self, expected: &Type, actual: &Type) -> GenericConstraintFailure {
        GenericConstraintFailure {
            argument: self.source(),
            conflict: type_parameter_constraint_conflict(expected, actual),
        }
    }
}
