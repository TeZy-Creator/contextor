use crate::{model::Analysis, util::now_millis};
use anyhow::{Context, Result, bail};
use sha2::{Digest, Sha256};
use std::{
    env, fs,
    io::{BufReader, BufWriter, Write},
    path::{Path, PathBuf},
};

const SNAPSHOT_RETENTION: usize = 20;

pub fn save(analysis: &Analysis, repository_root: &Path) -> Result<PathBuf> {
    let base = storage_directory()?;
    save_at(&base, analysis, repository_root)
}

pub fn load_latest(repository_root: &Path) -> Result<Option<Analysis>> {
    let base = storage_directory()?;
    load_latest_at(&base, repository_root)
}

pub fn storage_directory() -> Result<PathBuf> {
    let base = if let Some(path) = env::var_os("CONTEXTOR_DATA_DIR") {
        PathBuf::from(path)
    } else {
        platform_data_directory().context(
            "cannot determine an application-data directory; set CONTEXTOR_DATA_DIR or use \
             `contextor analyze` without snapshots",
        )?
    };
    Ok(base.join("snapshots"))
}

pub fn save_at(base: &Path, analysis: &Analysis, repository_root: &Path) -> Result<PathBuf> {
    let directory = base.join(repository_key(repository_root));
    fs::create_dir_all(&directory)
        .with_context(|| format!("cannot create snapshot directory {}", directory.display()))?;
    let (path, temporary) = unique_path(&directory)?;
    let result = (|| {
        let file = fs::File::create(&temporary)
            .with_context(|| format!("cannot create {}", temporary.display()))?;
        let mut writer = BufWriter::new(file);
        serde_json::to_writer_pretty(&mut writer, analysis)
            .context("cannot serialize analysis snapshot")?;
        writer
            .write_all(b"\n")
            .context("cannot finish analysis snapshot")?;
        writer.flush().context("cannot flush analysis snapshot")?;
        drop(writer);
        fs::rename(&temporary, &path)
            .with_context(|| format!("cannot move snapshot into place at {}", path.display()))?;
        prune(&directory);
        Ok(path)
    })();
    if result.is_err() {
        let _ = fs::remove_file(&temporary);
    }
    result
}

pub fn load_latest_at(base: &Path, repository_root: &Path) -> Result<Option<Analysis>> {
    let directory = base.join(repository_key(repository_root));
    let entries = match fs::read_dir(&directory) {
        Ok(entries) => entries,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(None),
        Err(error) => {
            return Err(error).with_context(|| {
                format!("cannot read snapshot directory {}", directory.display())
            });
        }
    };
    let mut snapshots = entries
        .filter_map(Result::ok)
        .filter(|entry| {
            entry
                .file_type()
                .map(|file_type| file_type.is_file() && !file_type.is_symlink())
                .unwrap_or(false)
        })
        .map(|entry| entry.path())
        .filter(|path| {
            path.file_name()
                .and_then(|name| name.to_str())
                .is_some_and(|name| name.starts_with("snapshot-") && name.ends_with(".json"))
        })
        .collect::<Vec<_>>();
    snapshots.sort();
    let Some(path) = snapshots.pop() else {
        return Ok(None);
    };
    let file = fs::File::open(&path)
        .with_context(|| format!("cannot open snapshot {}", path.display()))?;
    let analysis: Analysis = serde_json::from_reader(BufReader::new(file))
        .with_context(|| format!("cannot parse snapshot {}", path.display()))?;
    if analysis.schema_version != crate::model::SCHEMA_VERSION {
        bail!(
            "snapshot schema version {} is not supported; run `contextor analyze` to create a current snapshot",
            analysis.schema_version
        );
    }
    Ok(Some(analysis))
}

pub fn repository_key(root: &Path) -> String {
    let canonical = root.canonicalize().unwrap_or_else(|_| root.to_path_buf());
    let mut hasher = Sha256::new();
    hasher.update(canonical.to_string_lossy().as_bytes());
    let digest = hasher.finalize();
    digest[..12]
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect()
}

fn unique_path(directory: &Path) -> Result<(PathBuf, PathBuf)> {
    for sequence in 0..1000 {
        let name = format!("snapshot-{:020}-{:03}.json", now_millis(), sequence);
        let path = directory.join(&name);
        if !path.exists() {
            return Ok((path.clone(), directory.join(format!(".{name}.tmp"))));
        }
    }
    bail!("cannot allocate a snapshot filename")
}

fn prune(directory: &Path) {
    let Ok(entries) = fs::read_dir(directory) else {
        return;
    };
    let mut snapshots = entries
        .filter_map(Result::ok)
        .filter(|entry| {
            entry
                .file_type()
                .map(|file_type| file_type.is_file() && !file_type.is_symlink())
                .unwrap_or(false)
        })
        .map(|entry| entry.path())
        .filter(|path| {
            path.file_name()
                .and_then(|name| name.to_str())
                .is_some_and(|name| name.starts_with("snapshot-") && name.ends_with(".json"))
        })
        .collect::<Vec<_>>();
    snapshots.sort();
    for old in snapshots.iter().rev().skip(SNAPSHOT_RETENTION) {
        let _ = fs::remove_file(old);
    }
}

#[cfg(target_os = "windows")]
fn platform_data_directory() -> Option<PathBuf> {
    env::var_os("LOCALAPPDATA")
        .or_else(|| env::var_os("APPDATA"))
        .map(PathBuf::from)
        .map(|path| path.join("Contextor"))
}

#[cfg(target_os = "macos")]
fn platform_data_directory() -> Option<PathBuf> {
    env::var_os("HOME")
        .map(PathBuf::from)
        .map(|path| path.join("Library/Application Support/Contextor"))
}

#[cfg(not(any(target_os = "windows", target_os = "macos")))]
fn platform_data_directory() -> Option<PathBuf> {
    if let Some(path) = env::var_os("XDG_DATA_HOME") {
        return Some(PathBuf::from(path).join("contextor"));
    }
    env::var_os("HOME")
        .map(PathBuf::from)
        .map(|path| path.join(".local/share/contextor"))
}
#[cfg(test)]
mod tests {
    use super::*;

    fn analysis(root: &Path) -> Analysis {
        let options = crate::ScanOptions::default();
        crate::analyze(root, &options).expect("analyze fixture")
    }

    #[test]
    fn later_saves_load_latest_even_within_one_millisecond() {
        let root = tempfile::tempdir().expect("repo");
        let data = tempfile::tempdir().expect("data");
        fs::write(root.path().join("a.txt"), "one").expect("write");
        save_at(data.path(), &analysis(root.path()), root.path()).expect("first save");
        fs::write(root.path().join("a.txt"), "a different content").expect("write");
        save_at(data.path(), &analysis(root.path()), root.path()).expect("second save");

        let latest = load_latest_at(data.path(), root.path())
            .expect("load")
            .expect("snapshot");
        assert_eq!(latest.files[0].size, "a different content".len() as u64);
    }
}
