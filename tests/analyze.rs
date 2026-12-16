mod common;

use common::*;
use std::path::Path;

#[test]
fn analyze_counts_structure_and_json_stdout() {
    let ws = Workspace::new();
    ws.write(
        "Cargo.toml",
        "[package]\nname = \"fixture-app\"\nversion = \"0.1.0\"\n",
    );
    ws.write("README.md", "# fixture\n");
    ws.write("src/main.rs", "fn main() {}\n");
    ws.write("src/nested/deep.rs", "pub fn deep() {}\n");
    ws.write("src/nested/other/mod.rs", "mod here;\n");
    let created = 5;

    let output = ws.run(&["analyze", ".", "--format", "json", "--max-depth", "12"]);
    assert!(
        output.status.success(),
        "analyze failed: {}",
        stderr(&output)
    );
    let stdout = stdout(&output);
    let analysis: serde_json::Value = serde_json::from_str(&stdout)
        .unwrap_or_else(|error| panic!("stdout is not JSON ({error}):\n{stdout}"));

    assert_eq!(analysis["counts"]["files"], created);
    assert_eq!(analysis["files"].as_array().map(Vec::len), Some(created));
    // diagnostics (if any) belong on stderr, never mixed into the JSON document
    assert!(!stdout.contains("warning:"), "stdout polluted:\n{stdout}");
    assert_eq!(analysis["schema_version"], 1);

    let entries = analysis["structure"].as_array().expect("structure");
    let structure: Vec<&str> = entries
        .iter()
        .map(|entry| entry["path"].as_str().expect("structure path"))
        .collect();
    for directory in ["src", "src/nested", "src/nested/other"] {
        assert!(
            structure.contains(&directory),
            "missing {directory} in {structure:?}"
        );
        assert!(ws.path(directory).is_dir());
    }
    let src = entries
        .iter()
        .find(|entry| entry["path"] == "src")
        .expect("src entry");
    assert_eq!(
        src["files"], 3,
        "src subtree holds main.rs, deep.rs, mod.rs"
    );
}

#[test]
fn exclusions_skip_default_dirs_gitignore_and_custom_globs() {
    let ws = Workspace::new();
    ws.write(".gitignore", "generated/\n");
    ws.write("src/lib.rs", "pub fn ok() {}\n");
    ws.write("node_modules/pkg/index.js", "module.exports = 1;\n");
    ws.write("target/debug/artifact", "binary-ish\n");
    ws.write(".git/HEAD", "ref: refs/heads/main\n");
    ws.write("generated/report.txt", "ignored by gitignore\n");

    let analysis = ws.analyze_json(&[]);
    let mut found = paths(&analysis["files"]);
    found.sort();
    // `.gitignore` itself is scanned (it is a configuration file), the files it ignores are not
    assert_eq!(
        found,
        vec![".gitignore".to_string(), "src/lib.rs".to_string()]
    );
    assert_eq!(analysis["counts"]["files"], 2);

    let directories: Vec<String> = analysis["directories"]
        .as_array()
        .expect("directories")
        .iter()
        .map(|value| value.as_str().unwrap_or_default().to_string())
        .collect();
    for excluded in ["node_modules", "target", ".git", "generated"] {
        assert!(
            !directories
                .iter()
                .any(|path| path == excluded || path.starts_with(&format!("{excluded}/"))),
            "excluded directory `{excluded}` was traversed: {directories:?}"
        );
    }
    // the root .gitignore itself is not ignored; it is a configuration file
    assert!(
        analysis["configuration_files"]
            .as_array()
            .expect("configuration")
            .iter()
            .any(|value| value == ".gitignore")
    );
    assert!(!found.iter().any(|path| path.contains("report.txt")));
}

#[test]
fn custom_exclude_glob_removes_matching_files() {
    let ws = Workspace::new();
    ws.write("src/lib.rs", "pub fn ok() {}\n");
    ws.write("drafts/notes.txt", "removed only by the custom glob\n");
    ws.write("drafts/nested/more.txt", "also removed\n");

    let analysis = ws.analyze_json(&[]);
    assert_eq!(
        paths(&analysis["files"]),
        vec![
            "drafts/nested/more.txt".to_string(),
            "drafts/notes.txt".to_string(),
            "src/lib.rs".to_string()
        ]
    );

    let analysis = ws.analyze_json(&["--exclude", "drafts"]);
    assert_eq!(
        paths(&analysis["files"]),
        vec!["src/lib.rs".to_string()],
        "the custom glob kept drafts"
    );
    let directories: Vec<&str> = analysis["directories"]
        .as_array()
        .unwrap()
        .iter()
        .filter_map(|dir| dir.as_str())
        .collect();
    assert!(
        directories.iter().all(|dir| !dir.starts_with("drafts")),
        "{directories:?}"
    );
    let exclusions = analysis["scan"]["exclusions"].as_array().unwrap();
    assert!(exclusions.iter().any(|value| value == "drafts"));
    assert!(exclusions.iter().any(|value| value == "node_modules"));

    // a bare file name is anchored to the repository root in override patterns
    let analysis = ws.analyze_json(&["--exclude", "src/lib.rs"]);
    assert_eq!(
        paths(&analysis["files"]),
        vec![
            "drafts/nested/more.txt".to_string(),
            "drafts/notes.txt".to_string()
        ]
    );
}

