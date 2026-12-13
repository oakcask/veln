use std::collections::BTreeSet;
use std::path::Path;
use std::process::Command;

use super::normalize_source_text;

pub trait RuleSource {
    fn typing_rules(&self, repo_root: &Path) -> Result<String, String>;
    fn complete_grammar(&self, repo_root: &Path) -> Result<String, String>;
}

pub struct SwiplRuleSource;

impl RuleSource for SwiplRuleSource {
    fn complete_grammar(&self, repo_root: &Path) -> Result<String, String> {
        project(repo_root, "source-surface-executable.pl", "--grammar")
    }

    fn typing_rules(&self, repo_root: &Path) -> Result<String, String> {
        project(repo_root, "typing/typing-executable.pl", "--rules")
    }
}

fn project(repo_root: &Path, script: &str, mode: &str) -> Result<String, String> {
    let output = Command::new("swipl")
        .current_dir(repo_root)
        .args(["-q", "--on-error=halt", "-f", "none", "-s"])
        .arg(repo_root.join("docs/specification").join(script))
        .args(["--", mode])
        .output()
        .map_err(|error| {
            format!(
                "install SWI-Prolog before regenerating the language-reference catalog: {error}"
            )
        })?;
    if !output.status.success() || output.stdout.is_empty() {
        return Err(format!(
            "repair {script} {mode} before embedding the language reference ({status}):\n{}",
            String::from_utf8_lossy(&output.stderr),
            status = output.status
        ));
    }
    String::from_utf8(output.stdout).map_err(|error| {
        format!("emit UTF-8 from {script} {mode} for the language reference: {error}")
    })
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub(crate) struct GrammarProduction {
    pub(crate) name: String,
    pub(crate) lines: Vec<String>,
}

pub(crate) fn parse_grammar(text: &str) -> Result<Vec<GrammarProduction>, String> {
    let mut productions = Vec::new();
    for line in normalize_source_text(text).lines() {
        if line.trim().is_empty() {
            continue;
        }
        if line.starts_with(' ') {
            let Some(last): Option<&mut GrammarProduction> = productions.last_mut() else {
                return Err("the executable grammar starts with a continuation line".to_string());
            };
            last.lines.push(line.to_string());
            continue;
        }
        let Some((name, _)) = line.split_once("::=") else {
            return Err(format!(
                "the executable grammar line does not contain a production separator: {line}"
            ));
        };
        productions.push(GrammarProduction {
            name: name.trim().to_string(),
            lines: vec![line.to_string()],
        });
    }
    let mut names = BTreeSet::new();
    for production in &productions {
        if !names.insert(production.name.clone()) {
            return Err(format!(
                "the executable grammar repeats production `{}`",
                production.name
            ));
        }
    }
    Ok(productions)
}
