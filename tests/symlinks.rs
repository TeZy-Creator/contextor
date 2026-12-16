#![cfg(unix)]
mod common;

use common::*;
use std::os::unix::fs::symlink;

#[test]
fn symlinked_directory_is_not_traversed() {
    let ws = Workspace::new();
    let outside = ws.temp.path().join("outside");
    std::fs::create_dir_all(&outside).expect("outside dir");
    std::fs::write(outside.join("secret.txt"), "outside the repo\n").expect("outside file");
    ws.write("src/main.rs", "fn main() {}\n");
    symlink(&outside, ws.path("linked")).expect("dir symlink");
    symlink(outside.join("secret.txt"), ws.path("file-link.txt")).expect("file symlink");

    let analysis = ws.analyze_json(&[]);
    assert_eq!(paths(&analysis["files"]), vec!["src/main.rs".to_string()]);
    assert_eq!(analysis["counts"]["files"], 1);
    let directories: Vec<String> = analysis["directories"]
        .as_array()
        .unwrap()
        .iter()
        .map(|value| value.as_str().unwrap().to_string())
        .collect();
    assert_eq!(directories, vec!["src".to_string()]);
    assert_eq!(analysis["counts"]["total_bytes"], 13);
}
