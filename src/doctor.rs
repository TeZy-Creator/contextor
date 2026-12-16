use crate::{
    detect::make_targets,
    model::{Analysis, Confidence, DoctorReport, DoctorTotals, Finding, InstructionReport},
    secret::safe_repo_text,
    util::{TextRead, basename, read_text_capped},
};
use std::{
    collections::{BTreeMap, BTreeSet},
    fs,
    path::{Path, PathBuf},
};

/// `max_bytes`, `max_lines` and `strict` come from the caller so the library
/// stays free of CLI and environment concerns.
pub fn diagnose(
    root: &Path,
    analysis: &Analysis,
    max_bytes: usize,
    max_lines: usize,
    strict: bool,
) -> DoctorReport {
    let commands = CommandContext::load(root);
    let basenames =
        analysis
            .files
            .iter()
            .fold(BTreeMap::<&str, Vec<&str>>::new(), |mut map, file| {
                map.entry(basename(&file.path))
                    .or_default()
                    .push(&file.path);
                map
            });

    let mut files = Vec::new();
    let mut totals = DoctorTotals::default();
    for instruction in &analysis.instruction_files {
        let path = root.join(&instruction.path);
        let metadata = match fs::symlink_metadata(&path) {
            Ok(metadata) => metadata,
            Err(error) => {
                let report = InstructionReport {
                    path: instruction.path.clone(),
                    bytes: instruction.bytes,
                    lines: None,
                    findings: vec![Finding {
                        code: "unreadable_instruction".to_string(),
                        confidence: Confidence::Inferred,
                        message: format!("The file could not be inspected: {error}."),
                        line: None,
                        evidence: None,
                    }],
                };
                totals.instruction_files += 1;
                totals.possible += 1;
                files.push(report);
                continue;
            }
        };
        let mut findings = Vec::new();
        let mut line_count = None;

        if metadata.file_type().is_symlink() {
            findings.push(Finding {
                code: "unreadable_instruction".to_string(),
                confidence: Confidence::Inferred,
                message: "The instruction file is a symbolic link and was not followed."
                    .to_string(),
                line: None,
                evidence: None,
            });
        } else if metadata.len() > max_bytes as u64 {
            findings.push(Finding {
                code: "oversized_instruction".to_string(),
                confidence: Confidence::Detected,
                message: format!(
                    "The file is {} bytes, above the configured {} byte limit; content checks were skipped.",
                    metadata.len(),
                    max_bytes
                ),
                line: None,
                evidence: None,
            });
        } else {
            match read_text_capped(&path, max_bytes as u64) {
                TextRead::Text(text) => {
                    let lines = text.lines().count();
                    line_count = Some(lines);
                    if text.trim().is_empty() {
                        findings.push(Finding {
                            code: "empty_instruction".to_string(),
                            confidence: Confidence::Detected,
                            message: "The instruction file is empty or whitespace-only.".to_string(),
                            line: None,
                            evidence: None,
                        });
                    } else {
                        if lines > max_lines {
                            findings.push(Finding {
                                code: "oversized_instruction".to_string(),
                                confidence: Confidence::Detected,
                                message: format!(
                                    "The file has {lines} lines, above the configured {max_lines} line limit."
                                ),
                                line: None,
                                evidence: None,
                            });
                        }
                        findings.extend(find_duplicates(&text, strict));
                        findings.extend(find_contradictions(&text, strict));
                        findings.extend(check_references(
                            root,
                            &instruction.path,
                            &text,
                            &basenames,
                            strict,
                        ));
                        findings.extend(commands.check(&text, strict));
                    }
                }
                TextRead::TooLarge => findings.push(Finding {
                    code: "oversized_instruction".to_string(),
                    confidence: Confidence::Detected,
                    message: format!(
                        "The file grew above the configured {max_bytes} byte limit; content checks were skipped."
                    ),
                    line: None,
                    evidence: None,
                }),
                TextRead::Binary => findings.push(Finding {
                    code: "binary_instruction".to_string(),
                    confidence: Confidence::Detected,
                    message: "The file contains binary or invalid UTF-8 data and was not parsed."
                        .to_string(),
                    line: None,
                    evidence: None,
                }),
                TextRead::Error(error) => findings.push(Finding {
                    code: "unreadable_instruction".to_string(),
                    confidence: Confidence::Inferred,
                    message: format!("The file could not be read: {error}."),
                    line: None,
                    evidence: None,
                }),
            }
        }

        findings.sort_by(|left, right| {
            left.line
                .unwrap_or(0)
                .cmp(&right.line.unwrap_or(0))
                .then_with(|| left.code.cmp(&right.code))
                .then_with(|| left.message.cmp(&right.message))
        });
        totals.instruction_files += 1;
        for finding in &findings {
            match finding.confidence {
                Confidence::Detected => totals.confirmed += 1,
                Confidence::Inferred => totals.possible += 1,
            }
        }
        files.push(InstructionReport {
            path: instruction.path.clone(),
            bytes: metadata.len(),
            lines: line_count,
            findings,
        });
    }

    DoctorReport {
        schema_version: crate::model::SCHEMA_VERSION,
        generator: crate::model::GENERATOR.to_string(),
        totals,
        files,
    }
}

