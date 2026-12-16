mod detect;
mod structure;
mod util;

pub mod config;
pub mod diff;
pub mod doctor;
pub mod generate;
pub mod model;
pub mod render;
pub mod scan;
pub mod secret;
pub mod snapshot;

use anyhow::Result;
use std::path::Path;

pub use config::{Config, OutputFormat};
pub use model::*;
pub use scan::{DEFAULT_EXCLUSIONS, ScanOptions};

use util::now_seconds;

pub fn analyze(root: &Path, options: &ScanOptions) -> Result<Analysis> {
    let scanned = scan::scan(root, options)?;
    let detection = detect::detect(&scanned.root, &scanned.files, &scanned.directories);
    let mapped = structure::build(&structure::StructureInput {
        files: &scanned.files,
        directories: &scanned.directories,
        manifests: &detection.manifests,
        configuration_files: &detection.configuration_files,
        documentation_files: &detection.documentation_files,
        instruction_files: &detection.instructions.files,
        important_patterns: &options.important_patterns,
        structure_depth: options.structure_depth,
    })?;

    Ok(Analysis {
        schema_version: model::SCHEMA_VERSION,
        generator: model::GENERATOR.to_string(),
        analyzed_at: now_seconds(),
        project: detection.project,
        git: detection.git,
        counts: scanned.counts,
        ecosystems: detection.ecosystems,
        languages: detection.languages,
        frameworks: detection.frameworks,
        manifests: detection.manifests,
        configuration_files: detection.configuration_files,
        documentation_files: detection.documentation_files,
        test_directories: detection.test_directories,
        instruction_files: detection.instructions.files,
        structure: mapped.entries,
        structure_omitted: mapped.omitted,
        important_files: mapped.important_files,
        commands: detection.commands,
        scan: model::ScanSummary {
            max_depth: options.max_depth,
            max_file_size: options.max_file_size,
            structure_depth: options.structure_depth,
            exclusions: scanned.exclusions,
            important_patterns: options.important_patterns.clone(),
        },
        files: scanned.files,
        directories: scanned.directories,
        warnings: scanned.warnings.samples,
        warning_count: scanned.warnings.total,
    })
}
