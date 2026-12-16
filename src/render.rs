use crate::{
    model::{Analysis, CommandInfo, DiffReport, DoctorReport, FileDelta, ManifestCategory},
    util::{display_path, human_size, path_depth},
};

/// Rendering options. `strict` also masks base64-looking values and path segments.
#[derive(Debug, Clone, Copy, Default)]
pub struct RenderOptions {
    pub strict: bool,
}
use anyhow::Result;
use serde::Serialize;
use std::fmt::Write;

pub fn to_json_pretty<T: Serialize>(value: &T) -> Result<String> {
    let mut output = serde_json::to_string_pretty(value)?;
    output.push('\n');
    Ok(output)
}

pub fn analysis_markdown(analysis: &Analysis, options: RenderOptions) -> String {
    let mut out = String::new();
    let _ = writeln!(out, "# Contextor Repository Analysis\n");
    let _ = writeln!(
        out,
        "- **Project:** {} (from {})",
        md_text(&analysis.project.name),
        inline_code(&analysis.project.name_source, options)
    );
    let _ = writeln!(
        out,
        "- **Languages:** {}",
        if analysis.languages.is_empty() {
            "none detected".to_string()
        } else {
            analysis
                .languages
                .iter()
                .take(8)
                .map(|language| {
                    format!(
                        "{} ({})",
                        md_text(&language.name),
                        plural(language.files, "file")
                    )
                })
                .collect::<Vec<_>>()
                .join(", ")
        }
    );
    let _ = writeln!(
        out,
        "- **Size:** {} files, {} directories, {}",
        analysis.counts.files,
        analysis.counts.directories,
        human_size(analysis.counts.total_bytes)
    );
    if let Some(git) = &analysis.git {
        let branch = git.branch.as_deref().unwrap_or("detached HEAD");
        let commit = git
            .commit
            .as_deref()
            .map(short_hash)
            .unwrap_or_else(|| "no commit".to_string());
        let _ = writeln!(
            out,
            "- **Git:** {} @ {}",
            inline_code(branch, options),
            inline_code(&commit, options)
        );
    }
    let _ = writeln!(
        out,
        "- **Analysis limits:** depth {}, file read limit {}\n",
        analysis.scan.max_depth,
        human_size(analysis.scan.max_file_size)
    );

    let _ = writeln!(out, "## Structure\n");
    let _ = writeln!(
        out,
        "_Inferred from the file tree; directory depth limited to {}._\n",
        analysis.scan.structure_depth
    );
    let _ = writeln!(out, "```text");
    if analysis.structure.is_empty() {
        let _ = writeln!(out, "(no directories)");
    } else {
        for entry in &analysis.structure {
            let depth = path_depth(&entry.path).saturating_sub(1);
            let name = display_path(&entry.path, options.strict);
            let _ = writeln!(
                out,
                "{}{}/  {}",
                "  ".repeat(depth),
                name,
                plural(entry.files, "file")
            );
        }
    }
    let _ = writeln!(out, "```");
    if analysis.structure_omitted > 0 {
        let _ = writeln!(
            out,
            "\n_{} more directories not shown._",
            analysis.structure_omitted
        );
    }

    let _ = writeln!(out, "\n## Important Files\n");
    if analysis.important_files.is_empty() {
        let _ = writeln!(out, "No important files identified.");
    } else {
        for file in &analysis.important_files {
            let _ = writeln!(
                out,
                "- {} - {}",
                inline_code(&file.path, options),
                md_text(&file.category)
            );
        }
    }

    let _ = writeln!(out, "\n## Detected Systems\n");
    if analysis.ecosystems.is_empty() {
        let _ = writeln!(out, "No project ecosystem detected.");
    } else {
        let _ = writeln!(
            out,
            "{}",
            analysis
                .ecosystems
                .iter()
                .map(|system| format!("- {}", md_text(system)))
                .collect::<Vec<_>>()
                .join("\n")
        );
    }
    if !analysis.frameworks.is_empty() {
        let _ = writeln!(out, "\n### Frameworks\n");
        for framework in &analysis.frameworks {
            let _ = writeln!(
                out,
                "- {} ({}, {})",
                md_text(&framework.name),
                md_text(&framework.ecosystem),
                inline_code(&framework.evidence, options)
            );
        }
    }

    let _ = writeln!(out, "\n## Commands\n");
    if analysis.commands.is_empty() {
        let _ = writeln!(out, "No build or test commands detected.");
    } else {
        let _ = writeln!(
            out,
            "Commands were not executed or verified.\n\n| Purpose | Command | Source | Confidence |"
        );
        let _ = writeln!(out, "| --- | --- | --- | --- |");
        for command in &analysis.commands {
            let _ = writeln!(
                out,
                "| {} | {} | {} | {} |",
                command.purpose.as_str(),
                table_code(&command.command, options),
                table_code(&command.source, options),
                confidence(command)
            );
        }
    }

    let _ = writeln!(out, "\n## Agent Instructions\n");
    if analysis.instruction_files.is_empty() {
        let _ = writeln!(out, "No agent instruction files detected.");
    } else {
        for file in &analysis.instruction_files {
            let _ = writeln!(
                out,
                "- {} ({} bytes)",
                inline_code(&file.path, options),
                file.bytes
            );
        }
    }

    let _ = writeln!(out, "\n## Repository Signals\n");
    let _ = writeln!(out, "| Signal | Value |");
    let _ = writeln!(out, "| --- | --- |");
    let _ = writeln!(
        out,
        "| Project manifests | {} |",
        analysis
            .manifests
            .iter()
            .filter(|manifest| manifest.category == ManifestCategory::Project)
            .count()
    );
    let _ = writeln!(
        out,
        "| Test directories | {} |",
        if analysis.test_directories.is_empty() {
            "none detected".to_string()
        } else {
            analysis
                .test_directories
                .iter()
                .take(6)
                .map(|path| inline_code(path, options))
                .collect::<Vec<_>>()
                .join(", ")
        }
    );
    let _ = writeln!(
        out,
        "| Documentation files | {} |",
        analysis.documentation_files.len()
    );
    let _ = writeln!(
        out,
        "| Configuration files | {} |",
        analysis.configuration_files.len()
    );
    if analysis.warning_count > 0 {
        let _ = writeln!(
            out,
            "\n{} scan {} recorded. Use `--verbose` to print them.",
            analysis.warning_count,
            plural(analysis.warning_count, "warning")
        );
    }

    let _ = writeln!(
        out,
        "\n---\n_Read-only analysis. Contextor did not execute project commands._"
    );
    out
}