fn find_duplicates(text: &str, strict: bool) -> Vec<Finding> {
    let mut seen: BTreeMap<String, Vec<usize>> = BTreeMap::new();
    let mut in_code = false;
    for (index, line) in text.lines().enumerate() {
        let line_number = index + 1;
        let trimmed = line.trim();
        if trimmed.starts_with("```") || trimmed.starts_with("~~~") {
            in_code = !in_code;
            continue;
        }
        if trimmed.is_empty()
            || trimmed.starts_with('#')
            || trimmed
                .chars()
                .all(|character| matches!(character, '|' | '-' | ':' | ' '))
            || (!in_code && trimmed.len() < 24)
        {
            continue;
        }
        let normalized = normalize_instruction(trimmed);
        if normalized.len() < 24 {
            continue;
        }
        seen.entry(normalized).or_default().push(line_number);
    }
    seen.into_iter()
        .filter(|(_, lines)| lines.len() > 1)
        .map(|(_, lines)| {
            let first = lines[1];
            let evidence = text
                .lines()
                .nth(first.saturating_sub(1))
                .map(|line| safe_repo_text(line, 160, strict))
                .unwrap_or_default();
            let all_lines = lines
                .iter()
                .map(usize::to_string)
                .collect::<Vec<_>>()
                .join(", ");
            Finding {
                code: "duplicate_instruction".to_string(),
                confidence: Confidence::Detected,
                message: format!("The same instruction appears on lines {all_lines}."),
                line: Some(first),
                evidence: Some(evidence),
            }
        })
        .collect()
}

