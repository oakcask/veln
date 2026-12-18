use super::*;

impl FunctionChecker<'_> {
    pub(super) fn observe_handler_resolution(
        &mut self,
        expr: &Expr,
        position: usize,
        resolution: &HandlerPathResolution<'_>,
    ) {
        use crate::typing_oracle::observations::{
            HandlerEntryObservation, HandlerSelectionFailure,
        };
        if let Some(body) = self.observations.as_mut() {
            let key = (expr.node_id, position);
            let failure = match resolution {
                HandlerPathResolution::Found(_) => None,
                HandlerPathResolution::PrivateCompanionTargetMismatch { .. } => {
                    Some(HandlerSelectionFailure::PrivateCompanionTarget)
                }
                HandlerPathResolution::QuarantinedImportTarget => {
                    Some(HandlerSelectionFailure::QuarantinedImportTarget)
                }
                HandlerPathResolution::Missing => Some(HandlerSelectionFailure::Unresolved),
            };
            if let Some(failure) = failure {
                body.handler_entries
                    .insert(key, HandlerEntryObservation::Unselected(failure));
            } else {
                body.handler_entries.remove(&key);
            }
        }
    }

    pub(super) fn observe_selected_handler(
        &mut self,
        expr: &Expr,
        position: usize,
        handler: &HandlerSignature,
        admitted: bool,
    ) {
        use crate::typing_oracle::observations::{
            EffectSignatureGap, HandlerEntryObservation, SelectedHandler,
        };
        if let Some(body) = self.observations.as_mut() {
            let observation = match SelectedHandler::from_signature(handler, admitted) {
                Some(selected) => HandlerEntryObservation::Selected(selected),
                None => HandlerEntryObservation::UnavailableSignature(
                    EffectSignatureGap::for_signature(handler.quarantined_signature),
                ),
            };
            body.handler_entries
                .insert((expr.node_id, position), observation);
        }
    }
}
