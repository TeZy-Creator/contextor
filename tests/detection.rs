//! Git metadata, framework detection and command detection from real fixture files.

mod common;

use common::*;

const COMMIT: &str = "0123456789abcdef0123456789abcdef01234567";
const PACKED: &str = "fedcba9876543210fedcba9876543210fedcba98";

#[test]
fn malformed_manifests_fall_back_to_the_directory_name() {
    for (file, contents) in [
        ("package.json", "{ this is not json"),
        ("Cargo.toml", "[[[ broken"),
        ("pubspec.yaml", "name: [unclosed"),
        ("composer.json", "<?php echo 1;"),
        ("pyproject.toml", "[project]\nname = [broken\n"),
    ] {
        let ws = Workspace::new();
        ws.write("src/main.rs", "fn main() {}\n");
        ws.write(file, contents);
        let analysis = ws.analyze_json(&[]);
        let name = analysis["project"]["name"].as_str().expect("name");
        assert_eq!(name, "fixture", "{file} produced {name:?}");
        assert_eq!(analysis["project"]["name_source"], "directory name");
    }
}

#[test]
fn git_metadata_is_read_from_head_and_ref() {
    let ws = Workspace::new();
    ws.write("src/main.rs", "fn main() {}\n");
    ws.write(".git/HEAD", "ref: refs/heads/feature/my-branch\n");
    ws.write(".git/refs/heads/feature/my-branch", format!("{COMMIT}\n"));

    let analysis = ws.analyze_json(&[]);
    assert_eq!(analysis["git"]["branch"], "feature/my-branch");
    assert_eq!(analysis["git"]["commit"], COMMIT);
}

#[test]
fn git_metadata_falls_back_to_packed_refs_and_detached_head() {
    let ws = Workspace::new();
    ws.write("src/main.rs", "fn main() {}\n");
    ws.write(".git/HEAD", "ref: refs/heads/main\n");
    ws.write(
        ".git/packed-refs",
        format!("# pack-refs with: peeled fully-peeled\n{PACKED} refs/heads/main\n{PACKED} refs/tags/v1\n"),
    );

    let packed = ws.analyze_json(&[]);
    assert_eq!(packed["git"]["branch"], "main");
    assert_eq!(packed["git"]["commit"], PACKED);

    ws.write(".git/HEAD", format!("{COMMIT}\n"));
    let detached = ws.analyze_json(&[]);
    assert_eq!(detached["git"]["branch"], serde_json::Value::Null);
    assert_eq!(detached["git"]["commit"], COMMIT);
}

#[test]
fn git_metadata_rejects_malformed_references() {
    for head in [
        "ref: ../../etc/passwd\n",
        "ref: refs/heads/../main\n",
        "ref: refs/remotes/origin/main\n",
        "garbage\n",
        "ref: refs/heads/main\n",
    ] {
        let ws = Workspace::new();
        ws.write("src/main.rs", "fn main() {}\n");
        ws.write(".git/HEAD", head);
        if head == "ref: refs/heads/main\n" {
            ws.write(".git/refs/heads/main", "not-a-hash\n");
        }
        let analysis = ws.analyze_json(&[]);
        let git = &analysis["git"];
        assert!(
            git.is_null() || git["commit"].is_null(),
            "accepted malformed HEAD {head:?}: {git}"
        );
        if !git.is_null() {
            assert!(
                git["branch"].is_null() || !git["branch"].as_str().unwrap().contains(".."),
                "leaked a traversal branch for {head:?}: {git}"
            );
        }
    }
}

