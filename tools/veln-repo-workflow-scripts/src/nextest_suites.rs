use std::collections::BTreeMap;
use std::fs;
use std::io;
use std::path::Path;

use serde_json::json;

use crate::{PackageSelection, ShardPlan, plan_shards, read_nextest_elapsed_seconds};

const TOOLCHAIN_FILTER: &str = "binary(=toolchain_harness) & test(generated_toolchain_cases::)";

#[derive(Debug, PartialEq)]
pub struct SuiteShardPlan {
    pub suite: String,
    pub packages: Vec<String>,
    pub filterset: String,
    pub plan: ShardPlan,
}

pub fn plan_nextest_suites(
    root: &Path,
    selection: &PackageSelection,
    target_seconds: u64,
    fallback_shards: u64,
    max_shards: u64,
) -> io::Result<Vec<SuiteShardPlan>> {
    if target_seconds == 0 || fallback_shards == 0 || max_shards == 0 {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "Test shard bounds must be positive.",
        ));
    }
    let mut groups: BTreeMap<&str, Vec<String>> = BTreeMap::new();
    for package in selection.reasons.keys() {
        let group = match package.as_str() {
            "veln-cli" => "cli",
            "veln-sema" => "sema",
            "veln-backend-jvm" => "backend",
            "veln-language-service" | "veln-lsp" | "veln-mcp" => "adapters",
            name if name.starts_with("veln-repo-") => "repository",
            _ => "foundation",
        };
        groups.entry(group).or_default().push(package.clone());
    }
    let mut targets = groups
        .into_iter()
        .map(|(group, packages)| {
            let filterset = if group == "repository" {
                "all()".to_owned()
            } else {
                format!("not ({TOOLCHAIN_FILTER})")
            };
            (build_scope_identity(group, &packages), packages, filterset)
        })
        .collect::<Vec<_>>();
    if selection.reasons.contains_key("veln-cli") {
        targets.push((
            "toolchain".to_owned(),
            vec!["veln-cli".to_owned()],
            TOOLCHAIN_FILTER.to_owned(),
        ));
    }
    let mut plans: Vec<_> = targets
        .into_iter()
        .map(|(suite, packages, filterset)| {
            // Group identities include selected membership, so partial PR scopes
            // cannot reuse timings for a different package set.
            let elapsed = read_suite_elapsed_seconds(root, &suite)?;
            // Only the known long-running generated toolchain suite needs multiple
            // cold-start partitions. New package targets start with one build.
            let fallback = if suite == "toolchain" {
                fallback_shards
            } else {
                1
            };
            Ok(SuiteShardPlan {
                suite,
                packages,
                filterset,
                plan: plan_shards(&elapsed, target_seconds, fallback, max_shards),
            })
        })
        .collect::<io::Result<_>>()?;
    cap_total_shards(&mut plans, max_shards)?;
    Ok(plans)
}

fn build_scope_identity(group: &str, packages: &[String]) -> String {
    if packages.len() == 1 && group != "repository" {
        return format!("package-{}", packages[0]);
    }
    // FNV-1a gives a stable, compact artifact identity without duplicating long
    // package lists in GitHub artifact names. Selection never depends on this hash.
    let hash = packages
        .iter()
        .flat_map(|p| p.bytes().chain(std::iter::once(0)))
        .fold(0xcbf29ce484222325_u64, |hash, byte| {
            (hash ^ u64::from(byte)).wrapping_mul(0x100000001b3)
        });
    let prefix = if group == "repository" {
        "repository".to_owned()
    } else {
        format!("group-{group}")
    };
    format!("{prefix}-{hash:016x}")
}

