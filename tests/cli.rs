mod common;

use common::*;
use std::fs;

#[test]
fn version_prints_a_version_and_exits_zero() {
    let ws = Workspace::new();
    let output = ws.run(&["--version"]);
    assert!(output.status.success(), "{}", stderr(&output));
    let text = stdout(&output);
    assert_eq!(
        text.trim(),
        format!("contextor {}", env!("CARGO_PKG_VERSION"))
    );
    assert!(output.stderr.is_empty());
}

#[test]
fn init_creates_template_and_refuses_to_overwrite() {
    let ws = Workspace::new();
    ws.write("src/main.rs", "fn main() {}\n");

    let output = ws.run(&["init", "."]);
    assert!(output.status.success(), "{}", stderr(&output));
    let config = fs::read_to_string(ws.path("contextor.toml")).expect("contextor.toml");
    let parsed: toml_like::Table = toml_like::parse(&config);
    assert_eq!(parsed.get("max_depth"), Some("12"));

    let original = b"max_depth = 3\n".to_vec();
    fs::write(ws.path("contextor.toml"), &original).expect("replace config");
    let output = ws.run(&["init", "."]);
    assert!(!output.status.success(), "init overwrote existing config");
    assert!(
        stderr(&output).contains("already exists"),
        "{}",
        stderr(&output)
    );
    assert_eq!(fs::read(ws.path("contextor.toml")).unwrap(), original);

    // the template written by init is accepted by analyze
    fs::remove_file(ws.path("contextor.toml")).unwrap();
    assert!(ws.run(&["init", "."]).status.success());
    let output = ws.run(&["analyze", ".", "--format", "json"]);
    assert!(output.status.success(), "{}", stderr(&output));
    let analysis: serde_json::Value = serde_json::from_str(&stdout(&output)).expect("JSON");
    assert_eq!(analysis["scan"]["max_depth"], 12);
}

#[test]
fn malformed_config_fails_without_panicking() {
    let ws = Workspace::new();
    ws.write("src/main.rs", "fn main() {}\n");

    for (broken, needle) in [
        ("max_depth = \n", "invalid TOML"),
        ("max_depth = 0\n", "max_depth must be between 1 and 128"),
        ("surprise = true\n", "unknown field"),
        (
            "structure_depth = 99\n",
            "structure_depth must be between 1 and 12",
        ),
    ] {
        ws.write("contextor.toml", broken);
        for command in ["analyze", "generate", "doctor", "diff"] {
            let output = ws.run(&[command, "."]);
            assert!(!output.status.success(), "{command} accepted `{broken}`");
            assert!(stdout(&output).is_empty(), "{command} wrote a report");
            let message = stderr(&output);
            assert!(message.contains(needle), "{command}: {message}");
            assert!(message.contains("contextor.toml"), "{command}: {message}");
            assert!(!message.contains("panicked"), "{command}: {message}");
        }
        assert_eq!(
            fs::read_to_string(ws.path("contextor.toml")).unwrap(),
            broken
        );
    }
}

#[test]
fn unreadable_arguments_fail_with_a_message() {
    let ws = Workspace::new();
    let file = ws.path("plain.txt");
    ws.write("plain.txt", "not a repository\n");
    let output = ws.run(&["analyze", file.to_str().unwrap()]);
    assert!(!output.status.success());
    assert!(
        stderr(&output).contains("is not a directory"),
        "{}",
        stderr(&output)
    );

    let output = ws.run(&["analyze", ".", "--max-depth", "0"]);
    assert!(!output.status.success());
    assert!(
        stderr(&output).contains("--max-depth"),
        "{}",
        stderr(&output)
    );

    let output = ws.run(&["analyze", ".", "--exclude", "["]);
    assert!(!output.status.success());
    assert!(!stderr(&output).contains("panicked"), "{}", stderr(&output));
}

/// Tiny TOML reader for the two template keys the tests care about; avoids pulling a parser in.
mod toml_like {
    pub struct Table(Vec<(String, String)>);

    impl Table {
        pub fn get(&self, key: &str) -> Option<&str> {
            self.0
                .iter()
                .find(|(candidate, _)| candidate == key)
                .map(|(_, value)| value.as_str())
        }
    }

    pub fn parse(text: &str) -> Table {
        Table(
            text.lines()
                .filter(|line| !line.trim().starts_with('#') && !line.trim().starts_with('['))
                .filter_map(|line| line.split_once('='))
                .map(|(key, value)| (key.trim().to_string(), value.trim().to_string()))
                .collect(),
        )
    }
}
