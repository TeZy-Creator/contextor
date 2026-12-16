//! Shared fixture helpers for the CLI integration tests.
#![allow(dead_code)]

use serde_json::Value;
use std::{
    path::{Path, PathBuf},
    process::{Command, Output},
};

pub const BIN: &str = env!("CARGO_BIN_EXE_contextor");

pub struct Workspace {
    pub temp: tempfile::TempDir,
    pub repo: PathBuf,
    pub data: PathBuf,
}

impl Workspace {
    /// A fixture repository (with a random directory name) and an isolated `CONTEXTOR_DATA_DIR`.
    pub fn new() -> Self {
        let temp = tempfile::tempdir().expect("tempdir");
        let data = temp.path().join("data");
        let repo = temp.path().join("fixture");
        std::fs::create_dir_all(&repo).expect("create fixture root");
        Self { temp, repo, data }
    }

    pub fn write(&self, relative: &str, contents: impl AsRef<[u8]>) -> &Self {
        write(&self.repo, relative, contents);
        self
    }

    pub fn path(&self, relative: &str) -> PathBuf {
        self.repo.join(relative)
    }

    pub fn run(&self, args: &[&str]) -> Output {
        self.run_in(&self.repo, args)
    }

    /// Runs in `cwd` (which must live inside the fixture so `--output` stays out of the repo);
    /// the repository is always passed explicitly as the command path.
    pub fn run_in(&self, cwd: &Path, args: &[&str]) -> Output {
        let mut command = Command::new(BIN);
        command
            .current_dir(cwd)
            .env("CONTEXTOR_DATA_DIR", &self.data);
        command.args(args);
        command.output().expect("contextor binary should run")
    }

    pub fn analyze_json(&self, extra: &[&str]) -> Value {
        let repo = self.repo.to_string_lossy().into_owned();
        let mut args = vec!["analyze", &repo, "--format", "json"];
        args.extend_from_slice(extra);
        let output = self.run_in(self.temp.path(), &args);
        assert!(
            output.status.success(),
            "analyze failed: {}",
            stderr(&output)
        );
        let stdout = stdout(&output);
        serde_json::from_str(&stdout)
            .unwrap_or_else(|error| panic!("stdout is not JSON ({error}):\n{stdout}"))
    }

    pub fn doctor_json(&self) -> Value {
        let output = self.run(&["doctor", ".", "--format", "json"]);
        assert!(
            output.status.success(),
            "doctor failed: {}",
            stderr(&output)
        );
        serde_json::from_str(&stdout(&output)).expect("doctor stdout is JSON")
    }

    pub fn snapshot_files(&self) -> Vec<PathBuf> {
        let mut found = Vec::new();
        let mut pending = vec![self.data.to_owned()];
        while let Some(directory) = pending.pop() {
            let Ok(entries) = std::fs::read_dir(&directory) else {
                continue;
            };
            for entry in entries.flatten() {
                let path = entry.path();
                if path.is_dir() {
                    pending.push(path);
                } else {
                    found.push(path);
                }
            }
        }
        found
    }
}

pub fn write(repo: &Path, relative: &str, contents: impl AsRef<[u8]>) {
    let path = repo.join(relative);
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent).expect("create parent directory");
    }
    std::fs::write(path, contents).expect("write fixture file");
}

pub fn stdout(output: &Output) -> String {
    String::from_utf8_lossy(&output.stdout).into_owned()
}

pub fn stderr(output: &Output) -> String {
    String::from_utf8_lossy(&output.stderr).into_owned()
}

pub fn paths(files: &Value) -> Vec<String> {
    files
        .as_array()
        .expect("array")
        .iter()
        .map(|file| file["path"].as_str().expect("path").to_string())
        .collect()
}

pub fn file<'a>(analysis: &'a Value, path: &str) -> &'a Value {
    analysis["files"]
        .as_array()
        .expect("files")
        .iter()
        .find(|file| file["path"] == path)
        .unwrap_or_else(|| panic!("`{path}` missing from files"))
}

pub fn findings<'a>(report: &'a Value, path: &str) -> &'a Value {
    &report["files"]
        .as_array()
        .expect("files")
        .iter()
        .find(|file| file["path"] == path)
        .unwrap_or_else(|| panic!("`{path}` missing from doctor report"))["findings"]
}

pub fn finding_codes(findings: &Value) -> Vec<String> {
    findings
        .as_array()
        .expect("findings")
        .iter()
        .map(|finding| finding["code"].as_str().expect("code").to_string())
        .collect()
}
