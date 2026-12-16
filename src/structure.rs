use crate::{
    model::{
        FileRecord, ImportantFile, InstructionFileInfo, ManifestCategory, ManifestFile,
        StructureEntry,
    },
    util::{basename, is_root_file, path_depth},
};
use anyhow::{Context, Result};
use globset::{GlobBuilder, GlobSet, GlobSetBuilder};
use std::collections::{BTreeMap, BTreeSet};

const MAX_STRUCTURE_ENTRIES: usize = 40;
const MAX_IMPORTANT_FILES: usize = 20;

const CONVENTIONAL_DIRECTORIES: &[&str] = &[
    "src",
    "lib",
    "app",
    "apps",
    "packages",
    "crates",
    "cmd",
    "internal",
    "pkg",
    "tests",
    "test",
    "spec",
    "docs",
    "documentation",
    "examples",
    "benches",
    "scripts",
    "config",
    "configs",
    "infra",
    "infrastructure",
    "migrations",
    "public",
    "assets",
    ".github",
    "api",
    "server",
    "client",
    "web",
    "backend",
    "frontend",
    "core",
    "modules",
    "services",
];

const LOCKFILES: &[&str] = &[
    "Cargo.lock",
    "package-lock.json",
    "pnpm-lock.yaml",
    "yarn.lock",
    "bun.lockb",
    "poetry.lock",
    "Pipfile.lock",
    "Gemfile.lock",
    "go.sum",
    "composer.lock",
    "pubspec.lock",
];

const ENTRY_POINTS: &[&str] = &[
    "src/main.rs",
    "src/lib.rs",
    "build.rs",
    "src/main.ts",
    "src/index.ts",
    "src/app.ts",
    "src/main.js",
    "src/index.js",
    "src/main.py",
    "src/lib.py",
    "main.py",
    "app.py",
    "manage.py",
    "main.go",
    "cmd/main.go",
    "Program.cs",
    "index.ts",
    "index.js",
];

pub struct StructureResult {
    pub entries: Vec<StructureEntry>,
    pub omitted: usize,
    pub important_files: Vec<ImportantFile>,
}

pub struct StructureInput<'a> {
    pub files: &'a [FileRecord],
    pub directories: &'a [String],
    pub manifests: &'a [ManifestFile],
    pub configuration_files: &'a [String],
    pub documentation_files: &'a [String],
    pub instruction_files: &'a [InstructionFileInfo],
    pub important_patterns: &'a [String],
    pub structure_depth: usize,
}

pub fn build(input: &StructureInput<'_>) -> Result<StructureResult> {
    let StructureInput {
        files,
        directories,
        manifests,
        configuration_files,
        documentation_files,
        instruction_files,
        important_patterns,
        structure_depth,
    } = *input;
    let mut subtree_counts = directories
        .iter()
        .map(|directory| (directory.as_str(), 0_usize))
        .collect::<BTreeMap<_, _>>();
    for file in files {
        let parts = file.path.split('/').collect::<Vec<_>>();
        for index in 1..parts.len() {
            let directory = parts[..index].join("/");
            if let Some(count) = subtree_counts.get_mut(directory.as_str()) {
                *count += 1;
            }
        }
    }

    let important_paths = manifests
        .iter()
        .map(|manifest| manifest.path.as_str())
        .chain(configuration_files.iter().map(String::as_str))
        .chain(instruction_files.iter().map(|file| file.path.as_str()))
        .collect::<BTreeSet<_>>();
    let mut candidates = directories
        .iter()
        .filter(|directory| path_depth(directory) <= structure_depth)
        .filter_map(|directory| {
            let files = *subtree_counts.get(directory.as_str())?;
            if files == 0 {
                return None;
            }
            let depth = path_depth(directory);
            let first = directory.split('/').next().unwrap_or(directory);
            let conventional = CONVENTIONAL_DIRECTORIES.contains(&first);
            let contains_important = important_paths
                .iter()
                .any(|path| path.starts_with(&format!("{directory}/")));
            let score = usize::from(conventional) * 10_000
                + usize::from(depth == 1) * 100
                + files.min(500)
                + usize::from(contains_important) * 400
                + (structure_depth.saturating_sub(depth)) * 5;
            Some((directory.clone(), files, score))
        })
        .collect::<Vec<_>>();
    candidates.sort_by(|left, right| right.2.cmp(&left.2).then_with(|| left.0.cmp(&right.0)));
    let mut selected = BTreeSet::new();
    for (directory, _, _) in &candidates {
        if selected.len() >= MAX_STRUCTURE_ENTRIES {
            break;
        }
        selected.insert(directory.clone());
        let mut ancestor = directory.as_str();
        while let Some(parent) = ancestor.rsplit_once('/').map(|(parent, _)| parent) {
            if direct_child_candidate(parent, &subtree_counts, structure_depth) {
                selected.insert(parent.to_string());
            }
            ancestor = parent;
        }
    }
    let entries = selected
        .iter()
        .filter_map(|directory| {
            subtree_counts
                .get(directory.as_str())
                .map(|files| StructureEntry {
                    path: directory.clone(),
                    files: *files,
                })
        })
        .collect::<Vec<_>>();
    let omitted = directories.len().saturating_sub(entries.len());

    let important_files = rank_important_files(
        files,
        manifests,
        configuration_files,
        documentation_files,
        instruction_files,
        important_patterns,
    )?;

    Ok(StructureResult {
        entries,
        omitted,
        important_files,
    })
}

