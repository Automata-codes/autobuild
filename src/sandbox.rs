//! Sandbox primitives: every tool path resolves inside the workspace,
//! binary detection keeps grep/read honest, and errors say why.

use std::path::{Component, Path, PathBuf};

#[derive(Debug)]
pub enum ToolError {
    OutsideWorkspace(PathBuf),
    NotFound(PathBuf),
    Denied(String),
    PatternNotFound(String),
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

    #[test]
    fn binary_heuristic() {
        assert!(looks_binary(b"a\0b"));
        assert!(!looks_binary(b"plain text"));
    }
}