pub fn doctor_markdown(report: &DoctorReport, options: RenderOptions) -> String {
    let mut out = String::new();
    let _ = writeln!(out, "# Contextor Instruction Doctor\n");
    let _ = writeln!(
        out,
        "Analyzed {} agent instruction {}.\n",
        report.totals.instruction_files,
        if report.totals.instruction_files == 1 {
            "file"
        } else {
            "files"
        }
    );
    let _ = writeln!(
        out,
        "- Confirmed findings: {}\n- Possible findings: {}\n",
        report.totals.confirmed, report.totals.possible
    );
    if report.files.is_empty() {
        let _ = writeln!(out, "No agent instruction files detected.");
        let _ = writeln!(
            out,
            "\n---\n_Recommendations only. No instruction files were modified._"
        );
        return out;
    }
    for file in &report.files {
        let size = human_size(file.bytes);
        let lines = file
            .lines
            .map(|lines| format!(", {lines} lines"))
            .unwrap_or_default();
        let _ = writeln!(
            out,
            "## {}\n\n_{size}{lines}_\n",
            inline_code(&file.path, options)
        );
        if file.findings.is_empty() {
            let _ = writeln!(out, "No deterministic findings.");
            continue;
        }
        for finding in &file.findings {
            let location = finding
                .line
                .map(|line| format!(", line {line}"))
                .unwrap_or_default();
            let label = match finding.confidence {
                crate::model::Confidence::Detected => "confirmed",
                crate::model::Confidence::Inferred => "possible",
            };
            let _ = writeln!(
                out,
                "- **{label}** {} ({label}{location})",
                inline_code(&finding.code, options)
            );
            let _ = writeln!(out, "  {}", md_text(&finding.message));
            if let Some(evidence) = &finding.evidence {
                let _ = writeln!(out, "  Evidence: {}", inline_code(evidence, options));
            }
        }
        let _ = writeln!(out);
    }
    let _ = writeln!(
        out,
        "---\n_Recommendations only. No instruction files were modified._"
    );
    out
}

