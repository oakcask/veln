use super::super::companion_diagnostics::{PrivateTarget, private_companion_target_diagnostic};
use super::*;

#[derive(Default)]
pub(crate) struct HandlerAnalysis {
    pub(crate) diagnostics: Vec<Diagnostic>,
    pub(crate) checked_call_types: crate::semantic_model::CheckedCallTypes,
}

impl HandlerAnalysis {
    pub(super) fn extend(&mut self, other: Self) {
        self.diagnostics.extend(other.diagnostics);
        self.checked_call_types.extend(other.checked_call_types);
    }
}

pub(crate) fn check_handler_declarations(
    module: &SurfaceModule,
    environment: &TypeEnvironment,
) -> HandlerAnalysis {
    let mut analysis = HandlerAnalysis::default();
    for handler in &module.handlers {
        analysis.extend(check_handler_declaration(handler, environment));
    }
    analysis
}

fn check_handler_declaration(
    handler: &HandlerDecl,
    environment: &TypeEnvironment,
) -> HandlerAnalysis {
    let Some(signature) = declaration_signature(handler, environment) else {
        return HandlerAnalysis::default();
    };
    let effect = match environment.resolve_user_effect_path_in_owner(
        &handler.effect,
        handler.module_name.as_deref(),
        handler.package_name.as_deref(),
    ) {
        UserEffectPathResolution::Found(effect) => effect,
        UserEffectPathResolution::PrivateCompanionTargetMismatch { effect, access } => {
            return HandlerAnalysis {
                diagnostics: vec![private_companion_target_diagnostic(
                    handler.node_id.display("handler"),
                    "handler_declaration",
                    &handler.effect.join("::"),
                    PrivateTarget::Effect(effect),
                    access,
                    handler.effect_span.clone(),
                )],
                ..HandlerAnalysis::default()
            };
        }
        UserEffectPathResolution::QuarantinedImportTarget => return HandlerAnalysis::default(),
        UserEffectPathResolution::Missing => {
            return HandlerAnalysis {
                diagnostics: vec![unknown_effect_diagnostic(handler, environment)],
                ..HandlerAnalysis::default()
            };
        }
    };

    let mut analysis = HandlerAnalysis {
        diagnostics: declared_effect_diagnostics(handler, environment),
        ..HandlerAnalysis::default()
    };
    analysis
        .diagnostics
        .extend(duplicate_clause_diagnostics(handler, signature, effect));
    analysis
        .diagnostics
        .extend(missing_clause_diagnostics(handler, signature, effect));
    for clause in &handler.operation_clauses {
        analysis.extend(check_clause(
            handler,
            clause,
            signature,
            effect,
            environment,
        ));
    }
    analysis
}

pub(super) fn declaration_signature<'a>(
    handler: &HandlerDecl,
    environment: &'a TypeEnvironment,
) -> Option<&'a HandlerSignature> {
    let name = handler.name.as_ref()?;
    match environment.handler_path_in_owner(
        std::slice::from_ref(name),
        handler.module_name.as_deref(),
        handler.package_name.as_deref(),
    ) {
        HandlerPathResolution::Found(signature) => Some(signature),
        HandlerPathResolution::PrivateCompanionTargetMismatch { .. }
        | HandlerPathResolution::QuarantinedImportTarget
        | HandlerPathResolution::Missing => None,
    }
}
