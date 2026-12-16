use crate::util::{one_line, truncate_chars};

const TOKEN_PREFIXES: &[&str] = &[
    "github_pat_",
    "ghp_",
    "gho_",
    "ghu_",
    "ghs_",
    "ghr_",
    "glpat-",
    "sk-ant-",
    "sk-",
    "xoxb-",
    "xoxp-",
    "xoxa-",
    "xoxr-",
    "xoxs-",
    "npm_",
    "pypi-",
    "hf_",
    "AIza",
];

// Whole key words that name a credential. `passwd` is deliberately absent: it
// is a system file (`/etc/passwd`), not an assignment key.
const SENSITIVE_WORDS: &[&str] = &[
    "secret",
    "secrets",
    "token",
    "tokens",
    "password",
    "passwords",
    "passphrase",
    "pwd",
    "pwdhash",
    "passwdhash",
    "apikey",
    "accesskey",
    "privatekey",
    "secretkey",
    "auth",
    "credential",
    "credentials",
    "authorization",
];

// Fragments that mark a key as credential-bearing inside a compound word
// (`api_key`, `client_secret`, `db_password`). Deliberately narrower than the
// word list so that `token` in prose does not match `tokenizer`.
const SENSITIVE_FRAGMENTS: &[&str] = &[
    "secret",
    "password",
    "passphrase",
    "apikey",
    "accesskey",
    "privatekey",
    "credential",
];

const PLACEHOLDER_VALUES: &[&str] = &[
    "example",
    "changeme",
    "your-token-here",
    "your_api_key_here",
    "null",
    "none",
    "true",
    "false",
];

/// Redact credential shapes before repository-derived text reaches output.
///
/// Known limits: only recognizable shapes are caught (provider prefixes, AWS key
/// ids, `key = value` style assignments, PEM headers) plus anything that looks
/// like an opaque secret. Base64-looking tokens and path segments are masked only
/// in strict mode.
pub fn redact(text: &str, strict: bool) -> String {
    let mut result = String::with_capacity(text.len());
    for (index, line) in text.split('\n').enumerate() {
        if index > 0 {
            result.push('\n');
        }
        result.push_str(&redact_line(line, strict));
    }
    result
}

pub(crate) fn safe_repo_text(text: &str, max_chars: usize, strict: bool) -> String {
    let clean = one_line(&redact(text, strict).replace(['\u{2028}', '\u{2029}'], " "));
    truncate_chars(&clean, max_chars)
}

/// Paths are repository data, not credentials. A credential key in a file name
/// is masked; in strict mode base64-looking segments are masked too.
pub(crate) fn safe_repo_path(path: &str, strict: bool) -> String {
    let masked_key = path_secret_segments(path)
        .map(|segments| mask_segments(path, &segments))
        .unwrap_or_else(|| path.to_string());
    // Segments are compared without their extension so `token.json` is caught.
    if strict {
        let opaque = opaque_segments(&masked_key);
        return mask_segments(&masked_key, &opaque);
    }
    masked_key
}

fn redact_line(line: &str, strict: bool) -> String {
    if line.to_ascii_uppercase().contains("BEGIN")
        && line.to_ascii_uppercase().contains("PRIVATE KEY")
    {
        return "[REDACTED: private key]".to_string();
    }

    let mut ranges = token_ranges(line);
    if let Some((start, _)) = sensitive_assignment(line) {
        ranges.push((start, line.len()));
    }
    ranges.extend(flag_value_ranges(line));
    ranges.extend(dsn_password_ranges(line));
    if strict {
        ranges.extend(opaque_ranges(line));
    }
    if ranges.is_empty() {
        return line.to_string();
    }
    mask_ranges(line, &mut ranges)
}

fn mask_ranges(line: &str, ranges: &mut [(usize, usize)]) -> String {
    ranges.sort_unstable_by_key(|range| range.0);
    let mut output = String::with_capacity(line.len());
    let mut cursor = 0;
    for (start, end) in ranges.iter().copied() {
        if start < cursor || start >= end || end > line.len() {
            continue;
        }
        if !line.is_char_boundary(start) || !line.is_char_boundary(end) {
            continue;
        }
        output.push_str(&line[cursor..start]);
        output.push_str("[REDACTED]");
        cursor = end;
    }
    output.push_str(&line[cursor..]);
    output
}

fn mask_segments(path: &str, segments: &[(usize, usize)]) -> String {
    mask_ranges(path, &mut segments.to_vec())
}

