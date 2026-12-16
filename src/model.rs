use serde::{Deserialize, Serialize};

pub const SCHEMA_VERSION: u32 = 1;
pub const GENERATOR: &str = concat!("contextor ", env!("CARGO_PKG_VERSION"));

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Confidence {
    Detected,
    Inferred,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum CommandPurpose {
    Build,
    Test,
}

impl CommandPurpose {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Build => "build",
            Self::Test => "test",
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ProjectInfo {
    pub name: String,
    pub name_source: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct GitInfo {
    pub branch: Option<String>,
    pub commit: Option<String>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct Counts {
    pub files: usize,
    pub directories: usize,
    pub total_bytes: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LanguageStat {
    pub name: String,
    pub files: usize,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Framework {
    pub name: String,
    pub ecosystem: String,
    pub evidence: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ManifestFile {
    pub path: String,
    pub kind: String,
    pub category: ManifestCategory,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ManifestCategory {
    Project,
    Dependencies,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct InstructionFileInfo {
    pub path: String,
    pub bytes: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct StructureEntry {
    pub path: String,
    pub files: usize,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ImportantFile {
    pub path: String,
    pub category: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CommandInfo {
    pub purpose: CommandPurpose,
    pub command: String,
    pub confidence: Confidence,
    pub source: String,
    pub executed: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ScanSummary {
    pub max_depth: usize,
    pub max_file_size: u64,
    pub structure_depth: usize,
    pub exclusions: Vec<String>,
    pub important_patterns: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct FileRecord {
    pub path: String,
    pub size: u64,
    pub modified_at: u64,
    pub sha256: Option<String>,
    pub language: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Analysis {
    pub schema_version: u32,
    pub generator: String,
    pub analyzed_at: u64,
    pub project: ProjectInfo,
    pub git: Option<GitInfo>,
    pub counts: Counts,
    pub ecosystems: Vec<String>,
    pub languages: Vec<LanguageStat>,
    pub frameworks: Vec<Framework>,
    pub manifests: Vec<ManifestFile>,
    pub configuration_files: Vec<String>,
    pub documentation_files: Vec<String>,
    pub test_directories: Vec<String>,
    pub instruction_files: Vec<InstructionFileInfo>,
    pub structure: Vec<StructureEntry>,
    pub structure_omitted: usize,
    pub important_files: Vec<ImportantFile>,
    pub commands: Vec<CommandInfo>,
    pub scan: ScanSummary,
    pub files: Vec<FileRecord>,
    pub directories: Vec<String>,
    pub warnings: Vec<String>,
    pub warning_count: usize,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ContextDocument {
    pub schema_version: u32,
    pub generator: String,
    pub project: ProjectInfo,
    pub git: Option<GitInfo>,
    pub counts: Counts,
    pub ecosystems: Vec<String>,
    pub languages: Vec<LanguageStat>,
    pub frameworks: Vec<Framework>,
    pub structure: Vec<StructureEntry>,
    pub structure_omitted: usize,
    pub important_files: Vec<ImportantFile>,
    pub commands: Vec<CommandInfo>,
    pub instruction_files: Vec<String>,
    pub test_directories: Vec<String>,
    pub documentation_files: Vec<String>,
    pub configuration_files: Vec<String>,
    pub manifests: Vec<ManifestFile>,
}

impl From<&Analysis> for ContextDocument {
    fn from(analysis: &Analysis) -> Self {
        Self {
            schema_version: SCHEMA_VERSION,
            generator: GENERATOR.to_string(),
            project: analysis.project.clone(),
            git: analysis.git.clone(),
            counts: analysis.counts.clone(),
            ecosystems: analysis.ecosystems.clone(),
            languages: analysis.languages.clone(),
            frameworks: analysis.frameworks.clone(),
            structure: analysis.structure.clone(),
            structure_omitted: analysis.structure_omitted,
            important_files: analysis.important_files.clone(),
            commands: analysis.commands.clone(),
            instruction_files: analysis
                .instruction_files
                .iter()
                .map(|file| file.path.clone())
                .collect(),
            test_directories: analysis.test_directories.clone(),
            documentation_files: analysis.documentation_files.clone(),
            configuration_files: analysis.configuration_files.clone(),
            manifests: analysis.manifests.clone(),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Finding {
    pub code: String,
    pub confidence: Confidence,
    pub message: String,
    pub line: Option<usize>,
    pub evidence: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct InstructionReport {
    pub path: String,
    pub bytes: u64,
    pub lines: Option<usize>,
    pub findings: Vec<Finding>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct DoctorTotals {
    pub instruction_files: usize,
    pub confirmed: usize,
    pub possible: usize,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DoctorReport {
    pub schema_version: u32,
    pub generator: String,
    pub totals: DoctorTotals,
    pub files: Vec<InstructionReport>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct FileFingerprint {
    pub size: u64,
    pub modified_at: u64,
    pub sha256: Option<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum DiffBasis {
    Sha256,
    Metadata,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct FileDelta {
    pub path: String,
    pub before: Option<FileFingerprint>,
    pub after: Option<FileFingerprint>,
    pub basis: Option<DiffBasis>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct FileDiff {
    pub added: Vec<FileDelta>,
    pub removed: Vec<FileDelta>,
    pub modified: Vec<FileDelta>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct SetDiff {
    pub added: Vec<String>,
    pub removed: Vec<String>,
    pub modified: Vec<String>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct DiffSummary {
    pub files_added: usize,
    pub files_removed: usize,
    pub files_modified: usize,
    pub directories_added: usize,
    pub directories_removed: usize,
    pub manifests_changed: usize,
    pub instruction_files_changed: usize,
    pub configuration_changed: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DiffReport {
    pub schema_version: u32,
    pub generator: String,
    pub project: ProjectInfo,
    pub configuration_changed: bool,
    pub changed_configuration: Vec<String>,
    pub previous_scan: ScanSummary,
    pub current_scan: ScanSummary,
    pub files: FileDiff,
    pub directories: SetDiff,
    pub manifests: SetDiff,
    pub instruction_files: SetDiff,
    pub summary: DiffSummary,
}
