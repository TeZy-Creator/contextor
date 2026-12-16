## What this changes

<!-- One or two sentences. -->

## Why

<!-- The problem it solves. Link an issue if there is one. -->

## How it was verified

<!-- Commands you ran and what they printed. New behavior needs a test that exercises it. -->

- [ ] `cargo fmt --all --check`
- [ ] `cargo clippy --all-targets --all-features -- -D warnings`
- [ ] `cargo test --all-targets`

## Checklist

- [ ] No new network, account or AI-provider dependency.
- [ ] No repository file is modified unless the command the user ran is supposed to write it.
- [ ] New detection rules say whether they are detected or inferred.
- [ ] Docs updated when flags, config keys or output changed.
