pub(crate) mod check;
pub(crate) mod doc;
pub(crate) mod explain;
pub(crate) mod fmt;
pub(crate) mod metrics;
pub(crate) mod package;
pub(crate) mod repair;
pub(crate) mod run;
mod run_report;
#[cfg(test)]
mod runnable_entry_tests;
pub(crate) mod test;
pub(crate) mod test_scheduler;

use std::env;
use std::path::PathBuf;

use veln_ast::{FunctionKind, SurfaceModule};
use veln_diagnostics::{Diagnostic, DiagnosticKind, JsonValue, Severity};

const HOST_EFFECT_LABELS: &[&str] = &[
    "stdio",
    "fs",
    "net",
    "db",
    "time",
    "random",
    "process",
    "concurrency",
];

pub(super) struct RunnableEntryDiagnostic {
    pub(super) kind: FunctionKind,
    pub(super) subject: &'static str,
    pub(super) node_kind: &'static str,
    pub(super) boundary: &'static str,
}

pub(super) fn retained_user_effect_diagnostic(
    module: &SurfaceModule,
    core: Option<&veln_core::CheckedProgram>,
    entry: &str,
    config: RunnableEntryDiagnostic,
) -> Option<Diagnostic> {
    let function = module
        .functions
        .iter()
        .find(|function| function.kind == config.kind && function.name.as_deref() == Some(entry))?;
    let effects = core
        .and_then(|core| {
            core.functions.iter().find(|core_function| {
                core_function.node_id == function.node_id && core_function.span == function.span
            })
        })
        .map(|core_function| &core_function.effects)?;
    let effect = effects
        .iter()
        .find(|effect| !HOST_EFFECT_LABELS.contains(&effect.as_str()))?;
    Some(Diagnostic::new(
        "effect.unhandled_user",
        Severity::Error,
        DiagnosticKind::Effect,
        format!(
            "runnable {} retains user-defined effect `{effect}`",
            config.subject
        ),
        Some(function.span.clone()),
        JsonValue::object([
            ("phase", JsonValue::string("effect")),
            (
                "node_id",
                JsonValue::string(function.node_id.display(config.node_kind)),
            ),
            ("effect", JsonValue::string(effect.clone())),
            ("boundary", JsonValue::string(config.boundary)),
        ]),
    ))
}

#[derive(Clone, Debug)]
pub(crate) struct CommandAnalysisStart {
    invocation_dir: PathBuf,
    pub(crate) package_root: PathBuf,
}

impl CommandAnalysisStart {
    pub(crate) fn select() -> Result<Self, String> {
        let invocation_dir = env::current_dir()
            .and_then(|dir| dir.canonicalize())
            .map_err(|error| error.to_string())?;
        let package_root = veln_project::select_package_root(&invocation_dir)
            .map_err(|error| error.to_string())?;
        Ok(Self {
            invocation_dir,
            package_root,
        })
    }

    pub(crate) fn resolve_inputs(&self, inputs: Vec<PathBuf>) -> Vec<PathBuf> {
        if self.invocation_dir == self.package_root {
            return inputs;
        }
        inputs
            .into_iter()
            .map(|input| {
                if input.is_absolute() {
                    input
                } else {
                    self.invocation_dir.join(input)
                }
            })
            .collect()
    }
}

#[cfg(all(test, windows))]
mod tests {
    use super::*;
    use std::fs;
    use std::time::{SystemTime, UNIX_EPOCH};

    #[test]
    fn relative_inputs_resolve_in_selected_root_path_form() {
        let temp = TempProject::new("command-analysis-start-path-form");
        temp.write("veln.toml", "[package]\nname = \"path_form\"\n");
        temp.write("src/main.veln", "fn main() -> i32 = 1\n");

        let start = CommandAnalysisStart {
            invocation_dir: temp.path("src").canonicalize().unwrap(),
            package_root: temp.root().canonicalize().unwrap(),
        };

        let inputs = start.resolve_inputs(vec![PathBuf::from("main.veln")]);
        assert_eq!(inputs.len(), 1);
        assert!(
            inputs[0].strip_prefix(&start.package_root).is_ok(),
            "resolved input `{}` should share the package root path form `{}`",
            inputs[0].display(),
            start.package_root.display()
        );
    }

    struct TempProject {
        root: PathBuf,
    }

    impl TempProject {
        fn new(name: &str) -> Self {
            let nanos = SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .unwrap()
                .as_nanos();
            let root =
                env::temp_dir().join(format!("veln-cli-{name}-{}-{nanos}", std::process::id()));
            fs::create_dir_all(&root).unwrap();
            Self { root }
        }

        fn root(&self) -> &PathBuf {
            &self.root
        }

        fn path(&self, relative: &str) -> PathBuf {
            self.root.join(relative)
        }

        fn write(&self, relative: &str, contents: &str) {
            let path = self.path(relative);
            if let Some(parent) = path.parent() {
                fs::create_dir_all(parent).unwrap();
            }
            fs::write(path, contents).unwrap();
        }
    }

    impl Drop for TempProject {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.root);
        }
    }
}
