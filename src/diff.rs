use crate::model::{
    Analysis, DiffBasis, DiffReport, DiffSummary, FileDelta, FileDiff, FileFingerprint, SetDiff,
};
use std::collections::{BTreeMap, BTreeSet};

pub fn compare(previous: &Analysis, current: &Analysis) -> DiffReport {
    let previous_files = previous
        .files
        .iter()
        .map(|file| (file.path.as_str(), file))
        .collect::<BTreeMap<_, _>>();
    let current_files = current
        .files
        .iter()
        .map(|file| (file.path.as_str(), file))
        .collect::<BTreeMap<_, _>>();
    let mut files = FileDiff::default();
    let mut modified_paths = BTreeSet::new();

    for (path, before) in &previous_files {
        match current_files.get(path) {
            None => files
                .removed
                .push(delta(path, Some(fingerprint(before)), None, None)),
            Some(after) => {
                let (changed, basis) = compare_files(before, after);
                if changed {
                    modified_paths.insert((*path).to_string());
                    files.modified.push(delta(
                        path,
                        Some(fingerprint(before)),
                        Some(fingerprint(after)),
                        basis,
                    ));
                }
            }
        }
    }
    for (path, after) in &current_files {
        if !previous_files.contains_key(path) {
            files
                .added
                .push(delta(path, None, Some(fingerprint(after)), None));
        }
    }

    let previous_directories = previous
        .directories
        .iter()
        .cloned()
        .collect::<BTreeSet<_>>();
    let current_directories = current.directories.iter().cloned().collect::<BTreeSet<_>>();
    let added_directories = current_directories
        .difference(&previous_directories)
        .cloned()
        .collect::<Vec<_>>();
    let removed_directories = previous_directories
        .difference(&current_directories)
        .cloned()
        .collect::<Vec<_>>();

    let previous_manifests = previous
        .manifests
        .iter()
        .map(|manifest| manifest.path.clone())
        .collect::<BTreeSet<_>>();
    let current_manifests = current
        .manifests
        .iter()
        .map(|manifest| manifest.path.clone())
        .collect::<BTreeSet<_>>();
    let manifests_added = current_manifests
        .difference(&previous_manifests)
        .cloned()
        .collect::<Vec<_>>();
    let manifests_removed = previous_manifests
        .difference(&current_manifests)
        .cloned()
        .collect::<Vec<_>>();
    let manifests_modified = current_manifests
        .intersection(&previous_manifests)
        .filter(|path| modified_paths.contains(*path))
        .cloned()
        .collect::<Vec<_>>();
    let manifests = SetDiff {
        added: manifests_added,
        removed: manifests_removed,
        modified: manifests_modified,
    };

    let previous_instructions = previous
        .instruction_files
        .iter()
        .map(|file| file.path.clone())
        .collect::<BTreeSet<_>>();
    let current_instructions = current
        .instruction_files
        .iter()
        .map(|file| file.path.clone())
        .collect::<BTreeSet<_>>();
    let instructions_added = current_instructions
        .difference(&previous_instructions)
        .cloned()
        .collect::<Vec<_>>();
    let instructions_removed = previous_instructions
        .difference(&current_instructions)
        .cloned()
        .collect::<Vec<_>>();
    let instructions_modified = current_instructions
        .intersection(&previous_instructions)
        .filter(|path| modified_paths.contains(*path))
        .cloned()
        .collect::<Vec<_>>();
    let instruction_files = SetDiff {
        added: instructions_added,
        removed: instructions_removed,
        modified: instructions_modified,
    };

    let changed_configuration = changed_configuration(previous, current);
    let configuration_changed = !changed_configuration.is_empty();
    let summary = DiffSummary {
        files_added: files.added.len(),
        files_removed: files.removed.len(),
        files_modified: files.modified.len(),
        directories_added: added_directories.len(),
        directories_removed: removed_directories.len(),
        manifests_changed: manifests.added.len()
            + manifests.removed.len()
            + manifests.modified.len(),
        instruction_files_changed: instruction_files.added.len()
            + instruction_files.removed.len()
            + instruction_files.modified.len(),
        configuration_changed,
    };

    DiffReport {
        schema_version: crate::model::SCHEMA_VERSION,
        generator: crate::model::GENERATOR.to_string(),
        project: current.project.clone(),
        configuration_changed,
        changed_configuration,
        previous_scan: previous.scan.clone(),
        current_scan: current.scan.clone(),
        files,
        directories: SetDiff {
            added: added_directories,
            removed: removed_directories,
            modified: Vec::new(),
        },
        manifests,
        instruction_files,
        summary,
    }
}

fn compare_files(
    before: &crate::model::FileRecord,
    after: &crate::model::FileRecord,
) -> (bool, Option<DiffBasis>) {
    match (before.sha256.as_deref(), after.sha256.as_deref()) {
        (Some(left), Some(right)) => (left != right, Some(DiffBasis::Sha256)),
        (None, None) => (
            before.size != after.size || before.modified_at != after.modified_at,
            Some(DiffBasis::Metadata),
        ),
        _ => (
            before.size != after.size
                || before.modified_at != after.modified_at
                || before.sha256.is_some() != after.sha256.is_some(),
            Some(DiffBasis::Metadata),
        ),
    }
}

fn fingerprint(file: &crate::model::FileRecord) -> FileFingerprint {
    FileFingerprint {
        size: file.size,
        modified_at: file.modified_at,
        sha256: file.sha256.clone(),
    }
}

fn delta(
    path: &str,
    before: Option<FileFingerprint>,
    after: Option<FileFingerprint>,
    basis: Option<DiffBasis>,
) -> FileDelta {
    FileDelta {
        path: path.to_string(),
        before,
        after,
        basis,
    }
}

fn changed_configuration(previous: &Analysis, current: &Analysis) -> Vec<String> {
    let mut changed = Vec::new();
    if previous.scan.max_depth != current.scan.max_depth {
        changed.push("max_depth".to_string());
    }
    if previous.scan.max_file_size != current.scan.max_file_size {
        changed.push("max_file_size".to_string());
    }
    if previous.scan.structure_depth != current.scan.structure_depth {
        changed.push("structure_depth".to_string());
    }
    if !same_list(&previous.scan.exclusions, &current.scan.exclusions) {
        changed.push("exclusions".to_string());
    }
    if !same_list(
        &previous.scan.important_patterns,
        &current.scan.important_patterns,
    ) {
        changed.push("important_files".to_string());
    }
    changed
}

fn same_list(left: &[String], right: &[String]) -> bool {
    let mut left = left.to_vec();
    let mut right = right.to_vec();
    left.sort();
    right.sort();
    left == right
}
