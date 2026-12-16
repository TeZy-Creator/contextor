# Contextor: engineering report

Date: 2026-12-16. Version: 0.1.0. Platform tested: Windows 11 x64, rustc 1.99.1
stable, release profile (`lto = "thin"`, `codegen-units = 1`, `strip = true`).

## 1. Implemented features

| Command | What it does | Writes |
| --- | --- | --- |
| `analyze [PATH]` | Read-only scan. Counts files, directories and bytes; detects languages, ecosystems, manifests, frameworks, configuration/documentation/test/instruction files, git branch and commit. | A snapshot in the app-data dir. |
| `generate [PATH] --output DIR` | Everything above, reduced to a compact context document. | `contextor.md` and `contextor.json`. Defaults to the repository root. |
| `doctor [PATH]` | Heuristic audit of `AGENTS.md`, `CLAUDE.md`, `CLAUDE.local.md`, `GEMINI.md`, `.cursorrules`, `.cursor/rules/*.mdc`, `.github/copilot-instructions.md`, `.windsurfrules`, plus nested `AGENTS.md`/`CLAUDE.md`. | Nothing. |
| `diff [PATH]` | Compares the working tree against the latest `analyze` snapshot. | Nothing. |
| `init [PATH]` | Writes a commented `contextor.toml`. | `contextor.toml`, only if absent. |

Global flags: `--format json|markdown`, `--exclude <GLOB>` (repeatable),
`--max-depth <N>`, `--output <PATH>` (directory for `generate`, report file
for the other commands), `-v/--verbose`, `--strict-redaction`, `--version`.
Exit codes: `0` success, `1` error. Reports go to stdout; diagnostics go to
stderr, so JSON on stdout stays parseable.

Detection is either `detected` (a literal fact: a script declared in a manifest,
a Makefile target, a file that exists) or `inferred` (a convention or a
judgment). Every command in the output carries `executed: false`.

Doctor finding codes: `duplicate_instruction`, `contradictory_instructions`,
`missing_path`, `outdated_path`, `redundant_documentation_reference`,
`nonexistent_command`, `oversized_instruction`, `empty_instruction`,
`binary_instruction`, `unreadable_instruction`.

## 2. Architecture

Single binary crate, library plus thin CLI. One directory walk, then pure
functions over the result.

```
scan (ignore::WalkBuilder + globset overrides)
  -> detect   (languages, manifests, frameworks, commands, git, instructions)
  -> structure (compact directory map, ranked important files)
  -> render   (analyze markdown/JSON)
     generate (contextor.md + contextor.json)
     doctor   (instruction findings)
     snapshot (save) -> diff (compare current tree with latest snapshot)
```

| Module | Responsibility |
| --- | --- |
| `src/main.rs` | clap CLI, dispatch, exit codes, stdout/stderr routing, colours. |
| `src/scan.rs` | Walker setup, exclusions, hashing, large/binary/symlink handling, warnings. |
| `src/detect.rs` | Extension table, manifest readers, framework and command rules, git metadata from `.git/HEAD`, refs and `packed-refs`. |
| `src/structure.rs` | Directory ranking and the important-file table. |
| `src/doctor.rs` | Instruction-file parsing, reference extraction, heuristics. |
| `src/generate.rs` | Context document writer. |
| `src/diff.rs`, `src/snapshot.rs` | Snapshot storage (atomic temp+rename, retention 20, repo key = SHA-256 of the canonical path) and comparison. |
| `src/secret.rs` | Secret redaction. |
| `src/config.rs` | `contextor.toml` loading and validation. |
| `src/render.rs` | Markdown/JSON rendering helpers. |
| `src/model.rs` | Serde data model, `schema_version = 1`. |

Dependencies: 8 direct crates (`anyhow`, `clap`, `globset`, `ignore`, `serde`,
`serde_json`, `sha2`, `toml`) and 73 crates in `Cargo.lock` once transitive
dependencies are resolved on Windows; `tempfile` is a dev-dependency only. No
async runtime, no `tracing`, no `thiserror`. Rationale per crate is in
`docs/architecture.md`.

Git metadata is parsed from disk. No `git` process, and no repository script,
is ever started.

## 3. Build instructions

```bash
git clone <this repository>
cd contextor
cargo build --release        # target/release/contextor
cargo test --all-targets
cargo fmt --all --check
cargo clippy --all-targets --all-features -- -D warnings
```