#[test]
fn max_depth_limits_traversal() {
    let ws = Workspace::new();
    ws.write("top.rs", "fn top() {}\n");
    ws.write("one/a.rs", "fn a() {}\n");
    ws.write("one/two/b.rs", "fn b() {}\n");
    ws.write("one/two/three/c.rs", "fn c() {}\n");

    let analysis = ws.analyze_json(&["--max-depth", "2"]);
    let found = paths(&analysis["files"]);
    assert!(found.contains(&"one/a.rs".to_string()));
    assert!(!found.contains(&"one/two/b.rs".to_string()), "{found:?}");
    assert!(
        !found.contains(&"one/two/three/c.rs".to_string()),
        "{found:?}"
    );
    assert_eq!(analysis["counts"]["files"], 2);
    assert_eq!(analysis["scan"]["max_depth"], 2);

    let shallow = ws.analyze_json(&["--max-depth", "1"]);
    assert_eq!(paths(&shallow["files"]), vec!["top.rs".to_string()]);

    let deep = ws.analyze_json(&["--max-depth", "12"]);
    assert_eq!(deep["counts"]["files"], 4);
}

#[test]
fn large_files_are_counted_without_hash_and_binary_files_survive() {
    let ws = Workspace::new();
    ws.write("small.txt", "hello\n");
    ws.write("blob/large.bin.dat", vec![b'x'; 1_200_000]);
    ws.write("blob/binary.dat", [0u8, 159, 146, 150, 0, 1, 2, 3]);

    let analysis = ws.analyze_json(&[]);
    let large = file(&analysis, "blob/large.bin.dat");
    assert_eq!(large["size"], 1_200_000);
    assert!(large["sha256"].is_null(), "large file should not be hashed");
    let small = file(&analysis, "small.txt");
    assert_eq!(small["sha256"].as_str().map(str::len), Some(64));
    let binary = file(&analysis, "blob/binary.dat");
    assert_eq!(binary["sha256"].as_str().map(str::len), Some(64));
    assert_eq!(analysis["counts"]["files"], 3);
    assert_eq!(analysis["counts"]["total_bytes"], 6 + 1_200_000 + 8);
    assert_eq!(analysis["warning_count"], 0);
    // the binary payload never leaks into the rendered document as raw bytes
    let rendered = serde_json::to_string(&analysis).expect("serialize");
    assert!(!rendered.contains('\u{1}') && !rendered.contains('\u{9f}'));
}

#[test]
fn multiple_languages_are_counted() {
    let ws = Workspace::new();
    ws.write("src/main.rs", "fn main() {}\n");
    ws.write("src/lib.rs", "pub fn lib() {}\n");
    ws.write("src/extra.rs", "pub fn extra() {}\n");
    ws.write("scripts/tool.py", "print('hi')\n");
    ws.write("scripts/other.py", "print('other')\n");
    ws.write("web/app.ts", "export const app = 1;\n");
    ws.write("web/types.ts", "export type T = number;\n");
    ws.write("web/head.ts", "export const head = 1;\n");
    ws.write("web/tail.ts", "export const tail = 1;\n");

    let analysis = ws.analyze_json(&[]);
    let mut languages: Vec<(String, u64)> = analysis["languages"]
        .as_array()
        .expect("languages")
        .iter()
        .map(|entry| {
            (
                entry["name"].as_str().expect("name").to_string(),
                entry["files"].as_u64().expect("files"),
            )
        })
        .collect();
    languages.sort();
    assert_eq!(
        languages,
        vec![
            ("Python".to_string(), 2),
            ("Rust".to_string(), 3),
            ("TypeScript".to_string(), 4)
        ]
    );
}

#[test]
fn missing_manifest_uses_directory_name() {
    let ws = Workspace::new();
    ws.write("src/thing.rs", "fn thing() {}\n");
    assert_eq!(std::fs::read_dir(&ws.repo).unwrap().count(), 1);

    let analysis = ws.analyze_json(&[]);
    assert_eq!(analysis["project"]["name"], "fixture");
    assert_eq!(analysis["project"]["name_source"], "directory name");
    assert!(analysis["manifests"].as_array().unwrap().is_empty());

    // a manifest without a name is not a recognizable project name either
    let ws = Workspace::new();
    ws.write("package.json", "{ \"version\": \"1.0.0\" }\n");
    let analysis = ws.analyze_json(&[]);
    assert_eq!(analysis["project"]["name"], "fixture");
    assert_eq!(analysis["project"]["name_source"], "directory name");
    assert_eq!(analysis["manifests"][0]["path"], "package.json");
}

#[test]
fn nonexistent_path_fails_with_stderr() {
    let ws = Workspace::new();
    let missing = ws.repo.join("does-not-exist");
    let output = ws.run(&["analyze", missing.to_str().expect("utf8 path")]);
    assert!(!output.status.success());
    assert!(stdout(&output).is_empty());
    let message = stderr(&output);
    assert!(message.contains("error:"), "{message}");
    assert!(message.contains("does-not-exist"), "{message}");
    assert!(!message.contains("panicked"), "{message}");
    assert!(!Path::new(missing.to_str().unwrap()).exists());
}