fn find_contradictions(text: &str, strict: bool) -> Vec<Finding> {
    #[derive(Clone, Copy, PartialEq, Eq)]
    enum Polarity {
        Positive,
        Negative,
    }
    let mut directives = Vec::new();
    let mut in_code = false;
    for (index, line) in text.lines().enumerate() {
        let trimmed = line.trim();
        if trimmed.starts_with("```") || trimmed.starts_with("~~~") {
            in_code = !in_code;
            continue;
        }
        if in_code || trimmed.starts_with('#') {
            continue;
        }
        let cleaned = trimmed
            .trim_start_matches(['-', '*', '+'])
            .trim_start_matches(|character: char| character.is_ascii_digit() || character == '.')
            .trim_start();
        let cleaned = match cleaned.strip_prefix(['-', '–', '—', '*']) {
            Some(rest) => rest.trim_start(),
            None => cleaned,
        };
        let lower = cleaned.to_ascii_lowercase();
        let (polarity, rest) = if let Some(rest) = lower
            .strip_prefix("never use ")
            .or_else(|| lower.strip_prefix("do not use "))
            .or_else(|| lower.strip_prefix("don't use "))
            .or_else(|| lower.strip_prefix("must not use "))
            .or_else(|| lower.strip_prefix("should not use "))
            .or_else(|| lower.strip_prefix("avoid using "))
            .or_else(|| lower.strip_prefix("avoid "))
            .or_else(|| lower.strip_prefix("never "))
            .or_else(|| lower.strip_prefix("do not "))
            .or_else(|| lower.strip_prefix("don't "))
            .or_else(|| lower.strip_prefix("must not "))
            .or_else(|| lower.strip_prefix("should not "))
        {
            (Polarity::Negative, rest)
        } else if let Some(rest) = lower
            .strip_prefix("always use ")
            .or_else(|| lower.strip_prefix("please use "))
            .or_else(|| lower.strip_prefix("prefer "))
            .or_else(|| lower.strip_prefix("use "))
            .or_else(|| lower.strip_prefix("always "))
            .or_else(|| lower.strip_prefix("must "))
            .or_else(|| lower.strip_prefix("should "))
        {
            (Polarity::Positive, rest)
        } else {
            continue;
        };
        let key = normalize_instruction(rest);
        if key.len() < 8 {
            continue;
        }
        directives.push((index + 1, polarity, key, cleaned.to_string()));
    }

    let positives = directives
        .iter()
        .filter(|(_, polarity, _, _)| *polarity == Polarity::Positive)
        .collect::<Vec<_>>();
    let mut findings = Vec::new();
    for (line, polarity, key, snippet) in &directives {
        if *polarity != Polarity::Negative {
            continue;
        }
        if let Some((positive_line, _, _, positive_snippet)) = positives
            .iter()
            .find(|(_, _, positive_key, _)| positive_key == key)
        {
            findings.push(Finding {
                code: "contradictory_instructions".to_string(),
                confidence: Confidence::Inferred,
                message: format!(
                    "Possible contradiction with line {positive_line}; both lines target the same directive."
                ),
                line: Some(*line),
                evidence: Some(format!(
                    "L{positive_line}: {} | L{line}: {}",
                    safe_repo_text(positive_snippet, 90, strict),
                    safe_repo_text(snippet, 90, strict)
                )),
            });
            if findings.len() >= 10 {
                break;
            }
        }
    }
    findings
}

fn check_references(
    root: &Path,
    instruction_path: &str,
    text: &str,
    basenames: &BTreeMap<&str, Vec<&str>>,
    strict: bool,
) -> Vec<Finding> {
    let references = extract_references(text);
    let instruction_dir = Path::new(instruction_path)
        .parent()
        .map(|parent| root.join(parent))
        .unwrap_or_else(|| root.to_path_buf());
    let mut findings = Vec::new();
    for (target, lines) in references {
        let root_candidate = safe_join(root, &target);
        let local_candidate = safe_join(&instruction_dir, &target);
        let exists = root_candidate.as_ref().is_some_and(|path| path.exists())
            || local_candidate.as_ref().is_some_and(|path| path.exists());
        if !exists {
            let name = basename(&target);
            let candidates = basenames
                .get(name)
                .map(|paths| {
                    paths
                        .iter()
                        .filter(|path| **path != target.as_str())
                        .copied()
                        .collect::<Vec<_>>()
                })
                .unwrap_or_default();
            let (code, message) = if candidates.len() == 1 {
                (
                    "outdated_path",
                    format!(
                        "Referenced path `{target}` does not exist; the same filename exists at `{}`. The path may be stale.",
                        candidates[0]
                    ),
                )
            } else {
                (
                    "missing_path",
                    format!(
                        "Referenced path `{target}` does not exist from the repository root or the instruction file's directory."
                    ),
                )
            };
            // Existence is a filesystem fact; only the "same filename elsewhere"
            // suggestion is a judgment, and it carries its own wording.
            findings.push(Finding {
                code: code.to_string(),
                confidence: Confidence::Detected,
                message: safe_repo_text(&message, 300, strict),
                line: Some(lines[0]),
                evidence: None,
            });
            continue;
        }
        if lines.len() > 1 && is_documentation_path(&target) {
            findings.push(Finding {
                code: "redundant_documentation_reference".to_string(),
                confidence: Confidence::Inferred,
                message: format!(
                    "The documentation path `{target}` is referenced on lines {}.",
                    lines
                        .iter()
                        .map(usize::to_string)
                        .collect::<Vec<_>>()
                        .join(", ")
                ),
                line: Some(lines[1]),
                evidence: None,
            });
        }
    }
    findings
}

