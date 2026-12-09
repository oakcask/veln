use super::*;

pub(crate) fn canonical_user_effect_label(
    segments: &[String],
    uses: &[UseDecl],
    current_module: Option<&str>,
    current_package: Option<&str>,
    effects: &[EffectSignature],
    companion_effect_access_targets: &BTreeMap<String, CompanionAccessTarget>,
) -> Option<String> {
    user_effect_signature_for_path(
        segments,
        uses,
        current_module,
        current_package,
        effects,
        companion_effect_access_targets,
    )
    .map(|effect| effect.qualified_name.clone())
}

pub(in crate::types) fn user_effect_signature_for_path<'a>(
    segments: &[String],
    uses: &[UseDecl],
    current_module: Option<&str>,
    current_package: Option<&str>,
    effects: &'a [EffectSignature],
    companion_effect_access_targets: &BTreeMap<String, CompanionAccessTarget>,
) -> Option<&'a EffectSignature> {
    match segments {
        [name] => effects.iter().find(|effect| {
            effect.name == *name
                && effect.module_name.as_deref() == current_module
                && effect.package_name.as_deref() == current_package
        }),
        [_, .., name] => {
            let use_decl = imported_use_for_path_in_owner(
                uses,
                &segments[..segments.len() - 1],
                current_module,
                current_package,
            )?;
            effects.iter().find(|effect| {
                effect.name == *name
                    && effect.module_name.as_deref() == Some(use_decl.name.as_str())
                    && effect.package_name == use_decl.resolved_target().package
                    && imported_effect_is_visible(
                        use_decl,
                        current_module,
                        use_decl.name.as_str(),
                        effect.visibility,
                        companion_effect_access_targets,
                    )
            })
        }
        _ => None,
    }
}

fn quarantined_public_user_effect_label(
    segments: &[String],
    quarantined_uses: &[UseDecl],
    current_module: Option<&str>,
    current_package: Option<&str>,
    effects: &[EffectSignature],
) -> Option<String> {
    let [_, .., name] = segments else {
        return None;
    };
    let use_decl = imported_use_for_path_in_owner(
        quarantined_uses,
        &segments[..segments.len() - 1],
        current_module,
        current_package,
    )?;
    let mut matches = effects.iter().filter(|effect| {
        effect.name == *name
            && effect.module_name.as_deref() == Some(use_decl.name.as_str())
            && effect.package_name == use_decl.resolved_target().package
            && effect.visibility == Visibility::Public
    });
    let first = matches.next()?;
    matches
        .next()
        .is_none()
        .then(|| first.qualified_name.clone())
}

pub(crate) fn imported_effect_is_visible(
    use_decl: &UseDecl,
    current_module: Option<&str>,
    target_module: &str,
    visibility: Visibility,
    companion_effect_access_targets: &BTreeMap<String, CompanionAccessTarget>,
) -> bool {
    visibility == Visibility::Public
        || (use_decl.package.is_none()
            && current_module.is_some_and(|current_module| {
                (use_decl.importing_package.as_deref() == Some(veln_stdlib::PACKAGE_NAME)
                    && target_module.starts_with("std::"))
                    || companion_effect_access_targets
                        .get(current_module)
                        .is_some_and(|access| access.target_module == target_module)
            }))
}

pub(in crate::types) fn canonical_declared_effects(
    declared: Vec<String>,
    uses: &[UseDecl],
    quarantined_uses: &[UseDecl],
    current_module: Option<&str>,
    current_package: Option<&str>,
    effects: &[EffectSignature],
    companion_effect_access_targets: &BTreeMap<String, CompanionAccessTarget>,
) -> Vec<String> {
    let mut canonical = Vec::new();
    for effect in declared {
        if effect.starts_with("...") {
            push_unique_effect(&mut canonical, &effect);
            continue;
        }
        let segments = effect.split("::").map(str::to_string).collect::<Vec<_>>();
        let label = canonical_user_effect_label(
            &segments,
            uses,
            current_module,
            current_package,
            effects,
            companion_effect_access_targets,
        )
        .unwrap_or(effect);
        if quarantined_public_user_effect_label(
            &segments,
            quarantined_uses,
            current_module,
            current_package,
            effects,
        )
        .is_some()
        {
            continue;
        }
        push_unique_effect(&mut canonical, &label);
    }
    canonical
}