fn cap_total_shards(plans: &mut [SuiteShardPlan], max_shards: u64) -> io::Result<()> {
    if plans.len() as u64 > max_shards || max_shards > 256 {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            format!(
                "Set NEXTEST_MAX_SHARDS between {} and 256 so each selected build scope runs within one bounded GitHub matrix.",
                plans.len()
            ),
        ));
    }
    let desired: Vec<_> = plans.iter().map(|suite| suite.plan.shard_count).collect();
    let total: u64 = desired.iter().sum();
    if total <= max_shards {
        return Ok(());
    }
    // Reserve one build per scope, then share additional partitions by demand.
    let remaining = max_shards - plans.len() as u64;
    let demand = total - plans.len() as u64;
    let mut remainders = Vec::new();
    for (index, suite) in plans.iter_mut().enumerate() {
        let weighted = remaining * (desired[index] - 1);
        suite.plan.shard_count = 1 + weighted / demand;
        remainders.push((index, weighted % demand));
    }
    remainders.sort_by_key(|(index, remainder)| (std::cmp::Reverse(*remainder), *index));
    let allocated: u64 = plans.iter().map(|suite| suite.plan.shard_count).sum();
    for (index, _) in remainders
        .into_iter()
        .take((max_shards - allocated) as usize)
    {
        plans[index].plan.shard_count += 1;
    }
    Ok(())
}

fn read_suite_elapsed_seconds(root: &Path, suite: &str) -> io::Result<Vec<f64>> {
    if !root.exists() {
        return Ok(Vec::new());
    }
    let mut times = BTreeMap::new();
    let mut expected_count = None;
    for entry in fs::read_dir(root)? {
        let entry = entry?;
        let name = entry.file_name();
        let Some((artifact_suite, index, count)) = name.to_str().and_then(shard_artifact_parts)
        else {
            continue;
        };
        if artifact_suite != suite {
            continue;
        }
        let (Ok(index), Ok(count)) = (index.parse::<u64>(), count.parse::<u64>()) else {
            return Ok(Vec::new());
        };
        if index == 0 || index > count || expected_count.is_some_and(|prior| prior != count) {
            return Ok(Vec::new());
        }
        expected_count = Some(count);
        let elapsed = read_nextest_elapsed_seconds(&entry.path())?;
        if elapsed.len() != 1 || times.insert(index, elapsed[0]).is_some() {
            return Ok(Vec::new());
        }
    }
    if expected_count != Some(times.len() as u64) {
        return Ok(Vec::new());
    }
    Ok(times.into_values().collect())
}

fn shard_artifact_parts(name: &str) -> Option<(&str, &str, &str)> {
    // Suite names may contain hyphens, including `-of-`. Separate the shard
    // suffix from the right before comparing the complete suite identity.
    let (suite_and_index, count) = name.strip_prefix("nextest-junit-")?.rsplit_once("-of-")?;
    let (suite, index) = suite_and_index.rsplit_once('-')?;
    Some((suite, index, count))
}

pub fn render_suite_shard_outputs(plans: &[SuiteShardPlan]) -> String {
    let mut include = Vec::new();
    for suite in plans {
        for shard in 1..=suite.plan.shard_count {
            include.push(json!({
                "suite": suite.suite,
                "packages": suite.packages.join(" "),
                "shard": shard,
                "shard_count": suite.plan.shard_count,
                "filterset": suite.filterset,
            }));
        }
    }
    format!(
        "has_tests={}\nmatrix={}\n",
        !include.is_empty(),
        json!({"include": include})
    )
}

pub fn render_suite_shard_summary(
    plans: &[SuiteShardPlan],
    selection: &PackageSelection,
) -> String {
    let mut summary = String::from("Rust test selection\n\n");
    if let Some(reason) = &selection.full_reason {
        summary.push_str(&format!(
            "All packages selected: {}\n\n",
            summary_text(reason)
        ));
    }
    for (package, reason) in &selection.reasons {
        summary.push_str(&format!("- {package}: {}\n", summary_text(reason)));
    }
    if plans.is_empty() {
        summary.push_str("No changed inputs require Rust tests.\n");
    }
    summary.push_str(&format!(
        "\nMatrix jobs: {} (package grouping changes build placement, never test selection).\n",
        plans
            .iter()
            .map(|suite| suite.plan.shard_count)
            .sum::<u64>()
    ));
    summary.push_str("\nCargo build scopes (dependencies are built by Cargo; their own tests require separate selection):\n");
    for suite in plans {
        let timing = suite.plan.measured_seconds.map_or_else(
            || "no complete timing history".to_owned(),
            |s| format!("{s:.1}s prior test wall time"),
        );
        summary.push_str(&format!(
            "- {}: packages [{}], {} shard(s), {timing}\n",
            suite.suite,
            suite.packages.join(", "),
            suite.plan.shard_count
        ));
        if suite
            .plan
            .required_shards
            .is_some_and(|desired| desired > suite.plan.shard_count)
        {
            summary.push_str("  The shared job budget limits partitions; inspect slow tests or regroup build scopes before increasing account-wide runner demand.\n");
        }
    }
    summary
}

