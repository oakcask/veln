use std::collections::BTreeMap;

use veln_ast::{HandlerDecl, SurfaceModule, UseDecl};

use crate::adt::registry::AdtRegistry;
use crate::name_recovery::normal_use_decls;
use crate::semantic_model::Type;
use crate::type_syntax::parse_type_or_unknown;
use crate::types::effect_inference::canonical_user_effect_label;
use crate::types::signatures::{
    CompanionAccessTarget, EffectSignature, HandlerOperationClauseSignature, HandlerSignature,
    synthetic_handler_clause_function_target,
};

use super::{canonical_declared_effects, canonicalize_type_effects_in_owner};

pub(in crate::types) fn handler_signatures(
    module: &SurfaceModule,
    effects: &[EffectSignature],
    adts: &AdtRegistry,
    companion_effect_access_targets: &BTreeMap<String, CompanionAccessTarget>,
) -> Vec<HandlerSignature> {
    let uses = normal_use_decls(module);
    let quarantined_uses = crate::name_recovery::quarantined_use_decls(module);
    let context = HandlerSignatureContext {
        uses: &uses,
        quarantined_uses: &quarantined_uses,
        effects,
        adts,
        companion_effect_access_targets,
    };
    module
        .handlers
        .iter()
        .filter_map(|handler| context.signature(handler))
        .collect()
}

struct HandlerSignatureContext<'a> {
    uses: &'a [UseDecl],
    quarantined_uses: &'a [UseDecl],
    effects: &'a [EffectSignature],
    adts: &'a AdtRegistry,
    companion_effect_access_targets: &'a BTreeMap<String, CompanionAccessTarget>,
}

impl HandlerSignatureContext<'_> {
    fn signature(&self, handler: &HandlerDecl) -> Option<HandlerSignature> {
        let name = handler.name.clone()?;
        Some(HandlerSignature {
            #[cfg(feature = "typing-oracle")]
            quarantined_signature: false,
            declaration_span: handler.span.clone(),
            qualified_name: qualified_handler_name(handler.module_name.as_deref(), &name),
            name,
            module_name: handler.module_name.clone(),
            package_name: handler.package_name.clone(),
            visibility: handler.visibility,
            params: handler
                .params
                .iter()
                .map(|param| self.canonical_type(param.ty.as_deref(), handler))
                .collect(),
            effect: self.handled_effect(handler),
            effects: self.declared_effects(handler),
            operation_clauses: operation_clause_signatures(handler),
        })
    }

    fn canonical_type(&self, ty: Option<&str>, handler: &HandlerDecl) -> Type {
        canonicalize_type_effects_in_owner(
            parse_type_or_unknown(ty),
            self.uses,
            self.quarantined_uses,
            handler.module_name.as_deref(),
            handler.package_name.as_deref(),
            self.effects,
            self.adts,
            self.companion_effect_access_targets,
        )
    }

    fn handled_effect(&self, handler: &HandlerDecl) -> String {
        canonical_user_effect_label(
            &handler.effect,
            self.uses,
            handler.module_name.as_deref(),
            handler.package_name.as_deref(),
            self.effects,
            self.companion_effect_access_targets,
        )
        .unwrap_or_else(|| handler.effect.join("::"))
    }

    fn declared_effects(&self, handler: &HandlerDecl) -> Vec<String> {
        canonical_declared_effects(
            handler.effects.clone().unwrap_or_default(),
            self.uses,
            self.quarantined_uses,
            handler.module_name.as_deref(),
            handler.package_name.as_deref(),
            self.effects,
            self.companion_effect_access_targets,
        )
    }
}

fn qualified_handler_name(module_name: Option<&str>, name: &str) -> String {
    module_name.map_or_else(|| name.to_string(), |module| format!("{module}::{name}"))
}

fn operation_clause_signatures(handler: &HandlerDecl) -> Vec<HandlerOperationClauseSignature> {
    handler
        .operation_clauses
        .iter()
        .filter_map(|clause| {
            Some(HandlerOperationClauseSignature {
                operation: clause.operation.clone()?,
                target_name: synthetic_handler_clause_function_target(
                    handler.module_name.as_deref(),
                    handler.package_name.as_deref(),
                    handler.name.as_deref().unwrap_or("missing"),
                    clause.operation.as_deref().unwrap_or("missing"),
                ),
            })
        })
        .collect()
}
