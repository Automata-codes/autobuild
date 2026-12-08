//! Workspace tools the agent may call. Every path resolves inside the
//! workspace (see `sandbox`), every mutation needs explicit approval,
//! and reads are bounded. That approval seam is the product: pros get
//! power, never surprises.

use crate::sandbox::{looks_binary, resolve_inside, ToolError};
use std::path::{Path, PathBuf};
use std::process::Command;

pub fn list_files(workspace: &Path, max: usize) -> Result<Vec<String>, ToolError> {
    let mut out = Vec::new();
    for p in walk_files(workspace, max) {
        let shown = if p.is_dir() {
            format!("{}/", p.display())
        } else {
            p.display().to_string()
        };
        out.push(shown);
    }
    out.sort();
    Ok(out)
}

/// Sorted walk of workspace entries (files + dirs), skipping build/VCS noise.
pub fn walk_files(workspace: &Path, max: usize) -> Vec<PathBuf> {
    let mut out = Vec::new();
    let mut stack = vec![workspace.to_path_buf()];
    while let Some(dir) = stack.pop() {
        let Ok(entries) = std::fs::read_dir(&dir) else {
            continue;
        };
        let mut paths: Vec<PathBuf> = entries.flatten().map(|e| e.path()).collect();
        paths.sort();
        for p in paths {
            let name = p
                .file_name()
                .unwrap_or_default()
                .to_string_lossy()
                .to_string();
            if matches!(name.as_str(), "target" | ".git" | "__pycache__" | ".autobuild") {
                continue;
            }
            let is_dir = p.is_dir();
            out.push(p.clone());
            if is_dir {
                stack.push(p);
            }
            if out.len() >= max {
                return out;
            }
        }
    }
    out.sort();
    out
}

/// Read at most `max_bytes`, lossy UTF-8, for agent context.
pub fn read_file(workspace: &Path, rel: &str, max_bytes: usize) -> Result<String, ToolError> {
    let path = resolve_inside(workspace, rel)?;
    if !path.exists() {
        return Err(ToolError::NotFound(path));
    }
    let bytes = std::fs::read(&path).map_err(ToolError::Io)?;
    let slice = &bytes[..bytes.len().min(max_bytes)];
    Ok(String::from_utf8_lossy(slice).to_string())
}

/// Paged read for large files: `max_bytes` starting at byte `offset`.
pub fn read_range(
    workspace: &Path,
    rel: &str,
    offset: usize,
    max_bytes: usize,
) -> Result<String, ToolError> {
    let path = resolve_inside(workspace, rel)?;
    if !path.exists() {
        return Err(ToolError::NotFound(path));
    }
    let bytes = std::fs::read(&path).map_err(ToolError::Io)?;
    if offset >= bytes.len() {
        return Ok(String::new());
    }
    let end = (offset + max_bytes).min(bytes.len());
    Ok(String::from_utf8_lossy(&bytes[offset..end]).to_string())
}

/// Write is only for callers that recorded explicit user approval.
pub fn write_file(
    workspace: &Path,
    rel: &str,
    content: &str,
    approved: bool,
) -> Result<PathBuf, ToolError> {
    if !approved {
        return Err(ToolError::Denied(
            "write requires approval (--yes or interactive confirm)".into(),
        ));
    }
    let path = resolve_inside(workspace, rel)?;
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent).map_err(ToolError::Io)?;
    }
    std::fs::write(&path, content).map_err(ToolError::Io)?;
    Ok(path)
}

/// Exact-string edit: replace every occurrence of `find` with `repl`.
/// Fails loudly when the pattern is absent — silent no-ops are how
/// agents gaslight users about work they didn't do.
/// Actionable pattern-not-found message: the pattern (bounded) plus
/// the file lines most similar by token overlap, so the model can
/// correct the find string in the same turn instead of spending a
/// re-read discovering whitespace/quote differences.
fn pattern_not_found_message(text: &str, find: &str) -> String {
    let pat: String = find.chars().take(200).collect();
    let mut msg = format!(
        "{pat} (no exact match; copy exact text from the similar lines below or a fresh read_file, including whitespace)"
    );
    let mut tokens: Vec<String> = Vec::new();
    for tok in find.split(|c: char| !(c.is_alphanumeric() || c == '_')) {
        let t = tok.to_lowercase();
        if t.chars().count() >= 3 && !tokens.contains(&t) {
            tokens.push(t);
        }
    }
    let mut scored: Vec<(usize, usize, String)> = Vec::new();
    for (i, line) in text.lines().enumerate() {
        let low = line.to_lowercase();
        let score = tokens.iter().filter(|t| low.contains(t.as_str())).count();
        if score > 0 {
            let trimmed: String = line.trim().chars().take(160).collect();
            scored.push((score, i + 1, trimmed));
        }
    }
    scored.sort_by(|a, b| b.0.cmp(&a.0).then(a.1.cmp(&b.1)));
    if !scored.is_empty() {
        msg.push_str("\nSimilar lines:");
        for (_, n, line) in scored.iter().take(3) {
            msg.push_str(&format!("\n- L{n}: {line}"));
        }
    }
    msg
}