#[test]
fn frameworks_come_from_real_manifests() {
    let ws = Workspace::new();
    ws.write(
        "package.json",
        r#"{"name":"web","dependencies":{"react":"18.0.0","next":"14.0.0"},"devDependencies":{"typescript":"5.0.0","vitest":"1.0.0"}}"#,
    );
    ws.write(
        "requirements.txt",
        "fastapi==0.110.0\npytest>=7\nrequests==2.31.0\n",
    );
    ws.write("src/app.ts", "export const x = 1;\n");

    let analysis = ws.analyze_json(&[]);
    let frameworks = analysis["frameworks"].as_array().expect("frameworks");
    let names = frameworks
        .iter()
        .map(|framework| framework["name"].as_str().unwrap().to_string())
        .collect::<Vec<_>>();
    for expected in [
        "React",
        "Next.js",
        "TypeScript toolchain",
        "Vitest",
        "FastAPI",
        "pytest",
    ] {
        assert!(
            names.contains(&expected.to_string()),
            "{expected} missing from {names:?}"
        );
    }
    assert!(
        !names.contains(&"requests".to_string()),
        "unlisted package reported: {names:?}"
    );
    let react = frameworks
        .iter()
        .find(|framework| framework["name"] == "React")
        .expect("react");
    assert_eq!(react["ecosystem"], "Node.js");
    assert!(
        react["evidence"].as_str().unwrap().contains("package.json"),
        "{react}"
    );
}

#[test]
fn frameworks_come_from_rust_go_and_ruby_manifests() {
    let ws = Workspace::new();
    ws.write(
        "Cargo.toml",
        "[package]\nname = \"svc\"\nversion = \"0.1.0\"\n\n[dependencies]\naxum = \"0.7\"\ntokio = { version = \"1\", features = [\"full\"] }\n",
    );
    ws.write(
        "go.mod",
        "module example.com/svc\n\nrequire github.com/gin-gonic/gin v1.9.0\n",
    );
    ws.write("Gemfile", "gem 'rails', '~> 7.0'\ngem 'rspec'\n");

    let analysis = ws.analyze_json(&[]);
    let frameworks = analysis["frameworks"].as_array().expect("frameworks");
    let found = frameworks
        .iter()
        .map(|framework| {
            (
                framework["name"].as_str().unwrap().to_string(),
                framework["ecosystem"].as_str().unwrap().to_string(),
            )
        })
        .collect::<Vec<_>>();
    for expected in [
        ("Axum", "Rust"),
        ("Tokio", "Rust"),
        ("Gin", "Go"),
        ("Ruby on Rails", "Ruby"),
        ("RSpec", "Ruby"),
    ] {
        assert!(
            found
                .iter()
                .any(|entry| entry == &(expected.0.to_string(), expected.1.to_string())),
            "{expected:?} missing from {found:?}"
        );
    }
}

#[test]
fn commands_are_declared_or_inferred_but_never_executed() {
    let ws = Workspace::new();
    ws.write(
        "package.json",
        r#"{"name":"web","scripts":{"build":"vite build","test":"vitest"}}"#,
    );
    ws.write(
        "Makefile",
        "build:\n\tcargo build\n\ndeploy-prod:\n\techo deploy\n",
    );
    ws.write(
        "Cargo.toml",
        "[package]\nname = \"svc\"\nversion = \"0.1.0\"\n",
    );

    let analysis = ws.analyze_json(&[]);
    let commands = analysis["commands"].as_array().expect("commands");
    let lookup = |command: &str| {
        commands
            .iter()
            .find(|entry| entry["command"] == command)
            .unwrap_or_else(|| panic!("{command} missing from {commands:?}"))
    };
    assert_eq!(lookup("npm run build")["confidence"], "detected");
    assert_eq!(lookup("npm test")["confidence"], "detected");
    assert_eq!(lookup("make build")["confidence"], "detected");
    assert_eq!(lookup("cargo build")["confidence"], "inferred");
    for command in commands {
        assert_eq!(command["executed"], false, "{command}");
        let purpose = command["purpose"].as_str().expect("purpose");
        assert!(
            purpose == "build" || purpose == "test",
            "unexpected purpose {purpose}"
        );
    }
    assert!(
        !commands
            .iter()
            .any(|entry| entry["command"].as_str().unwrap().contains("deploy-prod")),
        "non build/test target reported as a command"
    );
}
