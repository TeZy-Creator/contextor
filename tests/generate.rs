mod common;

use common::*;
use std::fs;

#[test]
fn generate_writes_markdown_and_json_into_output_dir() {
    let ws = Workspace::new();
    ws.write(
        "package.json",
        "{ \"name\": \"widget-service\", \"scripts\": { \"build\": \"tsc\", \"test\": \"vitest run\" } }\n",
    );
    ws.write("src/index.ts", "export const start = () => 1;\n");
    ws.write("AGENTS.md", "Use pnpm for every dependency change.\n");
    let out = ws.temp.path().join("ctx");

    let output = ws.run_in(
        ws.temp.path(),
        &[
            "generate",
            ws.repo.to_str().unwrap(),
            "--output",
            out.to_str().unwrap(),
        ],
    );
    assert!(
        output.status.success(),
        "generate failed: {}",
        stderr(&output)
    );

    let markdown = fs::read_to_string(out.join("contextor.md")).expect("contextor.md");
    let json = fs::read_to_string(out.join("contextor.json")).expect("contextor.json");
    assert!(!markdown.trim().is_empty());
    assert!(markdown.contains("widget-service"), "{markdown}");
    assert!(markdown.contains("`AGENTS.md`"), "{markdown}");
    assert!(markdown.contains("npm test"), "{markdown}");

    let document: serde_json::Value = serde_json::from_str(&json).expect("contextor.json parses");
    assert_eq!(document["project"]["name"], "widget-service");
    assert_eq!(document["counts"]["files"], 3);
    assert_eq!(
        document["instruction_files"],
        serde_json::json!(["AGENTS.md"])
    );
    assert_eq!(document["schema_version"], 1);
    // the generated context never embeds file contents
    assert!(!json.contains("pnpm for every dependency change"));

    // `--format json` reports the written paths as JSON on stdout
    let output = ws.run_in(
        ws.temp.path(),
        &[
            "--format",
            "json",
            "generate",
            ws.repo.to_str().unwrap(),
            "--output",
            out.to_str().unwrap(),
        ],
    );
    assert!(output.status.success(), "{}", stderr(&output));
    let status: serde_json::Value = serde_json::from_str(&stdout(&output)).expect("status JSON");
    assert_eq!(status["generated"].as_array().map(Vec::len), Some(2));
    assert_eq!(
        fs::read_to_string(out.join("contextor.md")).unwrap(),
        markdown
    );
}

#[test]
fn generated_context_and_doctor_redact_repository_secrets() {
    let ws = Workspace::new();
    let token = format!("ghp_{}", "a1B2c3D4e5F6g7H8i9J0k1L2m3N4o5P6q7R8");
    assert_eq!(token.len(), 40);
    let password = "hunter2hunter2";
    // The generated context and `analyze` output never embed file contents (they only list
    // paths and metadata), so the reachable redaction surface is AGENTS.md content that
    // `doctor` turns into finding evidence. `doctor` runs it through `secret::redact`.
    ws.write(
        "AGENTS.md",
        format!(
            "# Rules\n\nAuthenticate with `{token}` when calling GitHub.\npassword = {password}\n\
             Use `npm run deploy` to publish.\n"
        ),
    );
    ws.write(
        "package.json",
        r#"{ "name": "redaction-fixture", "scripts": { "test": "node test.js" } }"#,
    );

    let doctor = ws.run(&["doctor", ".", "--format", "json"]);
    assert!(doctor.status.success(), "{}", stderr(&doctor));
    let report: serde_json::Value = serde_json::from_str(&stdout(&doctor)).expect("doctor JSON");
    assert!(
        finding_codes(findings(&report, "AGENTS.md")).contains(&"nonexistent_command".to_string()),
        "fixture must exercise command evidence: {report}"
    );

    let out = ws.temp.path().join("ctx");
    let generate = ws.run_in(
        ws.temp.path(),
        &[
            "generate",
            ws.repo.to_str().unwrap(),
            "--output",
            out.to_str().unwrap(),
        ],
    );
    assert!(generate.status.success(), "{}", stderr(&generate));
    let markdown = fs::read_to_string(out.join("contextor.md")).unwrap();
    let document = fs::read_to_string(out.join("contextor.json")).unwrap();

    let analyze = ws.run_in(ws.temp.path(), &["analyze", ws.repo.to_str().unwrap()]);
    assert!(analyze.status.success(), "{}", stderr(&analyze));
    let analyze_json = ws.run_in(
        ws.temp.path(),
        &["analyze", ws.repo.to_str().unwrap(), "--format", "json"],
    );
    assert!(analyze_json.status.success(), "{}", stderr(&analyze_json));

    for (name, text) in [
        ("doctor json", stdout(&doctor)),
        ("doctor markdown", {
            let md = ws.run(&["doctor", "."]);
            assert!(md.status.success(), "{}", stderr(&md));
            stdout(&md)
        }),
        ("generated markdown", markdown),
        ("generated json", document),
        ("analyze markdown", stdout(&analyze)),
        ("analyze json", stdout(&analyze_json)),
    ] {
        assert!(!text.contains(&token), "{name} leaked the token");
        assert!(!text.contains(password), "{name} leaked the password");
        assert!(
            !text.contains("a1B2c3D4e5F6"),
            "{name} leaked the token body"
        );
    }

    // The guard inside doctor is `secret::redact`: same input, same redaction.
    let raw = format!("token {token}\npassword = {password}\n");
    let redacted = contextor::secret::redact(&raw, false);
    assert!(!redacted.contains(&token));
    assert!(!redacted.contains(password));
    assert_eq!(redacted.matches("[REDACTED]").count(), 2);
    assert!(raw.contains(&token) && raw.contains(password));
    // A prose prefix no longer defeats the key lookup; `phone` is not a credential key.
    let prefixed = "see https://example.com password = hunter2hunter2";
    assert!(!contextor::secret::redact(prefixed, false).contains("hunter2hunter2"));
    assert_eq!(
        contextor::secret::redact("phone = hunter2hunter2", false),
        "phone = hunter2hunter2"
    );
}