fn direct_child_candidate(
    directory: &str,
    subtree_counts: &BTreeMap<&str, usize>,
    structure_depth: usize,
) -> bool {
    path_depth(directory) <= structure_depth
        && subtree_counts
            .get(directory)
            .is_some_and(|files| *files > 0)
}

fn rank_important_files(
    files: &[FileRecord],
    manifests: &[ManifestFile],
    configuration_files: &[String],
    documentation_files: &[String],
    instruction_files: &[InstructionFileInfo],
    important_patterns: &[String],
) -> Result<Vec<ImportantFile>> {
    let manifest_categories = manifests
        .iter()
        .map(|manifest| (manifest.path.as_str(), manifest.category))
        .collect::<BTreeMap<_, _>>();
    let configuration = configuration_files
        .iter()
        .map(String::as_str)
        .collect::<BTreeSet<_>>();
    let documentation = documentation_files
        .iter()
        .map(String::as_str)
        .collect::<BTreeSet<_>>();
    let instructions = instruction_files
        .iter()
        .map(|file| file.path.as_str())
        .collect::<BTreeSet<_>>();
    let custom = build_glob_set(important_patterns)?;

    let mut ranked: BTreeMap<&str, (usize, &str)> = BTreeMap::new();
    for file in files {
        let path = file.path.as_str();
        let mut score = 0;
        let mut category = "";
        if instructions.contains(path) {
            score = 1_000;
            category = "agent instructions";
        } else if let Some(manifest_category) = manifest_categories.get(path) {
            if is_root_file(path) {
                score = if *manifest_category == ManifestCategory::Project {
                    900
                } else {
                    500
                };
                category = "project manifest";
            } else {
                score = 450;
                category = "package manifest";
            }
        } else if is_root_file(path) && basename(path).eq_ignore_ascii_case("readme.md") {
            score = 850;
            category = "documentation";
        } else if configuration.contains(path) {
            let is_lockfile = LOCKFILES.contains(&basename(path));
            score = if path.starts_with(".github/workflows/") {
                650
            } else if is_lockfile {
                300
            } else {
                700
            };
            category = if path.starts_with(".github/workflows/") {
                "CI configuration"
            } else if is_lockfile {
                "dependency lockfile"
            } else {
                "configuration"
            };
        } else if documentation.contains(path) {
            score = 350;
            category = "documentation";
        } else if ENTRY_POINTS.contains(&path) {
            score = 600;
            category = "entry point";
        }
        if score == 0 && custom.is_match(path) {
            score = 750;
            category = "custom pattern";
        }
        if score == 0 {
            continue;
        }
        if is_root_file(path) {
            score += 50;
        }
        ranked
            .entry(path)
            .and_modify(|entry| {
                if score > entry.0 {
                    *entry = (score, category);
                }
            })
            .or_insert((score, category));
    }

    let mut ranked = ranked
        .into_iter()
        .map(|(path, (score, category))| (path, score, category))
        .collect::<Vec<_>>();
    ranked.sort_by(|left, right| right.1.cmp(&left.1).then_with(|| left.0.cmp(right.0)));
    ranked.truncate(MAX_IMPORTANT_FILES);
    Ok(ranked
        .into_iter()
        .map(|(path, _, category)| ImportantFile {
            path: path.to_string(),
            category: category.to_string(),
        })
        .collect())
}

fn build_glob_set(patterns: &[String]) -> Result<GlobSet> {
    let mut builder = GlobSetBuilder::new();
    for pattern in patterns {
        let glob = GlobBuilder::new(pattern)
            .literal_separator(true)
            .build()
            .with_context(|| format!("invalid important_files glob `{pattern}`"))?;
        builder.add(glob);
    }
    builder
        .build()
        .context("cannot compile important file globs")
}
