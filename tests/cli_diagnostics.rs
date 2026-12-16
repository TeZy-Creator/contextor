//! Diagnostics routing (`-v`), report files (`--output FILE`) and strict redaction.

mod common;

use common::*;
use std::fs;

#[test]
fn verbose_json_keeps_stdout_pure_and_sends_diagnostics_to_stderr() {
    let ws = Workspace::new();
    ws.write("src/main.rs", "fn main() {}\n");

    let quiet = ws.run_in(
        ws.temp.path(),
        &["analyze", ws.repo.to_str().unwrap(), "--format", "json"],
    );
    assert!(quiet.status.success(), "{}", stderr(&quiet));
    assert!(
        quiet.stderr.is_empty(),
        "quiet run wrote to stderr: {}",
        stderr(&quiet)
    );

    let verbose = ws.run_in(
        ws.temp.path(),
        &[
            "analyze",
            ws.repo.to_str().unwrap(),
            "--format",
            "json",
            "-v",
        ],
    );
    assert!(verbose.status.success(), "{}", stderr(&verbose));
    let analysis: serde_json::Value =
        serde_json::from_str(&stdout(&verbose)).expect("stdout stays JSON with -v");
    assert_eq!(analysis["counts"]["files"], 1);

    let diagnostics = stderr(&verbose);
    assert!(
        diagnostics.contains("snapshot:"),
        "-v did not report the snapshot path: {diagnostics}"
    );
    let snapshot_path = diagnostics
        .lines()
        .find_map(|line| line.strip_prefix("snapshot: "))
        .expect("snapshot line")
        .trim()
        .to_string();
    let snapshot = std::path::Path::new(&snapshot_path);
    assert!(snapshot.is_file(), "{snapshot_path} was not created");
    assert!(
        snapshot.starts_with(&ws.data),
        "snapshot written outside CONTEXTOR_DATA_DIR: {snapshot_path}"
    );
    assert!(
        !snapshot_path.starts_with(ws.repo.to_string_lossy().as_ref()),
        "snapshot written inside the repository: {snapshot_path}"
    );
}

#[test]
fn verbose_doctor_and_diff_write_only_to_stderr() {
    let ws = Workspace::new();
    ws.write("src/main.rs", "fn main() {}\n");
    ws.write("AGENTS.md", "Read `src/missing_file.rs` first.\n");
    let analyze = ws.run(&["analyze", "."]);
    assert!(analyze.status.success(), "{}", stderr(&analyze));

    for command in ["doctor", "diff"] {
        let output = ws.run(&[command, ".", "--format", "json", "-v"]);
        assert!(output.status.success(), "{command}: {}", stderr(&output));
        serde_json::from_str::<serde_json::Value>(&stdout(&output))
            .unwrap_or_else(|error| panic!("{command} stdout is not JSON ({error})"));
    }
}

#[test]
fn output_flag_writes_the_report_to_a_file() {
    let ws = Workspace::new();
    ws.write("src/main.rs", "fn main() {}\n");
    let report = ws.temp.path().join("report.json");

    let output = ws.run_in(
        ws.temp.path(),
        &[
            "analyze",
            ws.repo.to_str().unwrap(),
            "--format",
            "json",
            "--output",
            report.to_str().unwrap(),
        ],
    );
    assert!(output.status.success(), "{}", stderr(&output));
    assert!(stdout(&output).is_empty(), "--output also wrote to stdout");
    let written = fs::read_to_string(&report).expect("report file");
    let analysis: serde_json::Value = serde_json::from_str(&written).expect("report is JSON");
    assert_eq!(analysis["counts"]["files"], 1);

    let markdown = ws.temp.path().join("report.md");
    let output = ws.run_in(
        ws.temp.path(),
        &[
            "analyze",
            ws.repo.to_str().unwrap(),
            "--output",
            markdown.to_str().unwrap(),
        ],
    );
    assert!(output.status.success(), "{}", stderr(&output));
    let written = fs::read_to_string(&markdown).expect("markdown report");
    assert!(
        written.starts_with("# Contextor Repository Analysis"),
        "{written}"
    );
    assert!(
        !written.contains('\u{1b}'),
        "ANSI escapes leaked into a file"
    );
}

#[test]
fn strict_redaction_masks_opaque_values_only_when_asked() {
    let ws = Workspace::new();
    ws.write("src/main.rs", "fn main() {}\n");
    // A value with no recognizable prefix, written where doctor prints evidence.
    ws.write(
        "AGENTS.md",
        "```bash\ncurl -H \"Authorization: ZXhhbXBsZV9zZWNyZXRfdmFsdWVfMTIzNDU2\" https://example.com\ndeploy --token vX9_Kq2LmZ4Jb7Rw\n```\n",
    );
    // No Makefile: `deploy` cannot be verified, so the evidence line is kept.
    ws.write("Makefile", "build:\n\ttrue\n");

    let plain = ws.run(&["doctor", ".", "--format", "json"]);
    assert!(plain.status.success(), "{}", stderr(&plain));
    let plain_text = stdout(&plain);
    assert!(
        !plain_text.contains("ZXhhbXBsZV9zZWNyZXRfdmFsdWVfMTIzNDU2"),
        "credential in an Authorization header leaked: {plain_text}"
    );

    let strict = ws.run(&["doctor", ".", "--format", "json", "--strict-redaction"]);
    assert!(strict.status.success(), "{}", stderr(&strict));
    let strict_text = stdout(&strict);
    assert!(
        !strict_text.contains("vX9_Kq2LmZ4Jb7Rw"),
        "strict mode did not mask an opaque value: {strict_text}"
    );
}

#[test]
fn strict_redaction_can_be_enabled_from_the_environment() {
    let ws = Workspace::new();
    ws.write("src/main.rs", "fn main() {}\n");
    ws.write(
        "AGENTS.md",
        "```bash\ndeploy --token vX9_Kq2LmZ4Jb7Rw\n```\n",
    );

    let mut command = std::process::Command::new(BIN);
    command
        .current_dir(&ws.repo)
        .env("CONTEXTOR_DATA_DIR", &ws.data)
        .env("CONTEXTOR_STRICT_REDACTION", "1")
        .args(["doctor", ".", "--format", "json"]);
    let output = command.output().expect("run contextor");
    assert!(output.status.success(), "{}", stderr(&output));
    let text = stdout(&output);
    assert!(!text.contains("vX9_Kq2LmZ4Jb7Rw"), "{text}");
}