pub fn diff_markdown(report: &DiffReport, options: RenderOptions) -> String {
    let mut out = String::new();
    let _ = writeln!(out, "# Contextor Diff\n");
    let _ = writeln!(
        out,
        "**Project:** {}  \n**Baseline:** latest `analyze` snapshot\n",
        md_text(&report.project.name)
    );
    let _ = writeln!(out, "| Change | Count |");
    let _ = writeln!(out, "| --- | ---: |");
    let _ = writeln!(out, "| Files added | {} |", report.summary.files_added);
    let _ = writeln!(out, "| Files removed | {} |", report.summary.files_removed);
    let _ = writeln!(
        out,
        "| Files modified | {} |",
        report.summary.files_modified
    );
    let _ = writeln!(
        out,
        "| Directories added | {} |",
        report.summary.directories_added
    );
    let _ = writeln!(
        out,
        "| Directories removed | {} |",
        report.summary.directories_removed
    );
    let _ = writeln!(
        out,
        "| Project manifests changed | {} |",
        report.summary.manifests_changed
    );
    let _ = writeln!(
        out,
        "| Agent instructions changed | {} |",
        report.summary.instruction_files_changed
    );
    let _ = writeln!(
        out,
        "| Analysis configuration changed | {} |",
        if report.configuration_changed {
            "yes"
        } else {
            "no"
        }
    );

    if report.configuration_changed {
        let _ = writeln!(
            out,
            "\n> Analysis configuration changed: {}. Some file changes may come from the configuration, not the repository.",
            report.changed_configuration.join(", ")
        );
    }

    let has_changes = !report.files.added.is_empty()
        || !report.files.removed.is_empty()
        || !report.files.modified.is_empty()
        || !report.directories.added.is_empty()
        || !report.directories.removed.is_empty()
        || !report.manifests.added.is_empty()
        || !report.manifests.removed.is_empty()
        || !report.manifests.modified.is_empty()
        || !report.instruction_files.added.is_empty()
        || !report.instruction_files.removed.is_empty()
        || !report.instruction_files.modified.is_empty();
    if !has_changes {
        let _ = writeln!(
            out,
            "\nNo repository changes detected against the latest snapshot."
        );
    } else {
        render_file_delta(&mut out, "Files Added", &report.files.added, options);
        render_file_delta(&mut out, "Files Removed", &report.files.removed, options);
        render_file_delta(&mut out, "Files Modified", &report.files.modified, options);
        render_set(
            &mut out,
            "Directories Added",
            &report.directories.added,
            options,
        );
        render_set(
            &mut out,
            "Directories Removed",
            &report.directories.removed,
            options,
        );
        render_set(
            &mut out,
            "Project Manifests Added",
            &report.manifests.added,
            options,
        );
        render_set(
            &mut out,
            "Project Manifests Removed",
            &report.manifests.removed,
            options,
        );
        render_set(
            &mut out,
            "Project Manifests Modified",
            &report.manifests.modified,
            options,
        );
        render_set(
            &mut out,
            "Agent Instructions Added",
            &report.instruction_files.added,
            options,
        );
        render_set(
            &mut out,
            "Agent Instructions Removed",
            &report.instruction_files.removed,
            options,
        );
        render_set(
            &mut out,
            "Agent Instructions Modified",
            &report.instruction_files.modified,
            options,
        );
    }
    let _ = writeln!(
        out,
        "\n---\n_Read-only comparison. Run `contextor analyze` to record a new baseline._"
    );
    out
}

fn render_file_delta(out: &mut String, title: &str, files: &[FileDelta], options: RenderOptions) {
    if files.is_empty() {
        return;
    }
    let _ = writeln!(out, "\n## {title}\n");
    for file in files {
        let detail = match file.basis {
            Some(crate::model::DiffBasis::Sha256) => {
                let before = file
                    .before
                    .as_ref()
                    .and_then(|fingerprint| fingerprint.sha256.as_deref())
                    .map(short_hash)
                    .unwrap_or_else(|| "?".to_string());
                let after = file
                    .after
                    .as_ref()
                    .and_then(|fingerprint| fingerprint.sha256.as_deref())
                    .map(short_hash)
                    .unwrap_or_else(|| "?".to_string());
                format!(" (sha256 {before} -> {after})")
            }
            Some(crate::model::DiffBasis::Metadata) => " (metadata fallback)".to_string(),
            None => String::new(),
        };
        let _ = writeln!(out, "- {}{detail}", inline_code(&file.path, options));
    }
}

fn render_set(out: &mut String, title: &str, paths: &[String], options: RenderOptions) {
    if paths.is_empty() {
        return;
    }
    let _ = writeln!(out, "\n## {title}\n");
    for path in paths {
        let _ = writeln!(out, "- {}", inline_code(path, options));
    }
}

fn confidence(command: &CommandInfo) -> &'static str {
    match command.confidence {
        crate::model::Confidence::Detected => "detected",
        crate::model::Confidence::Inferred => "inferred",
    }
}

fn short_hash(hash: &str) -> String {
    hash.chars().take(12).collect()
}

pub(crate) fn plural(count: usize, noun: &str) -> String {
    if count == 1 {
        format!("{count} {noun}")
    } else {
        format!("{count} {noun}s")
    }
}

pub(crate) fn inline_code(value: &str, options: RenderOptions) -> String {
    format!("`{}`", display_path(value, options.strict))
}

pub(crate) fn table_code(value: &str, options: RenderOptions) -> String {
    display_path(value, options.strict).replace('|', "\\|")
}

pub(crate) fn md_text(value: &str) -> String {
    let mut output = String::with_capacity(value.len());
    for character in value.chars() {
        if matches!(
            character,
            '\\' | '`' | '*' | '_' | '[' | ']' | '<' | '>' | '#' | '|'
        ) {
            output.push('\\');
        }
        if character.is_control() {
            output.push(' ');
        } else {
            output.push(character);
        }
    }
    output
}
