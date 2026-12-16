# Architecture

Contextor is a single Rust binary. It reads a repository, builds a deterministic model of it, and renders that model. It does not execute repository code, start a process, open a socket, or keep state running after the command exits.

## Design constraints

- Local-only and provider-independent.
- One pass over the file tree for a scan.
- No source-file contents in generated context.
- No writes to the repository except explicit `generate` and `init`.
- Snapshots live in the user's application-data directory.
- Every heuristic result is labeled as detected or inferred.
- The tool must remain useful with no configuration file.

## Pipeline

```text
path + contextor.toml + CLI flags
               |
        effective options
               |
      ignore::WalkBuilder       .gitignore, exclusions, depth, symlinks
               |
        in-memory index         paths, sizes, mtimes, SHA-256
               |
    detection + structure map   identity, ecosystems, commands, files
               |
    analyze / doctor / generate / diff
               |
    Markdown or JSON output; snapshot on analyze
```

The scanner stops at the first directory or file it cannot read and records a warning. It never follows symbolic links. Files above `max_file_size` remain in the index with metadata, but are not read or hashed.

## Modules

| Module | Responsibility |
| --- | --- |
| `scan` | Directory walk, exclusions, file index, counts |
| `detect` | Project identity, Git metadata, ecosystems, frameworks, commands |
| `structure` | Depth-limited directory map and important-file ranking |
| `doctor` | Deterministic instruction-file checks |
| `generate` | Compact context Markdown and JSON |
| `diff` | Snapshot comparison |
| `snapshot` | App-data storage, retention, repository key |
| `render` | Analysis, doctor, and diff output |
| `secret` | Credential-pattern redaction for any repo-derived text |
| `config` | Optional `contextor.toml` parsing and defaults |

## Data flow

### Analyze

The walker applies, in order, ignore overrides for built-in and custom exclusions, repository `.gitignore` files, hidden-file handling, and the depth limit. Regular files are hashed with SHA-256 when they fit within the file-size limit. The index is sorted before detection so output is stable across runs and platforms.

`analyze` writes one snapshot under:

- Windows: `%LOCALAPPDATA%\Contextor\snapshots\<repo-key>\`
- macOS: `~/Library/Application Support/Contextor/snapshots/<repo-key>/`
- Linux: `$XDG_DATA_HOME/contextor/snapshots/<repo-key>/` or `~/.local/share/contextor/snapshots/<repo-key>/`

`CONTEXTOR_DATA_DIR` overrides the Contextor data directory, which is useful for tests and portable installs. The `<repo-key>` is a truncated SHA-256 of the canonical repository path. The twenty newest snapshots are retained. A snapshot write failure is a warning, not a failed analysis.

`diff` scans the working tree, loads the newest snapshot for the same repository key, and compares both. It does not replace the snapshot, so the same comparison can be inspected repeatedly. Run `analyze` again to advance the baseline.

### Generate

`generate` reuses the analysis model but projects it into a smaller schema: no full file index, no hashes, no warnings, no scan configuration. Both `contextor.md` and `contextor.json` are written. The default output directory is the repository root; `--output` selects another directory.

### Doctor

Only files recognized as agent instructions are read. Reads are capped by `[instructions].max_bytes`; files above the cap are reported and skipped. Findings carry `confidence: confirmed` for literal checks (empty, oversized, duplicate text, missing command) and `confidence: possible` for judgment calls (missing path, outdated path, contradiction). Evidence is sanitized, truncated, and redacted before output. Nothing is written to the instruction files.

## Detection rules

- Languages come from file extensions and special filenames, not file contents.
- Project identity comes from a root manifest when a supported parser recognizes it; otherwise it falls back to the directory name.
- Git branch and commit are read directly from `.git/HEAD`, refs, or `packed-refs`. No `git` process is spawned.
- Frameworks come from recognized dependency names in root manifests or simple manifest text patterns.
- Commands come from manifest scripts or well-known ecosystem conventions. All commands carry `executed: false`.
- The structure map is capped at 40 directories, prefers conventional source, test, and documentation directories, and reports how many directories were omitted.
- The important-file list is ranked and capped at 20.

## Snapshots and diff fidelity

Snapshots are JSON files containing the analysis index. They are not a database and have no migration layer; `schema_version` is checked on load. File changes are exact when both sides have a SHA-256 hash. For files above the size limit or unreadable files, Contextor falls back to size and modification time and labels the diff basis `metadata`. A configuration change is reported separately so a depth or exclusion change is not mistaken for a repository change.

Known limits:

- File hashes require reading file contents up to the limit; large files are metadata-only.
- Nested package scripts are not merged into root command detection.
- Git status (dirty/clean) is not computed because that would require running Git.
- Non-UTF-8 path components are rendered lossily.
- Contradiction checking is a small deterministic heuristic, not semantic analysis.

## Dependencies

`clap` parses the CLI. `ignore` supplies correct `.gitignore` behavior and efficient traversal. `serde`, `serde_json`, and `toml` implement documents and configuration. `sha2` provides content identity. `globset` compiles configured important-file patterns. `anyhow` keeps error context at the application boundary. `thiserror` and `tracing` were not needed: there is one binary, errors are already structured by module, and failures are written directly to stderr.