fn token_ranges(line: &str) -> Vec<(usize, usize)> {
    let mut ranges = Vec::new();
    for prefix in TOKEN_PREFIXES {
        let mut search_from = 0;
        while let Some(offset) = line[search_from..].find(prefix) {
            let start = search_from + offset;
            let valid_start = line[..start]
                .chars()
                .next_back()
                .is_none_or(|character| !character.is_ascii_alphanumeric() && character != '_');
            if valid_start && let Some(end) = token_end(line, start, prefix) {
                ranges.push((start, end));
            }
            search_from = start + prefix.len();
        }
    }

    for prefix in ["AKIA", "ASIA"] {
        let mut search_from = 0;
        while let Some(offset) = line[search_from..].find(prefix) {
            let start = search_from + offset;
            let end = start + 20;
            if end <= line.len()
                && line[start..end]
                    .bytes()
                    .all(|byte| byte.is_ascii_uppercase() || byte.is_ascii_digit())
            {
                ranges.push((start, end));
            }
            search_from = start + prefix.len();
        }
    }
    ranges
}

/// `--password hunter2` passes the value as the next word, so only that word is
/// masked and the rest of the command stays readable as evidence.
fn flag_value_ranges(line: &str) -> Vec<(usize, usize)> {
    let mut ranges = Vec::new();
    let mut position = 0;
    let words = line
        .split_whitespace()
        .map(|word| {
            let start = line[position..]
                .find(word)
                .map(|find| position + find)
                .unwrap_or(position);
            position = start + word.len();
            (start, word)
        })
        .collect::<Vec<_>>();
    for (index, (_, word)) in words.iter().enumerate() {
        let Some(flag) = word.strip_prefix("--").or_else(|| {
            // Short forms such as `-p hunter2` only count when the word is a flag alone.
            word.strip_prefix('-').filter(|rest| rest.len() == 1)
        }) else {
            continue;
        };
        if flag.contains('=') || !is_sensitive_key(flag) {
            continue;
        }
        let Some((next_start, next)) = words.get(index + 1) else {
            continue;
        };
        if next.starts_with('-') || next.len() < 6 {
            continue;
        }
        let end = next_start + next.trim_end_matches(is_trailing_punctuation).len();
        ranges.push((*next_start, end));
    }
    ranges
}

fn is_trailing_punctuation(character: char) -> bool {
    matches!(character, '.' | ',' | ';' | ')' | '`' | '"' | '\'')
}

fn token_end(line: &str, start: usize, prefix: &str) -> Option<usize> {
    let mut end = start + prefix.len();
    while end < line.len() {
        let byte = line.as_bytes()[end];
        if byte.is_ascii_alphanumeric() || byte == b'_' || byte == b'-' || byte == b'.' {
            end += 1;
        } else {
            break;
        }
    }
    let minimum = match prefix {
        "sk-" => 20,
        "AIza" => 39,
        "npm_" => 36,
        "pypi-" => 36,
        "hf_" => 30,
        _ => prefix.len() + 8,
    };
    (end - start >= minimum).then_some(end)
}

/// Connection strings of the form `scheme://user:password@host` carry the
/// password without any key name, so they need their own rule.
fn dsn_password_ranges(line: &str) -> Vec<(usize, usize)> {
    let mut ranges = Vec::new();
    let mut search_from = 0;
    while let Some(offset) = line[search_from..].find("://") {
        let authority = search_from + offset + 3;
        let end = line[authority..]
            .find(|character: char| {
                character.is_whitespace() || matches!(character, '/' | '"' | '\'' | '`' | ')' | ',')
            })
            .map(|find| authority + find)
            .unwrap_or(line.len());
        if let Some(at) = line[authority..end].rfind('@') {
            let credentials = &line[authority..authority + at];
            if let Some(colon) = credentials.find(':')
                && credentials.len() - colon > 1
            {
                let start = authority + colon + 1;
                if start < authority + at {
                    ranges.push((start, authority + at));
                }
            }
        }
        search_from = authority;
    }
    ranges
}

fn is_sensitive_key(word: &str) -> bool {
    let lower = word.to_ascii_lowercase();
    if SENSITIVE_WORDS.contains(&lower.as_str()) {
        return true;
    }
    let parts = lower
        .split(|character: char| !character.is_ascii_alphanumeric())
        .filter(|part| !part.is_empty())
        .collect::<Vec<_>>();
    parts.iter().any(|part| SENSITIVE_WORDS.contains(part))
        || SENSITIVE_FRAGMENTS
            .iter()
            .any(|fragment| lower.replace(['_', '-', '.'], "").contains(fragment))
}

