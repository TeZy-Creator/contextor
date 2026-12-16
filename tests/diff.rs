mod common;

use common::*;
use std::fs;

fn diff_json(ws: &Workspace) -> serde_json::Value {
    let output = ws.run(&["diff", ".", "--format", "json"]);
    assert!(output.status.success(), "diff failed: {}", stderr(&output));
    serde_json::from_str(&stdout(&output)).expect("diff stdout is JSON")
}

fn api_diff(ws: &Workspace) -> contextor::DiffReport {
    let root = fs::canonicalize(&ws.repo).expect("canonicalize");
    let options = contextor::ScanOptions {
        max_depth: 12,
        max_file_size: 1024 * 1024,
        structure_depth: 3,
        exclusions: Vec::new(),
        important_patterns: Vec::new(),
        hash_files: true,
    };
    let previous = contextor::snapshot::load_latest_at(&ws.data.join("snapshots"), &root)
        .expect("load snapshot")
        .expect("snapshot exists after analyze");
    let current = contextor::analyze(&root, &options).expect("analyze");
    contextor::diff::compare(&previous, &current)
}

fn delta_paths(deltas: &[contextor::FileDelta]) -> Vec<String> {
    deltas.iter().map(|delta| delta.path.clone()).collect()
}

#[test]
fn diff_reports_added_modified_removed_and_writes_no_snapshot() {
    let ws = Workspace::new();
    ws.write("src/lib.rs", "pub fn one() {}\n");
    ws.write("src/old.rs", "pub fn old() {}\n");
    ws.write("notes.md", "# notes\n");
    ws.write(
        "Cargo.toml",
        "[package]\nname = \"diff-fixture\"\nversion = \"0.1.0\"\n",
    );

    let analyze = ws.run(&["analyze", "."]);
    assert!(analyze.status.success(), "{}", stderr(&analyze));
    let snapshots_after_analyze = ws.snapshot_files();
    assert_eq!(snapshots_after_analyze.len(), 1);

    fs::write(ws.path("src/lib.rs"), "pub fn two() {}\n").expect("modify");
    fs::write(ws.path("src/new.rs"), "pub fn added() {}\n").expect("add");
    fs::remove_file(ws.path("src/old.rs")).expect("remove");

    let report = diff_json(&ws);
    let added: Vec<String> = report["files"]["added"]
        .as_array()
        .unwrap()
        .iter()
        .map(|delta| delta["path"].as_str().unwrap().to_string())
        .collect();
    let removed: Vec<String> = report["files"]["removed"]
        .as_array()
        .unwrap()
        .iter()
        .map(|delta| delta["path"].as_str().unwrap().to_string())
        .collect();
    let modified: Vec<String> = report["files"]["modified"]
        .as_array()
        .unwrap()
        .iter()
        .map(|delta| delta["path"].as_str().unwrap().to_string())
        .collect();
    assert_eq!(added, vec!["src/new.rs".to_string()]);
    assert_eq!(removed, vec!["src/old.rs".to_string()]);
    assert_eq!(modified, vec!["src/lib.rs".to_string()]);
    assert_eq!(report["summary"]["files_added"], 1);
    assert_eq!(report["summary"]["files_removed"], 1);
    assert_eq!(report["summary"]["files_modified"], 1);
    assert_eq!(report["files"]["modified"][0]["basis"], "sha256");
    assert_eq!(report["project"]["name"], "diff-fixture");
    assert_eq!(report["configuration_changed"], false);

    // diff is read-only: the snapshot set is unchanged
    assert_eq!(ws.snapshot_files(), snapshots_after_analyze);

    // the typed API agrees with the rendered JSON
    let direct = api_diff(&ws);
    assert_eq!(delta_paths(&direct.files.added), added);
    assert_eq!(delta_paths(&direct.files.removed), removed);
    assert_eq!(delta_paths(&direct.files.modified), modified);
}

#[test]
fn diff_without_snapshot_fails_and_diff_detects_configuration_drift() {
    let ws = Workspace::new();
    ws.write("main.rs", "fn main() {}\n");

    let output = ws.run(&["diff", ".", "--format", "json"]);
    assert!(!output.status.success());
    assert!(
        stderr(&output).contains("no previous snapshot"),
        "{}",
        stderr(&output)
    );
    assert!(
        ws.snapshot_files().is_empty(),
        "failed diff must not write snapshots"
    );

    assert!(ws.run(&["analyze", "."]).status.success());
    let before = ws.snapshot_files();
    ws.write("kept.rs", "fn kept() {}\n");
    let report = diff_json(&ws);
    assert_eq!(report["files"]["added"][0]["path"], "kept.rs");
    assert_eq!(ws.snapshot_files(), before);

    // a new analyze records a baseline; the next diff must see the configuration change
    assert!(
        ws.run(&["analyze", ".", "--max-depth", "5"])
            .status
            .success()
    );
    let report = diff_json(&ws);
    assert_eq!(report["configuration_changed"], true);
    assert_eq!(
        report["changed_configuration"],
        serde_json::json!(["max_depth"])
    );
    assert!(report["files"]["added"].as_array().unwrap().is_empty());
    assert_eq!(ws.snapshot_files().len(), 2);
}
