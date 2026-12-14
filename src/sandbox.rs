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

    #[cfg(unix)]
    #[test]
    fn resolve_inside_differential_fuzz() {
        // Path-jail differential net (cycle 651): generated
        // path strings over a generated tree (symlinks to
        // outside, relative escapes, inside aliases, a
        // symlink chain that leaves and re-enters, dangling
        // links, a self-loop) are classified by an
        // independent model of the documented semantics:
        // absolute paths and any ParentDir component refuse;
        // otherwise the longest existing ancestor of the
        // lexical candidate must canonicalize inside the
        // canonical workspace. Ok results must also equal
        // the exact lexical join of the normal segments.
        let base = std::env::temp_dir().join(format!("ab-jailfuzz-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&base);
        let ws = base.join("ws");
        let outside = base.join("outside");
        std::fs::create_dir_all(ws.join("a/b")).unwrap();
        std::fs::create_dir_all(&outside).unwrap();
        std::fs::write(ws.join("a/file.txt"), "x").unwrap();
        std::fs::write(ws.join("a/b/deep.txt"), "x").unwrap();
        std::fs::write(outside.join("secret.txt"), "SECRET").unwrap();
        let link = |target: &Path, at: PathBuf| std::os::unix::fs::symlink(target, at).unwrap();
        link(&outside, ws.join("link_out"));
        link(&outside.join("secret.txt"), ws.join("link_out_file"));
        link(Path::new("../../outside"), ws.join("a/link_rel_out"));
        link(Path::new("a"), ws.join("link_in"));
        link(Path::new("file.txt"), ws.join("a/link_in_file"));
        link(&ws.join("a/b"), ws.join("a/link_abs_in"));
        link(Path::new("nowhere-missing"), ws.join("dangling"));
        link(Path::new("loop"), ws.join("loop"));
        // Leaves the jail and re-enters it: final canonical
        // containment decides (pinned semantics).
        link(&ws.join("a"), outside.join("link_back"));
        let ws_canon = std::fs::canonicalize(&ws).unwrap();
        fn model(ws: &Path, ws_canon: &Path, rel: &str) -> Option<PathBuf> {
            if rel.starts_with('/') {
                return None;
            }
            let mut segs: Vec<String> = Vec::new();
            for seg in rel.split('/') {
                if seg.is_empty() || seg == "." {
                    continue;
                }
                if seg == ".." {
                    return None;
                }
                segs.push(seg.to_string());
            }
            let mut candidate = ws.to_path_buf();
            for s in &segs {
                candidate.push(s);
            }
            for len in (0..=segs.len()).rev() {
                let mut prefix = ws.to_path_buf();
                for s in &segs[..len] {
                    prefix.push(s);
                }
                if let Ok(canon) = std::fs::canonicalize(&prefix) {
                    return if canon.starts_with(ws_canon) {
                        Some(candidate)
                    } else {
                        None
                    };
                }
            }
            Some(candidate)
        }
        let mut state: u64 = 0x6a61_696c_6675_7a7a;
        let mut next = move || {
            state ^= state >> 12;
            state ^= state << 25;
            state ^= state >> 27;
            state.wrapping_mul(0x2545_F491_4F6C_DD1D)
        };
        let pool = [
            "a", "b", "file.txt", "deep.txt", "secret.txt", "link_out",
            "link_out_file", "link_rel_out", "link_in", "link_in_file",
            "link_abs_in", "link_back", "dangling", "loop", "..", ".", "",
            "new.txt",
        ];
        let mut ok_cases = 0usize;
        let mut err_cases = 0usize;
        for _ in 0..2000 {
            let nseg = 1 + (next() % 4) as usize;
            let mut rel = String::new();
            for _ in 0..nseg {
                if !rel.is_empty() {
                    rel.push('/');
                }
                rel.push_str(pool[(next() as usize) % pool.len()]);
            }
            let roll = next() % 20;
            if roll == 0 {
                rel = format!("/{rel}");
            } else if roll == 1 {
                rel = format!("{}/{rel}", ws.display());
            }
            let want = model(&ws, &ws_canon, &rel);
            let got = resolve_inside(&ws, &rel);
            match (want, got) {
                (Some(w), Ok(g)) => {
                    ok_cases += 1;
                    assert_eq!(g, w, "path mismatch rel={rel:?}");
                    assert!(g.starts_with(&ws), "escape rel={rel:?} -> {g:?}");
                }
                (None, Err(_)) => err_cases += 1,
                (w, g) => panic!("classification rel={rel:?} want_ok={} got={g:?}", w.is_some()),
            }
        }
        assert!(ok_cases > 200, "barely ok: {ok_cases}");
        assert!(err_cases > 200, "barely err: {err_cases}");
        // Nonexistent workspace: lexical fallback (documented):
        // relative normal paths resolve, escapes still refuse.
        let ghost = base.join("no-such-ws");
        assert_eq!(
            resolve_inside(&ghost, "a/b.txt").unwrap(),
            ghost.join("a/b.txt")
        );
        assert!(resolve_inside(&ghost, "../x").is_err());
        assert!(resolve_inside(&ghost, "/abs").is_err());
        let _ = std::fs::remove_dir_all(&base);
    }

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

    #[test]
    fn looks_binary_boundary_differential_fuzz() {
        // looks_binary boundary net (cycle 706): the read/
        // grep refusal gate is exactly "a NUL byte within
        // the first 8192 bytes" - an off-by-one at the seam
        // flips refusals for files straddling the window.
        // Generated slices (lengths swept around 8192, NUL
        // planted at every boundary offset, NUL-free and
        // NUL-dense randomized bytes) are checked against
        // the window oracle.
        fn oracle(bytes: &[u8]) -> bool {
            bytes.iter().take(8192).any(|&b| b == 0)
        }
        // Boundary sweep: NUL at each offset near the seam.
        for len in [0usize, 1, 8190, 8191, 8192, 8193, 8194, 9000, 16384] {
            assert_eq!(looks_binary(&vec![b'a'; len]), oracle(&vec![b'a'; len]), "clean len={len}");
            if len > 0 {
                for pos in [0usize, 1, len / 2, len - 1] {
                    if pos >= len {
                        continue;
                    }
                    let mut v = vec![b'a'; len];
                    v[pos] = 0;
                    assert_eq!(looks_binary(&v), oracle(&v), "len={len} pos={pos}");
                }
            }
        }
        for pos in [8190usize, 8191, 8192, 8193, 9000] {
            let mut v = vec![b'a'; 10000];
            v[pos] = 0;
            assert_eq!(looks_binary(&v), oracle(&v), "seam pos={pos}");
        }
        assert!(looks_binary(&[0u8]));
        assert!(!looks_binary(&[]));
        // Randomized byte soup at varied lengths.
        let mut state: u64 = 0x6269_6e61_7279_6865;
        let mut next = move || {
            state ^= state >> 12;
            state ^= state << 25;
            state ^= state >> 27;
            state.wrapping_mul(0x2545_F491_4F6C_DD1D)
        };
        let mut compared = 0usize;
        for _ in 0..600 {
            let len = match next() % 4 {
                0 => (next() % 100) as usize,
                1 => 8180 + (next() % 30) as usize,
                2 => (next() % 20000) as usize,
                _ => (next() % 8192) as usize,
            };
            let mut v: Vec<u8> = (0..len).map(|_| (next() % 256) as u8).collect();
            // Bias half the cases to be NUL-free / NUL-late.
            match next() % 3 {
                0 => v.iter_mut().for_each(|b| if *b == 0 { *b = b'x' }),
                1 => {
                    if len > 8192 {
                        v[8192..].iter_mut().for_each(|b| if *b == 0 { *b = b'x' });
                    }
                }
                _ => {}
            }
            assert_eq!(looks_binary(&v), oracle(&v), "len={len}");
            compared += 1;
        }
        assert!(compared >= 600);
    }
}