fn sensitive_assignment(line: &str) -> Option<(usize, usize)> {
    let delimiter = find_assignment(line)?;
    // The key may be attached to the value (`--password=x`, `--api-key x`).
    let key = line[..delimiter]
        .rsplit(|character: char| character.is_whitespace())
        .find(|word| !word.is_empty())?;
    if key.contains('/') || key.contains('.') {
        return None;
    }
    // CLI flags carry credential keys too (`--password=hunter2`); the dashes are
    // not part of the key. `--verbose` and friends never reach the lists.
    let key = key.trim_start_matches('-');
    if !is_sensitive_key(key) {
        return None;
    }
    let value_start = delimiter
        + if line[delimiter..].starts_with(':') {
            2
        } else {
            1
        };
    let value_start = skip_whitespace(line, value_start);
    let value = line[value_start..].trim();
    if value.len() < 6
        || value.starts_with("[REDACTED")
        || value.starts_with('<')
        || value.starts_with("${")
        || value.starts_with("***")
        || PLACEHOLDER_VALUES.contains(&value.to_ascii_lowercase().as_str())
    {
        return None;
    }
    Some((value_start, line.len()))
}

// `=` and `: ` assign a value. `://` is part of a URL scheme, so the `: ` before
// a `//` is skipped: `postgres://user:password@host` still masks the password.
fn find_assignment(line: &str) -> Option<usize> {
    let bytes = line.as_bytes();
    let mut quoted = false;
    for (index, byte) in bytes.iter().enumerate() {
        match byte {
            b'"' | b'\'' => quoted = !quoted,
            b'=' if !quoted
                && bytes.get(index + 1) != Some(&b'=')
                && bytes.get(index.wrapping_sub(1)) != Some(&b'=') =>
            {
                return Some(index);
            }
            b':' if !quoted
                && bytes.get(index + 1).is_none_or(|next| *next == b' ')
                && !line[index..].starts_with("://") =>
            {
                return Some(index);
            }
            _ => {}
        }
    }
    None
}

fn skip_whitespace(line: &str, from: usize) -> usize {
    let from = from.min(line.len());
    from + line[from..].len() - line[from..].trim_start().len()
}

fn path_secret_segments(path: &str) -> Option<Vec<(usize, usize)>> {
    let mut masked = Vec::new();
    let mut offset = 0;
    for segment in path.split_inclusive(['/', '\\']) {
        let name = segment.trim_end_matches(['/', '\\']);
        let stem = name.rsplit_once('.').map(|(stem, _)| stem).unwrap_or(name);
        let stem = stem.strip_prefix('.').unwrap_or(stem);
        if is_sensitive_key(stem) && stem.len() > 3 {
            masked.push((offset, offset + segment.len()));
        }
        offset += segment.len();
    }
    (!masked.is_empty()).then_some(masked)
}

/// Segments that look like an opaque secret: long, low-entropy-varied runs of
/// base64/base62 characters. Plain file names and words are left alone.
fn opaque_segments(path: &str) -> Vec<(usize, usize)> {
    let mut masked = Vec::new();
    let mut offset = 0;
    for segment in path.split_inclusive(['/', '\\']) {
        let name = segment.trim_end_matches(['/', '\\']);
        let stem = name.rsplit_once('.').map(|(stem, _)| stem).unwrap_or(name);
        if is_opaque_path_segment(stem) {
            masked.push((offset, offset + segment.len()));
        }
        offset += segment.len();
    }
    masked
}

fn opaque_ranges(line: &str) -> Vec<(usize, usize)> {
    line.split_inclusive(|character: char| {
        character.is_whitespace() || matches!(character, '"' | '\'' | '`' | '(' | ')' | ',' | ';')
    })
    .scan(0, |offset, chunk| {
        let start = *offset;
        *offset += chunk.len();
        Some((start, chunk))
    })
    .filter(|(_, chunk)| is_opaque(chunk.trim_matches(is_punctuation)))
    .map(|(start, chunk)| (start, start + chunk.trim_end_matches(is_punctuation).len()))
    .filter(|(start, end)| start < end)
    .collect()
}

fn is_punctuation(character: char) -> bool {
    character.is_whitespace()
        || matches!(
            character,
            '"' | '\''
                | '`'
                | '('
                | ')'
                | '['
                | ']'
                | '{'
                | '}'
                | '<'
                | '>'
                | ','
                | ';'
                | ':'
                | '.'
        )
}

fn is_opaque(text: &str) -> bool {
    if text.len() < 16 || text.len() > 100 {
        return false;
    }
    let has_digit = text.bytes().any(|byte| byte.is_ascii_digit());
    let has_alpha = text.bytes().any(|byte| byte.is_ascii_alphabetic());
    if !has_digit || !has_alpha {
        return false;
    }
    let mut digits = 0;
    let mut symbols = 0;
    for byte in text.bytes() {
        if byte.is_ascii_digit() {
            digits += 1;
        } else if matches!(byte, b'_' | b'-' | b'+' | b'/' | b'=') {
            symbols += 1;
        } else if !byte.is_ascii_alphanumeric() {
            return false;
        }
    }
    // Ordinary words with a number in them (`index2`, `utf8_buffer_10`) stay
    // readable. Path segments also look like a hash name (`a1b2c3d4e5f6`) or a
    // random run (`xK9_mQ2p`); only the latter, with uppercase letters, is masked
    // so expect-test fixtures and hashed file names survive.
    symbols > 0 || (text.chars().any(|character| character.is_ascii_uppercase()) && digits >= 4)
}

