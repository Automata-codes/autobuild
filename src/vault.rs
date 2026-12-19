//! Secret hygiene: detect and redact credentials before they reach
//! provider payloads, traces, or tool output, and keep ambient
//! credentials out of child shell processes.
//!
//! Detection is deliberately pattern-based and side-effect free:
//! findings carry byte ranges and a coarse kind, never a copy of the
//! secret. Redaction is idempotent so a redacted trace can be
//! re-redacted safely.

use std::ffi::OsStr;
use std::process::Command;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SecretFinding {
    pub kind: &'static str,
    pub start: usize,
    pub end: usize,
}

/// Environment variables that are deliberately inherited by default.
/// This is the safe core used by strict shell profiles; the legacy
/// shell path also scrubs sensitive names and values while preserving
/// custom non-secret variables for local toolchains/tests.
pub const SAFE_ENV_VARS: &[&str] = &[
    "PATH",
    "HOME",
    "USER",
    "LOGNAME",
    "SHELL",
    "LANG",
    "LC_ALL",
    "LC_CTYPE",
    "LC_MESSAGES",
    "LC_NUMERIC",
    "LC_TIME",
    "LC_COLLATE",
    "LC_MONETARY",
    "TERM",
    "COLORTERM",
    "NO_COLOR",
    "TMPDIR",
    "TMP",
    "TEMP",
    "PWD",
    "RUSTUP_HOME",
    "RUSTUP_TOOLCHAIN",
    "CARGO_HOME",
    "CARGO_TARGET_DIR",
    "RUST_BACKTRACE",
    "RUST_LOG",
    "SSL_CERT_FILE",
    "SSL_CERT_DIR",
    "XDG_RUNTIME_DIR",
];

pub fn is_sensitive_env_name(name: &str) -> bool {
    let upper = name.trim().to_ascii_uppercase();
    if upper.is_empty() {
        return false;
    }
    if upper == "AUTOBUILD_API_KEY" {
        return true;
    }
    let segments: Vec<&str> = upper.split('_').filter(|s| !s.is_empty()).collect();
    if segments.iter().any(|s| {
        matches!(
            *s,
            "SECRET"
                | "SECRETS"
                | "TOKEN"
                | "TOKENS"
                | "PASSWORD"
                | "PASSWD"
                | "CREDENTIAL"
                | "CREDENTIALS"
                | "APIKEY"
                | "PASS"
        )
    }) {
        return true;
    }
    if upper.ends_with("_KEY")
        || upper.ends_with("_KEYS")
        || upper == "DATABASE_URL"
        || upper == "REDIS_URL"
        || upper.ends_with("_DATABASE_URL")
    {
        return true;
    }
    false
}

fn is_token_char(b: u8, dash: bool) -> bool {
    b.is_ascii_alphanumeric() || b == b'_' || (dash && b == b'-')
}

/// Scan one token prefix followed by a minimum run of token characters.
fn scan_prefixed(
    bytes: &[u8],
    prefix: &[u8],
    min_tail: usize,
    dash: bool,
    kind: &'static str,
    out: &mut Vec<SecretFinding>,
) {
    let mut i = 0usize;
    while i + prefix.len() <= bytes.len() {
        if &bytes[i..i + prefix.len()] == prefix {
            let mut end = i + prefix.len();
            while end < bytes.len() && is_token_char(bytes[end], dash) {
                end += 1;
            }
            if end - (i + prefix.len()) >= min_tail {
                out.push(SecretFinding {
                    kind,
                    start: i,
                    end,
                });
                i = end;
                continue;
            }
        }
        i += 1;
    }
}

fn scan_pem(bytes: &[u8], out: &mut Vec<SecretFinding>) {
    let mut i = 0usize;
    while i + 10 <= bytes.len() {
        if bytes[i..].starts_with(b"-----BEGIN ") {
            if let Some(rel_nl) = bytes[i..].iter().position(|&b| b == b'\n') {
                let header_end = i + rel_nl;
                let header = String::from_utf8_lossy(&bytes[i..header_end]);
                if header.contains("PRIVATE KEY") {
                    let after_header = header_end + 1;
                    let end = if let Some(pos) = bytes[after_header..]
                        .windows(9)
                        .position(|w| w == b"-----END ")
                    {
                        let tail_start = after_header + pos;
                        bytes[tail_start..]
                            .iter()
                            .position(|&b| b == b'\n')
                            .map(|n| tail_start + n)
                            .unwrap_or(bytes.len())
                    } else {
                        bytes.len()
                    };
                    out.push(SecretFinding {
                        kind: "pem-private-key",
                        start: i,
                        end,
                    });
                    i = end;
                    continue;
                }
            }
        }
        i += 1;
    }
}

