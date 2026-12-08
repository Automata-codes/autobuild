//! Sandbox primitives: every tool path resolves inside the workspace,
//! binary detection keeps grep/read honest, and errors say why.

use std::path::{Component, Path, PathBuf};

#[derive(Debug)]
pub enum ToolError {
    OutsideWorkspace(PathBuf),
    NotFound(PathBuf),
    Denied(String),
    PatternNotFound(String),
    MultipleMatches(usize, String),
    Io(std::io::Error),
}

impl std::fmt::Display for ToolError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            ToolError::OutsideWorkspace(p) => {
                write!(f, "refusing path outside workspace: {}", p.display())
            }
            ToolError::NotFound(p) => write!(f, "not found: {}", p.display()),
            ToolError::Denied(m) => write!(f, "denied: {m}"),
            ToolError::PatternNotFound(p) => write!(f, "pattern not found: {p}"),
            ToolError::MultipleMatches(n, p) => write!(
                f,
                "multiple occurrences ({n}) of pattern: {p}; refine to a unique anchor or pass replace_all=true"
            ),
            ToolError::Io(e) => write!(f, "io error: {e}"),
        }
    }
}
impl std::error::Error for ToolError {}

/// Resolve `rel` inside `workspace`, rejecting absolute escapes and `..`.
pub fn resolve_inside(workspace: &Path, rel: &str) -> Result<PathBuf, ToolError> {
    let candidate = Path::new(rel);
    if candidate.is_absolute() {
        return Err(ToolError::OutsideWorkspace(candidate.to_path_buf()));
    }
    let mut out = workspace.to_path_buf();
    for comp in candidate.components() {
        match comp {
            Component::Normal(part) => out.push(part),
            Component::CurDir => {}
            Component::ParentDir | Component::RootDir | Component::Prefix(_) => {
                return Err(ToolError::OutsideWorkspace(candidate.to_path_buf()))
            }
        }
    }
    // Symlink-escape guard (CWE-22 canonicalization): lexical
    // containment is not enough — resolve the existing ancestor of
    // the target and require it under the canonical workspace, so
    // a symlink inside the jail cannot read/write outside it.
    // Nonexistent workspaces fall back to the lexical result.
    if let Ok(ws_canon) = std::fs::canonicalize(workspace) {
        let mut anc = out.clone();
        loop {
            match std::fs::canonicalize(&anc) {
                Ok(canon) => {
                    if !canon.starts_with(&ws_canon) {
                        return Err(ToolError::OutsideWorkspace(candidate.to_path_buf()));
                    }
                    break;
                }
                Err(_) => {
                    if !anc.pop() {
                        break;
                    }
                }
            }
        }
    }
    Ok(out)
}

/// Heuristic: a NUL byte in the first 8 KiB marks binary content.
pub fn looks_binary(bytes: &[u8]) -> bool {
    bytes.iter().take(8192).any(|&b| b == 0)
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

    #[cfg(unix)]
    #[test]
    fn rejects_symlink_escape() {
        // CWE-22: lexical containment is not enough — a symlink
        // inside the workspace pointing outside must not let tools
        // read or write through it, directly or via a new file in a
        // symlinked directory.
        let base = std::env::temp_dir().join(format!("ab-symlink-{}", std::process::id()));
        let ws = base.join("ws");
        let outside = base.join("outside");
        std::fs::create_dir_all(&ws).unwrap();
        std::fs::create_dir_all(&outside).unwrap();
        std::fs::write(outside.join("secret.txt"), "SECRET\n").unwrap();
        std::os::unix::fs::symlink(outside.join("secret.txt"), ws.join("link.txt")).unwrap();
        std::os::unix::fs::symlink(&outside, ws.join("linkdir")).unwrap();
        assert!(resolve_inside(&ws, "link.txt").is_err(), "symlink file escape allowed");
        assert!(
            resolve_inside(&ws, "linkdir/secret.txt").is_err(),
            "symlink dir escape allowed"
        );
        assert!(
            resolve_inside(&ws, "linkdir/new.txt").is_err(),
            "new file through symlink dir allowed"
        );
        // Ordinary inside paths (existing or not yet created) stay allowed.
        assert!(resolve_inside(&ws, "real.txt").is_ok());
        assert!(resolve_inside(&ws, "src/main.rs").is_ok());
        let _ = std::fs::remove_dir_all(&base);
    }

    #[test]
    fn binary_heuristic() {
        assert!(looks_binary(b"a\0b"));
        assert!(!looks_binary(b"plain text"));
    }
}
