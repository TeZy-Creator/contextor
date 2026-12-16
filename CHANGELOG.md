# Changelog

All notable changes to this project are documented in this file. The format
follows [Keep a Changelog](https://keepachangelog.com/en/1.1.0/), and this
project adheres to [Semantic Versioning](https://semver.org/spec/v2.0.0.html).

## [Unreleased]

## [0.1.0]

First release. Everything below is new.

### Added

- `analyze`: read-only repository scan. Counts files, directories and bytes,
  detects languages, ecosystems, manifests, frameworks, configuration files,
  documentation files, test directories and agent instruction files.
- `generate`: writes `contextor.md` and `contextor.json` with project identity,
  languages, inferred structure, important files, detected commands and agent
  instruction files. Never includes file contents or environment variables.
- `doctor`: heuristic review of `AGENTS.md`, `CLAUDE.md`, `GEMINI.md`,
  `.cursor/rules/`, `.github/copilot-instructions.md` and `.windsurfrules`.
  Findings are marked confirmed (literal fact) or possible (judgment). Files are
  never modified.
- `diff`: compares the working tree against the last snapshot written by
  `analyze` and separates file changes from analysis-configuration changes.
- `init`: writes a commented `contextor.toml` and refuses to overwrite one.
- Global flags `--format json|markdown`, `--exclude`, `--max-depth`, `--output`,
  `--verbose`, `--strict-redaction`, plus `--version`. `--output FILE` writes a
  report to a file for `analyze`/`doctor`/`diff`.
- Secret redaction for text that reaches the context document, using provider
  token prefixes, AWS access key ids, `key: value` assignments (including
  `pwd`/`pass`/`auth`-style keys and `--flag value` forms), DSN passwords
  (`scheme://user:pass@host`) and PEM blocks. Opt-in `--strict-redaction`
  additionally masks base64-looking values and credential-looking path segments.
- Snapshots stored outside the repository, keyed by the SHA-256 of the
  repository path, kept to the last 20.

### Notes

- Verified on Windows x64. Linux and macOS builds run in CI but are not yet
  validated by users on those platforms.
