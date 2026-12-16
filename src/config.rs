use anyhow::{Context, Result, bail};
use clap::ValueEnum;
use serde::{Deserialize, Serialize};
use std::{
    fs,
    path::{Path, PathBuf},
};

pub const CONFIG_FILE: &str = "contextor.toml";
const MAX_CONFIG_BYTES: u64 = 256 * 1024;
const MIB: u64 = 1024 * 1024;

pub const TEMPLATE: &str = r#"# Contextor configuration. Every field is optional.
# Custom exclusions are added to the built-in list.
exclude = []

# Recursion limit for repository analysis.
max_depth = 12

# Directory depth used by the compact structure map.
structure_depth = 3

# Files above this size are indexed but never read or hashed.
max_file_size = 1048576

# Extra glob patterns to rank as important files.
important_files = []

[output]
format = "markdown"

# Mask base64-looking values and path segments too. Noisier; opt-in.
strict_redaction = false

[instructions]
# Agent instruction files above either limit are reported, not parsed.
max_bytes = 65536
max_lines = 500
"#;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, ValueEnum)]
#[serde(rename_all = "lowercase")]
pub enum OutputFormat {
    Markdown,
    Json,
}

impl OutputFormat {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Markdown => "markdown",
            Self::Json => "json",
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct OutputConfig {
    pub format: OutputFormat,
    /// Mask base64-looking values and path segments in addition to the default rules.
    pub strict_redaction: bool,
}

impl Default for OutputConfig {
    fn default() -> Self {
        Self {
            format: OutputFormat::Markdown,
            strict_redaction: false,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct InstructionConfig {
    pub max_bytes: usize,
    pub max_lines: usize,
}

impl Default for InstructionConfig {
    fn default() -> Self {
        Self {
            max_bytes: 65_536,
            max_lines: 500,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Config {
    pub exclude: Vec<String>,
    pub max_depth: usize,
    pub structure_depth: usize,
    pub max_file_size: u64,
    pub important_files: Vec<String>,
    pub output: OutputConfig,
    pub instructions: InstructionConfig,
}

impl Default for Config {
    fn default() -> Self {
        Self {
            exclude: Vec::new(),
            max_depth: 12,
            structure_depth: 3,
            max_file_size: 1024 * 1024,
            important_files: Vec::new(),
            output: OutputConfig::default(),
            instructions: InstructionConfig::default(),
        }
    }
}

pub fn config_path(root: &Path) -> PathBuf {
    root.join(CONFIG_FILE)
}

pub fn load(root: &Path) -> Result<Config> {
    let path = config_path(root);
    let metadata = match fs::symlink_metadata(&path) {
        Ok(metadata) => metadata,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(Config::default()),
        Err(error) => {
            return Err(error).with_context(|| format!("cannot inspect {}", path.display()));
        }
    };
    if !metadata.file_type().is_file() || metadata.file_type().is_symlink() {
        bail!(
            "{} must be a regular file (symbolic links are not followed)",
            path.display()
        );
    }
    if metadata.len() > MAX_CONFIG_BYTES {
        bail!("{} is larger than 256 KiB", path.display());
    }
    let bytes = fs::read(&path).with_context(|| format!("cannot read {}", path.display()))?;
    if bytes.contains(&0) {
        bail!("{} is not a text file", path.display());
    }
    let text = String::from_utf8(bytes)
        .with_context(|| format!("{} is not valid UTF-8", path.display()))?;
    let config: Config =
        toml::from_str(&text).with_context(|| format!("invalid TOML in {}", path.display()))?;
    config
        .validate()
        .with_context(|| format!("invalid configuration in {}", path.display()))?;
    Ok(config)
}

impl Config {
    pub fn validate(&self) -> Result<()> {
        if !(1..=128).contains(&self.max_depth) {
            bail!("max_depth must be between 1 and 128");
        }
        if !(1..=12).contains(&self.structure_depth) {
            bail!("structure_depth must be between 1 and 12");
        }
        if !(1..=64 * MIB).contains(&self.max_file_size) {
            bail!("max_file_size must be between 1 byte and 64 MiB");
        }
        if !(1..=4 * MIB as usize).contains(&self.instructions.max_bytes) {
            bail!("instructions.max_bytes must be between 1 byte and 4 MiB");
        }
        if !(1..=100_000).contains(&self.instructions.max_lines) {
            bail!("instructions.max_lines must be between 1 and 100000");
        }
        for pattern in &self.exclude {
            if pattern.trim().is_empty() {
                bail!("exclude patterns cannot be empty");
            }
        }
        for pattern in &self.important_files {
            globset::GlobBuilder::new(pattern)
                .literal_separator(true)
                .build()
                .with_context(|| format!("invalid important_files glob `{pattern}`"))?;
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn shipped_template_is_valid() {
        let config: Config = toml::from_str(TEMPLATE).expect("template must parse");
        config.validate().expect("template must validate");
        assert_eq!(config.max_depth, 12);
    }

    #[test]
    fn malformed_config_is_rejected() {
        let error = toml::from_str::<Config>("max_depth = ").expect_err("must fail");
        assert!(error.to_string().contains("value"));
    }
}