pub fn edit_replace(
    workspace: &Path,
    rel: &str,
    find: &str,
    repl: &str,
    approved: bool,
) -> Result<PathBuf, ToolError> {
    if !approved {
        return Err(ToolError::Denied(
            "edit requires approval (--yes or interactive confirm)".into(),
        ));
    }
    if find.is_empty() {
        return Err(ToolError::Denied("edit pattern must not be empty".into()));
    }
    let path = resolve_inside(workspace, rel)?;
    if !path.exists() {
        return Err(ToolError::NotFound(path));
    }
    let text = std::fs::read_to_string(&path).map_err(ToolError::Io)?;
    if !text.contains(find) {
        return Err(ToolError::PatternNotFound(pattern_not_found_message(
            &text, find,
        )));
    }
    let updated = text.replace(find, repl);
    std::fs::write(&path, updated).map_err(ToolError::Io)?;
    Ok(path)
}

/// Workspace text search: `path:line: content`, bounded.
pub fn grep(workspace: &Path, needle: &str, max: usize) -> Result<Vec<String>, ToolError> {
    if needle.is_empty() {
        return Err(ToolError::Denied("grep pattern must not be empty".into()));
    }
    let mut hits = Vec::new();
    for p in walk_files(workspace, 4096) {
        if !p.is_file() {
            continue;
        }
        let Ok(meta) = p.metadata() else { continue };
        if meta.len() > 1_048_576 {
            continue;
        }
        let Ok(bytes) = std::fs::read(&p) else { continue };
        if looks_binary(&bytes) {
            continue;
        }
        let text = String::from_utf8_lossy(&bytes);
        for (idx, line) in text.lines().enumerate() {
            if line.contains(needle) {
                hits.push(format!("{}:{}: {}", p.display(), idx + 1, line.trim()));
                if hits.len() >= max {
                    return Ok(hits);
                }
            }
        }
    }
    Ok(hits)
}

/// Shell stays off unless the user set allow_shell.
pub fn run_shell(
    workspace: &Path,
    command: &str,
    allow_shell: bool,
) -> Result<String, ToolError> {
    run_shell_status(workspace, command, allow_shell).map(|(s, _)| s)
}

/// Like `run_shell`, but also returns the process exit code (`None`
/// if terminated by signal). The verification gate needs the code:
/// model-facing shell output deliberately hides failure status so
/// the model reads the output, but a programmatic gate must not.
pub fn run_shell_status(
    workspace: &Path,
    command: &str,
    allow_shell: bool,
) -> Result<(String, Option<i32>), ToolError> {
    if !allow_shell {
        return Err(ToolError::Denied(
            "shell is disabled — set AUTOBUILD_ALLOW_SHELL=1 or .autobuild/config allow_shell=true".into(),
        ));
    }
    let output = Command::new("sh")
        .arg("-c")
        .arg(command)
        .current_dir(workspace)
        .output()
        .map_err(ToolError::Io)?;
    let code = output.status.code();
    let mut s = String::from_utf8_lossy(&output.stdout).to_string();
    let err = String::from_utf8_lossy(&output.stderr).to_string();
    if !err.is_empty() {
        s.push_str(&err);
    }
    Ok((s, code))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rejects_escapes() {
        let ws = Path::new("/tmp/ws");
        assert!(resolve_inside(ws, "../secret").is_err());
        assert!(resolve_inside(ws, "/etc/passwd").is_err());
        assert_eq!(
            resolve_inside(ws, "src/main.rs").unwrap(),
            PathBuf::from("/tmp/ws/src/main.rs")
        );
    }

    #[test]
    fn write_needs_approval() {
        assert!(write_file(Path::new("/tmp"), "x.txt", "hi", false).is_err());
    }

    #[test]
    fn read_range_pages_large_files() {
        let dir = std::env::temp_dir().join(format!("ab-range-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("big.txt"), "0123456789".repeat(100)).unwrap();
        assert_eq!(read_range(&dir, "big.txt", 10, 10).unwrap(), "0123456789");
        assert_eq!(read_range(&dir, "big.txt", 9999, 10).unwrap(), "");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn edit_and_grep_round_trip() {
        let dir = std::env::temp_dir().join(format!("ab-tools-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("a.txt"), "alpha beta\n").unwrap();
        edit_replace(&dir, "a.txt", "beta", "gamma", true).unwrap();
        let hits = grep(&dir, "gamma", 10).unwrap();
        assert_eq!(hits.len(), 1);
        assert!(hits[0].contains(":1:"));
        assert!(edit_replace(&dir, "a.txt", "nope", "x", true).is_err());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn edit_pattern_not_found_shows_similar_lines() {
        // ACI: a bare "pattern not found" forces a re-read turn to
        // discover the exact text. The error itself should carry the
        // nearest lines so the model can correct the find string now.
        let dir = std::env::temp_dir().join(format!("ab-editerr-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(
            dir.join("a.txt"),
            "def average(xs):\n    return sum(xs) / len(xs)\n",
        )
        .unwrap();
        let err = edit_replace(&dir, "a.txt", "return sum(xs)/len(xs)", "x", true)
            .unwrap_err()
            .to_string();
        assert!(err.contains("pattern not found"), "{err}");
        assert!(
            err.contains("return sum(xs) / len(xs)"),
            "error lacks the similar line:\n{err}"
        );
        assert!(err.contains("read_file"), "error lacks correction hint:\n{err}");
        // Success path unchanged.
        edit_replace(&dir, "a.txt", "return sum(xs) / len(xs)", "return 0", true).unwrap();
        assert!(std::fs::read_to_string(dir.join("a.txt")).unwrap().contains("return 0"));
        let _ = std::fs::remove_dir_all(&dir);
    }
}