fn extract_references(text: &str) -> BTreeMap<String, Vec<usize>> {
    let mut references = BTreeMap::<String, Vec<usize>>::new();
    for (index, line) in text.lines().enumerate() {
        let line_number = index + 1;
        for span in inline_code_spans(line) {
            if let Some(target) = normalize_reference(&span) {
                references.entry(target).or_default().push(line_number);
            }
        }
        let mut rest = line;
        while let Some(start) = rest.find("](") {
            let after = &rest[start + 2..];
            let Some(end) = after.find(')') else {
                break;
            };
            let destination = after[..end].trim();
            let destination = destination
                .strip_prefix('<')
                .and_then(|value| value.strip_suffix('>'))
                .unwrap_or(destination);
            let destination = destination.split_whitespace().next().unwrap_or("");
            if let Some(target) = normalize_reference(destination) {
                references.entry(target).or_default().push(line_number);
            }
            rest = &after[end + 1..];
        }
    }
    references
}

fn inline_code_spans(line: &str) -> Vec<String> {
    let mut spans = Vec::new();
    let mut rest = line;
    while let Some(start) = rest.find('`') {
        let after = &rest[start + 1..];
        let Some(end) = after.find('`') else {
            break;
        };
        if end > 0 {
            spans.push(after[..end].trim().to_string());
        }
        rest = &after[end + 1..];
    }
    spans
}

fn normalize_reference(value: &str) -> Option<String> {
    let mut target = value.trim();
    if target.is_empty()
        || target.starts_with('#')
        || target.starts_with('/')
        || target.starts_with('~')
        || target.starts_with('-')
        || target.as_bytes().get(1) == Some(&b':')
        || target.contains("://")
        || target.contains("mailto:")
        || target.chars().any(char::is_whitespace)
        || target.chars().any(|character| {
            matches!(
                character,
                '*' | '?' | '[' | ']' | '{' | '}' | '$' | '<' | '>'
            )
        })
    {
        return None;
    }
    if let Some((path, suffix)) = target.rsplit_once(':')
        && !suffix.is_empty()
        && suffix.chars().all(|character| character.is_ascii_digit())
    {
        target = path;
    }
    let target = target
        .split('#')
        .next()
        .unwrap_or(target)
        .trim_start_matches("./")
        .replace('\\', "/");
    if target.is_empty()
        || target.starts_with('/')
        || target == "."
        || target == ".."
        || target.split('/').any(|part| part == "..")
        || target.len() > 240
    {
        return None;
    }
    let has_slash = target.contains('/');
    let extension = target.rsplit_once('.').map(|(_, extension)| extension);
    let known = extension.is_some_and(|extension| {
        matches!(
            extension.to_ascii_lowercase().as_str(),
            "rs" | "ts"
                | "tsx"
                | "js"
                | "jsx"
                | "mjs"
                | "cjs"
                | "py"
                | "go"
                | "java"
                | "kt"
                | "kts"
                | "rb"
                | "php"
                | "cs"
                | "cpp"
                | "cc"
                | "c"
                | "h"
                | "hpp"
                | "sh"
                | "ps1"
                | "sql"
                | "html"
                | "css"
                | "scss"
                | "md"
                | "mdx"
                | "rst"
                | "toml"
                | "json"
                | "yaml"
                | "yml"
                | "xml"
                | "gradle"
                | "lock"
                | "txt"
                | "cfg"
                | "ini"
                | "env"
                | "vue"
                | "svelte"
                | "astro"
                | "swift"
                | "dart"
                | "ex"
                | "exs"
                | "lua"
                | "pl"
                | "r"
                | "jl"
                | "zig"
                | "nim"
                | "sol"
                | "proto"
                | "cmake"
        )
    });
    (has_slash || known).then_some(target)
}

fn safe_join(base: &Path, relative: &str) -> Option<PathBuf> {
    let path = Path::new(relative);
    if path.is_absolute() {
        return None;
    }
    for component in path.components() {
        if matches!(
            component,
            std::path::Component::ParentDir
                | std::path::Component::RootDir
                | std::path::Component::Prefix(_)
        ) {
            return None;
        }
    }
    Some(base.join(path))
}

fn is_documentation_path(path: &str) -> bool {
    let lower = path.to_ascii_lowercase();
    lower.ends_with(".md") || lower.ends_with(".mdx") || lower.ends_with(".rst")
}

