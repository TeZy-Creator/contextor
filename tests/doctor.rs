mod common;

use common::*;
use contextor::{Confidence, doctor, model::Finding};
use std::fs;

#[test]
fn doctor_reports_missing_path_without_modifying_the_file() {
    let ws = Workspace::new();
    let agents = "# Agent rules\n\nRead `docs/pipeline-spec.md` before editing the parser.\n\
                  Run `cargo test` before committing.\n";
    ws.write("AGENTS.md", agents);
    ws.write("docs/real.md", "# real\n");
    let before = fs::read(ws.path("AGENTS.md")).expect("read AGENTS.md");
    let before_modified = fs::metadata(ws.path("AGENTS.md"))
        .and_then(|meta| meta.modified())
        .expect("mtime");

    let report = ws.doctor_json();
    let findings = findings(&report, "AGENTS.md");
    let missing: Vec<&serde_json::Value> = findings
        .as_array()
        .expect("findings")
        .iter()
        .filter(|finding| finding["code"] == "missing_path")
        .collect();
    assert_eq!(
        missing.len(),
        1,
        "expected one missing_path finding: {findings}"
    );
    assert_eq!(missing[0]["confidence"], "detected");
    assert_eq!(missing[0]["line"], 3);
    assert!(
        missing[0]["message"]
            .as_str()
            .expect("message")
            .contains("docs/pipeline-spec.md")
    );
    let after = fs::read(ws.path("AGENTS.md")).expect("read AGENTS.md");
    assert_eq!(before, after, "doctor modified the instruction file");
    assert_eq!(
        before_modified,
        fs::metadata(ws.path("AGENTS.md"))
            .and_then(|meta| meta.modified())
            .expect("mtime")
    );
}

#[test]
fn doctor_reports_duplicates_and_oversized_instruction_files() {
    let ws = Workspace::new();
    let instruction = "Always run the formatter before committing code.\n";
    ws.write(
        "AGENTS.md",
        format!("# Rules\n\n{instruction}\n{instruction}Use tabs, not spaces, in Rust sources.\n"),
    );
    let long_file: String = (0..600)
        .map(|index| format!("Keep step {index} deterministic and reproducible everywhere.\n"))
        .collect();
    ws.write("CLAUDE.md", long_file);
    ws.write(
        "contextor.toml",
        "[instructions]\nmax_bytes = 65536\nmax_lines = 500\n",
    );

    let report = ws.doctor_json();
    let codes = finding_codes(findings(&report, "AGENTS.md"));
    assert!(
        codes.contains(&"duplicate_instruction".to_string()),
        "{codes:?}"
    );
    let duplicate = findings(&report, "AGENTS.md")
        .as_array()
        .unwrap()
        .iter()
        .find(|finding| finding["code"] == "duplicate_instruction")
        .unwrap();
    assert_eq!(duplicate["confidence"], "detected");
    // header is line 1, a blank line follows, the instruction sits on lines 3 and 5
    assert_eq!(duplicate["line"], 5);

    // 600 distinct lines exceed max_lines without tripping the duplicate check
    let long_findings = findings(&report, "CLAUDE.md");
    assert_eq!(
        finding_codes(long_findings),
        vec!["oversized_instruction".to_string()]
    );
    assert_eq!(long_findings[0]["confidence"], "detected");
    assert_eq!(long_findings[0]["line"], serde_json::Value::Null);
}

#[test]
fn doctor_findings_agree_between_api_and_stdout() {
    let ws = Workspace::new();
    ws.write(
        "AGENTS.md",
        "Use `src/nonexistent_module.rs` for the parser.\nAlways use tabs for indentation.\nNever use tabs for indentation.\n",
    );
    let report = ws.doctor_json();
    let codes = finding_codes(findings(&report, "AGENTS.md"));
    assert!(codes.contains(&"missing_path".to_string()), "{codes:?}");
    assert!(
        codes.contains(&"contradictory_instructions".to_string()),
        "{codes:?}"
    );

    // Path existence is a filesystem fact, so the API must agree with the CLI:
    // missing_path is Detected; only the contradiction heuristic is Inferred.
    let root = fs::canonicalize(&ws.repo).expect("canonicalize");
    let analysis = contextor::analyze(&root, &contextor::ScanOptions::default()).expect("analyze");
    let direct = doctor::diagnose(&root, &analysis, 65_536, 500, false);
    let direct_codes: Vec<String> = direct
        .files
        .iter()
        .flat_map(|file| file.findings.iter())
        .map(|finding: &Finding| finding.code.clone())
        .collect();
    assert_eq!(direct_codes, codes);
    assert!(direct.files[0].findings.iter().any(|finding| {
        finding.code == "missing_path" && finding.confidence == Confidence::Detected
    }));
    assert!(direct.files[0].findings.iter().any(|finding| {
        finding.code == "contradictory_instructions" && finding.confidence == Confidence::Inferred
    }));
    assert!(
        !direct.files[0].findings.is_empty(),
        "doctor must report the fixture findings"
    );
}
