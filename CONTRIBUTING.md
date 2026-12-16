# Contributing to Contextor

Contextor is a small tool on purpose. Contributions that keep it small, local
and predictable are the ones that get merged.

## Ground rules

- No network access, accounts, API keys, telemetry or background processes.
- Never execute repository scripts or detected build commands.
- Never follow symbolic links by default.
- Never modify a repository except through a command whose documented job is to
  write something (`generate`, `init`).
- New detection heuristics must state whether an item is `detected` (a literal
  fact read from a file) or `inferred` (a judgment). Do not blur the two.
- Every new non-trivial branch, parser or heuristic needs a test that fails
  without it and exercises real input.

## Development

```bash
git clone <your fork>
cd contextor
cargo build
cargo test
```

Before opening a pull request:

```bash
cargo fmt --all --check
cargo clippy --all-targets --all-features -- -D warnings
cargo test --all-targets
cargo build --release
```

CI is configured to run these checks on Linux, macOS and Windows. Until those
runs exist and pass, only Windows x64 has been verified locally. A change that
passes on one platform and fails on another needs a fix, not a `#[cfg]` around
the test.

## Layout

| Path | Contents |
| --- | --- |
| `src/main.rs` | CLI parsing, command dispatch, exit codes. |
| `src/scan.rs` | Directory walk, exclusions, hashing, limits. |
| `src/detect.rs` | Languages, manifests, frameworks, commands, git metadata. |
| `src/structure.rs` | Compact directory map and ranked important files. |
| `src/doctor.rs` | Instruction-file heuristics. |
| `src/generate.rs` | `contextor.md` / `contextor.json` writer. |
| `src/diff.rs`, `src/snapshot.rs` | Snapshots and comparison. |
| `src/secret.rs` | Secret redaction. |
| `docs/architecture.md` | Pipeline, data flow and known limits. |

## Adding a framework or command rule

Add the dependency name and the ecosystem to the tables in
`src/detect.rs::detect_frameworks`, or add a command in
`src/detect::detect_commands`. Use `Confidence::Detected` only when the manifest
literally declares the thing (a `package.json` script, a Makefile target). Use
`Confidence::Inferred` for ecosystem conventions.

## Commit and pull request style

Short imperative subject ("Add Gradle wrapper detection"), a body that explains
the why when it is not obvious, and tests in the same commit. Fill in the pull
request template's verification section with the commands you actually ran.

## Reporting bugs

Use the issue templates. Do not paste tokens, secrets or large repository
contents. A minimal layout that reproduces the problem is more useful than a
full dump.

## Security

See [SECURITY.md](SECURITY.md).