fn is_assign_boundary(b: u8) -> bool {
    !(b.is_ascii_alphanumeric() || b == b'_' || b == b'-')
}

fn scan_env_lines(bytes: &[u8], out: &mut Vec<SecretFinding>) {
    let mut i = 0usize;
    while i < bytes.len() {
        if !(bytes[i].is_ascii_alphabetic() || bytes[i] == b'_') {
            i += 1;
            continue;
        }
        if i > 0 && !is_assign_boundary(bytes[i - 1]) {
            i += 1;
            continue;
        }
        let name_start = i;
        let mut p = i + 1;
        while p < bytes.len()
            && (bytes[p].is_ascii_alphanumeric() || bytes[p] == b'_' || bytes[p] == b'-')
        {
            p += 1;
        }
        let name = String::from_utf8_lossy(&bytes[name_start..p]);
        if p < bytes.len()
            && matches!(bytes[p], b'=' | b':')
            && is_sensitive_env_name(&name)
        {
            p += 1;
            while p < bytes.len() && matches!(bytes[p], b' ' | b'\t') {
                p += 1;
            }
            let quote = if p < bytes.len() && matches!(bytes[p], b'"' | b'\'') {
                let q = bytes[p];
                p += 1;
                Some(q)
            } else {
                None
            };
            let val_start = p;
            while p < bytes.len() {
                let b = bytes[p];
                if let Some(q) = quote {
                    if b == q || b == b'\n' {
                        break;
                    }
                } else if matches!(
                    b,
                    b' ' | b'\t' | b'\r' | b'\n' | b'#' | b';' | b',' | b'"' | b'\''
                ) {
                    break;
                }
                p += 1;
            }
            let value = &bytes[val_start..p];
            if value.len() >= 4 && !value.starts_with(b"[REDACTED") {
                out.push(SecretFinding {
                    kind: "env-secret",
                    start: val_start,
                    end: p,
                });
            }
            i = p.max(name_start + 1);
        } else {
            i = p.max(i + 1);
        }
    }
}

fn scan_url_credentials(bytes: &[u8], out: &mut Vec<SecretFinding>) {
    let mut i = 0usize;
    while i + 3 <= bytes.len() {
        if &bytes[i..i + 3] == b"://" {
            let authority_start = i + 3;
            if let Some(rel_at) = bytes[authority_start..].iter().take(512).position(|&b| {
                b == b'@' || b == b'/' || b == b' ' || b == b'\n' || b == b'\r'
            }) {
                if bytes[authority_start + rel_at] == b'@' {
                    let authority = &bytes[authority_start..authority_start + rel_at];
                    if let Some(colon) = authority.iter().position(|&b| b == b':') {
                        if colon + 1 < authority.len()
                            && !authority[colon + 1..].starts_with(b"[REDACTED")
                        {
                            let start = authority_start + colon + 1;
                            let end = authority_start + rel_at;
                            if end - start >= 3 {
                                out.push(SecretFinding {
                                    kind: "url-credential",
                                    start,
                                    end,
                                });
                            }
                        }
                    }
                }
            }
            i = authority_start;
        } else {
            i += 1;
        }
    }
}

fn scan_bearer(bytes: &[u8], out: &mut Vec<SecretFinding>) {
    for prefix in [&b"Bearer "[..], &b"bearer "[..]] {
        let mut i = 0usize;
        while i + prefix.len() + 12 <= bytes.len() {
            if &bytes[i..i + prefix.len()] == prefix {
                let start = i + prefix.len();
                let mut end = start;
                while end < bytes.len()
                    && !matches!(
                        bytes[end],
                        b' ' | b'\t' | b'\r' | b'\n' | b'"' | b'\'' | b',' | b')' | b']'
                    )
                {
                    end += 1;
                }
                if end - start >= 16 && !bytes[start..].starts_with(b"[REDACTED") {
                    out.push(SecretFinding {
                        kind: "bearer-token",
                        start,
                        end,
                    });
                }
                i = end;
            } else {
                i += 1;
            }
        }
    }
}

