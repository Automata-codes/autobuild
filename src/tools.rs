//! Workspace tools the agent may call. Every path is resolved inside the
//! workspace and every mutating/shell action requires an explicit opt-in.
//! That approval seam is the product: pros get power, never surprises.

use std::path::{Component, Path, PathBuf};
use std::process::Command;

#[derive(Debug)]
pub enum ToolError {
    OutsideWorkspace(PathBuf),
    NotFound(PathBuf),
    Denied(String),
    Io(std::io::Error),
}

impl std::fmt::Display for ToolError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            ToolError::OutsideWorkspace(p) => write!(f, "refusing path outside workspace: {}", p.display()),
            ToolError::NotFound(p) => write!(f, "not found: {}", p.display()),
            ToolError::Denied(m) => write!(f, "denied: {m}"),
            ToolError::Io(e) => write!(f, "io error: {e}"),
        }
    }
}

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

pub fn list_files(workspace: &Path, max: usize) -> Result<Vec<String>, ToolError> {
    let mut out = Vec::new();
    let mut stack = vec![workspace.to_path_buf()];
    while let Some(dir) = stack.pop() {
        let entries = std::fs::read_dir(&dir).map_err(ToolError::Io)?;
        let mut names: Vec<PathBuf> = entries
            .flatten()
            .map(|e| e.path())
            .collect::<Vec<_>>();
        names.sort();
        for p in names {
            let name = p.file_name().unwrap_or_default().to_string_lossy().to_string();
            if name == "target" || name == ".git" {
                continue;
            }
            if p.is_dir() {
                out.push(format!("{}/", p.display()));
                stack.push(p);
            } else {
                out.push(p.display().to_string());
            }
            if out.len() >= max {
                return Ok(out);
            }
        }
    }
    out.sort();
    Ok(out)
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

/// Shell stays off unless the user set allow_shell. Even then it runs in
/// the workspace with inherited stdio captured for the transcript.
pub fn run_shell(
    workspace: &Path,
    command: &str,
    allow_shell: bool,
) -> Result<String, ToolError> {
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
    let mut s = String::from_utf8_lossy(&output.stdout).to_string();
    let err = String::from_utf8_lossy(&output.stderr).to_string();
    if !err.is_empty() {
        s.push_str(&err);
    }
    Ok(s)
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
}