Requires Rust 1.88 or newer (`edition = "2024"`). `Cargo.lock` is committed.
Verified locally on Windows x64; CI additionally builds, tests and smoke-tests
on Ubuntu, Windows and macOS runners (first CI runs green on all three OS,
commit d4c5133). No user validation on Linux/macOS hardware yet.

## 4. Test results

Last local run (Windows x64, `cargo test`, also repeated with
`--test-threads=1`):

```
unittests src/lib.rs        15 passed
unittests src/main.rs        0 passed
tests/analyze.rs             8 passed
tests/cli.rs                 4 passed
tests/cli_diagnostics.rs     5 passed
tests/detection.rs           7 passed
tests/diff.rs                2 passed
tests/doctor.rs              3 passed
tests/generate.rs            2 passed
tests/symlinks.rs            0 passed  (#[cfg(unix)]; no test runs on Windows)
doc-tests                    0 passed
Total executed on Windows: 46 passed, 0 failed.
```

`cargo fmt --all --check` and `cargo clippy --all-targets -- -D warnings` are
clean.

Unit tests cover exclusion glob expansion, gitignore handling, large-file
handling, the config template, malformed config, secret redaction (token shapes,
assignments, placeholders, prose), contradiction detection in both plain and
bullet form, snapshot ordering within one millisecond, and path normalization.

Integration tests build fixtures in temporary directories and assert on
properties derived from those fixtures: counts match created files, ignored
files are absent, `--max-depth` cuts the tree, oversized and binary files scan
cleanly, multiple languages are counted, unknown manifests fall back to the
directory name, `doctor` finds a missing path without touching the file, a
malformed `contextor.toml` fails without panicking, `generate` writes both files,
`diff` reports added/modified/removed paths and writes no snapshot, secrets do
not reach doctor output, `init` refuses to overwrite, and `--version` works.

Covered since: git `packed-refs` and detached-HEAD parsing, framework
detection from `package.json` dependencies, `-v` diagnostics routing to
stderr (JSON on stdout stays parseable), `--output FILE`, strict-redaction
end to end, and malformed-manifest project-name fallback. Still not covered:
the unix symlink path (compiles, never executed here).

## 5. Performance measurements

Measured on this machine: Intel Core i5-6500 (3.2 GHz, 4 cores), 16 GB RAM,
Windows 11 x64, real-time antivirus enabled, release binary of 3,374,080 bytes.
Timings are wall-clock around the process, PowerShell `Stopwatch`, 12 runs after
one discarded warm-up, so they include process start-up (median 15.4 ms for
`contextor --version`).

| Scenario | Median | Min | Max |
| --- | ---: | ---: | ---: |
| `--version` (start-up only) | 15.4 ms | 14.2 ms | 22.1 ms |
| `analyze` this repository (41 files) | 45.1 ms | 38.9 ms | 62.0 ms |
| `generate` 20,000-file synthetic tree | 478.3 ms | 440.5 ms | 1316.1 ms |
| `diff` 20,000-file synthetic tree | 3347.4 ms | 3026.1 ms | 6000.9 ms |
| `analyze` 20,000-file synthetic tree | 4017.8 ms | 3960.3 ms | 8558.6 ms |

The synthetic tree is 20,000 files totalling 638 KB spread over 400 package
directories, generated by a script, with no `.git` directory. Each `analyze` run
also writes a snapshot (12,096 bytes for this tree) and hashes every file;
`generate` and `diff` skip hashing. Per-file cost is therefore dominated by the
walk, the SHA-256 pass and the snapshot write, and by Windows real-time
antivirus scanning each opened file.

Output size for the 20k-file tree: `contextor.json` 2,773 bytes,
`contextor.md` 1,592 bytes (89 lines). Output size depends on the number of
categories found, not on repository size, because the structure map and the
important-file list are capped (40 directories, 20 files).

Final large-repo check (same machine, release binary): a 50,001-file tree
(5,700 directories) scanned in ~20 s per warm `analyze` run (hashing plus a
10.9 MB snapshot write; first run over freshly written files took 178 s,
dominated by real-time antivirus), ~2 s for `generate` (walk, no hashing).
A flat 10,000-file subset: `generate` ~110 ms, `analyze` ~2.5 s (hashing),
`diff` ~1.4-2.3 s (snapshot parse). Output stayed small: 1,797 bytes of
Markdown for the 50k tree.