/// Find secret spans (sorted, non-overlapping) without returning the
/// secret bytes themselves.
pub fn scan_secrets(text: &str) -> Vec<SecretFinding> {
    let bytes = text.as_bytes();
    let mut found = Vec::new();
    scan_pem(bytes, &mut found);
    scan_prefixed(bytes, b"AKIA", 16, false, "aws-access-key", &mut found);
    scan_prefixed(bytes, b"ASIA", 16, false, "aws-access-key", &mut found);
    scan_prefixed(bytes, b"ghp_", 20, false, "github-token", &mut found);
    scan_prefixed(bytes, b"gho_", 20, false, "github-token", &mut found);
    scan_prefixed(bytes, b"ghu_", 20, false, "github-token", &mut found);
    scan_prefixed(bytes, b"ghs_", 20, false, "github-token", &mut found);
    scan_prefixed(bytes, b"ghr_", 20, false, "github-token", &mut found);
    scan_prefixed(bytes, b"github_pat_", 20, false, "github-token", &mut found);
    scan_prefixed(bytes, b"sk-", 20, true, "api-key", &mut found);
    scan_prefixed(bytes, b"xoxb-", 10, true, "slack-token", &mut found);
    scan_prefixed(bytes, b"xoxp-", 10, true, "slack-token", &mut found);
    scan_prefixed(bytes, b"xoxa-", 10, true, "slack-token", &mut found);
    scan_prefixed(bytes, b"xoxr-", 10, true, "slack-token", &mut found);
    scan_prefixed(bytes, b"AIza", 30, true, "google-api-key", &mut found);
    scan_env_lines(bytes, &mut found);
    scan_url_credentials(bytes, &mut found);
    scan_bearer(bytes, &mut found);
    found.retain(|f| {
        f.start < f.end
            && f.end <= text.len()
            && text.is_char_boundary(f.start)
            && text.is_char_boundary(f.end)
    });
    found.sort_by(|a, b| a.start.cmp(&b.start).then_with(|| b.end.cmp(&a.end)));
    let mut merged: Vec<SecretFinding> = Vec::new();
    for f in found {
        if let Some(last) = merged.last_mut() {
            if f.start < last.end {
                if f.end > last.end {
                    last.end = f.end;
                    last.kind = "secret";
                }
                continue;
            }
        }
        merged.push(f);
    }
    merged
}

pub fn contains_secret(text: &str) -> bool {
    !scan_secrets(text).is_empty()
}

/// Replace every secret span with `[REDACTED:<kind>]`. Idempotent:
/// redacted output scans clean, so repeated calls are byte-stable.
pub fn redact(text: &str) -> String {
    let findings = scan_secrets(text);
    if findings.is_empty() {
        return text.to_string();
    }
    let mut out = String::with_capacity(text.len());
    let mut cursor = 0usize;
    for f in findings {
        out.push_str(&text[cursor..f.start]);
        out.push_str("[REDACTED:");
        out.push_str(f.kind);
        out.push(']');
        cursor = f.end;
    }
    out.push_str(&text[cursor..]);
    out
}

/// Names allowed to pass through a strict environment whitelist.
pub fn safe_env_passthrough(extra: &[String]) -> Vec<(String, String)> {
    let mut out = Vec::new();
    for (key, value) in std::env::vars() {
        let allowed = SAFE_ENV_VARS.contains(&key.as_str())
            || key.starts_with("LC_")
            || extra.iter().any(|k| k == &key);
        if allowed
            && !is_sensitive_env_name(&key)
            && !contains_secret(&value)
            && !value.is_empty()
        {
            out.push((key, value));
        }
    }
    out
}

