use super::terms::atom;
use super::{
    COMPANION_SCHEMA_PROJECT, CORPUS_DIRECTORY_CHECKS, CORPUS_EXPLICIT_PACKAGE_PROJECTS,
    CORPUS_EXPLICIT_PROJECTS, CORPUS_MANIFEST_PROJECTS, companion_schema_project, corpus_project,
    directory_check_project, effect_fixture_project, explicit_corpus_project, module,
    single_file_batches, workspace_batches, write_case, write_project_sources,
};
use std::{
    collections::{BTreeMap, BTreeSet},
    fs,
    io::{self, Write},
    path::Path,
};
use veln_project::Project;

pub(super) fn write_tracked_corpus(out: &mut impl Write, files: &str) -> io::Result<()> {
    let index = CorpusIndex::new(files);
    let mut observed = single_file_batches(files.split('\0'), &index.case_paths, &index.fixtures)?;
    // Nested roots and case markers may sort between sources in a workspace.
    // Keep those positions while observing the root package just once.
    let tracked = files
        .split('\0')
        .filter(|path| path.ends_with(".veln"))
        .collect();
    observed.extend(workspace_batches(Path::new("."), &tracked)?);
    write_corpus(out, files, index, observed)
}

struct CorpusIndex<'a> {
    fixtures: BTreeSet<&'a str>,
    projects: BTreeMap<&'a str, Vec<&'a str>>,
    case_paths: BTreeMap<&'a str, &'a str>,
}

impl<'a> CorpusIndex<'a> {
    fn new(files: &'a str) -> Self {
        let fixtures = files
            .split('\0')
            .filter_map(effect_fixture_project)
            .collect();
        let mut projects = BTreeMap::<_, Vec<_>>::new();
        let mut case_paths = BTreeMap::new();
        for path in files.split('\0') {
            if let Some(prefix) = path.strip_suffix("case.toml").filter(|p| p.ends_with('/')) {
                case_paths.insert(prefix, path);
            } else if path.ends_with(".veln")
                && let Some((prefix, relative)) = corpus_project(path, &fixtures)
            {
                projects.entry(prefix).or_default().push(relative);
            }
        }
        Self {
            fixtures,
            projects,
            case_paths,
        }
    }
}

fn write_corpus(
    out: &mut impl Write,
    files: &str,
    mut index: CorpusIndex<'_>,
    mut observed: BTreeMap<&str, Vec<u8>>,
) -> io::Result<()> {
    let mut count = 0;
    let mut cases = 0;
    let mut emitted_case = None;
    for path in files.split('\0') {
        if path.ends_with("/case.toml") {
            cases += 1;
            if emitted_case != Some(path) {
                write_case(out, path)?;
            }
        }
        if !path.ends_with(".veln") {
            continue;
        }
        if let Some((prefix, _)) = corpus_project(path, &index.fixtures) {
            // Each subtree is contiguous in Git's path order. Its source
            // batches keep that order but share one resolved project.
            if let Some(paths) = index.projects.remove(prefix) {
                emitted_case = write_project_batch(out, &index, prefix, &paths)?;
                count += paths.len();
            }
        } else {
            count += 1;
            write_single_source(out, path, observed.remove(path))?;
        }
    }
    if count == 0 || cases == 0 {
        return Err(io::Error::other(
            "No corpus inputs: run the oracle from the repository root",
        ));
    }
    writeln!(out, "fact(end_corpus({cases},{count})).")
}

fn write_project_batch<'a>(
    out: &mut impl Write,
    index: &CorpusIndex<'a>,
    prefix: &str,
    paths: &[&str],
) -> io::Result<Option<&'a str>> {
    let case = index.case_paths.get(prefix).copied();
    let fixture = index.fixtures.contains(prefix);
    let explicit = fixture
        || CORPUS_EXPLICIT_PROJECTS.contains(&prefix)
        || CORPUS_EXPLICIT_PACKAGE_PROJECTS.contains(&prefix);
    let directory_check = CORPUS_DIRECTORY_CHECKS.contains(&prefix);
    let root = prefix.trim_end_matches('/');
    let project = if directory_check {
        let case = case
            .ok_or_else(|| io::Error::other("Corpus directory check requires a case manifest"))?;
        directory_check_project(case, root, paths)?
    } else if explicit {
        let case = case
            .ok_or_else(|| io::Error::other("Explicit corpus project requires a case manifest"))?;
        if prefix == COMPANION_SCHEMA_PROJECT {
            companion_schema_project(Path::new("."), case, root, paths)?
        } else {
            explicit_corpus_project(Path::new("."), case, root, paths, fixture)?
        }
    } else {
        Project::discover(root, &[])?
    };
    // The root case marker can sort between two root sources.
    // Emit it during the shared pass, not after the last batch.
    let case = case.filter(|_| {
        (CORPUS_MANIFEST_PROJECTS.contains(&prefix) || explicit || directory_check)
            && sources_straddle_case_marker(paths)
    });
    write_project_sources(out, &project, paths, prefix, case)?;
    Ok(case)
}

fn sources_straddle_case_marker(paths: &[&str]) -> bool {
    paths.first().is_some_and(|p| *p < "case.toml")
        && paths.last().is_some_and(|p| *p > "case.toml")
}

fn write_single_source(out: &mut impl Write, path: &str, batch: Option<Vec<u8>>) -> io::Result<()> {
    if let Some(batch) = batch {
        return out.write_all(&batch);
    }
    let bytes = fs::read(path)?;
    match std::str::from_utf8(&bytes) {
        Ok(text) => module(out, path, text),
        Err(_) => writeln!(out, "fact(invalid_utf8({})).", atom(path)),
    }
}