fn is_opaque_path_segment(text: &str) -> bool {
    is_opaque(text)
        && text.len() >= 20
        && text.chars().any(|character| character.is_ascii_uppercase())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn redacts_provider_tokens() {
        // Built at runtime so the literal token shapes do not appear in source
        // (avoids secret-scanner false positives on push).
        let line = format!(
            "token ghp_{} and sk-{}",
            "abcdefghijklmnopqrstuvwxyz0123456789", "abcdefghijklmnopqrstuvwxyz"
        );
        let output = redact(&line, false);
        assert!(!output.contains("ghp_"));
        assert!(!output.contains("sk-"));
        assert_eq!(output.matches("[REDACTED]").count(), 2);
    }

    #[test]
    fn redacts_assignments_without_touching_plain_prose() {
        let output = redact(
            "api_key = \"correct-horse-battery\"\nThe token budget is useful.",
            false,
        );
        assert!(!output.contains("correct-horse-battery"), "{output}");
        assert!(output.contains("The token budget is useful."));
    }

    #[test]
    fn redacts_assignments_after_prose_or_urls() {
        let line = "see https://example.com password = hunter2hunter2";
        let redacted = redact(line, false);
        assert!(!redacted.contains("hunter2hunter2"), "{redacted}");
        assert!(redacted.contains("password = [REDACTED]"), "{redacted}");
        assert_eq!(
            redact("phone = hunter2hunter2", false),
            "phone = hunter2hunter2"
        );
        assert_eq!(
            redact("`/etc/passwd` is read by the setup step.", false),
            "`/etc/passwd` is read by the setup step."
        );
    }

    #[test]
    fn keeps_commands_without_credentials_readable() {
        for line in [
            "npm run secret-task --password hunter2hunter2",
            "make deploy",
            "cargo clippy --all-targets -- -D warnings",
            "npm run dev",
        ] {
            let redacted = redact(line, false);
            if line.contains("hunter2hunter2") {
                assert!(!redacted.contains("hunter2hunter2"), "{redacted}");
                assert!(
                    redacted.contains("npm run secret-task --password"),
                    "{redacted}"
                );
                assert!(redacted.contains("[REDACTED]"), "{redacted}");
            } else {
                assert_eq!(redacted, line);
            }
        }
    }

    #[test]
    fn redacts_unprefixed_keys_named_pwd_or_auth() {
        for line in [
            "PWD=hunter2hunter2",
            "db_pwd: hunter2hunter2",
            "postgres://admin:hunter2hunter2@localhost/app",
            "AUTH=hunter2hunter2",
            "client-credentials = hunter2hunter2",
        ] {
            let redacted = redact(line, false);
            assert!(!redacted.contains("hunter2hunter2"), "{line} -> {redacted}");
        }
    }

    #[test]
    fn leaves_non_credential_keys_and_comparisons_alone() {
        for line in [
            "max_token_length = 8192",
            "currency = USD volume",
            "if (passwd == root_shell) {",
            "tokenizer: keep this sentence",
            "password_policy.md describes rotation",
        ] {
            assert_eq!(redact(line, false), line);
        }
    }

    #[test]
    fn strict_mode_masks_base64_looking_values() {
        let line = "export CONTEXTOR_PROBE=Zm9vYmFyQmF6UXV4MTIzNDU2Nzg5MA";
        assert_eq!(redact(line, false), line);
        let strict = redact(line, true);
        assert!(!strict.contains("Zm9vYmFy"), "{strict}");
        assert_eq!(
            redact("plain_filename_name_here and index2 values", true),
            "plain_filename_name_here and index2 values"
        );
    }

    #[test]
    fn masks_credential_segments_in_paths() {
        assert_eq!(safe_repo_path("src/main.rs", false), "src/main.rs");
        assert_eq!(
            safe_repo_path("config/aws_secret_access_key.env", false),
            "config/[REDACTED]"
        );
        assert_eq!(safe_repo_path(".env", false), ".env");
        assert_eq!(
            safe_repo_path("dumps/xK9_mQ2pZ7vB4nR8sT1u.json", true),
            "dumps/[REDACTED]"
        );
        assert_eq!(safe_repo_path("src/lib.rs", true), "src/lib.rs");
        assert_eq!(
            safe_repo_path("fixtures/a1b2c3d4e5f60718.snap", true),
            "fixtures/a1b2c3d4e5f60718.snap"
        );
    }
}