/// Remove ambient credentials from a child command while preserving
/// ordinary custom variables for local toolchains/tests. This is a
/// compatibility-safe scrub; strict callers can use `apply_whitelist`.
pub fn scrub_command_env(cmd: &mut Command) {
    for (key, value) in std::env::vars_os() {
        let name = key.to_string_lossy();
        if is_sensitive_env_name(&name) || contains_secret(&value.to_string_lossy()) {
            cmd.env_remove(&key);
        }
    }
    for key in ["AUTOBUILD_API_KEY", "AUTOBUILD_PROVIDER", "AUTOBUILD_ENDPOINT"] {
        cmd.env_remove(OsStr::new(key));
    }
    // Also scrub any non-UTF-8 credential-like names via lossy check,
    // already covered by the vars_os loop above.
}

/// Strict whitelist environment: clears the environment, then adds
/// only safe variables plus explicitly allowed extra names. Secret
/// names and values are always refused.
pub fn apply_whitelist_env(cmd: &mut Command, extra: &[String]) {
    cmd.env_clear();
    for (key, value) in safe_env_passthrough(extra) {
        cmd.env(key, value);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn scanner_corpus_redacts_keys_tokens_and_env_values() {
        let corpus = [
            ("aws", "aws key AKIAABCDEFGHIJKLMNOP done"),
            ("openai", "export OPENAI_API_KEY=sk-1234567890abcdefghijklmnop"),
            ("github", "token ghp_abcdefghijklmnopqrstuvwxyz123456"),
            ("slack", "xoxb-1234567890-abcdefghijk"),
            ("google", "AIzaSyA1234567890abcdefghijklmnopqrstuv"),
            ("env", "DB_PASSWORD=hunter2secret\nNEXT=ok"),
            ("quoted-env", "AUTOBUILD_API_KEY=\"super-secret-value\""),
            ("pem", "-----BEGIN RSA PRIVATE KEY-----\nabcdef\n-----END RSA PRIVATE KEY-----"),
            ("bearer", "Authorization: Bearer abcdefghijklmnop123456"),
            ("url", "https://user:hunter2@example.test/path"),
        ];
        for (name, text) in corpus {
            let findings = scan_secrets(text);
            assert!(!findings.is_empty(), "{name} not detected");
            let redacted = redact(text);
            assert!(redacted.contains("[REDACTED:"), "{name} not redacted: {redacted}");
            assert!(!contains_secret(&redacted), "{name} still scans secret: {redacted}");
            assert_eq!(redact(&redacted), redacted, "{name} redaction not idempotent");
            for needle in ["hunter2", "super-secret-value", "sk-1234567890", "AKIAABCDEFGHIJKLMNOP", "ghp_abcdefghijklmnop"] {
                assert!(!redacted.contains(needle), "{name} leaked {needle}: {redacted}");
            }
        }
    }

    #[test]
    fn ordinary_code_is_not_redacted() {
        let text = "let api_key = read_from_env();\n// password validation helper\npub fn auth_token() {}\nhttps://example.test/path\n";
        assert_eq!(scan_secrets(text), Vec::<SecretFinding>::new());
        assert_eq!(redact(text), text);
        assert!(!is_sensitive_env_name("GIT_AUTHOR_NAME"));
        assert!(!is_sensitive_env_name("PATH"));
        assert!(is_sensitive_env_name("GITHUB_TOKEN"));
        assert!(is_sensitive_env_name("AWS_SECRET_ACCESS_KEY"));
        assert!(is_sensitive_env_name("AUTOBUILD_API_KEY"));
        assert!(is_sensitive_env_name("DATABASE_URL"));
    }

    #[test]
    fn overlaps_merge_and_unicode_boundaries_stay_valid() {
        let text = "prefix \u{1f600} AKIAABCDEFGHIJKLMNOP and sk-abcdefghijklmnopqrstuvwx";
        let findings = scan_secrets(text);
        assert_eq!(findings.len(), 2);
        let redacted = redact(text);
        assert!(redacted.starts_with("prefix \u{1f600} "));
        assert!(redacted.contains("[REDACTED:aws-access-key]"));
        assert!(redacted.contains("[REDACTED:api-key]"));
        // An embedded env assignment overlapping a token must still be
        // byte-valid and idempotent.
        let mixed = "TOKEN=sk-abcdefghijklmnopqrstuvwx";
        let once = redact(mixed);
        assert!(once.starts_with("TOKEN="), "{once}");
        assert_eq!(redact(&once), once);
    }
}
