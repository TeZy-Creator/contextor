use anyhow::{Context, Result};
use sha2::{Digest, Sha256};
use std::{
    fs::File,
    io::Read,
    path::{Component, Path},
    time::{SystemTime, UNIX_EPOCH},
};

pub(crate) const MAX_WARNING_SAMPLES: usize = 100;

#[derive(Debug, Default)]
pub struct Warnings {
    pub total: usize,
    pub samples: Vec<String>,
}

impl Warnings {
    pub fn push(&mut self, message: impl Into<String>) {
        self.total += 1;
        if self.samples.len() < MAX_WARNING_SAMPLES {
            self.samples.push(one_line(&message.into()));
        }
    }
}

pub(crate) enum TextRead {
    Text(String),
    TooLarge,
    Binary,
    Error(String),
}

pub(crate) fn read_text_capped(path: &Path, max_bytes: u64) -> TextRead {
    let file = match File::open(path) {
        Ok(file) => file,
        Err(error) => return TextRead::Error(error.to_string()),
    };
    let metadata = match file.metadata() {
        Ok(metadata) => metadata,
        Err(error) => return TextRead::Error(error.to_string()),
    };
    if metadata.len() > max_bytes {
        return TextRead::TooLarge;
    }
    let mut bytes = Vec::new();
    if let Err(error) = file
        .take(max_bytes.saturating_add(1))
        .read_to_end(&mut bytes)
    {
        return TextRead::Error(error.to_string());
    }
    if bytes.len() as u64 > max_bytes {
        return TextRead::TooLarge;
    }
    if bytes.contains(&0) {
        return TextRead::Binary;
    }
    match String::from_utf8(bytes) {
        Ok(text) => TextRead::Text(text),
        Err(_) => TextRead::Binary,
    }
}

pub(crate) fn file_sha256(path: &Path) -> Result<String> {
    let mut file = File::open(path)
        .with_context(|| format!("cannot open {}", safe_path(&path.to_string_lossy())))?;
    let mut hasher = Sha256::new();
    let mut buffer = [0_u8; 64 * 1024];
    loop {
        let read = file
            .read(&mut buffer)
            .context("cannot read file for hashing")?;
        if read == 0 {
            break;
        }
        hasher.update(&buffer[..read]);
    }
    let digest = hasher.finalize();
    let mut hex = String::with_capacity(digest.len() * 2);
    for byte in digest {
        use std::fmt::Write as _;
        write!(&mut hex, "{byte:02x}").expect("writing to a String cannot fail");
    }
    Ok(hex)
}

pub(crate) fn relative_path(root: &Path, path: &Path) -> String {
    let relative = path.strip_prefix(root).unwrap_or(path);
    relative
        .components()
        .filter_map(|component| match component {
            Component::Normal(part) => Some(part.to_string_lossy().into_owned()),
            Component::ParentDir => Some("..".to_string()),
            Component::CurDir => None,
            Component::RootDir | Component::Prefix(_) => None,
        })
        .collect::<Vec<_>>()
        .join("/")
}

pub(crate) fn path_depth(path: &str) -> usize {
    path.split('/').filter(|part| !part.is_empty()).count()
}

pub(crate) fn is_root_file(path: &str) -> bool {
    !path.is_empty() && !path.contains('/')
}

pub(crate) fn basename(path: &str) -> &str {
    path.rsplit('/').next().unwrap_or(path)
}

pub(crate) fn safe_path(value: &str) -> String {
    value
        .chars()
        .map(|character| {
            if character.is_control() {
                '?'
            } else if character == '`' {
                '\''
            } else {
                character
            }
        })
        .collect()
}

/// Paths are repository data: whitespace and control characters are collapsed so
/// a file name cannot break a Markdown list or terminal line, and the secret
/// masking in `secret::safe_repo_path` decides what else is hidden.
pub(crate) fn display_path(value: &str, strict: bool) -> String {
    let collapsed = one_line(&safe_path(value));
    crate::secret::safe_repo_path(&collapsed, strict)
}

pub(crate) fn one_line(value: &str) -> String {
    value.split_whitespace().collect::<Vec<_>>().join(" ")
}

pub(crate) fn truncate_chars(value: &str, max: usize) -> String {
    if value.chars().count() <= max {
        return value.to_string();
    }
    let mut shortened = value
        .chars()
        .take(max.saturating_sub(3))
        .collect::<String>();
    shortened.push_str("...");
    shortened
}

pub(crate) fn human_size(bytes: u64) -> String {
    const KIB: f64 = 1024.0;
    const MIB: f64 = 1024.0 * 1024.0;
    const GIB: f64 = 1024.0 * 1024.0 * 1024.0;
    if bytes < 1024 {
        return format!("{bytes} B");
    }
    if bytes < 1024 * 1024 {
        return format!("{:.1} KiB", bytes as f64 / KIB);
    }
    if bytes < 1024 * 1024 * 1024 {
        return format!("{:.1} MiB", bytes as f64 / MIB);
    }
    format!("{:.1} GiB", bytes as f64 / GIB)
}

pub(crate) fn unix_seconds(time: SystemTime) -> u64 {
    time.duration_since(UNIX_EPOCH)
        .map(|duration| duration.as_secs())
        .unwrap_or(0)
}

pub(crate) fn now_seconds() -> u64 {
    unix_seconds(SystemTime::now())
}

pub(crate) fn now_millis() -> u128 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|duration| duration.as_millis())
        .unwrap_or(0)
}
