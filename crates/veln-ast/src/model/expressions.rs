use super::{Expr, ExprKind};

impl Expr {
    pub fn callee_name_path(&self) -> Option<&[String]> {
        match &self.kind {
            ExprKind::NamePath { segments, .. } => Some(segments),
            ExprKind::TypeApply { callee, .. } => callee.callee_name_path(),
            _ => None,
        }
    }

    pub fn callee_name_path_and_type_args(&self) -> Option<(&[String], Option<&[String]>)> {
        match &self.kind {
            ExprKind::NamePath { segments, .. } => Some((segments, None)),
            ExprKind::TypeApply {
                callee, type_args, ..
            } => {
                let ExprKind::NamePath { segments, .. } = &callee.kind else {
                    return None;
                };
                Some((segments, Some(type_args)))
            }
            _ => None,
        }
    }
}