Not measured: cold page cache on Linux/macOS (unavailable here), repositories
with very large numbers of directories, and network drives.

## 6. Security limitations

Promises held by implementation and tests:

- No repository script or detected command is executed; all commands carry
  `executed: false`, and detection only reads files.
- Symbolic links are skipped (`follow_links(false)`, plus a `file_type().is_symlink()`
  guard). The unix test for this compiles but has not been executed here.
- No network code, no telemetry, no background processes.
- Only `generate` and `init` write, and only to the paths the user selected.
- Snapshots live outside the repository.
- Generated context contains no file contents and no environment variables.
- Text taken from repository files (manifest name/version, doctor evidence,
  instruction paths) passes through `secret::redact`.

Redaction is a safety net against common shapes only: known provider token
prefixes, `AKIA`/`ASIA` key ids, `key = value` / `key: value` assignments whose
key word contains a sensitive term (including `pwd`, `pass`, `auth`),
`--password value` flag forms, DSN passwords (`scheme://user:pass@host`),
and PEM private-key headers. It does not
cover high-entropy strings without a recognizable shape, credentials in binary
or encoded blobs, secrets split across lines, or keys spelled differently
(`pwd`, `pass`, `auth`).

Other limits: a secret placed in a *path* (file name) is not redacted, only
shortened; `missing_path` findings reflect the filesystem at run time and can be
wrong under generated or ignored files; `diff` compares against the latest
snapshot only, so it is not a history browser; snapshot ids are timestamps, so
two snapshots taken in the same millisecond are ordered by a sequence counter.

README and generated output are produced by the tool itself; numbers in this
report come from the runs above and nothing else was measured.

## 7. Supported ecosystems

Detection is table-driven and best-effort for each entry:

| Ecosystem | Manifests | Frameworks / tools recognized |
| --- | --- | --- |
| Rust | `Cargo.toml`, `Cargo.lock` | axum, actix-web, rocket, warp, tokio, clap, diesel, sqlx, bevy, egui, tauri, leptos, yew, ratatui |
| Node.js | `package.json` (+ npm/yarn/pnpm/bun lockfiles) | react, next, vue, svelte, sveltekit, angular, express, fastify, nestjs, vite, astro, nuxt, tailwind, jest, vitest, mocha, playwright, cypress, prisma, electron, react-native, typescript |
| Python | `pyproject.toml`, `requirements.txt`, `Pipfile`, `setup.py`, `setup.cfg` | fastapi, django, flask, pytest, sqlalchemy, pydantic, torch, tensorflow, numpy, pandas, streamlit |
| Go | `go.mod` | gin, echo, fiber, gorm |
| PHP | `composer.json` | laravel, symfony |
| Ruby | `Gemfile` | rails, rspec |
| Dart | `pubspec.yaml` | flutter |
| Elixir | `mix.exs` | — (build/test commands only) |
| Swift | `Package.swift` | — (build/test commands only) |
| C/C++ | `CMakeLists.txt` | — (build command only) |
| Java/Kotlin | `pom.xml`, `build.gradle(.kts)` (+ wrappers) | Maven, Gradle |
| .NET | `*.sln`, `*.csproj` | dotnet |
| Generic | `Makefile` | make targets used for commands |

Languages are recognized by file extension for 53 extensions (see
`LANGUAGE_BY_EXTENSION` in `src/detect.rs`). Anything outside these tables is
counted as files and skipped for naming, frameworks and commands.

## 8. Remaining work

- Validate Linux and macOS on real user hardware (CI build/test/smoke passes
  on all three runner OSes, but no end-user validation there yet).
- Prebuilt binaries and a release workflow; nothing is published to crates.io.
- Deeper framework coverage (Svelte/Solid, Fastify plugins, Gradle Kotlin DSL
  versions, monorepo workspace traversal).
- Git metadata through `include`/`commondir` worktrees and submodules (currently
  `.git` must be a directory with a plain `HEAD`).
- Ignore semantics for nested `.git/info/exclude` in non-git trees.
- Doctor: only contradiction, duplicate, reference and command heuristics exist;
  no semantic checks, and no support for Cursor rule front matter.
- Snapshot history (`diff` against an older snapshot), and optional `.gitignore`
  for `.contextor/` when generating into the repository.
- Published releases would need real download badges; none exist today and none
  are shown.
