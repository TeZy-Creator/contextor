use crate::{
    detect,
    model::{Counts, FileRecord},
    util::{Warnings, file_sha256, relative_path, unix_seconds},
};
use anyhow::{Context, Result, bail};
use ignore::{WalkBuilder, overrides::OverrideBuilder};
use std::{
    collections::BTreeSet,
    fs,
    path::{Path, PathBuf},
};

pub const DEFAULT_EXCLUSIONS: &[&str] = &[
    ".git",
    "node_modules",
    "target",
    "dist",
    "build",
    "bin",
    "obj",
    ".venv",
    "venv",
    "__pycache__",
    "vendor",
    ".env",
    ".env.local",
    ".env.*.local",
];

#[derive(Debug, Clone)]
pub struct ScanOptions {
    pub max_depth: usize,
    pub max_file_size: u64,
    pub structure_depth: usize,
    pub exclusions: Vec<String>,
    pub important_patterns: Vec<String>,
    pub hash_files: bool,
}

impl Default for ScanOptions {
    fn default() -> Self {
        Self {
            max_depth: 12,
            max_file_size: 1024 * 1024,
            structure_depth: 3,
            exclusions: Vec::new(),
            important_patterns: Vec::new(),
            hash_files: true,
        }
    }
}

#[derive(Debug)]
pub struct ScanResult {
    pub root: PathBuf,
    pub files: Vec<FileRecord>,
    pub directories: Vec<String>,
    pub counts: Counts,
    pub warnings: Warnings,
    pub exclusions: Vec<String>,
}

pub fn scan(root: &Path, options: &ScanOptions) -> Result<ScanResult> {
    let metadata = fs::metadata(root)
        .with_context(|| format!("cannot access repository path `{}`", root.display()))?;
    if !metadata.is_dir() {
        bail!("`{}` is not a directory", root.display());
    }
    let root = root
        .canonicalize()
        .with_context(|| format!("cannot resolve repository path `{}`", root.display()))?;

    let mut exclusions = DEFAULT_EXCLUSIONS
        .iter()
        .map(|pattern| pattern.to_string())
        .collect::<Vec<_>>();
    exclusions.extend(options.exclusions.iter().cloned());
    let mut seen = BTreeSet::new();
    exclusions.retain(|pattern| seen.insert(pattern.clone()));

    let mut overrides = OverrideBuilder::new(&root);
    for pattern in &exclusions {
        add_exclusion(&mut overrides, pattern)?;
    }
    let overrides = overrides
        .build()
        .context("cannot build exclusion patterns")?;

    let mut builder = WalkBuilder::new(&root);
    builder
        .hidden(false)
        .parents(false)
        .git_global(false)
        .git_ignore(true)
        .git_exclude(true)
        .require_git(false)
        .follow_links(false)
        .max_depth(Some(options.max_depth))
        .sort_by_file_name(|left, right| left.cmp(right))
        .overrides(overrides);

    let mut files = Vec::new();
    let mut directories = Vec::new();
    let mut warnings = Warnings::default();
    let mut total_bytes = 0_u64;

    for entry in builder.build() {
        let entry = match entry {
            Ok(entry) => entry,
            Err(error) => {
                warnings.push(format!("unreadable path: {error}"));
                continue;
            }
        };
        if entry.depth() == 0 {
            continue;
        }
        let Some(file_type) = entry.file_type() else {
            continue;
        };
        let relative = relative_path(&root, entry.path());
        if relative.is_empty() {
            continue;
        }
        if file_type.is_symlink() {
            continue;
        }
        if file_type.is_dir() {
            directories.push(relative);
            continue;
        }
        if !file_type.is_file() {
            continue;
        }
        let metadata = match entry.metadata() {
            Ok(metadata) => metadata,
            Err(error) => {
                warnings.push(format!("cannot read metadata for `{relative}`: {error}"));
                continue;
            }
        };
        let size = metadata.len();
        let sha256 = if options.hash_files && size <= options.max_file_size {
            match file_sha256(entry.path()) {
                Ok(hash) => Some(hash),
                Err(error) => {
                    warnings.push(format!("cannot hash `{relative}`: {error:#}"));
                    None
                }
            }
        } else {
            None
        };
        total_bytes = total_bytes.saturating_add(size);
        files.push(FileRecord {
            language: detect::language_for_path(&relative).map(str::to_string),
            path: relative,
            size,
            modified_at: metadata.modified().map(unix_seconds).unwrap_or(0),
            sha256,
        });
    }

    files.sort_by(|left, right| left.path.cmp(&right.path));
    directories.sort();
    directories.dedup();

    let counts = Counts {
        files: files.len(),
        directories: directories.len(),
        total_bytes,
    };
    Ok(ScanResult {
        root,
        files,
        directories,
        counts,
        warnings,
        exclusions,
    })
}