fn summary_text(text: &str) -> String {
    text.escape_debug()
        .to_string()
        .replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn selection(names: &[&str]) -> PackageSelection {
        PackageSelection {
            reasons: names
                .iter()
                .map(|s| ((*s).to_owned(), "changed input".to_owned()))
                .collect(),
            full_reason: None,
        }
    }

    fn report(root: &Path, suite: &str, index: u64, count: u64, seconds: f64) {
        let dir = root.join(format!("nextest-junit-{suite}-{index}-of-{count}"));
        fs::create_dir_all(&dir).unwrap();
        fs::write(
            dir.join("junit.xml"),
            format!(r#"<testsuites time="{seconds}"/>"#),
        )
        .unwrap();
    }

    #[test]
    fn cargo_package_scopes_and_test_filters_cover_each_selected_target_once() {
        let root = crate::tests::temporary_directory("package-scopes");
        let chosen = selection(&[
            "veln-cli",
            "veln-sema",
            "veln-repo-fuzz",
            "veln-repo-workflow-scripts",
        ]);
        let plans = plan_nextest_suites(&root, &chosen, 90, 4, 16).unwrap();
        assert_eq!(plans.len(), 4);
        assert_eq!(plans[0].packages, ["veln-cli"]);
        assert_eq!(plans[2].packages, ["veln-sema"]);
        assert_eq!(plans[3].suite, "toolchain");
        assert_eq!(plans[3].packages, ["veln-cli"]);
        assert_eq!(plans[3].plan.shard_count, 4);
        assert_eq!(
            plans[1].packages,
            ["veln-repo-fuzz", "veln-repo-workflow-scripts"]
        );
        assert_eq!(plans[1].plan.shard_count, 1);
        assert_eq!(plans[0].filterset, format!("not ({})", plans[3].filterset));
        let output = render_suite_shard_outputs(&plans);
        let matrix: serde_json::Value =
            serde_json::from_str(output.split_once("matrix=").unwrap().1).unwrap();
        let rows = matrix["include"].as_array().unwrap();
        assert_eq!(rows.len(), 7);
        let identities: std::collections::BTreeSet<_> = rows
            .iter()
            .map(|r| format!("{}-{}", r["suite"], r["shard"]))
            .collect();
        assert_eq!(identities.len(), rows.len());
        let summary = render_suite_shard_summary(&plans, &chosen);
        assert!(summary.contains("packages [veln-sema]"));
        assert!(summary.contains("4 shard(s), no complete timing history"));
        assert!(!summary.contains("shared job budget limits partitions"));
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn only_complete_matching_history_increases_package_partitions() {
        let root = crate::tests::temporary_directory("package-timings");
        report(&root, "workspace", 1, 1, 900.0);
        // Another suite with the same prefix must not invalidate this history.
        report(&root, "package-veln-sema-extra", 1, 1, 900.0);
        report(&root, "package-veln-sema", 1, 2, 10.0);
        let chosen = selection(&["veln-sema"]);
        assert_eq!(
            plan_nextest_suites(&root, &chosen, 90, 4, 16).unwrap()[0]
                .plan
                .shard_count,
            1
        );
        report(&root, "package-veln-sema", 2, 2, 100.0);
        let plan = plan_nextest_suites(&root, &chosen, 90, 4, 16)
            .unwrap()
            .remove(0);
        assert_eq!(plan.plan.shard_count, 3);
        assert_eq!(plan.plan.measured_seconds, Some(110.0));
        assert_eq!(
            plan_nextest_suites(&root, &chosen, 90, 4, 2).unwrap()[0]
                .plan
                .shard_count,
            2
        );
        fs::write(
            root.join("nextest-junit-package-veln-sema-2-of-2/junit.xml"),
            "invalid",
        )
        .unwrap();
        assert_eq!(
            plan_nextest_suites(&root, &chosen, 90, 4, 16).unwrap()[0]
                .plan
                .shard_count,
            1
        );
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn empty_selection_has_no_matrix_jobs_and_explains_success() {
        let root = crate::tests::temporary_directory("package-empty");
        let chosen = selection(&[]);
        let plans = plan_nextest_suites(&root, &chosen, 90, 4, 16).unwrap();
        assert!(plans.is_empty());
        assert_eq!(
            render_suite_shard_outputs(&plans),
            "has_tests=false\nmatrix={\"include\":[]}\n"
        );
        assert!(render_suite_shard_summary(&plans, &chosen).contains("No changed inputs"));
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn summary_keeps_paths_on_one_line_and_escapes_html() {
        let chosen = PackageSelection {
            reasons: [("veln-sema".to_owned(), "bad\n::error::<script>".to_owned())].into(),
            full_reason: None,
        };
        let summary = render_suite_shard_summary(&[], &chosen);
        assert!(summary.contains("bad\\n::error::&lt;script&gt;"));
        assert!(!summary.contains("\n::error::"));
    }

    #[test]
    fn grouped_scopes_preserve_every_selected_package_within_the_total_job_budget() {
        let root = crate::tests::temporary_directory("group-budget");
        let chosen = selection(&[
            "veln-ast",
            "veln-source",
            "veln-backend-jvm",
            "veln-cli",
            "veln-sema",
            "veln-language-service",
            "veln-lsp",
            "veln-mcp",
            "veln-repo-fuzz",
        ]);
        report(&root, "toolchain", 1, 1, 600.0);
        report(&root, "package-veln-sema", 1, 1, 200.0);
        let plans = plan_nextest_suites(&root, &chosen, 90, 4, 10).unwrap();
        assert_eq!(plans.len(), 7);
        assert_eq!(
            plans
                .iter()
                .map(|suite| suite.plan.shard_count)
                .sum::<u64>(),
            10
        );
        assert!(plans.iter().all(|suite| suite.plan.shard_count >= 1));
        let mut occurrences = BTreeMap::new();
        for suite in plans.iter().filter(|suite| suite.suite != "toolchain") {
            for package in &suite.packages {
                *occurrences.entry(package.clone()).or_insert(0) += 1;
            }
        }
        assert_eq!(
            occurrences,
            chosen
                .reasons
                .keys()
                .map(|name| (name.clone(), 1))
                .collect()
        );
        let minimum = plan_nextest_suites(&root, &chosen, 90, 4, 7).unwrap();
        assert_eq!(
            minimum
                .iter()
                .map(|suite| suite.plan.shard_count)
                .sum::<u64>(),
            7
        );
        assert!(plan_nextest_suites(&root, &chosen, 90, 4, 6).is_err());
        assert!(plan_nextest_suites(&root, &chosen, 90, 4, 257).is_err());
        let summary = render_suite_shard_summary(&plans, &chosen);
        let (toolchain, next_line) = summary
            .split_once("- toolchain:")
            .unwrap()
            .1
            .split_once('\n')
            .unwrap();
        assert!(toolchain.contains("600.0s prior test wall time"));
        assert!(next_line.starts_with("  The shared job budget limits partitions"));
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn group_timing_identity_changes_with_membership_but_not_input_order() {
        let root = crate::tests::temporary_directory("group-history");
        let original = selection(&["veln-ast", "veln-source"]);
        let plans = plan_nextest_suites(&root, &original, 90, 4, 10).unwrap();
        let identity = plans[0].suite.clone();
        report(&root, &identity, 1, 1, 200.0);
        assert_eq!(
            plan_nextest_suites(&root, &original, 90, 4, 10).unwrap()[0]
                .plan
                .shard_count,
            3
        );
        for (names, same_identity) in [
            (vec!["veln-source", "veln-ast"], true),
            (vec!["veln-source"], false),
            (vec!["veln-ast", "veln-source", "veln-core"], false),
        ] {
            let chosen = selection(&names);
            let plans = plan_nextest_suites(&root, &chosen, 90, 4, 10).unwrap();
            assert_eq!(plans[0].suite == identity, same_identity, "{names:?}");
            assert_eq!(
                plans[0].plan.shard_count,
                if same_identity { 3 } else { 1 },
                "{names:?}"
            );
        }
        fs::remove_dir_all(root).unwrap();
    }
}