fn normalize_instruction(value: &str) -> String {
    value
        .to_ascii_lowercase()
        .replace('`', "")
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
        .trim_matches(|character: char| matches!(character, '.' | ':' | ';' | '!' | '?'))
        .to_string()
}

struct CommandContext {
    package_scripts: Option<BTreeSet<String>>,
    make_targets: Option<BTreeSet<String>>,
}

impl CommandContext {
    fn load(root: &Path) -> Self {
        let package_scripts = match read_text_capped(&root.join("package.json"), 512 * 1024) {
            TextRead::Text(text) => serde_json::from_str::<serde_json::Value>(&text)
                .ok()
                .and_then(|json| {
                    json.get("scripts")
                        .and_then(|value| value.as_object())
                        .cloned()
                })
                .map(|scripts| scripts.keys().cloned().collect()),
            _ => None,
        };
        let make_targets = match read_text_capped(&root.join("Makefile"), 512 * 1024) {
            TextRead::Text(text) => Some(
                make_targets(&text)
                    .into_iter()
                    .map(str::to_string)
                    .collect::<BTreeSet<_>>(),
            ),
            _ => None,
        };
        Self {
            package_scripts,
            make_targets,
        }
    }

    fn check(&self, text: &str, strict: bool) -> Vec<Finding> {
        let mut findings = Vec::new();
        let mut checked = BTreeSet::new();
        for (line, command) in command_candidates(text) {
            if !checked.insert((command.clone(), line)) {
                continue;
            }
            let tokens = command.split_whitespace().collect::<Vec<_>>();
            let Some(executable) = tokens.first().copied() else {
                continue;
            };
            let mut missing = None;
            if matches!(executable, "npm" | "pnpm" | "yarn" | "bun")
                && let Some(scripts) = &self.package_scripts
            {
                let script = match tokens.as_slice() {
                    [_, "run", script, ..] if !script.starts_with('-') => Some(*script),
                    ["npm" | "pnpm" | "yarn" | "bun", "test", ..] => Some("test"),
                    _ => None,
                };
                if let Some(script) = script
                    && !scripts.contains(script)
                {
                    missing = Some(format!(
                        "Command `{command}` references script `{script}`, which is not defined in package.json."
                    ));
                }
            } else if executable == "make"
                && let Some(target) = tokens.get(1)
                && !target.starts_with('-')
                && !target.contains('=')
            {
                // No Makefile at the root means every target is unverifiable.
                let known = self
                    .make_targets
                    .as_ref()
                    .is_some_and(|targets| targets.contains(*target));
                if !known {
                    missing = Some(match &self.make_targets {
                        Some(_) => format!(
                            "Command `{command}` references make target `{target}`, which is not defined in the Makefile."
                        ),
                        None => format!(
                            "Command `{command}` references make target `{target}`, but no Makefile was found at the repository root."
                        ),
                    });
                }
            }
            if let Some(message) = missing {
                findings.push(Finding {
                    code: "nonexistent_command".to_string(),
                    confidence: Confidence::Detected,
                    message: safe_repo_text(&message, 300, strict),
                    line: Some(line),
                    evidence: Some(safe_repo_text(&command, 160, strict)),
                });
            }
        }
        findings
    }
}

fn command_candidates(text: &str) -> Vec<(usize, String)> {
    let mut commands = Vec::new();
    let mut in_code = false;
    for (index, line) in text.lines().enumerate() {
        let line_number = index + 1;
        let trimmed = line.trim();
        if trimmed.starts_with("```") || trimmed.starts_with("~~~") {
            in_code = !in_code;
            continue;
        }
        for span in inline_code_spans(line) {
            commands.push((line_number, span));
        }
        if in_code {
            for part in trimmed.split("&&").flat_map(|part| part.split(';')) {
                let command = part.trim().trim_start_matches("$ ").trim();
                if command.is_empty() || command.starts_with('#') {
                    continue;
                }
                commands.push((line_number, command.to_string()));
            }
        }
    }
    commands
}
#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn negated_bullets_contradict_positive_bullets() {
        let findings = find_contradictions(
            "- Always use double quotes in Rust code.\n- Never use double quotes in Rust code.\n",
            false,
        );
        assert!(
            findings
                .iter()
                .any(|finding| finding.code == "contradictory_instructions"),
            "{findings:?}"
        );
    }
}
