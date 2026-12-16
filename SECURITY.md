# Security policy

## Supported versions

Only the latest release receives security fixes. Before 1.0 that means the most
recent version on the default branch.

## Reporting a vulnerability

Do not open a public issue for a vulnerability. Use GitHub's private
vulnerability reporting on the repository's **Security** tab ("Report a
vulnerability"), or contact the maintainer through the address listed on their
GitHub profile if that tab is unavailable.

Include what you were running, the command, and the smallest repository layout
that reproduces the problem. Do not attach real tokens or repository contents;
fabricated examples are enough.

Expect an acknowledgement within a week. Fixes for confirmed issues are
released with a changelog entry that credits the reporter unless asked
otherwise.

## Threat model

Contextor treats every repository it reads as untrusted input. Its design
promises:

- No repository script or detected build command is ever executed. Commands are
  printed with `executed: false`.
- Symbolic links are not followed during the scan.
- No network access, no accounts, no telemetry, no background processes.
- Only `generate` (into `--output`) and `init` (creating `contextor.toml`) write
  inside a repository, and only when the user runs those commands.
- Snapshots live in the user's data directory, not in the repository.
- File contents are not copied into generated context; text that does reach the
  output passes through secret redaction.

Known limits are documented in `docs/architecture.md` under "Known limits".

## Out of scope

- Secrets that do not match a known pattern and that a repository author put in
  a file Contextor reads (manifests, instruction files).
- Damage caused by copying generated context into a third-party AI service.
  That service's data handling is outside this tool.