fn add_exclusion(builder: &mut OverrideBuilder, pattern: &str) -> Result<()> {
    let pattern = pattern
        .trim()
        .trim_start_matches("./")
        .trim_end_matches('/');
    if pattern.is_empty() {
        return Ok(());
    }
    let candidates = if pattern.contains('/') || pattern.contains('*') {
        vec![pattern.to_string()]
    } else {
        vec![
            pattern.to_string(),
            format!("**/{pattern}"),
            format!("{pattern}/**"),
            format!("**/{pattern}/**"),
        ]
    };
    for candidate in candidates {
        let glob = format!("!{candidate}");
        builder
            .add(&glob)
            .with_context(|| format!("invalid exclusion pattern `{pattern}`"))?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    fn write(path: &Path, contents: &str) {
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent).expect("create parent");
        }
        fs::write(path, contents).expect("write fixture");
    }

    #[test]
    fn respects_gitignore_and_builtin_exclusions() {
        let temp = tempfile::tempdir().expect("tempdir");
        let root = temp.path();
        write(&root.join("src/main.rs"), "fn main() {}");
        write(&root.join("node_modules/pkg/index.js"), "x");
        write(&root.join(".gitignore"), "ignored.txt\n");
        write(&root.join("ignored.txt"), "x");
        write(&root.join(".github/workflows/ci.yml"), "on: push");
        let result = scan(
            root,
            &ScanOptions {
                max_depth: 12,
                max_file_size: 1024,
                structure_depth: 3,
                exclusions: Vec::new(),
                important_patterns: Vec::new(),
                hash_files: true,
            },
        )
        .expect("scan");
        let paths = result
            .files
            .iter()
            .map(|file| file.path.as_str())
            .collect::<Vec<_>>();
        assert!(paths.contains(&"src/main.rs"));
        assert!(paths.contains(&".github/workflows/ci.yml"));
        assert!(!paths.contains(&"ignored.txt"));
        assert!(!paths.iter().any(|path| path.starts_with("node_modules/")));
        assert!(!paths.iter().any(|path| path.starts_with(".git/")));
        assert!(result.files.iter().all(|file| file.sha256.is_some()));
    }

    #[test]
    fn custom_exclusion_globs_are_applied() {
        let temp = tempfile::tempdir().expect("tempdir");
        let root = temp.path();
        write(&root.join("keep.rs"), "");
        write(&root.join("skip/generated.rs"), "");
        let result = scan(
            root,
            &ScanOptions {
                max_depth: 12,
                max_file_size: 1024,
                structure_depth: 3,
                exclusions: vec!["skip".to_string()],
                important_patterns: Vec::new(),
                hash_files: false,
            },
        )
        .expect("scan");
        assert_eq!(result.files.len(), 1);
        assert_eq!(result.files[0].path, "keep.rs");
    }

    #[test]
    fn large_files_are_indexed_without_hashing() {
        let temp = tempfile::tempdir().expect("tempdir");
        let root = temp.path();
        write(&root.join("large.txt"), "0123456789");
        let result = scan(
            root,
            &ScanOptions {
                max_depth: 12,
                max_file_size: 4,
                structure_depth: 3,
                exclusions: Vec::new(),
                important_patterns: Vec::new(),
                hash_files: true,
            },
        )
        .expect("scan");
        assert_eq!(result.files.len(), 1);
        assert_eq!(result.counts.total_bytes, 10);
        assert!(result.files[0].sha256.is_none());
    }
}
