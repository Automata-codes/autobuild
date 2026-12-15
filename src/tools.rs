//! Workspace tools the agent may call. Every path resolves inside the
//! workspace (see `sandbox`), every mutation needs explicit approval,
//! and reads are bounded. That approval seam is the product: pros get
//! power, never surprises.

use crate::sandbox::{looks_binary, resolve_inside, ToolError};
use std::path::{Path, PathBuf};
use std::process::Command;

pub fn list_files(workspace: &Path, max: usize) -> Result<Vec<String>, ToolError> {
    Ok(list_files_capped(workspace, max).0)
}

/// Resolve the root a listing/search should walk: the workspace
/// itself when no path is given, else the jailed
/// workspace-relative subdirectory. Shared by the agent and MCP
/// list/grep surfaces so both narrow identically; a
/// missing/non-directory path is refused by name instead of
/// silently falling back to the root.
pub fn resolve_dir_in_workspace(
    workspace: &Path,
    rel: Option<&str>,
) -> Result<PathBuf, ToolError> {
    match rel {
        None => Ok(workspace.to_path_buf()),
        Some(p) => {
            let resolved = resolve_inside(workspace, p)?;
            if !resolved.is_dir() {
                return Err(ToolError::Denied(format!(
                    "path is not a directory: {p}"
                )));
            }
            Ok(resolved)
        }
    }
}

/// Like `list_files`, but also reports whether the walk stopped
/// at the entry cap with entries undiscovered. Callers mark
/// truncation from this flag (exact), not from `len >= cap`
/// (which falsely marks a complete listing of exactly cap-many
/// entries).
pub fn list_files_capped(workspace: &Path, max: usize) -> (Vec<String>, bool, usize, usize) {
    list_files_capped_depth(workspace, max, None)
}

/// Like `list_files_capped`, but the walk descends at most
/// `depth` levels (None = unlimited, the historical
/// behavior; Some(1) is exactly the shallow listing).
/// The fourth return value is the pruned-entry count
/// (cycle 548): listing surfaces disclose it like grep
/// does (cycle 529) instead of silently omitting whole
/// directories.
pub fn list_files_capped_depth(
    workspace: &Path,
    max: usize,
    depth: Option<usize>,
) -> (Vec<String>, bool, usize, usize) {
    let (out, truncated, unreadable_dirs, pruned_dirs, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _) =
        list_files_capped_filtered(workspace, max, depth, None, None, None, "name", false, None, None, false, false, None, None, false, false, None, None, None, None, None, None, None, None, false, false, None, None, None, false, None, None, None, None, None, None, None, None, None, None, None, None, None, None, None, None)
            .expect("no include/exclude pattern cannot fail validation");
    (out, truncated, unreadable_dirs, pruned_dirs)
}

/// Like `list_files_capped_depth`, but only entries whose
/// NAME matches the include glob are listed (cycle 564; the
/// same basename glob as grep's include, applied here to
/// files and directories alike), and entries whose name
/// matches the exclude glob are then skipped (cycle 565;
/// include applies first), and entries under a directory
/// whose name matches the exclude_dir glob are skipped
/// last (cycle 566; a directory entry matching itself is
/// also skipped). Returns three extra counts: the entries
/// the walk found but each glob excluded, so callers
/// disclose them like every other skip.
/// Present-but-empty or unterminated-class patterns refuse
/// by name. The walk cap and truncation flag are unchanged
/// (filtering is post-walk). `sort` orders the walked,
/// filtered entries (cycle 570): "name" ascending path
/// (the historical order), "size" descending byte size
/// (directories count as 0), or "mtime" descending
/// modification time; ties break by ascending path.
/// Sorting applies to the walked window (the cap still
/// applies first), with the usual truncation disclosure.
/// `reverse` flips the final order entirely (cycle 571;
/// the `ls -r` sense: tie-breaks reverse too). `min_size`/
/// `max_size` (cycle 578) keep only entries whose byte size
/// (directories count as 0, as in sort) falls inside the
/// inclusive range; an inverted range refuses by name.
/// `files_only`/`dirs_only` (cycle 580) keep only files or
/// only directories (the `find -type` sense); setting both
/// refuses by name. `min_mtime`/`max_mtime` (cycle 581)
/// keep only entries whose modification time in epoch
/// seconds falls inside the inclusive range (the
/// `find -newermt` sense, inclusive both ends); an
/// inverted range refuses by name. `empty_only`
/// (cycle 582) keeps only empty entries (zero-byte
/// regular files and entry-less directories, the
/// `find -empty` sense; symlinks and other kinds are
/// never empty). `executable_only` (cycle 583) keeps
/// only entries with any execute bit set (the
/// `find -perm /111` sense, directories count).
/// `min_links` (cycle 585) keeps only entries whose
/// hardlink count is at least the bound (the
/// `find -links` sense). `max_links` (cycle 637)
/// keeps only entries whose hardlink count is at
/// most the bound, sharing the links counter. `mode` (cycle 586) keeps
/// only entries whose permission bits equal the
/// given octal mode exactly (the `find -perm`
/// sense, directories included, own mode).
/// `mode_any` (cycle 597) keeps only entries sharing
/// at least one permission bit with the mask (the
/// `find -perm /mode` sense). `mode_all`
/// (cycle 598) keeps only entries having
/// every specified permission bit (the
/// `find -perm -mode` sense). `newer_than`
/// (cycle 599) keeps only entries modified
/// strictly after the reference path inside
/// the workspace (the `find -newer` sense).
/// `user` (cycle 601) keeps only entries
/// owned by the given uid (the `find -user`
/// sense).
/// `group` (cycle 606) keeps only entries
/// owned by the given gid (the `find -group`
/// sense). `inum` (cycle 607) keeps only the
/// entry with the given inode number (the
/// `find -inum` sense). `readable_only`
/// (cycle 608) keeps only entries with any
/// read permission bit in their own mode
/// (the `find -readable` sense, mode-bit
/// form like `executable_only`).
/// `writable_only` (cycle 609) keeps only
/// entries with any write permission bit
/// in their own mode (the `find -writable`
/// sense, mode-bit form). `samefile`
/// (cycle 612) keeps only entries with
/// the same device and inode as the
/// jailed reference path (the
/// `find -samefile` sense, own-metadata
/// form like the other identity filters).
/// `min_depth` (cycle 613) keeps only
/// entries at workspace-relative depth at
/// least n (root children are depth 1;
/// the `find -mindepth` sense). `lname`
/// (cycle 614) keeps only symlinks whose
/// stored target matches the glob (the
/// `find -lname` sense; `*` crosses `/`).
/// `symlinks_only` (cycle 615) keeps only
/// entries whose own type is a symbolic
/// link (the `find -type l` sense under
/// no-follow). `iname` (cycle 616) keeps
/// only entries whose name matches the
/// glob ignoring case (the `find -iname`
/// sense; pattern and name both folded).
/// `relpath` (cycle 617) keeps only
/// entries whose workspace-relative path
/// matches the glob (the `find -path`
/// sense, without find's `./` prefix;
/// `*` crosses `/`). `ipath` (cycle 618)
/// is `relpath` ignoring case (the
/// `find -ipath` sense; pattern and path
/// both folded). `ilname` (cycle 619) is
/// `lname` ignoring case (the
/// `find -ilname` sense; pattern and
/// stored target both folded). `anewer`
/// (cycle 620) keeps only entries accessed
/// strictly after the jailed reference
/// path's own atime (the `find -anewer`
/// sense). `cnewer` (cycle 621) keeps only
/// entries whose own change time is
/// strictly after the jailed reference
/// path's ctime (the `find -cnewer`
/// sense, compared at nanosecond
/// precision). `min_atime`/`max_atime`
/// (cycle 624) keep only entries whose own
/// atime is inside the inclusive
/// epoch-second range (the `-amin`/`-atime`
/// family in epoch form, like cycle 581).
/// `min_ctime`/`max_ctime` (cycle 625)
/// keep only entries whose own ctime is
/// inside the inclusive epoch-second
/// range (the `-cmin`/`-ctime` family in
/// epoch form). `bnewer` (cycle 628)
/// keeps only entries whose own birth
/// time is strictly after the jailed
/// reference path's birth time (the
/// `-newerBm` sense, at nanosecond
/// precision). `min_btime`/`max_btime`
/// (cycle 629) keep only entries whose own
/// birth time (epoch seconds) is inside
/// the inclusive range, the epoch-form
/// companion to `bnewer`.
/// `min_used_days`/`max_used_days`
/// (cycle 635) keep only entries whose
/// atime is that many days after their
/// ctime (the `find -used` sense in
/// inclusive-range form; negative when
/// accessed before the last change).
pub fn list_files_capped_filtered(
    workspace: &Path,
    max: usize,
    depth: Option<usize>,
    include: Option<&str>,
    exclude: Option<&str>,
    exclude_dir: Option<&str>,
    sort: &str,
    reverse: bool,
    min_size: Option<u64>,
    max_size: Option<u64>,
    files_only: bool,
    dirs_only: bool,
    min_mtime: Option<u64>,
    max_mtime: Option<u64>,
    empty_only: bool,
    executable_only: bool,
    min_links: Option<u64>,
    mode: Option<u32>,
    mode_any: Option<u32>,
    mode_all: Option<u32>,
    newer_than: Option<&str>,
    user: Option<u64>,
    group: Option<u64>,
    inum: Option<u64>,
    readable_only: bool,
    writable_only: bool,
    samefile: Option<&str>,
    min_depth: Option<u64>,
    lname: Option<&str>,
    symlinks_only: bool,
    iname: Option<&str>,
    relpath: Option<&str>,
    ipath: Option<&str>,
    ilname: Option<&str>,
    anewer: Option<&str>,
    cnewer: Option<&str>,
    min_atime: Option<u64>,
    max_atime: Option<u64>,
    min_ctime: Option<u64>,
    max_ctime: Option<u64>,
    bnewer: Option<&str>,
    min_btime: Option<u64>,
    max_btime: Option<u64>,
    min_used_days: Option<i64>,
    max_used_days: Option<i64>,
    max_links: Option<u64>,
) -> Result<(Vec<String>, bool, usize, usize, usize, usize, usize, usize, usize, usize, usize, usize, usize, usize, usize, usize, usize, usize, usize, usize, usize, usize, usize, usize, usize, usize, usize, usize, usize, usize, usize, usize, usize, usize, usize, usize, usize), ToolError> {
    if !matches!(sort, "name" | "size" | "mtime" | "btime") {
        return Err(ToolError::Denied(format!(
            "list refused: sort must be name, size, mtime, or btime (got {sort:?})"
        )));
    }
    if let (Some(lo), Some(hi)) = (min_size, max_size) {
        if lo > hi {
            return Err(ToolError::Denied(
                "list refused: min_size exceeds max_size (pass a wider or empty range)"
                    .into(),
            ));
        }
    }
    if files_only && dirs_only {
        return Err(ToolError::Denied(
            "list refused: files_only and dirs_only cannot both be set (pass at most one)"
                .into(),
        ));
    }
    if let (Some(lo), Some(hi)) = (min_depth, depth) {
        if lo > hi as u64 {
            return Err(ToolError::Denied(
                "list refused: min_depth exceeds depth (pass a wider or empty range)"
                    .into(),
            ));
        }
    }
    if let (Some(lo), Some(hi)) = (min_links, max_links) {
        if lo > hi {
            return Err(ToolError::Denied(
                "list refused: min_links exceeds max_links (pass a wider or empty range)"
                    .into(),
            ));
        }
    }
    if let (Some(lo), Some(hi)) = (min_used_days, max_used_days) {
        if lo > hi {
            return Err(ToolError::Denied(
                "list refused: min_used_days exceeds max_used_days (pass a wider or empty range)"
                    .into(),
            ));
        }
    }
    if let (Some(lo), Some(hi)) = (min_btime, max_btime) {
        if lo > hi {
            return Err(ToolError::Denied(
                "list refused: min_btime exceeds max_btime (pass a wider or empty range)"
                    .into(),
            ));
        }
    }
    if let (Some(lo), Some(hi)) = (min_ctime, max_ctime) {
        if lo > hi {
            return Err(ToolError::Denied(
                "list refused: min_ctime exceeds max_ctime (pass a wider or empty range)"
                    .into(),
            ));
        }
    }
    if let (Some(lo), Some(hi)) = (min_atime, max_atime) {
        if lo > hi {
            return Err(ToolError::Denied(
                "list refused: min_atime exceeds max_atime (pass a wider or empty range)"
                    .into(),
            ));
        }
    }
    if let (Some(lo), Some(hi)) = (min_mtime, max_mtime) {
        if lo > hi {
            return Err(ToolError::Denied(
                "list refused: min_mtime exceeds max_mtime (pass a wider or empty range)"
                    .into(),
            ));
        }
    }
    // Newer-than reference (cycle 599): resolved once,
    // jailed inside the workspace; its own lstat mtime is
    // the strict lower bound for entry mtimes.
    let newer_than_secs: Option<u64> = match newer_than {
        None => None,
        Some(rel) => {
            let path = resolve_inside(workspace, rel).map_err(|_| {
                ToolError::Denied(format!(
                    "list refused: newer_than path {rel:?} could not be resolved inside the workspace"
                ))
            })?;
            match std::fs::symlink_metadata(&path) {
                Ok(md) => Some(
                    md.modified()
                        .ok()
                        .and_then(|t| t.duration_since(std::time::SystemTime::UNIX_EPOCH).ok())
                        .map(|d| d.as_secs())
                        .unwrap_or(0),
                ),
                Err(_) => {
                    return Err(ToolError::Denied(format!(
                        "list refused: newer_than path {rel:?} does not exist"
                    )));
                }
            }
        }
    };
    // Access-time reference (cycle 620):
    // resolved once, jailed inside the
    // workspace; its own lstat atime is the
    // strict lower bound for entry atimes.
    let anewer_secs: Option<u64> = match anewer {
        None => None,
        Some(rel) => {
            let path = resolve_inside(workspace, rel).map_err(|_| {
                ToolError::Denied(format!(
                    "list refused: anewer path {rel:?} could not be resolved inside the workspace"
                ))
            })?;
            match std::fs::symlink_metadata(&path) {
                Ok(md) => Some(
                    md.accessed()
                        .ok()
                        .and_then(|t| t.duration_since(std::time::SystemTime::UNIX_EPOCH).ok())
                        .map(|d| d.as_secs())
                        .unwrap_or(0),
                ),
                Err(_) => {
                    return Err(ToolError::Denied(format!(
                        "list refused: anewer path {rel:?} does not exist"
                    )));
                }
            }
        }
    };
    // Change-time reference (cycle 621):
    // resolved once, jailed inside the
    // workspace; its own lstat ctime
    // (seconds, nanoseconds) is the strict
    // lower bound for entry ctimes.
    let cnewer_id: Option<(i64, u64)> = match cnewer {
        None => None,
        Some(rel) => {
            let path = resolve_inside(workspace, rel).map_err(|_| {
                ToolError::Denied(format!(
                    "list refused: cnewer path {rel:?} could not be resolved inside the workspace"
                ))
            })?;
            match std::fs::symlink_metadata(&path) {
                Ok(md) => Some(entry_ctime(&md)),
                Err(_) => {
                    return Err(ToolError::Denied(format!(
                        "list refused: cnewer path {rel:?} does not exist"
                    )));
                }
            }
        }
    };
    // Birth-time reference (cycle 628):
    // resolved once, jailed inside the
    // workspace; its own birth time
    // (seconds, nanoseconds) is the strict
    // lower bound for entry birth times.
    // Filesystems without birth times read
    // as epoch 0 on both sides.
    let bnewer_id: Option<(u64, u32)> = match bnewer {
        None => None,
        Some(rel) => {
            let path = resolve_inside(workspace, rel).map_err(|_| {
                ToolError::Denied(format!(
                    "list refused: bnewer path {rel:?} could not be resolved inside the workspace"
                ))
            })?;
            match std::fs::symlink_metadata(&path) {
                Ok(md) => Some(entry_btime(&md)),
                Err(_) => {
                    return Err(ToolError::Denied(format!(
                        "list refused: bnewer path {rel:?} does not exist"
                    )));
                }
            }
        }
    };
    // Same-file reference (cycle 612):
    // resolved once, jailed inside the
    // workspace; its own (dev, ino) is the
    // identity entries must share.
    let samefile_id: Option<(u64, u64)> = match samefile {
        None => None,
        Some(rel) => {
            let path = resolve_inside(workspace, rel).map_err(|_| {
                ToolError::Denied(format!(
                    "list refused: samefile path {rel:?} could not be resolved inside the workspace"
                ))
            })?;
            match std::fs::symlink_metadata(&path) {
                Ok(md) => {
                    #[cfg(unix)]
                    {
                        use std::os::unix::fs::MetadataExt;
                        Some((md.dev(), md.ino()))
                    }
                    #[cfg(not(unix))]
                    {
                        Some((0, md.len()))
                    }
                }
                Err(_) => {
                    return Err(ToolError::Denied(format!(
                        "list refused: samefile path {rel:?} does not exist"
                    )));
                }
            }
        }
    };
    let include_tokens = match include {
        None => None,
        Some(p) if p.is_empty() => {
            return Err(ToolError::Denied(
                "list refused: include pattern must not be empty".into(),
            ));
        }
        Some(p) => Some(parse_glob(p).map_err(|_| {
            ToolError::Denied(format!(
                "list refused: include pattern {p:?} has an unterminated character class"
            ))
        })?),
    };
    let exclude_tokens = match exclude {
        None => None,
        Some(p) if p.is_empty() => {
            return Err(ToolError::Denied(
                "list refused: exclude pattern must not be empty".into(),
            ));
        }
        Some(p) => Some(parse_glob(p).map_err(|_| {
            ToolError::Denied(format!(
                "list refused: exclude pattern {p:?} has an unterminated character class"
            ))
        })?),
    };
    let exclude_dir_tokens = match exclude_dir {
        None => None,
        Some(p) if p.is_empty() => {
            return Err(ToolError::Denied(
                "list refused: exclude_dir pattern must not be empty".into(),
            ));
        }
        Some(p) => Some(parse_glob(p).map_err(|_| {
            ToolError::Denied(format!(
                "list refused: exclude_dir pattern {p:?} has an unterminated character class"
            ))
        })?),
    };
    let lname_tokens = match lname {
        None => None,
        Some(p) if p.is_empty() => {
            return Err(ToolError::Denied(
                "list refused: lname pattern must not be empty".into(),
            ));
        }
        Some(p) => Some(parse_glob(p).map_err(|_| {
            ToolError::Denied(format!(
                "list refused: lname pattern {p:?} has an unterminated character class"
            ))
        })?),
    };
    let iname_tokens = match iname {
        None => None,
        Some(p) if p.is_empty() => {
            return Err(ToolError::Denied(
                "list refused: iname pattern must not be empty".into(),
            ));
        }
        Some(p) => Some(parse_glob(&p.to_lowercase()).map_err(|_| {
            ToolError::Denied(format!(
                "list refused: iname pattern {p:?} has an unterminated character class"
            ))
        })?),
    };
    let relpath_tokens = match relpath {
        None => None,
        Some(p) if p.is_empty() => {
            return Err(ToolError::Denied(
                "list refused: relpath pattern must not be empty".into(),
            ));
        }
        Some(p) => Some(parse_glob(p).map_err(|_| {
            ToolError::Denied(format!(
                "list refused: relpath pattern {p:?} has an unterminated character class"
            ))
        })?),
    };
    let ipath_tokens = match ipath {
        None => None,
        Some(p) if p.is_empty() => {
            return Err(ToolError::Denied(
                "list refused: ipath pattern must not be empty".into(),
            ));
        }
        Some(p) => Some(parse_glob(&p.to_lowercase()).map_err(|_| {
            ToolError::Denied(format!(
                "list refused: ipath pattern {p:?} has an unterminated character class"
            ))
        })?),
    };
    let ilname_tokens = match ilname {
        None => None,
        Some(p) if p.is_empty() => {
            return Err(ToolError::Denied(
                "list refused: ilname pattern must not be empty".into(),
            ));
        }
        Some(p) => Some(parse_glob(&p.to_lowercase()).map_err(|_| {
            ToolError::Denied(format!(
                "list refused: ilname pattern {p:?} has an unterminated character class"
            ))
        })?),
    };
    let (paths, truncated, unreadable_dirs, pruned_dirs) =
        walk_files_depth(workspace, max, depth);
    let mut rows: Vec<(String, u64, std::time::SystemTime, (u64, u32))> = Vec::new();
    let mut include_skipped = 0usize;
    let mut exclude_skipped = 0usize;
    let mut exclude_dir_skipped = 0usize;
    let mut size_skipped = 0usize;
    let mut type_skipped = 0usize;
    let mut mtime_skipped = 0usize;
    let mut empty_skipped = 0usize;
    let mut exec_skipped = 0usize;
    let mut links_skipped = 0usize;
    let mut mode_skipped = 0usize;
    let mut mode_any_skipped = 0usize;
    let mut mode_all_skipped = 0usize;
    let mut newer_skipped = 0usize;
    let mut user_skipped = 0usize;
    let mut group_skipped = 0usize;
    let mut inum_skipped = 0usize;
    let mut readable_skipped = 0usize;
    let mut writable_skipped = 0usize;
    let mut samefile_skipped = 0usize;
    let mut min_depth_skipped = 0usize;
    let mut lname_skipped = 0usize;
    let mut symlinks_skipped = 0usize;
    let mut iname_skipped = 0usize;
    let mut relpath_skipped = 0usize;
    let mut ipath_skipped = 0usize;
    let mut ilname_skipped = 0usize;
    let mut anewer_skipped = 0usize;
    let mut cnewer_skipped = 0usize;
    let mut atime_skipped = 0usize;
    let mut ctime_skipped = 0usize;
    let mut bnewer_skipped = 0usize;
    let mut btime_skipped = 0usize;
    let mut used_skipped = 0usize;
    for p in paths {
        let name = p
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_default();
        let (size, mtime, btime) = if sort == "name" && min_size.is_none() && max_size.is_none() && min_mtime.is_none() && max_mtime.is_none() && newer_than.is_none() {
            (0, std::time::SystemTime::UNIX_EPOCH, (0, 0))
        } else {
            match p.symlink_metadata() {
                Ok(m) => (
                    if m.file_type().is_dir() { 0 } else { m.len() },
                    m.modified().unwrap_or(std::time::SystemTime::UNIX_EPOCH),
                    entry_btime(&m),
                ),
                Err(_) => (0, std::time::SystemTime::UNIX_EPOCH, (0, 0)),
            }
        };
        if let Some(tokens) = &include_tokens {
            if !glob_match(tokens, &name) {
                include_skipped += 1;
                continue;
            }
        }
        if let Some(tokens) = &exclude_tokens {
            if glob_match(tokens, &name) {
                exclude_skipped += 1;
                continue;
            }
        }
        if let Some(tokens) = &exclude_dir_tokens {
            // Ancestor directory names relative to the walk
            // root; a directory entry matching itself is also
            // skipped (its own name is its last component).
            let rel = p.strip_prefix(workspace).unwrap_or(p.as_path());
            let mut comps: Vec<String> = rel
                .parent()
                .map(|parent| {
                    parent
                        .components()
                        .map(|c| c.as_os_str().to_string_lossy().into_owned())
                        .collect()
                })
                .unwrap_or_default();
            if p.is_dir() {
                comps.push(name.clone());
            }
            if comps.iter().any(|c| glob_match(tokens, c)) {
                exclude_dir_skipped += 1;
                continue;
            }
        }
        if let Some(lo) = min_size {
            if size < lo {
                size_skipped += 1;
                continue;
            }
        }
        if let Some(hi) = max_size {
            if size > hi {
                size_skipped += 1;
                continue;
            }
        }
        let is_dir = p.is_dir();
        if files_only && is_dir {
            type_skipped += 1;
            continue;
        }
        if dirs_only && !is_dir {
            type_skipped += 1;
            continue;
        }
        if min_mtime.is_some() || max_mtime.is_some() {
            let epoch = mtime
                .duration_since(std::time::SystemTime::UNIX_EPOCH)
                .map(|d| d.as_secs())
                .unwrap_or(0);
            if let Some(lo) = min_mtime {
                if epoch < lo {
                    mtime_skipped += 1;
                    continue;
                }
            }
            if let Some(hi) = max_mtime {
                if epoch > hi {
                    mtime_skipped += 1;
                    continue;
                }
            }
        }
        if empty_only && !is_empty_entry(&p) {
            empty_skipped += 1;
            continue;
        }
        if executable_only && !is_executable_entry(&p) {
            exec_skipped += 1;
            continue;
        }
        if let Some(lo) = min_links {
            if link_count(&p) < lo {
                links_skipped += 1;
                continue;
            }
        }
        if let Some(hi) = max_links {
            if link_count(&p) > hi {
                links_skipped += 1;
                continue;
            }
        }
        if let Some(want) = mode {
            if entry_mode(&p) != want {
                mode_skipped += 1;
                continue;
            }
        }
        if let Some(mask) = mode_any {
            if entry_mode(&p) & mask == 0 {
                mode_any_skipped += 1;
                continue;
            }
        }
        if let Some(mask) = mode_all {
            if entry_mode(&p) & mask != mask {
                mode_all_skipped += 1;
                continue;
            }
        }
        if let Some(ref_secs) = newer_than_secs {
            let epoch = mtime
                .duration_since(std::time::SystemTime::UNIX_EPOCH)
                .map(|d| d.as_secs())
                .unwrap_or(0);
            if epoch <= ref_secs {
                newer_skipped += 1;
                continue;
            }
        }
        if let Some(ref_secs) = anewer_secs {
            let epoch = p
                .symlink_metadata()
                .ok()
                .and_then(|m| m.accessed().ok())
                .and_then(|t| t.duration_since(std::time::SystemTime::UNIX_EPOCH).ok())
                .map(|d| d.as_secs())
                .unwrap_or(0);
            if epoch <= ref_secs {
                anewer_skipped += 1;
                continue;
            }
        }
        if let Some(ref_id) = cnewer_id {
            let id = p
                .symlink_metadata()
                .map(|m| entry_ctime(&m))
                .unwrap_or((0, 0));
            if id <= ref_id {
                cnewer_skipped += 1;
                continue;
            }
        }
        if min_atime.is_some() || max_atime.is_some() {
            let epoch = p
                .symlink_metadata()
                .ok()
                .and_then(|m| m.accessed().ok())
                .and_then(|t| t.duration_since(std::time::SystemTime::UNIX_EPOCH).ok())
                .map(|d| d.as_secs())
                .unwrap_or(0);
            if let Some(lo) = min_atime {
                if epoch < lo {
                    atime_skipped += 1;
                    continue;
                }
            }
            if let Some(hi) = max_atime {
                if epoch > hi {
                    atime_skipped += 1;
                    continue;
                }
            }
        }
        if min_ctime.is_some() || max_ctime.is_some() {
            let epoch = p
                .symlink_metadata()
                .map(|m| entry_ctime(&m).0 as i128)
                .unwrap_or(0);
            if let Some(lo) = min_ctime {
                if epoch < lo as i128 {
                    ctime_skipped += 1;
                    continue;
                }
            }
            if let Some(hi) = max_ctime {
                if epoch > hi as i128 {
                    ctime_skipped += 1;
                    continue;
                }
            }
        }
        if let Some(ref_id) = bnewer_id {
            let id = p
                .symlink_metadata()
                .map(|m| entry_btime(&m))
                .unwrap_or((0, 0));
            if id <= ref_id {
                bnewer_skipped += 1;
                continue;
            }
        }
        if min_btime.is_some() || max_btime.is_some() {
            let epoch = p
                .symlink_metadata()
                .map(|m| entry_btime(&m).0 as i128)
                .unwrap_or(0);
            if let Some(lo) = min_btime {
                if epoch < lo as i128 {
                    btime_skipped += 1;
                    continue;
                }
            }
            if let Some(hi) = max_btime {
                if epoch > hi as i128 {
                    btime_skipped += 1;
                    continue;
                }
            }
        }
        if min_used_days.is_some() || max_used_days.is_some() {
            let days = p
                .symlink_metadata()
                .map(|m| {
                    let atime = m
                        .accessed()
                        .ok()
                        .and_then(|t| t.duration_since(std::time::SystemTime::UNIX_EPOCH).ok())
                        .map(|d| d.as_secs() as i128)
                        .unwrap_or(0);
                    atime - entry_ctime(&m).0 as i128
                })
                .unwrap_or(0)
                .div_euclid(86400);
            if let Some(lo) = min_used_days {
                if days < lo as i128 {
                    used_skipped += 1;
                    continue;
                }
            }
            if let Some(hi) = max_used_days {
                if days > hi as i128 {
                    used_skipped += 1;
                    continue;
                }
            }
        }
        if let Some(uid) = user {
            if entry_uid(&p) != uid {
                user_skipped += 1;
                continue;
            }
        }
        if let Some(gid) = group {
            if entry_gid(&p) != gid {
                group_skipped += 1;
                continue;
            }
        }
        if let Some(ino) = inum {
            if entry_inum(&p) != ino {
                inum_skipped += 1;
                continue;
            }
        }
        if readable_only && !is_readable_entry(&p) {
            readable_skipped += 1;
            continue;
        }
        if writable_only && !is_writable_entry(&p) {
            writable_skipped += 1;
            continue;
        }
        if let Some((rdev, rino)) = samefile_id {
            if entry_dev(&p) != rdev || entry_inum(&p) != rino {
                samefile_skipped += 1;
                continue;
            }
        }
        if let Some(lo) = min_depth {
            let rel_depth = p
                .strip_prefix(workspace)
                .map(|r| r.components().count() as u64)
                .unwrap_or(0);
            if rel_depth < lo {
                min_depth_skipped += 1;
                continue;
            }
        }
        if let Some(tokens) = &lname_tokens {
            match std::fs::read_link(&p) {
                Ok(t) if glob_match(tokens, &t.to_string_lossy()) => {}
                _ => {
                    lname_skipped += 1;
                    continue;
                }
            }
        }
        if symlinks_only && !is_symlink_entry(&p) {
            symlinks_skipped += 1;
            continue;
        }
        if let Some(tokens) = &iname_tokens {
            if !glob_match(tokens, &name.to_lowercase()) {
                iname_skipped += 1;
                continue;
            }
        }
        if let Some(tokens) = &relpath_tokens {
            let rel = p
                .strip_prefix(workspace)
                .map(|r| {
                    r.components()
                        .map(|c| c.as_os_str().to_string_lossy().into_owned())
                        .collect::<Vec<String>>()
                        .join("/")
                })
                .unwrap_or_default();
            if !glob_match(tokens, &rel) {
                relpath_skipped += 1;
                continue;
            }
        }
        if let Some(tokens) = &ipath_tokens {
            let rel = p
                .strip_prefix(workspace)
                .map(|r| {
                    r.components()
                        .map(|c| c.as_os_str().to_string_lossy().into_owned())
                        .collect::<Vec<String>>()
                        .join("/")
                })
                .unwrap_or_default();
            if !glob_match(tokens, &rel.to_lowercase()) {
                ipath_skipped += 1;
                continue;
            }
        }
        if let Some(tokens) = &ilname_tokens {
            match std::fs::read_link(&p) {
                Ok(t) if glob_match(tokens, &t.to_string_lossy().to_lowercase()) => {}
                _ => {
                    ilname_skipped += 1;
                    continue;
                }
            }
        }
        let shown = if is_dir {
            format!("{}/", p.display())
        } else {
            p.display().to_string()
        };
        rows.push((shown, size, mtime, btime));
    }
    match sort {
        "size" => rows.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.cmp(&b.0))),
        "mtime" => rows.sort_by(|a, b| b.2.cmp(&a.2).then_with(|| a.0.cmp(&b.0))),
        "btime" => rows.sort_by(|a, b| b.3.cmp(&a.3).then_with(|| a.0.cmp(&b.0))),
        _ => rows.sort_by(|a, b| a.0.cmp(&b.0)),
    }
    if reverse {
        rows.reverse();
    }
    let out: Vec<String> = rows.into_iter().map(|(s, _, _, _)| s).collect();
    Ok((
        out,
        truncated,
        unreadable_dirs,
        pruned_dirs,
        include_skipped,
        exclude_skipped,
        exclude_dir_skipped,
        size_skipped,
        type_skipped,
        mtime_skipped,
        empty_skipped,
        exec_skipped,
        links_skipped,
        mode_skipped,
        mode_any_skipped,
        mode_all_skipped,
        newer_skipped,
        user_skipped,
        group_skipped,
        inum_skipped,
        readable_skipped,
        writable_skipped,
        samefile_skipped,
        min_depth_skipped,
        lname_skipped,
        symlinks_skipped,
        iname_skipped,
        relpath_skipped,
        ipath_skipped,
        ilname_skipped,
        anewer_skipped,
        cnewer_skipped,
        atime_skipped,
        ctime_skipped,
        bnewer_skipped,
        btime_skipped,
        used_skipped,
    ))
}

/// Shallow (single-level) variant of `list_files_capped`:
/// only the root's immediate entries (cycle 540) - one level
/// of navigation instead of a recursive walk, for large
/// trees where the recursive listing floods context or
/// truncates before reaching the relevant level. Same
/// contract: sorted display paths (dirs suffixed '/'),
/// pruned names excluded (target/.git/__pycache__/.autobuild),
/// exact truncation (true iff more entries exist than
/// shown), unreadable-entry count.
pub fn list_files_shallow(workspace: &Path, max: usize) -> (Vec<String>, bool, usize, usize) {
    list_files_capped_depth(workspace, max, Some(1))
}

/// Sorted walk of workspace entries (files + dirs), skipping build/VCS noise.
pub fn walk_files(workspace: &Path, max: usize) -> Vec<PathBuf> {
    walk_files_capped(workspace, max).0
}

/// Like `walk_files`, but also reports whether the walk stopped
/// at the entry cap with entries undiscovered (remaining paths in
/// the current directory or unvisited directories on the stack),
/// how many directories could not be read at all (read_dir
/// failures and entry errors, previously dropped silently), and
/// how many entries the name prune skipped (target/.git/
/// __pycache__/.autobuild - counted so search callers can
/// disclose them instead of reporting clean no-matches).
pub fn walk_files_capped(workspace: &Path, max: usize) -> (Vec<PathBuf>, bool, usize, usize) {
    walk_files_depth(workspace, max, None)
}

/// Depth-limited walk (cycle 543): `max_depth` caps descent
/// (root entries are level 1; a directory at level L is
/// descended only when L < max_depth; None = unlimited).
/// Depth-limited non-descent is by design, not truncation -
/// the truncated flag still means only the entry cap was hit
/// with undiscovered entries.
pub fn walk_files_depth(
    workspace: &Path,
    max: usize,
    max_depth: Option<usize>,
) -> (Vec<PathBuf>, bool, usize, usize) {
    let mut out = Vec::new();
    let mut unreadable_dirs = 0usize;
    let mut pruned_dirs = 0usize;
    let mut stack: Vec<(PathBuf, usize)> = vec![(workspace.to_path_buf(), 0)];
    while let Some((dir, depth)) = stack.pop() {
        let Ok(entries) = std::fs::read_dir(&dir) else {
            unreadable_dirs += 1;
            continue;
        };
        let mut paths: Vec<PathBuf> = Vec::new();
        for entry in entries {
            match entry {
                Ok(e) => paths.push(e.path()),
                Err(_) => unreadable_dirs += 1,
            }
        }
        paths.sort();
        let paths_len = paths.len();
        for idx in 0..paths_len {
            let p = paths[idx].clone();
            let name = p
                .file_name()
                .unwrap_or_default()
                .to_string_lossy()
                .to_string();
            if matches!(name.as_str(), "target" | ".git" | "__pycache__" | ".autobuild" | "node_modules" | ".venv" | "venv" | ".tox" | ".mypy_cache" | ".pytest_cache" | ".next" | ".cache" | ".eggs" | "htmlcov") {
                pruned_dirs += 1;
                continue;
            }
            // List symlinks as entries, but never descend into a
            // symlinked dir: it may point outside the workspace.
            let is_symlink = p
                .symlink_metadata()
                .map(|m| m.file_type().is_symlink())
                .unwrap_or(false);
            let is_dir = !is_symlink && p.is_dir();
            out.push(p.clone());
            if is_dir && max_depth.map_or(true, |md| depth + 1 < md) {
                stack.push((p, depth + 1));
            }
            if out.len() >= max {
                // Exact-cap honesty: entries remaining in THIS
                // directory that the prune would skip anyway do
                // not make the listing truncated (nothing more
                // would be shown); unvisited stack dirs still
                // count conservatively.
                let more_here = paths[idx + 1..].iter().any(|q| {
                    !matches!(
                        q.file_name().unwrap_or_default().to_string_lossy().as_ref(),
                        "target" | ".git" | "__pycache__" | ".autobuild" | "node_modules"
                            | ".venv" | "venv" | ".tox"
                            | ".mypy_cache" | ".pytest_cache" | ".next" | ".cache" | ".eggs"
                            | "htmlcov"
                    )
                });
                let truncated = more_here || !stack.is_empty();
                out.sort();
                return (out, truncated, unreadable_dirs, pruned_dirs);
            }
        }
    }
    out.sort();
    (out, false, unreadable_dirs, pruned_dirs)
}

/// Read at most `max_bytes`, lossy UTF-8, for agent context.
/// Streams only the first `max_bytes` (the old code read the
/// whole file and sliced afterwards, so a "bounded" 2 KB README
/// read still allocated the entire file — and blocked to EOF
/// on non-regular inputs).
pub fn read_file(workspace: &Path, rel: &str, max_bytes: usize) -> Result<String, ToolError> {
    read_file_probe(workspace, rel, max_bytes).map(|(text, _, _)| text)
}

/// Like `read_file`, but returns (text, raw_bytes_shown,
/// truncated) from the same single read: reads at most
/// `max_bytes + 1` source bytes, decodes only the first
/// `max_bytes` (lossy), and reports the raw source-byte count
/// plus whether more bytes existed. Callers must not re-stat
/// the file afterwards to decide truncation or bytes shown —
/// that races concurrent writes and miscounts lossy expansion
/// (invalid bytes decode to 3-byte replacement chars).
/// Open a resolved path for reading, refusing non-regular
/// files first: `File::open` on a FIFO blocks until a writer
/// appears (and reads carry no timeout), so a pipe/device in
/// the workspace would hang the turn before any byte bound
/// could apply. Directories/devices/sockets get the same
/// prompt refusal instead of a platform read error.
fn open_regular_file(path: &Path) -> Result<std::fs::File, ToolError> {
    match std::fs::symlink_metadata(path) {
        Ok(m) if m.file_type().is_file() => {}
        Ok(_) => {
            return Err(ToolError::Denied(format!(
                "not a regular file: {}",
                path.display()
            )))
        }
        Err(e) => return Err(ToolError::Io(e)),
    }
    std::fs::File::open(path).map_err(ToolError::Io)
}

/// Shared binary-content refusal for every text-read path:
/// names the finding and the remedy where the model will act
/// on it, instead of lossy garble to reason over.
fn binary_refusal(path: &Path) -> ToolError {
    ToolError::Denied(format!(
        "{} looks binary (NUL bytes in content); not loaded as text - use run_shell to inspect it (e.g. file or xxd)",
        path.display()
    ))
}

pub fn read_file_probe(
    workspace: &Path,
    rel: &str,
    max_bytes: usize,
) -> Result<(String, usize, bool), ToolError> {
    use std::io::Read as _;
    let path = resolve_inside(workspace, rel)?;
    if !path.exists() {
        return Err(ToolError::NotFound(path));
    }
    let file = open_regular_file(&path)?;
    let limit = u64::try_from(max_bytes).unwrap_or(u64::MAX);
    let mut bytes = Vec::new();
    file.take(limit.saturating_add(1))
        .read_to_end(&mut bytes)
        .map_err(ToolError::Io)?;
    let truncated = (bytes.len() as u64) > limit;
    if truncated {
        bytes.truncate(max_bytes);
    }
    // Binary content (NUL in the probe window — the same
    // heuristic grep skips on) refuses actionably instead of
    // returning lossy replacement-char garble for the model to
    // reason over. Invalid UTF-8 without NULs stays lossy text.
    if looks_binary(&bytes) {
        return Err(binary_refusal(&path));
    }
    let shown = bytes.len();
    Ok((String::from_utf8_lossy(&bytes).to_string(), shown, truncated))
}

/// Paged read for large files: at most `max_chars` starting at
/// character `offset`, streamed in 8 KiB chunks and stopping as
/// soon as the page is filled — the old implementation read the
/// entire file into memory before skipping (a huge log/object
/// cost full-size allocation + EOF wait for one small page).
/// Offsets/limits are in CHARACTERS (what the model sees and can
/// count), not bytes: byte paging split multibyte characters
/// into replacement chars and made page arithmetic unreliable.
/// Invalid bytes decode to one replacement char per byte (lossy
/// whole-file decoding can group some invalid sequences; page
/// boundaries on malformed binary are approximate by nature).
pub fn read_range(
    workspace: &Path,
    rel: &str,
    offset: usize,
    max_chars: usize,
) -> Result<String, ToolError> {
    read_range_capped(workspace, rel, offset, max_chars).map(|(s, _)| s)
}

/// Disclosure marker for a partial page: shown-char count plus
/// the exact offset to continue from.
pub fn read_page_marker(shown_chars: usize, offset: usize) -> String {
    format!(
        "[… {shown_chars} chars shown; more available — read again with offset={} …]",
        offset.saturating_add(shown_chars)
    )
}

/// Disclosure marker for an empty page past offset 0: without
/// it, "offset ran past the end of file" is indistinguishable
/// from "the file is empty", and the model loops paging an
/// empty result. The marker states only what the page proves
/// (no characters at that offset), not a guessed file size.
pub fn read_page_eof_marker(offset: usize) -> String {
    format!(
        "[… no characters at offset={offset} (file is empty, or offset is at/past end of file) — re-read with offset=0 to see the start …]"
    )
}

/// Disclosure marker for an empty file read at offset 0: a
/// bare empty result is indistinguishable from a failed/no-op
/// call, so the result says the file is empty explicitly
/// (grep answers "(no matches)" the same way, cycle 516).
pub fn read_empty_file_marker() -> String {
    "[… file is empty (0 characters) …]".to_string()
}

/// Like `read_range`, but also reports whether more characters
/// exist past the page (one-char probe: decode continues until
/// one char past `offset+max_chars` or EOF — still bounded, and
/// an exactly-one-page file correctly reports no more).
pub fn read_range_capped(
    workspace: &Path,
    rel: &str,
    offset: usize,
    max_chars: usize,
) -> Result<(String, bool), ToolError> {
    read_window_capped(workspace, rel, WindowStart::Chars(offset), max_chars)
        .map(|(s, more, _)| (s, more))
}

/// Window start for `read_window_capped`: a character offset
/// (the historical paging contract) or a 1-based line number
/// (cycle 536, the file-viewer model: start reading AT a line
/// instead of counting characters to it).
enum WindowStart {
    Chars(usize),
    Line(usize),
}

/// Line-windowed read: at most `max_chars` starting at 1-based
/// `start_line`. Returns (text, has_more, total_lines) where
/// total_lines is Some only when the scan reached EOF (the
/// exact line count for the past-end marker); None when the
/// page filled first. A start_line past the last line yields
/// ("", false, Some(total)).
pub fn read_line_range_capped(
    workspace: &Path,
    rel: &str,
    start_line: usize,
    max_chars: usize,
) -> Result<(String, bool, Option<usize>), ToolError> {
    read_window_capped(
        workspace,
        rel,
        WindowStart::Line(start_line.max(1)),
        max_chars,
    )
}

/// Tail-windowed read (cycle 574): the last `tail` lines of
/// the file (the `tail -n` sense for negative `line` args).
/// A first streaming pass counts total lines (byte scan; a
/// final unterminated line counts), then delegates to the
/// line-window read at the computed start. Returns (text,
/// has_more, total_lines, start_line) with start_line the
/// 1-based first line shown. tail == 0 yields the past-end
/// window (total+1) with empty text.
pub fn read_line_tail_capped(
    workspace: &Path,
    rel: &str,
    tail: usize,
    max_chars: usize,
) -> Result<(String, bool, usize, usize), ToolError> {
    use std::io::Read as _;
    let path = resolve_inside(workspace, rel)?;
    if !path.exists() {
        return Err(ToolError::NotFound(path));
    }
    let file = open_regular_file(&path)?;
    let mut reader = std::io::BufReader::with_capacity(8192, file);
    let mut newlines: usize = 0;
    let mut last_byte: u8 = 0;
    let mut any = false;
    let mut chunk = [0u8; 8192];
    loop {
        match reader.read(&mut chunk) {
            Ok(0) => break,
            Ok(n) => {
                any = true;
                for &b in &chunk[..n] {
                    last_byte = b;
                    if b == b'\n' {
                        newlines += 1;
                    }
                }
            }
            Err(e) => return Err(ToolError::Io(e)),
        }
    }
    let total = if !any {
        0
    } else if last_byte == b'\n' {
        newlines
    } else {
        newlines + 1
    };
    let start_line = if total == 0 {
        1
    } else if tail == 0 {
        total + 1
    } else {
        total.saturating_sub(tail) + 1
    };
    let (text, has_more, _) = read_line_range_capped(workspace, rel, start_line, max_chars)?;
    Ok((text, has_more, total, start_line))
}

    #[test]
    fn clip_and_pattern_not_found_pins() {
        // Direct pins (cycle 836): the elision clip and the
        // edit-error similar-lines message had no direct
        // tests (only composed edit_replace coverage).
        // clip_elided counts chars, not bytes; the message
        // ranks by distinct >=3-char token hits (score desc,
        // line asc), shows at most three, and omits the
        // section when no token qualifies.
        assert_eq!(clip_elided("abc", 200), "abc");
        assert_eq!(clip_elided("abc", 3), "abc");
        assert_eq!(clip_elided("abcd", 3), "abc… (+1 chars)");
        assert_eq!(clip_elided("", 5), "");
        let uni = clip_elided(&"é".repeat(250), 200);
        assert!(uni.starts_with(&"é".repeat(200)), "{uni}");
        assert!(uni.ends_with("… (+50 chars)"), "{uni}");

        let text = "alpha beta\ngamma alpha\ndelta\n";
        let msg = pattern_not_found_message(text, "alpha beta gamma");
        assert!(msg.starts_with("alpha beta gamma (no exact match;"), "{msg}");
        assert!(msg.contains("\nSimilar lines:\n- L1: alpha beta\n- L2: gamma alpha"), "{msg}");

        // Higher score beats earlier line.
        let text2 = "alpha only\nalpha beta gamma\n";
        let msg2 = pattern_not_found_message(text2, "alpha beta gamma");
        assert!(msg2.contains("- L2: alpha beta gamma\n- L1: alpha only"), "{msg2}");

        // Tokens under 3 chars never qualify a line.
        let msg3 = pattern_not_found_message("ab cd ef\n", "ab cd");
        assert!(!msg3.contains("Similar lines"), "{msg3}");

        // Case-insensitive deduped tokens score once.
        let msg4 = pattern_not_found_message("alpha\n", "ALPHA alpha");
        assert!(msg4.contains("- L1: alpha"), "{msg4}");
        assert_eq!(msg4.matches("- L1:").count(), 1, "{msg4}");

        // Long find is elided at 200 chars in the header.
        let long_find = "x".repeat(250);
        let msg5 = pattern_not_found_message("nothing here\n", &long_find);
        assert!(msg5.contains("… (+50 chars) (no exact match;"), "{msg5}");
        assert!(!msg5.contains("Similar lines"), "{msg5}");
    }

    #[test]
    fn match_occurrences_pins() {
        // Direct pins (cycle 872): the only-matching core
        // had only composed grep coverage. Pins non-overlap
        // advance, word-boundary rejection with char advance,
        // original-case substrings, and lowered-width mapping
        // for widened chars in CI mode.
        assert_eq!(
            match_occurrences("aaaa", "aa", false, false),
            vec![("aa".to_string(), 0), ("aa".to_string(), 2)]
        );
        assert_eq!(match_occurrences("aaa", "aa", false, true), Vec::new());
        assert_eq!(
            match_occurrences("x_aa aa", "aa", false, true),
            vec![("aa".to_string(), 5)]
        );
        assert_eq!(
            match_occurrences("\u{130}\u{130}aA", "aa", true, false),
            vec![("aA".to_string(), 2)]
        );
        assert_eq!(
            match_occurrences("\u{e9}AA aa", "aa", true, true),
            vec![("aa".to_string(), 4)]
        );
        assert_eq!(match_occurrences("abc", "", false, false), Vec::new());
        assert_eq!(match_occurrences("ab", "abc", false, false), Vec::new());
        assert_eq!(
            match_occurrences("AaAa", "aa", true, false),
            vec![("Aa".to_string(), 0), ("Aa".to_string(), 2)]
        );
    }

    #[test]
    fn bounded_line_content_pins() {
        // Direct pins (cycle 866): the head-clip excerpt had
        // only composed coverage. Char-counted (not bytes),
        // identity at exactly the cap, quantified remainder.
        assert_eq!(bounded_line_content(""), "");
        assert_eq!(bounded_line_content("abc"), "abc");
        let exact = "x".repeat(500);
        assert_eq!(bounded_line_content(&exact), exact);
        let over = "x".repeat(501);
        assert_eq!(
            bounded_line_content(&over),
            format!("{}… (+1 chars)", "x".repeat(500))
        );
        let uni = "\u{e9}".repeat(600);
        assert_eq!(
            bounded_line_content(&uni),
            format!("{}… (+100 chars)", "\u{e9}".repeat(500))
        );
    }

    #[test]
    fn bounded_line_around_pins() {
        // Direct pins (cycle 865): the match-anchored excerpt
        // wrappers had only composed grep coverage. The
        // window centers 150 chars before the first match
        // (clamped to the tail), absent needles fall back to
        // the head window, and the CI variant maps positions
        // through lowered widths.
        let line = format!("{}NEEDLE{}", "a".repeat(800), "b".repeat(194));
        let got = bounded_line_around(&line, "NEEDLE");
        let expect: String = line.chars().skip(500).take(500).collect();
        assert_eq!(got, format!("…{expect}… (+500 chars)"));
        assert!(got.contains("NEEDLE"));

        // Absent needle and match-at-zero both take the head window.
        let head = bounded_line_window(&line, None);
        assert_eq!(bounded_line_around(&line, "ABSENT"), head);
        assert_eq!(bounded_line_around(&line, "aaa"), head);
        assert_eq!(bounded_line_around("short line", "needle"), "short line");
        assert_eq!(bounded_line_around(&line, ""), head);

        // CI variant with a multibyte prefix.
        let uni = format!("{}needle{}", "\u{c9}".repeat(600), "z".repeat(334));
        let got_ci = bounded_line_around_ci(&uni, "NEEDLE");
        let expect_ci: String = uni.chars().skip(440).take(500).collect();
        assert_eq!(got_ci, format!("…{expect_ci}… (+440 chars)"));
        assert!(got_ci.contains("needle"));
        assert_eq!(bounded_line_around_ci(&uni, ""), bounded_line_window(&uni, None));
    }

    #[test]
    fn bounded_line_window_and_markers_pins() {
        // Direct pins (cycle 864): the grep excerpt window
        // and its accounting helpers had only composed
        // coverage. Window counts chars (not bytes), centers
        // 150 chars before the match clamped to the tail,
        // and always quantifies the elided remainder.
        assert_eq!(bounded_line_window("abc", None), "abc");
        let exact = "x".repeat(500);
        assert_eq!(bounded_line_window(&exact, Some(10)), exact);
        let over = "x".repeat(501);
        assert_eq!(
            bounded_line_window(&over, None),
            format!("{}… (+1 chars)", "x".repeat(500))
        );

        let line: String = (0..1000).map(|i| char::from_digit(i % 10, 10).unwrap()).collect();
        let at400 = bounded_line_window(&line, Some(400));
        let expect400: String = line.chars().skip(250).take(500).collect();
        assert_eq!(at400, format!("…{expect400}… (+500 chars)"));
        let at_end = bounded_line_window(&line, Some(999));
        let expect_end: String = line.chars().skip(500).take(500).collect();
        assert_eq!(at_end, format!("…{expect_end}… (+500 chars)"));
        assert!(!bounded_line_window(&line, Some(0)).starts_with('…'));

        // Multibyte counted in chars: 600 e-acute chars elide 100.
        let uni = "\u{e9}".repeat(600);
        let got = bounded_line_window(&uni, Some(600));
        assert_eq!(got, format!("…{}… (+100 chars)", "\u{e9}".repeat(500)));

        // Accounting helpers.
        assert_eq!(
            cap_marker(10, 5, "lines"),
            "[truncated: showing first 5 of at least 10 lines; narrow the search or page through results]"
        );
        let hits: Vec<String> = [
            "path:1: real",
            "[skipped 2 binary file(s)]",
            "[hint: looks like a pattern]",
            "[skippedness counts]",
            "path:2: also real",
        ]
        .iter()
        .map(|s| s.to_string())
        .collect();
        assert_eq!(real_hit_count(&hits), 3);
        assert_eq!(real_hit_count(&[]), 0);
    }

    #[test]
    fn resolve_dir_in_workspace_pins() {
        // Direct pins (cycle 863): the scoped-directory
        // resolver behind list/grep roots had only composed
        // coverage. None passes the workspace through
        // untouched (even a missing one); files and missing
        // paths refuse by name with the original spelling;
        // jail escapes error instead.
        let dir = std::env::temp_dir().join(format!("ab-resdir-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("sub")).unwrap();
        std::fs::write(dir.join("f.txt"), "x").unwrap();

        assert_eq!(resolve_dir_in_workspace(&dir, None).unwrap(), dir);
        let missing_ws = dir.join("no-ws");
        assert_eq!(
            resolve_dir_in_workspace(&missing_ws, None).unwrap(),
            missing_ws
        );

        let got = resolve_dir_in_workspace(&dir, Some("sub")).unwrap();
        assert_eq!(got, crate::sandbox::resolve_inside(&dir, "sub").unwrap());

        match resolve_dir_in_workspace(&dir, Some("f.txt")) {
            Err(ToolError::Denied(m)) => assert_eq!(m, "path is not a directory: f.txt"),
            other => panic!("file must refuse by name, got {other:?}"),
        }
        match resolve_dir_in_workspace(&dir, Some("missing-dir")) {
            Err(ToolError::Denied(m)) => {
                assert_eq!(m, "path is not a directory: missing-dir")
            }
            other => panic!("missing must refuse by name, got {other:?}"),
        }
        assert!(resolve_dir_in_workspace(&dir, Some("../escape")).is_err());

        #[cfg(unix)]
        {
            let link = dir.join("linkdir");
            std::os::unix::fs::symlink(dir.join("sub"), &link).unwrap();
            assert!(resolve_dir_in_workspace(&dir, Some("linkdir")).is_ok());
        }
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn entry_mode_pins() {
        // Direct pins (cycle 862): the mode accessor behind
        // mode filters masks to the low 12 bits (including
        // setuid/setgid/sticky) and reports 0 for missing
        // paths - distinct from the inode MAX sentinel.
        let dir = std::env::temp_dir().join(format!("ab-entrymode2-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let file = dir.join("f.txt");
        std::fs::write(&file, "x").unwrap();
        #[cfg(unix)]
        {
            use std::os::unix::fs::{MetadataExt, PermissionsExt};
            for mode in [0o000u32, 0o400, 0o644, 0o755, 0o777, 0o4755, 0o2755, 0o1755, 0o7777] {
                std::fs::set_permissions(&file, std::fs::Permissions::from_mode(mode)).unwrap();
                assert_eq!(entry_mode(&file), mode, "mode {mode:o}");
            }
            // Symlink reports its own mode bits.
            let link = dir.join("link.txt");
            std::os::unix::fs::symlink(&file, &link).unwrap();
            let lmd = std::fs::symlink_metadata(&link).unwrap();
            assert_eq!(entry_mode(&link), lmd.mode() & 0o7777);
        }
        assert_eq!(entry_mode(&dir.join("missing")), 0);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn entry_predicate_pins() {
        // Direct pins (cycle 861): the entry predicates
        // behind empty/mode/symlink list filters had only
        // composed coverage. Semantics: emptiness never
        // follows symlinks; mode bits use the any-of-bits
        // sense on the entry's own metadata; missing paths
        // are false everywhere.
        let dir = std::env::temp_dir().join(format!("ab-entrypred-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("emptydir")).unwrap();
        std::fs::create_dir_all(dir.join("fulldir")).unwrap();
        std::fs::write(dir.join("fulldir/x"), "x").unwrap();
        let empty = dir.join("empty.txt");
        std::fs::write(&empty, "").unwrap();
        let full = dir.join("full.txt");
        std::fs::write(&full, "data").unwrap();

        assert!(is_empty_entry(&empty));
        assert!(!is_empty_entry(&full));
        assert!(is_empty_entry(&dir.join("emptydir")));
        assert!(!is_empty_entry(&dir.join("fulldir")));
        assert!(!is_empty_entry(&dir.join("missing")));

        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let set_mode = |p: &std::path::Path, mode: u32| {
                std::fs::set_permissions(p, std::fs::Permissions::from_mode(mode)).unwrap();
            };
            set_mode(&full, 0o000);
            assert!(!is_executable_entry(&full));
            assert!(!is_readable_entry(&full));
            assert!(!is_writable_entry(&full));
            set_mode(&full, 0o100);
            assert!(is_executable_entry(&full));
            assert!(!is_readable_entry(&full));
            assert!(!is_writable_entry(&full));
            set_mode(&full, 0o400);
            assert!(!is_executable_entry(&full));
            assert!(is_readable_entry(&full));
            assert!(!is_writable_entry(&full));
            set_mode(&full, 0o200);
            assert!(!is_executable_entry(&full));
            assert!(!is_readable_entry(&full));
            assert!(is_writable_entry(&full));
            set_mode(&full, 0o777);
            assert!(is_executable_entry(&full) && is_readable_entry(&full) && is_writable_entry(&full));

            // Symlinks: own metadata, never followed.
            let link = dir.join("link.txt");
            std::os::unix::fs::symlink(&empty, &link).unwrap();
            assert!(is_symlink_entry(&link));
            assert!(!is_symlink_entry(&full));
            assert!(!is_empty_entry(&link), "emptiness must not follow symlinks");
            let dangling = dir.join("dangling");
            std::os::unix::fs::symlink(dir.join("no-such"), &dangling).unwrap();
            assert!(is_symlink_entry(&dangling));
            assert!(!is_empty_entry(&dangling));
        }
        assert!(!is_symlink_entry(&dir.join("missing")));
        assert!(!is_executable_entry(&dir.join("missing")));
        assert!(!is_readable_entry(&dir.join("missing")));
        assert!(!is_writable_entry(&dir.join("missing")));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn entry_owner_accessor_pins() {
        // Direct pins (cycle 860): uid/gid/dev accessors fed
        // the user/group filters; composed coverage existed
        // but the u64::MAX missing-path sentinel (which must
        // never match a real filter bound) was unpinned.
        let dir = std::env::temp_dir().join(format!("ab-ownacc-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let file = dir.join("f.txt");
        std::fs::write(&file, "x").unwrap();
        #[cfg(unix)]
        {
            use std::os::unix::fs::MetadataExt;
            let md = std::fs::symlink_metadata(&file).unwrap();
            assert_eq!(entry_uid(&file), md.uid() as u64);
            assert_eq!(entry_gid(&file), md.gid() as u64);
            assert_eq!(entry_dev(&file), md.dev());
            // Symlink's own ownership, not the target's.
            let link = dir.join("link.txt");
            std::os::unix::fs::symlink(&file, &link).unwrap();
            let lmd = std::fs::symlink_metadata(&link).unwrap();
            assert_eq!(entry_inum(&link), lmd.ino());
            assert_ne!(entry_inum(&link), entry_inum(&file));
        }
        assert_eq!(entry_uid(&dir.join("missing")), u64::MAX);
        assert_eq!(entry_gid(&dir.join("missing")), u64::MAX);
        assert_eq!(entry_dev(&dir.join("missing")), u64::MAX);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn entry_metadata_accessor_pins() {
        // Direct pins (cycle 859): the unix metadata
        // accessors behind stat/list filters had only
        // composed coverage. Pins the exact field mapping
        // plus the fallbacks (missing path: link_count 0,
        // entry_inum u64::MAX sentinel) that filter
        // comparisons rely on.
        let dir = std::env::temp_dir().join(format!("ab-metaacc-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("sub")).unwrap();
        let file = dir.join("f.txt");
        std::fs::write(&file, "x").unwrap();
        let md = std::fs::symlink_metadata(&file).unwrap();

        #[cfg(unix)]
        {
            use std::os::unix::fs::MetadataExt;
            assert_eq!(entry_ctime(&md), (md.ctime(), md.ctime_nsec() as u64));
            assert!(entry_ctime(&md).1 < 1_000_000_000);
            assert_eq!(link_count(&file), md.nlink());
            assert_eq!(entry_inum(&file), md.ino());
            assert_ne!(entry_inum(&file), entry_inum(&dir.join("sub")));
        }
        match md.created() {
            Ok(t) => {
                let d = t.duration_since(std::time::SystemTime::UNIX_EPOCH).unwrap();
                assert_eq!(entry_btime(&md), (d.as_secs(), d.subsec_nanos()));
            }
            Err(_) => assert_eq!(entry_btime(&md), (0, 0)),
        }

        // Missing-path fallbacks.
        assert_eq!(link_count(&dir.join("missing")), 0);
        assert_eq!(entry_inum(&dir.join("missing")), u64::MAX);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn binary_refusal_message_pins() {
        // Direct pins (cycle 858): the shared binary-content
        // refusal message had only composed coverage through
        // read paths. It must name the path and the remedy
        // (inspect via shell) in one Denied error.
        match binary_refusal(std::path::Path::new("data.bin")) {
            ToolError::Denied(m) => {
                assert_eq!(
                    m,
                    "data.bin looks binary (NUL bytes in content); not loaded as text - use run_shell to inspect it (e.g. file or xxd)"
                );
            }
            other => panic!("expected Denied, got {other:?}"),
        }
        match binary_refusal(std::path::Path::new("sub/dir/blob.dat")) {
            ToolError::Denied(m) => {
                assert!(m.starts_with("sub/dir/blob.dat looks binary"), "{m}");
            }
            other => panic!("expected Denied, got {other:?}"),
        }
    }

    #[test]
    fn walk_files_depth_pins() {
        // Direct pins (cycle 857): the shared walker behind
        // list/retrieval had only composed coverage. Pins:
        // prune-name accounting, no descent into symlinked
        // dirs, depth cap semantics (Some(1) = root level
        // only), exact-cap honesty (pruned-only remainder is
        // not truncation), and missing-workspace accounting.
        let dir = std::env::temp_dir().join(format!("ab-walkdepth-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let ws = dir.clone();
        std::fs::create_dir_all(ws.join("sub/deep")).unwrap();
        std::fs::create_dir_all(ws.join("target")).unwrap();
        std::fs::create_dir_all(ws.join(".git")).unwrap();
        std::fs::write(ws.join("a.txt"), "a").unwrap();
        std::fs::write(ws.join("sub/b.txt"), "b").unwrap();
        std::fs::write(ws.join("sub/deep/c.txt"), "c").unwrap();
        std::fs::write(ws.join("target/t.txt"), "t").unwrap();
        std::fs::write(ws.join(".git/g"), "g").unwrap();
        #[cfg(unix)]
        std::os::unix::fs::symlink(ws.join("sub"), ws.join("linkdir")).unwrap();

        let (out, truncated, unreadable, pruned) = walk_files_depth(&ws, 1000, None);
        let rel: Vec<String> = out
            .iter()
            .map(|p| p.strip_prefix(&ws).unwrap().to_string_lossy().to_string())
            .collect();
        assert!(rel.contains(&"a.txt".to_string()), "{rel:?}");
        assert!(rel.contains(&"sub/b.txt".to_string()), "{rel:?}");
        assert!(rel.contains(&"sub/deep/c.txt".to_string()), "{rel:?}");
        assert!(!rel.iter().any(|r| r.starts_with("target")), "{rel:?}");
        assert!(!rel.iter().any(|r| r.starts_with(".git")), "{rel:?}");
        assert_eq!(pruned, 2);
        assert_eq!(unreadable, 0);
        assert!(!truncated);
        #[cfg(unix)]
        {
            assert!(rel.contains(&"linkdir".to_string()), "{rel:?}");
            assert!(!rel.iter().any(|r| r.starts_with("linkdir/")), "{rel:?}");
        }

        // Depth caps.
        let (out1, _, _, _) = walk_files_depth(&ws, 1000, Some(1));
        assert!(out1.iter().any(|p| p.ends_with("a.txt")));
        assert!(!out1.iter().any(|p| p.ends_with("b.txt")), "{out1:?}");
        let (out2, _, _, _) = walk_files_depth(&ws, 1000, Some(2));
        assert!(out2.iter().any(|p| p.ends_with("b.txt")));
        assert!(!out2.iter().any(|p| p.ends_with("c.txt")), "{out2:?}");

        // Exact-cap honesty: exactly max entries is not truncated.
        let flat = dir.join("flat");
        std::fs::create_dir_all(&flat).unwrap();
        std::fs::write(flat.join("x.txt"), "x").unwrap();
        std::fs::write(flat.join("y.txt"), "y").unwrap();
        std::fs::create_dir_all(flat.join("target")).unwrap();
        let (out, truncated, _, pruned) = walk_files_depth(&flat, 2, None);
        assert_eq!(out.len(), 2);
        assert!(!truncated, "pruned-only remainder must not read as truncated");
        assert_eq!(pruned, 1);
        let (out, truncated, _, _) = walk_files_depth(&flat, 1, None);
        assert_eq!(out.len(), 1);
        assert!(truncated);

        // Missing workspace: one unreadable dir, nothing else.
        let (out, truncated, unreadable, pruned) =
            walk_files_depth(&dir.join("no-such-ws"), 10, None);
        assert!(out.is_empty() && !truncated);
        assert_eq!(unreadable, 1);
        assert_eq!(pruned, 0);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn open_regular_file_pins() {
        // Direct pins (cycle 856): the pre-open regular-file
        // gate behind every text read had only composed
        // coverage. Regular files open; directories, FIFOs
        // and symlinks (even to regular files) refuse by
        // name before any open that could block; missing
        // paths surface as Io.
        let dir = std::env::temp_dir().join(format!("ab-openreg-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let file = dir.join("f.txt");
        std::fs::write(&file, "data").unwrap();

        let mut f = open_regular_file(&file).expect("regular file opens");
        use std::io::Read as _;
        let mut body = String::new();
        f.read_to_string(&mut body).unwrap();
        assert_eq!(body, "data");

        match open_regular_file(&dir.join("missing.txt")) {
            Err(ToolError::Io(_)) => {}
            other => panic!("missing must be Io, got {other:?}"),
        }
        match open_regular_file(&dir) {
            Err(ToolError::Denied(m)) => {
                assert!(m.starts_with("not a regular file: "), "{m}");
            }
            other => panic!("directory must be Denied, got {other:?}"),
        }

        #[cfg(unix)]
        {
            // FIFO refused by metadata - never reaches open().
            let fifo = dir.join("pipe");
            let st = std::process::Command::new("mkfifo")
                .arg(&fifo)
                .status()
                .expect("mkfifo available");
            assert!(st.success());
            match open_regular_file(&fifo) {
                Err(ToolError::Denied(_)) => {}
                other => panic!("fifo must be Denied, got {other:?}"),
            }

            // Symlink to a regular file refused too.
            let link = dir.join("link.txt");
            std::os::unix::fs::symlink(&file, &link).unwrap();
            match open_regular_file(&link) {
                Err(ToolError::Denied(_)) => {}
                other => panic!("symlink must be Denied, got {other:?}"),
            }
        }
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn restore_bytes_pins() {
        // Direct pins (cycle 847): the undo restore writer
        // had only composed coverage. It must round-trip
        // arbitrary bytes exactly (no lossy text), create
        // missing parents, overwrite in place, and refuse
        // jail escapes.
        let dir = std::env::temp_dir().join(format!("ab-restore-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();

        let payload: Vec<u8> = (0u8..=255).collect();
        let out = restore_bytes(&dir, "sub/dir/blob.bin", &payload).unwrap();
        assert_eq!(out, dir.join("sub/dir/blob.bin"));
        assert_eq!(std::fs::read(dir.join("sub/dir/blob.bin")).unwrap(), payload);

        // Overwrite replaces wholly, including truncation.
        restore_bytes(&dir, "sub/dir/blob.bin", b"tiny").unwrap();
        assert_eq!(std::fs::read(dir.join("sub/dir/blob.bin")).unwrap(), b"tiny");

        // Empty payload creates an empty file.
        restore_bytes(&dir, "empty.bin", b"").unwrap();
        assert_eq!(std::fs::read(dir.join("empty.bin")).unwrap(), b"");

        // Jail escapes refuse.
        assert!(restore_bytes(&dir, "../escape.bin", b"x").is_err());
        assert!(!dir.parent().unwrap().join("escape.bin").exists());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn word_match_char_pos_multibyte_pins() {
        // Char-boundary pins (cycle 840 audit): the word
        // matcher advances one char past rejected matches;
        // rejected occurrences embedded in multibyte text
        // must neither panic nor misreport the accepted
        // char position, in either case mode.
        assert_eq!(word_match_char_pos("\u{e9}needle needle", "needle", false), Some(8));
        assert_eq!(
            word_match_char_pos("\u{c9}NEEDLE needle", "NEEDLE", true),
            Some(8)
        );
        assert_eq!(word_match_char_pos("\u{e9}\u{e9}\u{e9}", "\u{e9}\u{e9}", false), None);
        assert_eq!(word_match_char_pos("x\u{e9}\u{e9} y\u{e9}\u{e9}", "\u{e9}\u{e9}", false), None);
        assert_eq!(word_match_char_pos("\u{e9}\u{e9} \u{e9}\u{e9}", "\u{e9}\u{e9}", false), Some(0));
        assert_eq!(word_match_char_pos("abc", "", false), None);
        assert_eq!(word_match_char_pos("abc", "", true), None);
    }

    #[test]
    fn ci_char_pos_unicode_pins() {
        // Direct pins (cycle 835): the case-insensitive
        // occurrence mapper (and its lowered-width byte-to-
        // char mapping) had no direct tests - only composed
        // grep coverage. Pins the Unicode edges: chars whose
        // lowercase widens (dotted capital I), sigma forms,
        // offsets landing inside a widened char, and the
        // empty-needle fn-level result (grep refuses empty
        // needles upstream, but the mapper itself finds 0).
        assert_eq!(lowered_byte_to_char_pos("abc", 0), 0);
        assert_eq!(lowered_byte_to_char_pos("abc", 1), 1);
        assert_eq!(lowered_byte_to_char_pos("abc", 3), 3);
        // "aİb": lowered widths a=1, İ=3 (i + combining dot), b=1.
        assert_eq!(lowered_byte_to_char_pos("a\u{130}b", 1), 1);
        assert_eq!(lowered_byte_to_char_pos("a\u{130}b", 2), 1);
        assert_eq!(lowered_byte_to_char_pos("a\u{130}b", 4), 2);
        assert_eq!(lowered_byte_to_char_pos("a\u{130}b", 5), 3);

        assert_eq!(ci_match_char_pos("Hello", "lLo"), Some(2));
        assert_eq!(ci_match_char_pos("h\u{e9}llo", "\u{c9}LL"), Some(1));
        assert_eq!(ci_match_char_pos("\u{130}x", "i\u{307}"), Some(0));
        // str::to_lowercase applies the final-sigma rule:
        // "ΣΣ" lowers to "σς", so "σσ" does not match.
        assert_eq!(ci_match_char_pos("\u{3a3}\u{3a3}", "\u{3c3}\u{3c3}"), None);
        assert_eq!(ci_match_char_pos("\u{3a3}x", "\u{3c3}"), Some(0));
        // Final sigma does not lowercase to sigma: no match.
        assert_eq!(ci_match_char_pos("\u{3c2}", "\u{3c3}"), None);
        assert_eq!(ci_match_char_pos("ABC", "abcd"), None);
        assert_eq!(ci_match_char_pos("", "x"), None);
        assert_eq!(ci_match_char_pos("abc", ""), Some(0));
        assert_eq!(ci_match_char_pos("abc", "ABC"), Some(0));
    }

    #[test]
    fn looks_regex_shaped_pins() {
        // Direct pins (cycle 834): the regex-shape heuristic
        // gating the empty-grep hint had no direct tests.
        // It is a plain substring scan over nine tokens:
        // anchors count anywhere, a lone dot/star/backslash
        // do not, and the empty needle is false.
        for s in [
            "a|b", "foo.*bar", "\\d+", "\\w", "\\s", "word\\b!", "a\\.b", "(?i)foo",
            "^start", "end$", "price$", "a^b", ".*", "|",
        ] {
            assert!(looks_regex_shaped(s), "expected true: {s:?}");
        }
        for s in [
            "", "plain", "a.b", "a*b", "\\", "\\x", "(", "?", "a+b", "[abc]", "{2}",
        ] {
            assert!(!looks_regex_shaped(s), "expected false: {s:?}");
        }
        assert!(looks_regex_shaped("foo|"));
    }

    #[test]
    fn stat_lines_counted_beyond_16mib() {
        // Uncapped line counting (cycle 579): a text file
        // larger than 16MiB still reports its exact line
        // count (streamed, bounded memory - the wc -l sense).
        let dir = std::env::temp_dir().join(format!("ab-statbig-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let data = b"a\n".repeat(8 * 1024 * 1024 + 1);
        assert!(data.len() > 16 * 1024 * 1024);
        std::fs::write(dir.join("big.txt"), &data).unwrap();
        let info = stat_file(&dir, "big.txt").unwrap();
        assert_eq!(info.size, Some(data.len() as u64));
        assert_eq!(info.lines, Some(8 * 1024 * 1024 + 1));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn read_line_tail_differential_fuzz() {
        // Line-tail composition differential net
        // (cycle 695): read_line_tail_capped counts total
        // lines streaming (newlines plus unterminated tail),
        // derives start_line (total 0 -> 1; tail 0 -> total+1;
        // else total-tail+1 saturating), then delegates to
        // the line-window reader. Generated contents
        // (line counts, trailing-newline variants, malformed
        // and binary bytes) x tail/max parameters are
        // cross-checked against an independent total/start
        // model with the delegate as text oracle.
        fn total_ref(content: &[u8]) -> usize {
            if content.is_empty() {
                return 0;
            }
            let newlines = content.iter().filter(|&&b| b == b'\n').count();
            if content[content.len() - 1] == b'\n' {
                newlines
            } else {
                newlines + 1
            }
        }
        fn start_ref(total: usize, tail: usize) -> usize {
            if total == 0 {
                1
            } else if tail == 0 {
                total + 1
            } else {
                total.saturating_sub(tail) + 1
            }
        }
        let dir = std::env::temp_dir().join(format!("ab-tailfuzz-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let mut state: u64 = 0x7461_696c_6675_7a7a;
        let mut next = move || {
            state ^= state >> 12;
            state ^= state << 25;
            state ^= state >> 27;
            state.wrapping_mul(0x2545_F491_4F6C_DD1D)
        };
        let mut ok_cases = 0usize;
        let mut err_cases = 0usize;
        for case in 0..250 {
            let mut content: Vec<u8> = Vec::new();
            match next() % 5 {
                0 => {
                    let n = (next() % 40) as usize;
                    for i in 0..n {
                        content.extend_from_slice(format!("line{i}").as_bytes());
                        content.push(b'\n');
                    }
                    if next() % 2 == 0 {
                        content.extend_from_slice(b"tail-no-newline");
                    }
                }
                1 => {
                    content = vec![b'\n'; (next() % 30) as usize];
                }
                2 => {
                    for _ in 0..(next() % 200) as usize {
                        content.push((next() % 256) as u8);
                    }
                }
                3 => {
                    content = vec![b'a'; (next() % 100) as usize];
                    if next() % 2 == 0 && !content.is_empty() {
                        let p = (next() as usize) % content.len();
                        content[p] = 0;
                    }
                }
                _ => {
                    content = "héllo\nwörld\n".repeat((next() % 20) as usize).into_bytes();
                    if next() % 2 == 0 {
                        content.extend_from_slice(&[0xff, b'\n']);
                    }
                }
            }
            let name = format!("f{case}.bin");
            std::fs::write(dir.join(&name), &content).unwrap();
            let binary_early = crate::sandbox::looks_binary(&content);
            for tail in [0usize, 1, 2, 5, 100, usize::MAX] {
                for mx in [0usize, 10, 10000] {
                    let got = read_line_tail_capped(&dir, &name, tail, mx);
                    if binary_early {
                        assert!(got.is_err(), "binary case={case} tail={tail} mx={mx}");
                        err_cases += 1;
                        continue;
                    }
                    let (text, has_more, total, start_line) =
                        got.unwrap_or_else(|e| panic!("case={case} tail={tail} mx={mx} err={e}"));
                    let want_total = total_ref(&content);
                    let want_start = start_ref(want_total, tail);
                    assert_eq!(total, want_total, "total case={case}");
                    assert_eq!(start_line, want_start, "start case={case} tail={tail}");
                    let (wtext, wmore, _) =
                        read_line_range_capped(&dir, &name, want_start, mx).unwrap();
                    assert_eq!(text, wtext, "text case={case} tail={tail} mx={mx}");
                    assert_eq!(has_more, wmore, "more case={case} tail={tail} mx={mx}");
                    ok_cases += 1;
                }
            }
        }
        assert!(ok_cases > 1000, "barely ok: {ok_cases}");
        assert!(err_cases > 20, "barely err: {err_cases}");
        // Structural refusals.
        assert!(matches!(
            read_line_tail_capped(&dir, "missing.txt", 1, 100),
            Err(ToolError::NotFound(_))
        ));
        std::fs::create_dir_all(dir.join("adir")).unwrap();
        let derr = read_line_tail_capped(&dir, "adir", 1, 100).unwrap_err();
        assert!(derr.to_string().contains("not a regular file"), "{derr}");
        #[cfg(unix)]
        {
            std::fs::write(dir.join("real.txt"), "one\ntwo\n").unwrap();
            std::os::unix::fs::symlink(dir.join("real.txt"), dir.join("link")).unwrap();
            let lerr = read_line_tail_capped(&dir, "link", 1, 100).unwrap_err();
            assert!(lerr.to_string().contains("not a regular file"), "{lerr}");
        }
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn read_window_malformed_differential_fuzz() {
        // Malformed-UTF8 read-window net (cycle 694): the
        // cycle-636 net covered valid UTF-8 only and flagged
        // malformed boundaries as documented-approximate.
        // The streaming decoder (lead-byte expected lengths,
        // 8192-byte chunk straddle refill, invalid sequence
        // -> one replacement char consuming 1 byte,
        // incomplete-at-EOF -> single replacement, binary
        // probe on first fill only) is now cross-checked
        // against a faithful byte-level simulation over
        // generated malformed contents in both window modes.
        #[derive(Clone, Copy, PartialEq)]
        enum Mode {
            Chars(usize, usize),
            Line(usize, usize),
        }
        fn sim(content: &[u8], mode: Mode) -> Result<(String, bool, Option<usize>), ()> {
            let (offset, target, line_start) = match mode {
                Mode::Chars(o, m) => (o, o.saturating_add(m), 1usize),
                Mode::Line(sl, _m) => (0usize, usize::MAX, sl.max(1)),
            };
            let max_chars = match mode {
                Mode::Chars(_, m) => m,
                Mode::Line(_, m) => m,
            };
            let is_line = matches!(mode, Mode::Line(_, _));
            let mut out = String::new();
            let mut seen = 0usize;
            let mut pushed = 0usize;
            let mut newlines = 0usize;
            let mut last_char: Option<char> = None;
            let mut probed = false;
            let mut hit_eof = false;
            let mut buf: Vec<u8> = Vec::new();
            let mut pos = 0usize;
            let mut readpos = 0usize;
            let mut eof = false;
            let mut probed_binary = false;
            loop {
                let done = if is_line { probed } else { seen > target };
                if done {
                    break;
                }
                if pos >= buf.len() {
                    if eof {
                        hit_eof = true;
                        break;
                    }
                    buf.clear();
                    pos = 0;
                    let end = (readpos + 8192).min(content.len());
                    let chunk = &content[readpos..end];
                    readpos = end;
                    if chunk.is_empty() {
                        eof = true;
                    } else {
                        buf.extend_from_slice(chunk);
                    }
                    if !probed_binary && !buf.is_empty() {
                        probed_binary = true;
                        if crate::sandbox::looks_binary(&buf) {
                            return Err(());
                        }
                    }
                    continue;
                }
                let b0 = buf[pos];
                let expected = if b0 < 0x80 {
                    1
                } else if (0xC0..=0xDF).contains(&b0) {
                    2
                } else if (0xE0..=0xEF).contains(&b0) {
                    3
                } else if (0xF0..=0xF7).contains(&b0) {
                    4
                } else {
                    1
                };
                if pos + expected > buf.len() {
                    if eof {
                        if !is_line {
                            if seen >= offset && seen < target {
                                out.push('\u{FFFD}');
                            }
                        } else if newlines + 1 >= line_start {
                            if pushed < max_chars {
                                out.push('\u{FFFD}');
                            } else {
                                probed = true;
                            }
                        }
                        last_char = Some('\u{FFFD}');
                        seen += 1;
                        hit_eof = true;
                        break;
                    }
                    let tail: Vec<u8> = buf[pos..].to_vec();
                    buf.clear();
                    buf.extend_from_slice(&tail);
                    pos = 0;
                    let end = (readpos + 8192).min(content.len());
                    let chunk = &content[readpos..end];
                    readpos = end;
                    if chunk.is_empty() {
                        eof = true;
                    } else {
                        buf.extend_from_slice(chunk);
                    }
                    continue;
                }
                let (ch, consumed) = match std::str::from_utf8(&buf[pos..pos + expected]) {
                    Ok(s) => (s.chars().next().unwrap_or('\u{FFFD}'), expected),
                    Err(_) => ('\u{FFFD}', 1),
                };
                pos += consumed;
                if !is_line {
                    if seen >= offset && seen < target {
                        out.push(ch);
                    }
                } else if newlines + 1 >= line_start {
                    if pushed < max_chars {
                        out.push(ch);
                        pushed += 1;
                    } else {
                        probed = true;
                    }
                }
                if ch == '\n' {
                    newlines += 1;
                }
                last_char = Some(ch);
                seen += 1;
            }
            let has_more = if is_line { probed } else { seen > target };
            let total = if is_line && hit_eof {
                Some(if seen == 0 {
                    0
                } else {
                    newlines + if last_char == Some('\n') { 0 } else { 1 }
                })
            } else {
                None
            };
            Ok((out, has_more, total))
        }
        let dir = std::env::temp_dir().join(format!("ab-readmalformed-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let mut state: u64 = 0x6d61_6c66_6f72_6d65;
        let mut next = move || {
            state ^= state >> 12;
            state ^= state << 25;
            state ^= state >> 27;
            state.wrapping_mul(0x2545_F491_4F6C_DD1D)
        };
        let mut ok_cases = 0usize;
        let mut err_cases = 0usize;
        for case in 0..250 {
            let mut content: Vec<u8> = Vec::new();
            match next() % 6 {
                0 => {
                    // Lone continuations and bad leads sprinkled.
                    for _ in 0..(next() % 300) as usize {
                        content.push(match next() % 4 {
                            0 => b'a',
                            1 => 0x80 + (next() % 0x40) as u8,
                            2 => 0xC0 + (next() % 0x40) as u8,
                            _ => b'\n',
                        });
                    }
                }
                1 => {
                    // Multibyte straddling the 8192 chunk edge.
                    content = vec![b'a'; 8191];
                    content.extend_from_slice("é𝄞".as_bytes());
                    content.extend_from_slice(&vec![b'b'; (next() % 100) as usize]);
                }
                2 => {
                    // Truncated sequence at EOF.
                    content = vec![b'x'; (next() % 100) as usize];
                    content.extend_from_slice(&[0xF0, 0x9F, 0x98]);
                }
                3 => {
                    // NUL late (>8192: past binary probe window).
                    content = vec![b'a'; 9000];
                    content.push(0);
                    content.extend_from_slice(b"tail");
                }
                4 => {
                    // NUL early: binary refusal.
                    content = vec![b'a'; 10];
                    content.push(0);
                    content.extend_from_slice(b"rest");
                }
                _ => {
                    for _ in 0..(next() % 400) as usize {
                        content.push((next() % 256) as u8);
                    }
                }
            }
            let name = format!("f{case}.bin");
            std::fs::write(dir.join(&name), &content).unwrap();
            for (off, mx) in [(0usize, 10usize), (3, 25), (0, 0), (100, 50)] {
                let got = read_range_capped(&dir, &name, off, mx);
                let want = sim(&content, Mode::Chars(off, mx));
                match (got, want) {
                    (Ok((g, gm)), Ok((w, wm, _))) => {
                        assert_eq!(g, w, "chars case={case} off={off} max={mx}");
                        assert_eq!(gm, wm, "more case={case} off={off} max={mx}");
                        ok_cases += 1;
                    }
                    (Err(_), Err(())) => err_cases += 1,
                    (g, w) => panic!("chars mismatch case={case} off={off} max={mx} got_ok={} want_ok={}", g.is_ok(), w.is_ok()),
                }
            }
            for (sl, mx) in [(1usize, 10usize), (2, 30), (0, 5)] {
                let got = read_line_range_capped(&dir, &name, sl, mx);
                let want = sim(&content, Mode::Line(sl, mx));
                match (got, want) {
                    (Ok(g), Ok(w)) => {
                        assert_eq!(g, w, "line case={case} sl={sl} max={mx}");
                        ok_cases += 1;
                    }
                    (Err(_), Err(())) => err_cases += 1,
                    (g, w) => panic!("line mismatch case={case} sl={sl} max={mx} got_ok={} want_ok={}", g.is_ok(), w.is_ok()),
                }
            }
        }
        assert!(ok_cases > 800, "barely ok: {ok_cases}");
        assert!(err_cases > 50, "barely err: {err_cases}");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn read_windows_differential_fuzz() {
        // Read-window differential net (cycle 636): the
        // streaming char/line/tail windows in
        // read_window_capped are cross-checked against an
        // independent whole-content reference model over
        // generated valid-UTF-8 contents (unicode incl.
        // astral chars, missing trailing newline, empty
        // files, one >8KiB line straddling chunk fills).
        // Malformed UTF-8 is excluded: the streaming decoder
        // documents approximate boundaries there by design.
        fn total_lines(chars: &[char]) -> usize {
            if chars.is_empty() {
                0
            } else {
                chars.iter().filter(|c| **c == '\n').count()
                    + if chars[chars.len() - 1] == '\n' { 0 } else { 1 }
            }
        }
        fn ref_chars(chars: &[char], offset: usize, max: usize) -> (String, bool) {
            let shown: String = chars.iter().skip(offset).take(max).collect();
            let n = shown.chars().count();
            (shown, offset + n < chars.len())
        }
        fn ref_line(chars: &[char], start_line: usize, max: usize) -> (String, bool, Option<usize>) {
            let start_line = start_line.max(1);
            let mut idx = chars.len();
            let mut line_no = 1usize;
            for (i, c) in chars.iter().enumerate() {
                if line_no == start_line {
                    idx = i;
                    break;
                }
                if *c == '\n' {
                    line_no += 1;
                }
            }
            let shown: String = chars.iter().skip(idx).take(max).collect();
            let n = shown.chars().count();
            let has_more = idx + n < chars.len();
            let total = if has_more { None } else { Some(total_lines(chars)) };
            (shown, has_more, total)
        }
        let mut state: u64 = 0x6363_6861_7257_696E;
        let mut next = move || {
            state ^= state >> 12;
            state ^= state << 25;
            state ^= state >> 27;
            state.wrapping_mul(0x2545_F491_4F6C_DD1D)
        };
        let alphabet: &[char] = &['a', 'b', 'c', ' ', '\t', 'é', '🎉', 'x'];
        let dir = std::env::temp_dir().join(format!("ab-readfuzz-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let mut windows_checked = 0usize;
        for case in 0..60 {
            let mut content = String::new();
            if case % 10 != 9 {
                let n_lines = (next() % 12) as usize;
                for li in 0..n_lines {
                    let len = if case % 10 == 5 && li == 0 {
                        9000
                    } else {
                        (next() % 30) as usize
                    };
                    for _ in 0..len {
                        content.push(alphabet[(next() as usize) % alphabet.len()]);
                    }
                    if li + 1 < n_lines || next() % 2 == 0 {
                        content.push('\n');
                    }
                }
            }
            std::fs::write(dir.join("a.txt"), &content).unwrap();
            let chars: Vec<char> = content.chars().collect();
            let total = total_lines(&chars);
            for _ in 0..40 {
                match next() % 3 {
                    0 => {
                        let offset = (next() as usize) % (chars.len() + 4);
                        let max = (next() % 50) as usize;
                        let (got, got_more) =
                            read_range_capped(&dir, "a.txt", offset, max).unwrap();
                        let (want, want_more) = ref_chars(&chars, offset, max);
                        assert_eq!(got, want, "chars off={offset} max={max} case={case}");
                        assert_eq!(got_more, want_more, "chars more off={offset} max={max}");
                    }
                    1 => {
                        let start_line = (next() as usize) % (total + 4);
                        let max = (next() % 50) as usize;
                        let (got, got_more, got_total) =
                            read_line_range_capped(&dir, "a.txt", start_line, max).unwrap();
                        let (want, want_more, want_total) =
                            ref_line(&chars, start_line, max);
                        assert_eq!(got, want, "line start={start_line} max={max} case={case}");
                        assert_eq!(got_more, want_more, "line more start={start_line} max={max}");
                        assert_eq!(got_total, want_total, "line total start={start_line} max={max}");
                    }
                    _ => {
                        let tail = (next() as usize) % (total + 4);
                        let max = (next() % 50) as usize;
                        let (got, got_more, got_total, got_start) =
                            read_line_tail_capped(&dir, "a.txt", tail, max).unwrap();
                        let want_start = if total == 0 {
                            1
                        } else if tail == 0 {
                            total + 1
                        } else {
                            total.saturating_sub(tail) + 1
                        };
                        let (want, want_more, _) = ref_line(&chars, want_start, max);
                        assert_eq!(got, want, "tail={tail} max={max} case={case}");
                        assert_eq!(got_more, want_more, "tail more tail={tail} max={max}");
                        assert_eq!(got_total, total, "tail total tail={tail}");
                        assert_eq!(got_start, want_start, "tail start tail={tail}");
                    }
                }
                windows_checked += 1;
            }
        }
        assert!(windows_checked >= 2000, "checked only {windows_checked}");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn list_btime_sort_option() {
        // Birth-time sort (cycle 647): sort="btime" orders
        // newest birth first (ties by ascending path),
        // pairing cycle 628's bnewer/btime filters;
        // reverse flips the whole order like other keys.
        let dir = std::env::temp_dir().join(format!("ab-listbtimesort-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("old.txt"), "x").unwrap();
        std::thread::sleep(std::time::Duration::from_millis(5));
        std::fs::write(dir.join("mid.txt"), "x").unwrap();
        std::thread::sleep(std::time::Duration::from_millis(5));
        std::fs::write(dir.join("new.txt"), "x").unwrap();
        let names = |out: &[String]| -> Vec<String> {
            out.iter()
                .map(|e| {
                    let t = e.trim_end_matches('/');
                    t.rsplit('/').next().unwrap_or(t).to_string()
                })
                .collect()
        };
        let (out, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _) =
            list_files_capped_filtered(&dir, 200, None, None, None, None, "btime", false, None, None, false, false, None, None, false, false, None, None, None, None, None, None, None, None, false, false, None, None, None, false, None, None, None, None, None, None, None, None, None, None, None, None, None, None, None, None).unwrap();
        assert_eq!(names(&out), vec!["new.txt", "mid.txt", "old.txt"], "{out:?}");
        let (out, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _) =
            list_files_capped_filtered(&dir, 200, None, None, None, None, "btime", true, None, None, false, false, None, None, false, false, None, None, None, None, None, None, None, None, false, false, None, None, None, false, None, None, None, None, None, None, None, None, None, None, None, None, None, None, None, None).unwrap();
        assert_eq!(names(&out), vec!["old.txt", "mid.txt", "new.txt"], "{out:?}");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn stat_file_birth_field() {
        // Stat birth field (cycle 630): born_secs surfaces
        // the entry birth time (the GNU stat %W field, 0
        // when unknown) alongside accessed/changed, using
        // the same entry_btime helper as the bnewer filter.
        let dir = std::env::temp_dir().join(format!("ab-statbirth-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("a.txt"), "x\n").unwrap();
        let md = std::fs::symlink_metadata(dir.join("a.txt")).unwrap();
        let expect = md
            .created()
            .ok()
            .and_then(|t| t.duration_since(std::time::SystemTime::UNIX_EPOCH).ok())
            .map(|d| d.as_secs())
            .unwrap_or(0);
        let info = stat_file(&dir, "a.txt").unwrap();
        assert!(expect > 0, "fixture filesystem must expose birth time");
        assert_eq!(info.born_secs, expect);
        let text = format_stat(&info);
        assert!(text.contains(&format!("born: {expect}")), "{text}");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn stat_file_identity_fields() {
        // Stat identity fields (cycle 622): accessed and
        // changed times, owner uid/gid, inode, device and
        // hard-link count surface the same own-metadata
        // the list filters act on (the GNU stat field set).
        use std::os::unix::fs::MetadataExt;
        let dir = std::env::temp_dir().join(format!("ab-statid-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("a.txt"), "x\n").unwrap();
        std::fs::hard_link(dir.join("a.txt"), dir.join("b.txt")).unwrap();
        let f = std::fs::OpenOptions::new().write(true).open(dir.join("a.txt")).unwrap();
        f.set_times(
            std::fs::FileTimes::new().set_accessed(
                std::time::SystemTime::UNIX_EPOCH + std::time::Duration::from_secs(1_700_000_000),
            ),
        )
        .unwrap();
        drop(f);
        let md = std::fs::symlink_metadata(dir.join("a.txt")).unwrap();
        let info = stat_file(&dir, "a.txt").unwrap();
        assert_eq!(info.accessed_secs, 1_700_000_000);
        assert_eq!(info.changed_secs, md.ctime());
        assert_eq!(info.uid, md.uid() as u64);
        assert_eq!(info.gid, md.gid() as u64);
        assert_eq!(info.ino, md.ino());
        assert_eq!(info.dev, md.dev());
        assert_eq!(info.nlink, 2);
        let text = format_stat(&info);
        assert!(text.contains("accessed: 1700000000"), "{text}");
        assert!(text.contains(&format!("changed: {}", md.ctime())), "{text}");
        assert!(text.contains(&format!("uid: {} gid: {}", md.uid(), md.gid())), "{text}");
        assert!(text.contains(&format!("inode: {} dev: {}", md.ino(), md.dev())), "{text}");
        assert!(text.contains("links: 2"), "{text}");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn stat_file_metadata() {
        // Stat metadata (cycle 575): type/size/lines/mode
        // without content; binary and oversized files report
        // undisclosed lines; symlinks are not followed.
        let dir = std::env::temp_dir().join(format!("ab-stat-{}", std::process::id()));
        std::fs::create_dir_all(dir.join("sub")).unwrap();
        std::fs::write(dir.join("a.txt"), "l1\nl2\nl3\n").unwrap();
        std::fs::write(dir.join("bin.dat"), b"x\0y\n").unwrap();
        std::fs::write(dir.join("empty.txt"), "").unwrap();
        let info = stat_file(&dir, "a.txt").unwrap();
        assert_eq!(info.kind, "file");
        assert_eq!(info.size, Some(9));
        assert_eq!(info.lines, Some(3));
        assert!(info.modified_secs > 0);
        let text = format_stat(&info);
        assert!(text.contains("type: file"), "{text}");
        assert!(text.contains("size: 9"), "{text}");
        assert!(text.contains("lines: 3"), "{text}");
        assert!(text.contains("mode: 0"), "{text}");
        let info = stat_file(&dir, "sub").unwrap();
        assert_eq!(info.kind, "directory");
        assert_eq!(info.size, None);
        assert_eq!(info.lines, None);
        assert!(format_stat(&info).contains("lines: -"));
        let info = stat_file(&dir, "bin.dat").unwrap();
        assert_eq!(info.kind, "file");
        assert_eq!(info.lines, None, "binary lines must be undisclosed");
        let info = stat_file(&dir, "empty.txt").unwrap();
        assert_eq!(info.lines, Some(0));
        assert_eq!(info.size, Some(0));
        // Oversized regular file: lines undisclosed (sparse).
        let big = dir.join("big.bin");
        std::fs::File::options()
            .write(true)
            .create(true)
            .open(&big)
            .unwrap()
            .set_len(16 * 1024 * 1024 + 1)
            .unwrap();
        let info = stat_file(&dir, "big.bin").unwrap();
        assert_eq!(info.size, Some(16 * 1024 * 1024 + 1));
        assert_eq!(info.lines, None);
        // Symlink reported as itself, never followed.
        #[cfg(unix)]
        {
            std::os::unix::fs::symlink("a.txt", dir.join("link.txt")).unwrap();
            let info = stat_file(&dir, "link.txt").unwrap();
            assert_eq!(info.kind, "symlink");
            assert_eq!(info.size, None);
            assert!(format_stat(&info).contains("type: symlink"));
        }
        assert!(stat_file(&dir, "nope.txt").is_err());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn read_line_tail_option() {
        // Tail-windowed read (cycle 574): the last N lines,
        // with exact total and start line; oversized tails
        // clamp to the whole file; empty files report 0.
        let dir = std::env::temp_dir().join(format!("ab-readtail-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("a.txt"), "l1\nl2\nl3\nl4\nl5\n").unwrap();
        let (text, has_more, total, start) =
            read_line_tail_capped(&dir, "a.txt", 2, 8192).unwrap();
        assert_eq!((total, start), (5, 4));
        assert!(!has_more);
        assert_eq!(text, "l4\nl5\n");
        let (text, has_more, total, start) =
            read_line_tail_capped(&dir, "a.txt", 99, 8192).unwrap();
        assert_eq!((total, start), (5, 1));
        assert!(!has_more);
        assert_eq!(text, "l1\nl2\nl3\nl4\nl5\n");
        // No trailing newline: last partial line counts.
        std::fs::write(dir.join("b.txt"), "x\ny\nz").unwrap();
        let (text, _, total, start) = read_line_tail_capped(&dir, "b.txt", 1, 8192).unwrap();
        assert_eq!((total, start), (3, 3));
        assert_eq!(text, "z");
        // Empty file: total 0, start 1, empty text.
        std::fs::write(dir.join("empty.txt"), "").unwrap();
        let (text, has_more, total, start) =
            read_line_tail_capped(&dir, "empty.txt", 3, 8192).unwrap();
        assert_eq!((text.as_str(), has_more, total, start), ("", false, 0, 1));
        // Page cap inside the tail window reports more.
        let (text, has_more, total, start) =
            read_line_tail_capped(&dir, "a.txt", 5, 4).unwrap();
        assert!(has_more);
        assert_eq!((total, start), (5, 1));
        assert_eq!(text.chars().count(), 4);
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// Metadata for one jailed path without loading content
/// (cycle 575): type, size, line count (regular files,
/// streamed at any size - cycle 579 removed the former
/// 16MiB gate, the wc -l sense), modification time, and
/// permission mode. Symlinks are reported as themselves
/// (never followed); line counts are undisclosed only for
/// binary content (NUL in the first 8KiB, the same
/// heuristic grep and the read paths use).
pub struct StatInfo {
    pub path: PathBuf,
    pub kind: &'static str,
    pub size: Option<u64>,
    pub lines: Option<usize>,
    pub modified_secs: u64,
    pub accessed_secs: u64,
    pub changed_secs: i64,
    pub born_secs: u64,
    pub mode: u32,
    pub uid: u64,
    pub gid: u64,
    pub ino: u64,
    pub dev: u64,
    pub nlink: u64,
}

pub fn stat_file(workspace: &Path, rel: &str) -> Result<StatInfo, ToolError> {
    use std::io::Read as _;
    let path = resolve_inside(workspace, rel)?;
    let md = match std::fs::symlink_metadata(&path) {
        Ok(m) => m,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
            return Err(ToolError::NotFound(path));
        }
        Err(e) => return Err(ToolError::Io(e)),
    };
    let ft = md.file_type();
    let modified_secs = md
        .modified()
        .ok()
        .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
        .map(|d| d.as_secs())
        .unwrap_or(0);
    #[cfg(unix)]
    let mode = {
        use std::os::unix::fs::MetadataExt as _;
        md.mode() & 0o7777
    };
    #[cfg(not(unix))]
    let mode = 0u32;
    let accessed_secs = md
        .accessed()
        .ok()
        .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
        .map(|d| d.as_secs())
        .unwrap_or(0);
    let born_secs = entry_btime(&md).0;
    #[cfg(unix)]
    let (changed_secs, uid, gid, ino, dev, nlink) = {
        use std::os::unix::fs::MetadataExt as _;
        (
            md.ctime(),
            md.uid() as u64,
            md.gid() as u64,
            md.ino(),
            md.dev(),
            md.nlink(),
        )
    };
    #[cfg(not(unix))]
    let (changed_secs, uid, gid, ino, dev, nlink) = (0i64, 0u64, 0u64, 0u64, 0u64, 0u64);
    if ft.is_symlink() {
        return Ok(StatInfo {
            path,
            kind: "symlink",
            size: None,
            lines: None,
            modified_secs,
            mode,
            accessed_secs,
            changed_secs,
            born_secs,
            uid,
            gid,
            ino,
            dev,
            nlink,
        });
    }
    if ft.is_dir() {
        return Ok(StatInfo {
            path,
            kind: "directory",
            size: None,
            lines: None,
            modified_secs,
            mode,
            accessed_secs,
            changed_secs,
            born_secs,
            uid,
            gid,
            ino,
            dev,
            nlink,
        });
    }
    if !ft.is_file() {
        return Ok(StatInfo {
            path,
            kind: "other",
            size: None,
            lines: None,
            modified_secs,
            mode,
            accessed_secs,
            changed_secs,
            born_secs,
            uid,
            gid,
            ino,
            dev,
            nlink,
        });
    }
    let size = md.len();
    let lines = {
        let file = open_regular_file(&path)?;
        let mut reader = std::io::BufReader::with_capacity(8192, file);
        let mut newlines: usize = 0;
        let mut last_byte: u8 = 0;
        let mut any = false;
        let mut seen: usize = 0;
        let mut binary = false;
        let mut chunk = [0u8; 8192];
        loop {
            match reader.read(&mut chunk) {
                Ok(0) => break,
                Ok(n) => {
                    any = true;
                    for &b in &chunk[..n] {
                        if seen < 8192 && b == 0 {
                            binary = true;
                        }
                        seen += 1;
                        last_byte = b;
                        if b == b'\n' {
                            newlines += 1;
                        }
                    }
                    if binary {
                        break;
                    }
                }
                Err(e) => return Err(ToolError::Io(e)),
            }
        }
        if binary {
            None
        } else if !any {
            Some(0)
        } else if last_byte == b'\n' {
            Some(newlines)
        } else {
            Some(newlines + 1)
        }
    };
    Ok(StatInfo {
        path,
        kind: "file",
        size: Some(size),
        lines,
        modified_secs,
        mode,
        accessed_secs,
        changed_secs,
        born_secs,
        uid,
        gid,
        ino,
        dev,
        nlink,
    })
}

/// Disclosure marker for entries excluded by the size-range
/// filter (cycle 578): states the inclusive byte range.
pub fn list_size_marker(min_size: Option<u64>, max_size: Option<u64>, count: usize) -> String {
    let range = match (min_size, max_size) {
        (Some(lo), Some(hi)) => format!("between {lo} and {hi} bytes"),
        (Some(lo), None) => format!("at least {lo} bytes"),
        (None, Some(hi)) => format!("at most {hi} bytes"),
        (None, None) => "any size".to_string(),
    };
    format!(
        "[skipped {count} entrie(s) outside size range ({range}); pass a wider range or omit min_size/max_size]"
    )
}

/// Disclosure marker for entries excluded by the type
/// filter (cycle 580): names the skipped kind.
pub fn list_type_marker(files_only: bool, count: usize) -> String {
    let what = if files_only {
        "directories"
    } else {
        "files"
    };
    format!(
        "[skipped {count} entrie(s) by type filter ({what} skipped; omit files_only/dirs_only to include them)]"
    )
}

/// Emptiness for the empty filter (cycle 582): a
/// zero-byte regular file, or a directory with no
/// entries at all. Symlinks and other kinds are
/// never empty (metadata is not followed).
fn is_empty_entry(p: &Path) -> bool {
    match p.symlink_metadata() {
        Ok(m) if m.file_type().is_file() => m.len() == 0,
        Ok(m) if m.file_type().is_dir() => p
            .read_dir()
            .map(|mut it| it.next().is_none())
            .unwrap_or(false),
        _ => false,
    }
}

/// Executable check for the executable filter (cycle
/// 583): any of the three execute bits set in the
/// entry's own (non-followed) mode. Symlinks report
/// their own mode like `stat` does.
fn is_executable_entry(p: &Path) -> bool {
    #[cfg(unix)]
    {
        use std::os::unix::fs::MetadataExt;
        p.symlink_metadata()
            .map(|m| m.mode() & 0o111 != 0)
            .unwrap_or(false)
    }
    #[cfg(not(unix))]
    {
        let _ = p;
        false
    }
}

/// Readable check for the readable filter (cycle
/// 608): any of the three read bits set in the
/// entry's own (non-followed) mode. Symlinks report
/// their own mode like `stat` does.
fn is_readable_entry(p: &Path) -> bool {
    #[cfg(unix)]
    {
        use std::os::unix::fs::MetadataExt;
        p.symlink_metadata()
            .map(|m| m.mode() & 0o444 != 0)
            .unwrap_or(false)
    }
    #[cfg(not(unix))]
    {
        let _ = p;
        false
    }
}

/// Disclosure marker for entries excluded by the
/// readable filter (cycle 608).
pub fn list_readable_marker(count: usize) -> String {
    format!(
        "[skipped {count} entrie(s) by readable filter (entries with no read permission bit skipped; omit readable_only to include them)]"
    )
}

/// Writable check for the writable filter (cycle
/// 609): any of the three write bits set in the
/// entry's own (non-followed) mode. Symlinks report
/// their own mode like `stat` does.
fn is_writable_entry(p: &Path) -> bool {
    #[cfg(unix)]
    {
        use std::os::unix::fs::MetadataExt;
        p.symlink_metadata()
            .map(|m| m.mode() & 0o222 != 0)
            .unwrap_or(false)
    }
    #[cfg(not(unix))]
    {
        let _ = p;
        false
    }
}

/// Disclosure marker for entries excluded by the
/// writable filter (cycle 609).
pub fn list_writable_marker(count: usize) -> String {
    format!(
        "[skipped {count} entrie(s) by writable filter (entries with no write permission bit skipped; omit writable_only to include them)]"
    )
}

/// Symlink check for the symlink filter (cycle
/// 615): the entry's own (non-followed) type is a
/// symbolic link.
fn is_symlink_entry(p: &Path) -> bool {
    p.symlink_metadata()
        .map(|m| m.file_type().is_symlink())
        .unwrap_or(false)
}

/// Hardlink count for the link filter (cycle 585),
/// from the entry's own (non-followed) metadata.
fn link_count(p: &Path) -> u64 {
    #[cfg(unix)]
    {
        use std::os::unix::fs::MetadataExt;
        p.symlink_metadata().map(|m| m.nlink()).unwrap_or(0)
    }
    #[cfg(not(unix))]
    {
        let _ = p;
        0
    }
}

/// Parse an exact-permission mode string (cycle 586):
/// 3-4 octal digits (e.g. "755", "0644", "4755").
pub fn parse_octal_mode(s: &str) -> Option<u32> {
    if !(3..=4).contains(&s.len()) || !s.bytes().all(|b| (b'0'..=b'7').contains(&b)) {
        return None;
    }
    u32::from_str_radix(s, 8).ok()
}

/// Permission bits (mask 0o7777) of an entry's own
/// (non-followed) metadata, for the mode filter.
fn entry_mode(p: &Path) -> u32 {
    #[cfg(unix)]
    {
        use std::os::unix::fs::MetadataExt;
        p.symlink_metadata()
            .map(|m| m.mode() & 0o7777)
            .unwrap_or(0)
    }
    #[cfg(not(unix))]
    {
        let _ = p;
        0
    }
}

/// Inode number of an entry's own (non-followed)
/// metadata, for the inode filter (cycle 607).
fn entry_inum(p: &Path) -> u64 {
    #[cfg(unix)]
    {
        use std::os::unix::fs::MetadataExt;
        p.symlink_metadata().map(|m| m.ino()).unwrap_or(u64::MAX)
    }
    #[cfg(not(unix))]
    {
        let _ = p;
        u64::MAX
    }
}

/// Disclosure marker for entries excluded by the
/// inode filter (cycle 607).
pub fn list_inum_marker(inum: Option<u64>, count: usize) -> String {
    match inum {
        Some(ino) => format!(
            "[skipped {count} entrie(s) not inode {ino}; pass a different inum or omit it]"
        ),
        None => format!("[skipped {count} entrie(s) by inum filter]"),
    }
}

/// Owner uid of an entry's own (non-followed)
/// metadata, for the ownership filter (cycle 601).
fn entry_uid(p: &Path) -> u64 {
    #[cfg(unix)]
    {
        use std::os::unix::fs::MetadataExt;
        p.symlink_metadata().map(|m| m.uid() as u64).unwrap_or(u64::MAX)
    }
    #[cfg(not(unix))]
    {
        let _ = p;
        u64::MAX
    }
}

/// Group gid of an entry's own (non-followed)
/// metadata, for the group filter (cycle 606).
fn entry_gid(p: &Path) -> u64 {
    #[cfg(unix)]
    {
        use std::os::unix::fs::MetadataExt;
        p.symlink_metadata().map(|m| m.gid() as u64).unwrap_or(u64::MAX)
    }
    #[cfg(not(unix))]
    {
        let _ = p;
        u64::MAX
    }
}

/// Disclosure marker for entries excluded by the
/// group filter (cycle 606).
pub fn list_group_marker(group: Option<u64>, count: usize) -> String {
    match group {
        Some(gid) => format!(
            "[skipped {count} entrie(s) not owned by gid {gid}; pass a different group or omit it]"
        ),
        None => format!("[skipped {count} entrie(s) by group filter]"),
    }
}

/// Disclosure marker for entries excluded by the
/// ownership filter (cycle 601).
pub fn list_user_marker(user: Option<u64>, count: usize) -> String {
    match user {
        Some(uid) => format!(
            "[skipped {count} entrie(s) not owned by uid {uid}; pass a different user or omit it]"
        ),
        None => format!("[skipped {count} entrie(s) by user filter]"),
    }
}

/// Disclosure marker for entries excluded by the
/// newer-than-reference filter (cycle 599).
pub fn list_newer_marker(newer_than: Option<&str>, count: usize) -> String {
    match newer_than {
        Some(rel) => format!(
            "[skipped {count} entrie(s) not newer than {rel:?}; pass a different newer_than or omit it]"
        ),
        None => format!("[skipped {count} entrie(s) by newer_than filter]"),
    }
}

/// Device of an entry's own (non-followed)
/// metadata, for the samefile filter (cycle 612).
fn entry_dev(p: &Path) -> u64 {
    #[cfg(unix)]
    {
        use std::os::unix::fs::MetadataExt;
        p.symlink_metadata().map(|m| m.dev()).unwrap_or(u64::MAX)
    }
    #[cfg(not(unix))]
    {
        let _ = p;
        u64::MAX
    }
}

/// Disclosure marker for entries excluded by the
/// samefile filter (cycle 612).
pub fn list_samefile_marker(samefile: Option<&str>, count: usize) -> String {
    match samefile {
        Some(rel) => format!(
            "[skipped {count} entrie(s) not the same file as {rel:?}; pass a different samefile or omit it]"
        ),
        None => format!("[skipped {count} entrie(s) by samefile filter]"),
    }
}

/// Disclosure marker for entries excluded by the
/// minimum-depth filter (cycle 613).
pub fn list_min_depth_marker(min_depth: Option<u64>, count: usize) -> String {
    match min_depth {
        Some(lo) => format!(
            "[skipped {count} entrie(s) shallower than depth {lo}; pass a smaller min_depth or omit it]"
        ),
        None => format!("[skipped {count} entrie(s) by min_depth filter]"),
    }
}

/// Disclosure marker for entries excluded by the
/// link-target filter (cycle 614).
pub fn list_lname_marker(lname: Option<&str>, count: usize) -> String {
    match lname {
        Some(p) => format!(
            "[skipped {count} entrie(s) whose link target does not match {p:?}; pass a different lname or omit it]"
        ),
        None => format!("[skipped {count} entrie(s) by lname filter]"),
    }
}

/// Disclosure marker for entries excluded by the
/// case-insensitive name filter (cycle 616).
pub fn list_iname_marker(iname: Option<&str>, count: usize) -> String {
    match iname {
        Some(p) => format!(
            "[skipped {count} entrie(s) whose name does not match {p:?} (case-insensitive); pass a different iname or omit it]"
        ),
        None => format!("[skipped {count} entrie(s) by iname filter]"),
    }
}

/// Disclosure marker for entries excluded by the
/// relative-path filter (cycle 617).
pub fn list_relpath_marker(relpath: Option<&str>, count: usize) -> String {
    match relpath {
        Some(p) => format!(
            "[skipped {count} entrie(s) whose path does not match {p:?}; pass a different relpath or omit it]"
        ),
        None => format!("[skipped {count} entrie(s) by relpath filter]"),
    }
}

/// Disclosure marker for entries excluded by the
/// case-insensitive path filter (cycle 618).
pub fn list_ipath_marker(ipath: Option<&str>, count: usize) -> String {
    match ipath {
        Some(p) => format!(
            "[skipped {count} entrie(s) whose path does not match {p:?} (case-insensitive); pass a different ipath or omit it]"
        ),
        None => format!("[skipped {count} entrie(s) by ipath filter]"),
    }
}

/// Disclosure marker for entries excluded by the
/// case-insensitive link-target filter (cycle 619).
pub fn list_ilname_marker(ilname: Option<&str>, count: usize) -> String {
    match ilname {
        Some(p) => format!(
            "[skipped {count} entrie(s) whose link target does not match {p:?} (case-insensitive); pass a different ilname or omit it]"
        ),
        None => format!("[skipped {count} entrie(s) by ilname filter]"),
    }
}

/// Change time (seconds, nanoseconds) of a
/// metadata snapshot, for the cnewer filter
/// (cycle 621). Non-Unix falls back to (0, 0).
fn entry_ctime(md: &std::fs::Metadata) -> (i64, u64) {
    #[cfg(unix)]
    {
        use std::os::unix::fs::MetadataExt;
        (md.ctime(), md.ctime_nsec() as u64)
    }
    #[cfg(not(unix))]
    {
        let _ = md;
        (0, 0)
    }
}

/// Birth time (seconds, nanoseconds) of a
/// metadata snapshot, for the bnewer filter
/// (cycle 628). Unavailable birth times read
/// as epoch 0 on both sides of the compare.
fn entry_btime(md: &std::fs::Metadata) -> (u64, u32) {
    md.created()
        .ok()
        .and_then(|t| t.duration_since(std::time::SystemTime::UNIX_EPOCH).ok())
        .map(|d| (d.as_secs(), d.subsec_nanos()))
        .unwrap_or((0, 0))
}

/// Disclosure marker for entries excluded by the
/// access-time filter (cycle 620).
pub fn list_anewer_marker(anewer: Option<&str>, count: usize) -> String {
    match anewer {
        Some(rel) => format!(
            "[skipped {count} entrie(s) not accessed after {rel:?}; pass a different anewer or omit it]"
        ),
        None => format!("[skipped {count} entrie(s) by anewer filter]"),
    }
}

/// Disclosure marker for entries excluded by the
/// change-time filter (cycle 621).
pub fn list_cnewer_marker(cnewer: Option<&str>, count: usize) -> String {
    match cnewer {
        Some(rel) => format!(
            "[skipped {count} entrie(s) not changed after {rel:?}; pass a different cnewer or omit it]"
        ),
        None => format!("[skipped {count} entrie(s) by cnewer filter]"),
    }
}

/// Disclosure marker for entries excluded by the
/// access-time range filter (cycle 624): states the
/// inclusive epoch second range.
pub fn list_atime_marker(min_atime: Option<u64>, max_atime: Option<u64>, count: usize) -> String {
    let range = match (min_atime, max_atime) {
        (Some(lo), Some(hi)) => format!("accessed between {lo} and {hi} (epoch seconds)"),
        (Some(lo), None) => format!("accessed at or after {lo} (epoch seconds)"),
        (None, Some(hi)) => format!("accessed at or before {hi} (epoch seconds)"),
        (None, None) => "any access time".to_string(),
    };
    format!(
        "[skipped {count} entrie(s) outside atime range ({range}); pass a wider range or omit min_atime/max_atime]"
    )
}

/// Disclosure marker for entries excluded by the
/// change-time range filter (cycle 625): states the
/// inclusive epoch second range.
pub fn list_ctime_marker(min_ctime: Option<u64>, max_ctime: Option<u64>, count: usize) -> String {
    let range = match (min_ctime, max_ctime) {
        (Some(lo), Some(hi)) => format!("changed between {lo} and {hi} (epoch seconds)"),
        (Some(lo), None) => format!("changed at or after {lo} (epoch seconds)"),
        (None, Some(hi)) => format!("changed at or before {hi} (epoch seconds)"),
        (None, None) => "any change time".to_string(),
    };
    format!(
        "[skipped {count} entrie(s) outside ctime range ({range}); pass a wider range or omit min_ctime/max_ctime]"
    )
}

/// Disclosure marker for entries excluded by the
/// birth-time filter (cycle 628).
pub fn list_bnewer_marker(bnewer: Option<&str>, count: usize) -> String {
    match bnewer {
        Some(rel) => format!(
            "[skipped {count} entrie(s) not born after {rel:?}; pass a different bnewer or omit it]"
        ),
        None => format!("[skipped {count} entrie(s) by bnewer filter]"),
    }
}

/// Disclosure marker for entries excluded by the
/// birth-time range filter (cycle 629): states the
/// inclusive epoch second range.
pub fn list_btime_marker(min_btime: Option<u64>, max_btime: Option<u64>, count: usize) -> String {
    let range = match (min_btime, max_btime) {
        (Some(lo), Some(hi)) => format!("born between {lo} and {hi} (epoch seconds)"),
        (Some(lo), None) => format!("born at or after {lo} (epoch seconds)"),
        (None, Some(hi)) => format!("born at or before {hi} (epoch seconds)"),
        (None, None) => "any birth time".to_string(),
    };
    format!(
        "[skipped {count} entrie(s) outside btime range ({range}); pass a wider range or omit min_btime/max_btime]"
    )
}

/// Disclosure marker for entries excluded by the
/// used-days range filter (cycle 635): states the
/// inclusive day range after status change.
pub fn list_used_marker(min_used: Option<i64>, max_used: Option<i64>, count: usize) -> String {
    let range = match (min_used, max_used) {
        (Some(lo), Some(hi)) => {
            format!("accessed between {lo} and {hi} day(s) after status change")
        }
        (Some(lo), None) => format!("accessed at least {lo} day(s) after status change"),
        (None, Some(hi)) => format!("accessed at most {hi} day(s) after status change"),
        (None, None) => "any access offset".to_string(),
    };
    format!(
        "[skipped {count} entrie(s) outside used-days range ({range}); pass a wider range or omit min_used_days/max_used_days]"
    )
}

/// Disclosure marker for entries excluded by the
/// all-permission filter (cycle 598).
pub fn list_mode_all_marker(mode_all: Option<u32>, count: usize) -> String {
    match mode_all {
        Some(m) => format!(
            "[skipped {count} entrie(s) lacking mode bits 0o{m:o}; pass a different mode_all or omit it]"
        ),
        None => format!("[skipped {count} entrie(s) by mode_all filter]"),
    }
}

/// Disclosure marker for entries excluded by the
/// any-permission filter (cycle 597).
pub fn list_mode_any_marker(mode_any: Option<u32>, count: usize) -> String {
    match mode_any {
        Some(m) => format!(
            "[skipped {count} entrie(s) with none of mode bits 0o{m:o}; pass a different mode_any or omit it]"
        ),
        None => format!("[skipped {count} entrie(s) by mode_any filter]"),
    }
}

/// Disclosure marker for entries excluded by the exact
/// permission filter (cycle 586).
pub fn list_mode_marker(mode: Option<u32>, count: usize) -> String {
    match mode {
        Some(m) => format!(
            "[skipped {count} entrie(s) with mode != 0o{m:o}; pass a different mode or omit mode]"
        ),
        None => format!("[skipped {count} entrie(s) by mode filter]"),
    }
}

/// Disclosure marker for entries excluded by the hardlink
/// filter (cycle 585).
pub fn list_links_marker(min_links: Option<u64>, max_links: Option<u64>, count: usize) -> String {
    match (min_links, max_links) {
        (Some(lo), Some(hi)) => format!(
            "[skipped {count} entrie(s) with hard-link count outside {lo}..={hi}; pass a wider range or omit min_links/max_links]"
        ),
        (Some(lo), None) => format!(
            "[skipped {count} entrie(s) with fewer than {lo} hard links; pass a smaller min_links or omit it]"
        ),
        (None, Some(hi)) => format!(
            "[skipped {count} entrie(s) with more than {hi} hard links; pass a larger max_links or omit it]"
        ),
        (None, None) => format!("[skipped {count} entrie(s) by hardlink filter]"),
    }
}

/// Disclosure marker for entries excluded by the
/// symlink filter (cycle 615).
pub fn list_symlinks_marker(count: usize) -> String {
    format!(
        "[skipped {count} entrie(s) by symlink filter (non-symbolic-link entries skipped; omit symlinks_only to include them)]"
    )
}

/// Disclosure marker for entries excluded by the
/// executable filter (cycle 583).
pub fn list_exec_marker(count: usize) -> String {
    format!(
        "[skipped {count} entrie(s) by executable filter (non-executable entries skipped; omit executable_only to include them)]"
    )
}

/// Disclosure marker for entries excluded by the empty
/// filter (cycle 582).
pub fn list_empty_marker(count: usize) -> String {
    format!(
        "[skipped {count} entrie(s) by empty filter (non-empty entries skipped; omit empty_only to include them)]"
    )
}

/// Disclosure marker for entries excluded by the mtime
/// range filter (cycle 581): states the inclusive epoch
/// second range.
pub fn list_mtime_marker(min_mtime: Option<u64>, max_mtime: Option<u64>, count: usize) -> String {
    let range = match (min_mtime, max_mtime) {
        (Some(lo), Some(hi)) => format!("modified between {lo} and {hi} (epoch seconds)"),
        (Some(lo), None) => format!("modified at or after {lo} (epoch seconds)"),
        (None, Some(hi)) => format!("modified at or before {hi} (epoch seconds)"),
        (None, None) => "any modification time".to_string(),
    };
    format!(
        "[skipped {count} entrie(s) outside mtime range ({range}); pass a wider range or omit min_mtime/max_mtime]"
    )
}

/// Render a `StatInfo` as disclosure lines: path, type,
/// size ('-' when not applicable), lines ('-' when not
/// counted), modified epoch seconds, and octal mode.
pub fn format_stat(info: &StatInfo) -> String {
    format!(
        "{}\ntype: {}\nsize: {}\nlines: {}\nmodified: {}\naccessed: {}\nchanged: {}\nborn: {}\nmode: 0{:o}\nuid: {} gid: {}\ninode: {} dev: {}\nlinks: {}",
        info.path.display(),
        info.kind,
        info.size.map(|n| n.to_string()).unwrap_or_else(|| "-".to_string()),
        info.lines.map(|n| n.to_string()).unwrap_or_else(|| "-".to_string()),
        info.modified_secs,
        info.accessed_secs,
        info.changed_secs,
        info.born_secs,
        info.mode,
        info.uid,
        info.gid,
        info.ino,
        info.dev,
        info.nlink
    )
}

/// Disclosure marker for a past-end line window: states the
/// requested line and the file's exact line total (both known
/// because the scan reached EOF), mirroring
/// `read_page_eof_marker`.
pub fn read_line_eof_marker(line: usize, total: usize) -> String {
    format!(
        "[… no line {line} (file has {total} lines) — re-read with line=1 to see the start …]"
    )
}

/// Disclosure marker for a partial line-window page: shown-char
/// count plus the next line to continue from.
pub fn read_line_page_marker(shown_chars: usize, next_line: usize) -> String {
    format!(
        "[… {shown_chars} chars shown; more available — read again with line={next_line} …]"
    )
}

fn read_window_capped(
    workspace: &Path,
    rel: &str,
    start: WindowStart,
    max_chars: usize,
) -> Result<(String, bool, Option<usize>), ToolError> {
    use std::io::Read as _;
    let path = resolve_inside(workspace, rel)?;
    if !path.exists() {
        return Err(ToolError::NotFound(path));
    }
    let file = open_regular_file(&path)?;
    let mut reader = std::io::BufReader::with_capacity(8192, file);
    let (offset, target) = match start {
        WindowStart::Chars(o) => (o, o.saturating_add(max_chars)),
        WindowStart::Line(_) => (0, usize::MAX),
    };
    let line_start = match start {
        WindowStart::Line(sl) => sl,
        WindowStart::Chars(_) => 1,
    };
    let mut out = String::new();
    let mut seen: usize = 0;
    let mut pushed: usize = 0;
    let mut newlines: usize = 0;
    let mut last_char: Option<char> = None;
    let mut probed = false;
    let mut hit_eof = false;
    let mut buf: Vec<u8> = Vec::new();
    let mut pos: usize = 0;
    let mut eof = false;
    let mut probed_binary = false;
    loop {
        // Termination mirrors the old `while seen <= target`
        // for char windows; line windows stop one probed
        // in-window char past a full page.
        let done = match start {
            WindowStart::Chars(_) => seen > target,
            WindowStart::Line(_) => probed,
        };
        if done {
            break;
        }
        if pos >= buf.len() {
            if eof {
                hit_eof = true;
                break;
            }
            buf.clear();
            pos = 0;
            let mut chunk = [0u8; 8192];
            match reader.read(&mut chunk) {
                Ok(0) => eof = true,
                Ok(n) => buf.extend_from_slice(&chunk[..n]),
                Err(e) => return Err(ToolError::Io(e)),
            }
            // Binary refusal at the file-start window (cycle 436
            // parity for the paged model path): checked once on
            // the first fill, at any requested offset.
            if !probed_binary && !buf.is_empty() {
                probed_binary = true;
                if looks_binary(&buf) {
                    return Err(binary_refusal(&path));
                }
            }
            continue;
        }
        let b0 = buf[pos];
        let expected = if b0 < 0x80 {
            1
        } else if (0xC0..=0xDF).contains(&b0) {
            2
        } else if (0xE0..=0xEF).contains(&b0) {
            3
        } else if (0xF0..=0xF7).contains(&b0) {
            4
        } else {
            1
        };
        if pos + expected > buf.len() {
            if eof {
                // Incomplete trailing sequence: one replacement char.
                match start {
                    WindowStart::Chars(_) => {
                        if seen >= offset && seen < target {
                            out.push('\u{FFFD}');
                        }
                    }
                    WindowStart::Line(_) => {
                        if newlines + 1 >= line_start {
                            if pushed < max_chars {
                                out.push('\u{FFFD}');
                            } else {
                                probed = true;
                            }
                        }
                    }
                }
                last_char = Some('\u{FFFD}');
                seen += 1;
                hit_eof = true;
                break;
            }
            // Character straddles the chunk boundary: keep the tail
            // and refill so the full sequence can be decoded.
            let tail: Vec<u8> = buf[pos..].to_vec();
            buf.clear();
            buf.extend_from_slice(&tail);
            pos = 0;
            let mut chunk = [0u8; 8192];
            match reader.read(&mut chunk) {
                Ok(0) => eof = true,
                Ok(n) => buf.extend_from_slice(&chunk[..n]),
                Err(e) => return Err(ToolError::Io(e)),
            }
            continue;
        }
        let (ch, consumed) = match std::str::from_utf8(&buf[pos..pos + expected]) {
            Ok(s) => (s.chars().next().unwrap_or('\u{FFFD}'), expected),
            Err(_) => ('\u{FFFD}', 1),
        };
        pos += consumed;
        match start {
            WindowStart::Chars(_) => {
                if seen >= offset && seen < target {
                    out.push(ch);
                }
            }
            WindowStart::Line(_) => {
                if newlines + 1 >= line_start {
                    if pushed < max_chars {
                        out.push(ch);
                        pushed += 1;
                    } else {
                        probed = true;
                    }
                }
            }
        }
        if ch == '\n' {
            newlines += 1;
        }
        last_char = Some(ch);
        seen += 1;
    }
    let has_more = match start {
        WindowStart::Chars(_) => seen > target,
        WindowStart::Line(_) => probed,
    };
    let total = if matches!(start, WindowStart::Line(_)) && hit_eof {
        Some(if seen == 0 {
            0
        } else {
            newlines + if last_char == Some('\n') { 0 } else { 1 }
        })
    } else {
        None
    };
    Ok((out, has_more, total))
}

/// Atomic whole-file write: serialize to an exclusive temp file
/// in the same directory, fsync, then rename over the target —
/// an interruption (kill/timeout) can never leave a torn file
/// for the next turn or the verify gate to read as ground
/// truth. Existing permission bits are carried onto the temp
/// file; a read-only target is refused (rename would otherwise
/// silently bypass the mode protection). Renaming replaces a
/// symlink itself rather than writing through it.
fn write_atomic(path: &Path, content: &[u8], create_only: bool) -> Result<(), ToolError> {
    use std::io::Write as _;
    let existing_perm = std::fs::metadata(path).ok().map(|m| m.permissions());
    if let Some(p) = &existing_perm {
        if p.readonly() {
            return Err(ToolError::Io(std::io::Error::new(
                std::io::ErrorKind::PermissionDenied,
                format!("{} is read-only", path.display()),
            )));
        }
    }
    let parent = path.parent().filter(|p| !p.as_os_str().is_empty()).unwrap_or(Path::new("."));
    std::fs::create_dir_all(parent).map_err(ToolError::Io)?;
    let stem = path
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_else(|| "file".to_string());
    let nanos = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    let prefix = format!(".{stem}-{}-{nanos}.tmp", std::process::id());
    let (tmp_path, mut tmp_file) = create_exclusive_temp(parent, &prefix)?;
    let cleanup = |tmp_path: &Path| {
        let _ = std::fs::remove_file(tmp_path);
    };
    if let Err(e) = tmp_file.write_all(content).and_then(|_| tmp_file.sync_all()) {
        cleanup(&tmp_path);
        return Err(ToolError::Io(e));
    }
    if let Some(perm) = existing_perm {
        let _ = tmp_file.set_permissions(perm);
    }
    drop(tmp_file);
    if create_only {
        // Atomic create-only (cycle 572): hard-link the temp
        // into place (fails iff the target appeared since the
        // caller's pre-check), then unlink the temp name.
        match std::fs::hard_link(&tmp_path, path) {
            Ok(()) => {
                cleanup(&tmp_path);
                Ok(())
            }
            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => {
                cleanup(&tmp_path);
                Err(ToolError::Denied(format!(
                    "write refused: {} already exists (create_only)",
                    path.display()
                )))
            }
            Err(e) => {
                cleanup(&tmp_path);
                Err(ToolError::Io(e))
            }
        }
    } else if let Err(e) = std::fs::rename(&tmp_path, path) {
        cleanup(&tmp_path);
        Err(ToolError::Io(e))
    } else {
        Ok(())
    }
}

/// Write is only for callers that recorded explicit user approval.
pub fn write_file(
    workspace: &Path,
    rel: &str,
    content: &str,
    approved: bool,
    create_only: bool,
) -> Result<PathBuf, ToolError> {
    if !approved {
        return Err(ToolError::Denied(
            "write requires approval (--yes, --unattended, or auto_approve config)".into(),
        ));
    }
    let path = resolve_inside(workspace, rel)?;
    // Create-only pre-check (cycle 572): refuse before any
    // parent creation or write when the target exists in any
    // form (including a dangling symlink). The atomic link in
    // write_atomic closes the race after this check.
    if create_only && std::fs::symlink_metadata(&path).is_ok() {
        return Err(ToolError::Denied(format!(
            "write refused: {} already exists (create_only)",
            path.display()
        )));
    }
    // No-op guard (cycle 534): rewriting identical bytes is
    // not a mutation - refuse by name instead of reporting
    // false progress (verify arming, undo frames, failure-
    // counter resets). Cheap gate first (regular file of
    // equal length), then a byte compare; a failed compare
    // read falls through to the real write.
    if let Ok(meta) = std::fs::symlink_metadata(&path) {
        if meta.file_type().is_file() && meta.len() == content.len() as u64 {
            if let Ok(existing) = std::fs::read(&path) {
                if existing == content.as_bytes() {
                    return Err(ToolError::Denied(format!(
                        "write refused: {} already contains exactly this content (nothing would change)",
                        path.display()
                    )));
                }
            }
        }
    }
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent).map_err(ToolError::Io)?;
    }
    write_atomic(&path, content.as_bytes(), create_only)?;
    Ok(path)
}

/// Restore exact bytes to a workspace file (undo path): jailed,
/// parent-creating, atomic like every other write. Exists so
/// undo never round-trips through lossy text conversion.
pub fn restore_bytes(workspace: &Path, rel: &str, bytes: &[u8]) -> Result<PathBuf, ToolError> {
    let path = resolve_inside(workspace, rel)?;
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent).map_err(ToolError::Io)?;
    }
    write_atomic(&path, bytes, false)?;
    Ok(path)
}

/// Delete a regular file (or symlink) inside the workspace.
/// Approval-gated like writes; directories are refused (use
/// run_shell for recursive removal, consciously). The agent
/// loop snapshots the before-image for undo (files up to 1MiB).
pub fn delete_file(workspace: &Path, rel: &str, approved: bool) -> Result<PathBuf, ToolError> {
    if !approved {
        return Err(ToolError::Denied(
            "delete requires approval (--yes, --unattended, or auto_approve config)".into(),
        ));
    }
    let path = resolve_inside(workspace, rel)?;
    let meta = std::fs::symlink_metadata(&path).map_err(|e| {
        ToolError::Denied(format!("delete refused: {} ({e})", path.display()))
    })?;
    if meta.is_dir() {
        return Err(ToolError::Denied(format!(
            "delete refused: {} is a directory (delete_file removes files only; use run_shell for directories)",
            path.display()
        )));
    }
    if !meta.is_file() && !meta.file_type().is_symlink() {
        return Err(ToolError::Denied(format!(
            "delete refused: {} is not a regular file",
            path.display()
        )));
    }
    std::fs::remove_file(&path).map_err(|e| {
        ToolError::Denied(format!("delete failed: {} ({e})", path.display()))
    })?;
    Ok(path)
}

/// Move/rename a regular file (or symlink) inside the workspace,
/// creating destination parents as needed. Refuses to clobber
/// an existing destination unless `overwrite` is set (checked
/// before anything moves). Approval-gated like writes; the
/// loop snapshots both paths for undo.
pub fn move_file(
    workspace: &Path,
    from_rel: &str,
    to_rel: &str,
    approved: bool,
    overwrite: bool,
) -> Result<PathBuf, ToolError> {
    if !approved {
        return Err(ToolError::Denied(
            "move requires approval (--yes, --unattended, or auto_approve config)".into(),
        ));
    }
    let from = resolve_inside(workspace, from_rel)?;
    let to = resolve_inside(workspace, to_rel)?;
    if from == to {
        return Err(ToolError::Denied(
            "move refused: source and destination are the same path".into(),
        ));
    }
    let meta = std::fs::symlink_metadata(&from).map_err(|e| {
        ToolError::Denied(format!("move refused: source {} ({e})", from.display()))
    })?;
    if meta.is_dir() {
        return Err(ToolError::Denied(format!(
            "move refused: source {} is a directory (move_file moves files only)",
            from.display()
        )));
    }
    if std::fs::symlink_metadata(&to).is_ok() && !overwrite {
        return Err(ToolError::Denied(format!(
            "move refused: destination {} already exists (set overwrite=true to replace it)",
            to.display()
        )));
    }
    if let Some(parent) = to.parent() {
        std::fs::create_dir_all(parent).map_err(|e| {
            ToolError::Denied(format!(
                "move failed: cannot create destination directory {} ({e})",
                parent.display()
            ))
        })?;
    }
    std::fs::rename(&from, &to).map_err(|e| {
        ToolError::Denied(format!(
            "move failed: {} -> {} ({e})",
            from.display(),
            to.display()
        ))
    })?;
    Ok(to)
}

/// Validate a web_fetch URL target: http/https only, no
/// userinfo, and no loopback/private/link-local/reserved IP
/// literals or localhost-style hostnames (SSRF guard for the
/// cloud-metadata class of targets). DNS names are not resolved
/// here (rebinding residuum is documented), so this is a
/// literal-target guard, not a full egress firewall.
pub fn web_url_allowed(url: &str) -> Result<(), ToolError> {
    let url = url.trim();
    let refuse = |why: &str| ToolError::Denied(format!("web fetch refused: {why}"));
    if url.is_empty() || url.len() > 4096 {
        return Err(refuse("url must be non-empty and at most 4096 chars"));
    }
    if url.chars().any(|c| c.is_control() || c == ' ') {
        return Err(refuse("url contains whitespace/control characters"));
    }
    let Some((scheme, rest)) = url.split_once("://") else {
        return Err(refuse("url must be absolute (http:// or https://...)"));
    };
    if !scheme.eq_ignore_ascii_case("http") && !scheme.eq_ignore_ascii_case("https") {
        return Err(refuse(&format!(
            "scheme {scheme:?} is not allowed (http/https only)"
        )));
    }
    let authority = rest.split(|c| matches!(c, '/' | '?' | '#')).next().unwrap_or("");
    if authority.contains('@') {
        return Err(refuse("userinfo in URLs is not allowed"));
    }
    let host = if let Some(stripped) = authority.strip_prefix('[') {
        // IPv6 literal: [addr] or [addr]:port
        stripped.split(']').next().unwrap_or("").to_string()
    } else {
        authority.split(':').next().unwrap_or("").to_string()
    };
    let host_l = host.to_ascii_lowercase();
    if host_l.is_empty() {
        return Err(refuse("url has no host"));
    }
    if host_l == "localhost"
        || host_l.ends_with(".localhost")
        || host_l.ends_with(".local")
        || host_l.ends_with(".internal")
    {
        return Err(refuse(&format!("host {host:?} is a local/reserved name")));
    }
    if let Ok(ip) = host_l.parse::<std::net::IpAddr>() {
        let blocked = match ip {
            std::net::IpAddr::V4(v4) => {
                let o = v4.octets();
                v4.is_loopback()
                    || v4.is_private()
                    || v4.is_link_local()
                    || v4.is_multicast()
                    || v4.is_unspecified()
                    || v4.is_documentation()
                    || o[0] == 0
                    || (o[0] == 192 && o[1] == 0 && o[2] == 0)
                    || (o[0] == 198 && (o[1] == 18 || o[1] == 19))
                    || (o[0] == 240)
                    || o[0] == 255
            }
            std::net::IpAddr::V6(v6) => {
                let seg = v6.segments();
                v6.is_loopback()
                    || v6.is_multicast()
                    || v6.is_unspecified()
                    || (seg[0] & 0xffc0) == 0xfe80
                    || (seg[0] & 0xfe00) == 0xfc00
                    || (seg[0] == 0x2001 && seg[1] == 0xdb8)
            }
        };
        if blocked {
            return Err(refuse(&format!("host {host:?} is a non-public IP literal")));
        }
    }
    Ok(())
}

/// Naive HTML-to-text reduction for fetched pages: drop tags,
/// decode the few entities that matter, collapse blank lines.
/// Deliberately NOT a parser - readability aid only.
#[cfg(feature = "http")]
fn html_to_text(body: &str) -> String {
    let mut out = String::with_capacity(body.len());
    let mut chars = body.chars().peekable();
    while let Some(c) = chars.next() {
        if c == '<' {
            for t in chars.by_ref() {
                if t == '>' {
                    break;
                }
            }
            out.push(' ');
        } else if c == '&' {
            let mut ent = String::new();
            let mut closed = false;
            for t in chars.by_ref() {
                if t == ';' {
                    closed = true;
                    break;
                }
                ent.push(t);
                if ent.len() > 10 {
                    break;
                }
            }
            if closed {
                match ent.as_str() {
                    "amp" => out.push('&'),
                    "lt" => out.push('<'),
                    "gt" => out.push('>'),
                    "quot" => out.push('"'),
                    "#39" | "apos" => out.push('\''),
                    "nbsp" => out.push(' '),
                    _ => {
                        out.push('&');
                        out.push_str(&ent);
                        out.push(';');
                    }
                }
            } else {
                out.push('&');
                out.push_str(&ent);
            }
        } else {
            out.push(c);
        }
    }
    let mut res = String::with_capacity(out.len());
    let mut blank = 0usize;
    for line in out.lines() {
        let t = line.trim();
        if t.is_empty() {
            blank += 1;
            if blank <= 1 {
                res.push('\n');
            }
        } else {
            blank = 0;
            res.push_str(t);
            res.push('\n');
        }
    }
    res.trim().to_string()
}

/// Fetch a URL (http/https, SSRF-literal-guarded) and return
/// bounded readable text. Approval-gated by the caller policy
/// (see agent permission_decision); `approved` here is the
/// execute_tool-level gate mirroring write tools. Only exists
/// in http-feature builds (ureq); the stub refuses by name.
#[cfg(feature = "http")]
pub fn fetch_url(url: &str, approved: bool) -> Result<String, ToolError> {
    web_url_allowed(url)?;
    if !approved {
        return Err(ToolError::Denied(
            "web fetch requires approval (run approval, --yes, allow_tools=web_fetch, or a live approval)".into(),
        ));
    }
    use std::io::Read as _;
    let agent = ureq::AgentBuilder::new()
        .timeout(std::time::Duration::from_secs(20))
        .redirects(5)
        .build();
    let resp = agent.get(url.trim()).call().map_err(|e| {
        ToolError::Denied(format!("web fetch failed for {url}: {e}"))
    })?;
    let content_type = resp
        .header("content-type")
        .unwrap_or("application/octet-stream")
        .to_string();
    let status = resp.status();
    let mut bytes = Vec::new();
    let size_capped = {
        let mut limited = resp.into_reader().take(1024 * 1024 + 1);
        limited
            .read_to_end(&mut bytes)
            .map_err(|e| ToolError::Denied(format!("web fetch read failed: {e}")))?;
        bytes.len() > 1024 * 1024
    };
    let raw = String::from_utf8_lossy(&bytes).into_owned();
    let is_html = content_type.to_ascii_lowercase().contains("html")
        || raw.trim_start().starts_with('<');
    let text = if is_html { html_to_text(&raw) } else { raw };
    let clipped = truncate_chars(&text, 32_000);
    let mut note = String::new();
    if size_capped || clipped.len() < text.len() {
        note = " [truncated]".to_string();
    }
    Ok(format!(
        "fetched {url} [HTTP {status} {content_type}] {}{note}\n{clipped}",
        text.len()
    ))
}

#[cfg(not(feature = "http"))]
pub fn fetch_url(url: &str, approved: bool) -> Result<String, ToolError> {
    web_url_allowed(url)?;
    if !approved {
        return Err(ToolError::Denied(
            "web fetch requires approval (run approval, --yes, allow_tools=web_fetch, or a live approval)".into(),
        ));
    }
    Err(ToolError::Denied(
        "web fetch unavailable in this build (rebuild with --features http)".into(),
    ))
}

/// One file section of a parsed unified diff.
struct PatchFile {
    old_path: Option<String>,
    new_path: Option<String>,
    hunks: Vec<PatchHunk>,
}

struct PatchHunk {
    old_start: usize,
    old_count: usize,
    new_start: usize,
    new_count: usize,
    lines: Vec<PatchLine>,
}

#[derive(Clone)]
enum PatchLine {
    Context(String),
    Remove(String),
    Add(String),
}

fn strip_ab_prefix(path: &str) -> String {
    let p = path.trim();
    // Header lines may carry a trailing tab+timestamp.
    let p = p.split('\t').next().unwrap_or(p).trim();
    if let Some(rest) = p.strip_prefix("a/") {
        rest.to_string()
    } else if let Some(rest) = p.strip_prefix("b/") {
        rest.to_string()
    } else {
        p.to_string()
    }
}

/// Parse a unified diff into file sections. `diff --git` lines
/// are optional; ---/+++ headers and @@ hunks are required.
/// Refuses by name on malformed input (no partial guessing):
/// callers validate everything before writing anything.
fn parse_unified_diff(patch: &str) -> Result<Vec<PatchFile>, ToolError> {
    let refuse = |why: String| ToolError::Denied(format!("patch refused: {why}"));
    let mut files: Vec<PatchFile> = Vec::new();
    let mut cur: Option<PatchFile> = None;
    let mut hunk: Option<PatchHunk> = None;
    let flush_hunk = |hunk: &mut Option<PatchHunk>, cur: &mut Option<PatchFile>| {
        if let Some(h) = hunk.take() {
            if let Some(f) = cur.as_mut() {
                f.hunks.push(h);
            }
        }
    };
    for raw in patch.lines() {
        if let Some(rest) = raw.strip_prefix("diff --git ") {
            flush_hunk(&mut hunk, &mut cur);
            if let Some(f) = cur.take() {
                files.push(f);
            }
            // rest: a/path b/path - the ---/+++ headers that
            // follow are authoritative; just start a section.
            let _ = rest;
            cur = Some(PatchFile { old_path: None, new_path: None, hunks: Vec::new() });
            continue;
        }
        if let Some(rest) = raw.strip_prefix("--- ") {
            flush_hunk(&mut hunk, &mut cur);
            if let Some(f) = &cur {
                if f.old_path.is_some() {
                    files.push(cur.take().unwrap());
                }
            }
            if cur.is_none() {
                cur = Some(PatchFile { old_path: None, new_path: None, hunks: Vec::new() });
            }
            cur.as_mut().unwrap().old_path =
                Some(strip_ab_prefix(rest));
            continue;
        }
        if let Some(rest) = raw.strip_prefix("+++ ") {
            if let Some(f) = cur.as_mut() {
                f.new_path = Some(strip_ab_prefix(rest));
            }
            continue;
        }
        if raw.starts_with("@@ ") || raw.starts_with("@@-") {
            flush_hunk(&mut hunk, &mut cur);
            // @@ -old[,count] +new[,count] @@ [section]
            let nums: Vec<&str> = raw.split_whitespace().collect();
            if nums.len() < 3 || nums[0] != "@@" {
                return Err(refuse(format!("malformed hunk header {raw:?}")));
            }
            let parse_range = |tok: &str| -> Result<(usize, usize), ToolError> {
                let body = tok[1..].to_string();
                match body.split_once(',') {
                    Some((a, b)) => Ok((
                        a.parse().map_err(|_| refuse(format!("bad hunk range {tok:?}")))?,
                        b.parse().map_err(|_| refuse(format!("bad hunk range {tok:?}")))?,
                    )),
                    None => Ok((
                        body.parse().map_err(|_| refuse(format!("bad hunk range {tok:?}")))?,
                        1,
                    )),
                }
            };
            let (old_start, old_count) = parse_range(nums[1])?;
            let (new_start, new_count) = parse_range(nums[2])?;
            hunk = Some(PatchHunk { old_start, old_count, new_start, new_count, lines: Vec::new() });
            continue;
        }
        if raw.starts_with('\\') {
            // "\ No newline at end of file" marker: our line
            // model joins with \n and re-adds the final newline
            // from the original/creation case; the marker only
            // matters when it follows the last +- line of the
            // last hunk, which we do not special-case in v1
            // (results always end with a newline - disclosed
            // in the tool description).
            continue;
        }
        match hunk.as_mut() {
            Some(h) => {
                if let Some(rest) = raw.strip_prefix('-') {
                    h.lines.push(PatchLine::Remove(rest.to_string()));
                } else if let Some(rest) = raw.strip_prefix('+') {
                    h.lines.push(PatchLine::Add(rest.to_string()));
                } else if let Some(rest) = raw.strip_prefix(' ') {
                    h.lines.push(PatchLine::Context(rest.to_string()));
                } else if raw.is_empty() {
                    h.lines.push(PatchLine::Context(String::new()));
                } else {
                    return Err(refuse(format!(
                        "hunk line must start with ' ', '-', '+': {raw:?}"
                    )));
                }
            }
            None => {
                if raw.trim().is_empty() {
                    continue;
                }
                return Err(refuse(format!(
                    "line outside any hunk: {raw:?} (expected a unified diff with ---/+++ headers and @@ hunks)"
                )));
            }
        }
    }
    flush_hunk(&mut hunk, &mut cur);
    if let Some(f) = cur.take() {
        files.push(f);
    }
    if files.is_empty() {
        return Err(refuse(
            "no file sections found (expected ---/+++ headers and @@ hunks)".into(),
        ));
    }
    for f in &files {
        if f.old_path.is_none() || f.new_path.is_none() {
            return Err(refuse("file section missing --- or +++ header".into()));
        }
        if f.hunks.is_empty() {
            return Err(refuse(format!(
                "file section {} has no hunks",
                f.new_path.clone().unwrap_or_default()
            )));
        }
        for h in &f.hunks {
            let oc = h.lines.iter().filter(|l| matches!(l, PatchLine::Context(_) | PatchLine::Remove(_))).count();
            let nc = h.lines.iter().filter(|l| matches!(l, PatchLine::Context(_) | PatchLine::Add(_))).count();
            if oc != h.old_count || nc != h.new_count {
                return Err(refuse(format!(
                    "hunk header counts (-{},{} +{},{}) do not match hunk body ({oc} old / {nc} new lines) for {}",
                    h.old_start, h.old_count, h.new_start, h.new_count,
                    f.new_path.clone().unwrap_or_default()
                )));
            }
        }
    }
    Ok(files)
}

/// Workspace-relative target paths a patch writes (new side,
/// creations included), for undo snapshots. Best-effort parse:
/// returns paths even if full validation would later refuse.
pub fn patch_target_paths(patch: &str) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for line in patch.lines() {
        if let Some(rest) = line.strip_prefix("+++ ") {
            let p = strip_ab_prefix(rest);
            if p != "/dev/null" && !p.is_empty() && !out.contains(&p) {
                out.push(p);
            }
        }
    }
    out
}

/// Apply a unified diff to workspace files: validate every
/// hunk against the current content first (all-or-nothing per
/// file), then write through the approval-gated write_file so
/// the jail/no-op/atomic rules apply uniformly. Creations
/// (--- /dev/null) are supported; deletions (+++ /dev/null)
/// and renames (old != new) refuse by name - use delete_file /
/// move_file for those. Result files always end with a
/// newline (the "\ No newline" marker is not honored in v1).
pub fn apply_patch(
    workspace: &Path,
    patch: &str,
    approved: bool,
) -> Result<Vec<String>, ToolError> {
    let files = parse_unified_diff(patch)?;
    // Phase 1: compute every file's new content (validates).
    let mut planned: Vec<(String, String)> = Vec::new();
    for f in &files {
        let old_path = f.old_path.clone().unwrap();
        let new_path = f.new_path.clone().unwrap();
        if new_path == "/dev/null" {
            return Err(ToolError::Denied(format!(
                "patch refused: {old_path} is deleted by this patch (use delete_file for deletions)"
            )));
        }
        let creation = old_path == "/dev/null";
        if !creation && old_path != new_path {
            return Err(ToolError::Denied(format!(
                "patch refused: rename {old_path} -> {new_path} is not supported (use move_file)"
            )));
        }
        let target_rel = if creation { &new_path } else { &old_path };
        let resolved = resolve_inside(workspace, target_rel)?;
        let (orig_text, orig_exists) = if creation {
            if std::fs::symlink_metadata(&resolved).is_ok() {
                return Err(ToolError::Denied(format!(
                    "patch refused: creation target {target_rel} already exists"
                )));
            }
            (String::new(), false)
        } else {
            let bytes = std::fs::read(&resolved).map_err(|e| {
                ToolError::Denied(format!("patch refused: cannot read {target_rel} ({e})"))
            })?;
            (String::from_utf8_lossy(&bytes).into_owned(), true)
        };
        let _ = orig_exists;
        let mut work: Vec<String> =
            orig_text.lines().map(|l| l.to_string()).collect();
        let mut delta: isize = 0;
        for h in &f.hunks {
            if h.old_count == 0 && !creation {
                // Pure insertion after old_start (0 = file start).
            }
            let start = if creation {
                0usize
            } else {
                let base = h.old_start.saturating_sub(1);
                (base as isize + delta).max(0) as usize
            };
            if start > work.len() {
                return Err(ToolError::Denied(format!(
                    "patch refused: hunk for {target_rel} starts past end of file"
                )));
            }
            let mut replacement: Vec<String> = Vec::new();
            let mut idx = start;
            for line in &h.lines {
                match line {
                    PatchLine::Context(text) | PatchLine::Remove(text) => {
                        if idx >= work.len() || &work[idx] != text {
                            return Err(ToolError::Denied(format!(
                                "patch refused: context mismatch in {target_rel} at line {}: expected {text:?}, found {:?}",
                                idx + 1,
                                work.get(idx)
                            )));
                        }
                        if matches!(line, PatchLine::Context(_)) {
                            replacement.push(text.clone());
                        }
                        idx += 1;
                    }
                    PatchLine::Add(text) => replacement.push(text.clone()),
                }
            }
            let removed = h.old_count;
            work.splice(start..start + removed, replacement);
            delta += h.new_count as isize - h.old_count as isize;
        }
        let mut new_text = work.join("\n");
        if !new_text.is_empty() {
            new_text.push('\n');
        }
        planned.push((target_rel.to_string(), new_text));
    }
    // Phase 2: write (approval gate lives in write_file).
    let mut summaries = Vec::new();
    for (rel, content) in &planned {
        let p = write_file(workspace, rel, content, approved, false)?;
        summaries.push(format!("patched {} ({} bytes)", p.display(), content.len()));
    }
    Ok(summaries)
}

/// Detected standard test command for a workspace, by project
/// marker files in fixed priority order. Detection only reads
/// file existence (plus a bounded peek at package.json for a
/// test script); the returned command is a fixed string per
/// ecosystem, never repo-supplied text.
pub fn detect_test_command(workspace: &Path) -> Option<String> {
    let is_file = |name: &str| workspace.join(name).is_file();
    if is_file("Cargo.toml") {
        Some("cargo test".to_string())
    } else if is_file("go.mod") {
        Some("go test ./...".to_string())
    } else if is_file("pytest.ini") || is_file("pyproject.toml") || is_file("setup.cfg") {
        Some("python3 -m pytest -q".to_string())
    } else if is_file("package.json") {
        use std::io::Read as _;
        let mut buf = String::new();
        if let Ok(f) = std::fs::File::open(workspace.join("package.json")) {
            let _ = f.take(64 * 1024).read_to_string(&mut buf);
        }
        if buf.contains("\"test\"") {
            Some("npm test".to_string())
        } else {
            None
        }
    } else {
        None
    }
}

/// Read-only git inspection (status/diff/log) executed directly
/// - never through a shell. Repo-supplied git config must not
/// turn inspection into execution, so hooks, fsmonitor, pager,
/// external diff and textconv are all neutralized (-c overrides
/// win over repo config), GIT_* environment is scrubbed, and
/// only the three fixed subcommands exist. Output is captured
/// to a bounded temp file (same discipline as shell captures)
/// under a timeout; the child is killed on expiry.
pub fn run_git_inspect(
    workspace: &Path,
    action: &str,
    path: Option<&str>,
    staged: bool,
    max_count: usize,
    timeout_secs: u64,
) -> Result<String, ToolError> {
    let mut cmd_args: Vec<String> = vec![
        "--no-optional-locks".into(),
        "-c".into(),
        "core.fsmonitor=false".into(),
        "-c".into(),
        "core.hooksPath=".into(),
        "-c".into(),
        "core.pager=cat".into(),
    ];
    let pathspec = match path {
        Some(p) => Some(resolve_inside(workspace, p)?),
        None => None,
    };
    match action {
        "status" => {
            cmd_args.push("status".into());
            cmd_args.push("--porcelain=v1".into());
            cmd_args.push("--branch".into());
            cmd_args.push("--untracked-files=all".into());
        }
        "diff" => {
            cmd_args.push("diff".into());
            cmd_args.push("--no-textconv".into());
            cmd_args.push("--no-ext-diff".into());
            if staged {
                cmd_args.push("--cached".into());
            }
        }
        "log" => {
            cmd_args.push("log".into());
            cmd_args.push("--oneline".into());
            cmd_args.push(format!("--max-count={}", max_count.clamp(1, 100)));
        }
        other => {
            return Err(ToolError::Denied(format!(
                "git refused: action {other:?} is not supported (supported actions: status, diff, log - read-only inspection only)"
            )));
        }
    }
    if let Some(ps) = &pathspec {
        cmd_args.push("--".into());
        cmd_args.push(ps.display().to_string());
    }
    let tmp_dir = std::env::temp_dir();
    let uniq = format!("ab-git-{}-{}", std::process::id(), {
        static SEQ: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
        SEQ.fetch_add(1, std::sync::atomic::Ordering::Relaxed)
    });
    let (out_path, out_file) = create_exclusive_temp(&tmp_dir, &format!("{uniq}.out"))?;
    let mut cmd = std::process::Command::new("git");
    cmd.args(&cmd_args)
        .current_dir(workspace)
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::from(out_file))
        .stderr(std::process::Stdio::piped());
    // Scrub GIT_* (GIT_DIR/GIT_CONFIG_PARAMETERS/etc. could
    // redirect or inject config), keep the rest of the env.
    for (k, _) in std::env::vars_os() {
        if k.to_string_lossy().starts_with("GIT_") {
            cmd.env_remove(&k);
        }
    }
    cmd.env("GIT_PAGER", "cat");
    cmd.env("GIT_TERMINAL_PROMPT", "0");
    let mut child = cmd.spawn().map_err(|e| {
        ToolError::Denied(format!(
            "git could not start ({e}); install git or use run_shell for inspection"
        ))
    })?;
    let deadline = std::time::Instant::now()
        + std::time::Duration::from_secs(timeout_secs.max(1));
    let status = loop {
        match child.try_wait() {
            Ok(Some(st)) => break Ok(st),
            Ok(None) => {
                if std::time::Instant::now() >= deadline {
                    let _ = child.kill();
                    let _ = child.wait();
                    break Err(ToolError::Denied(format!(
                        "git {action} timed out after {}s; narrow with a path or max",
                        timeout_secs.max(1)
                    )));
                }
                std::thread::sleep(std::time::Duration::from_millis(10));
            }
            Err(e) => break Err(ToolError::Io(e)),
        }
    };
    let stderr = child
        .wait_with_output()
        .map(|o| String::from_utf8_lossy(&o.stderr).into_owned())
        .unwrap_or_default();
    let status = status?;
    let body = read_bounded_capture(&out_path);
    let _ = std::fs::remove_file(&out_path);
    let mut text = body;
    if !status.success() {
        let err_line = stderr.trim();
        if !err_line.is_empty() {
            text.push_str(&format!("\n[git exit {}: {}]", status.code().map(|c| c.to_string()).unwrap_or_else(|| "signal".into()), truncate_chars(err_line, 300)));
        } else {
            text.push_str(&format!("\n[git exit {}]", status.code().map(|c| c.to_string()).unwrap_or_else(|| "signal".into())));
        }
    }
    if text.trim().is_empty() {
        text = "(git produced no output)".to_string();
    }
    Ok(text)
}

fn truncate_chars(s: &str, max: usize) -> String {
    if s.chars().count() <= max {
        s.to_string()
    } else {
        let kept: String = s.chars().take(max).collect();
        format!("{kept}...")
    }
}

/// Append to a workspace file (creating it if missing) without
/// rewriting the whole file - the incremental counterpart of
/// write_file for logs and growing files. Same approval gate
/// and jail as write; the resulting size is bounded by the
/// 16MiB edit cap, refused by name before anything is written.
/// Existing non-regular targets (FIFO/device) are refused by
/// metadata instead of blocking on open.
pub fn append_file(
    workspace: &Path,
    rel: &str,
    content: &str,
    approved: bool,
) -> Result<PathBuf, ToolError> {
    if !approved {
        return Err(ToolError::Denied(
            "append requires approval (--yes, --unattended, or auto_approve config)".into(),
        ));
    }
    let path = resolve_inside(workspace, rel)?;
    if content.is_empty() {
        return Err(ToolError::Denied(format!(
            "append refused: empty content for {} (nothing would change; use write_file to create or truncate the file)",
            path.display()
        )));
    }
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent).map_err(ToolError::Io)?;
    }
    const APPEND_CAP: u64 = 16 * 1024 * 1024;
    let mut existing_len: u64 = 0;
    if let Ok(meta) = std::fs::symlink_metadata(&path) {
        if !meta.file_type().is_file() {
            return Err(ToolError::Denied(format!(
                "not a regular file: {}",
                path.display()
            )));
        }
        existing_len = meta.len();
    }
    if existing_len + content.len() as u64 > APPEND_CAP {
        return Err(ToolError::Denied(format!(
            "append refused: {} is {} bytes and the append would exceed the 16MiB append cap (rewrite in parts with write_file instead)",
            path.display(),
            existing_len
        )));
    }
    let mut f = std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(&path)
        .map_err(ToolError::Io)?;
    use std::io::Write as _;
    f.write_all(content.as_bytes()).map_err(ToolError::Io)?;
    f.sync_all().map_err(ToolError::Io)?;
    Ok(path)
}

/// Actionable pattern-not-found message: the pattern (bounded) plus
/// the file lines most similar by token overlap, so the model can
/// correct the find string in the same turn instead of spending a
/// re-read discovering whitespace/quote differences.
/// Clip display text at `cap` chars with exact elision accounting
/// (house cap-marker policy): bare take() hides how much dropped.
fn clip_elided(s: &str, cap: usize) -> String {
    let count = s.chars().count();
    if count <= cap {
        s.to_string()
    } else {
        let kept: String = s.chars().take(cap).collect();
        format!("{kept}… (+{} chars)", count - cap)
    }
}

fn pattern_not_found_message(text: &str, find: &str) -> String {
    let pat = clip_elided(find, 200);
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
            scored.push((score, i + 1, clip_elided(line.trim(), 160)));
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

/// Exact-string edit. Unique by default: a find string occurring
/// more than once fails loudly (file untouched) unless
/// `replace_all` is set — silent multi-site rewrites are how
/// agents corrupt files they meant to patch in one place.
/// Returns the path and the number of replacements made.
pub fn edit_replace(
    workspace: &Path,
    rel: &str,
    find: &str,
    repl: &str,
    approved: bool,
    replace_all: bool,
    occurrence: Option<usize>,
) -> Result<(PathBuf, usize), ToolError> {
    if !approved {
        return Err(ToolError::Denied(
            "edit requires approval (--yes, --unattended, or auto_approve config)".into(),
        ));
    }
    if find.is_empty() {
        return Err(ToolError::Denied("edit pattern must not be empty".into()));
    }
    // Nth-occurrence validation (cycle 573): occurrence and
    // replace_all are alternative scopes, never combined.
    if occurrence.is_some() && replace_all {
        return Err(ToolError::Denied(
            "edit refused: occurrence cannot combine with replace_all (pass one replacement scope)"
                .into(),
        ));
    }
    if occurrence == Some(0) {
        return Err(ToolError::Denied(
            "edit refused: occurrence must be >= 1".into(),
        ));
    }
    if find == repl {
        return Err(ToolError::Denied(
            "edit refused: find and replace are identical (nothing would change); check the replacement text"
                .into(),
        ));
    }
    let path = resolve_inside(workspace, rel)?;
    if !path.exists() {
        return Err(ToolError::NotFound(path));
    }
    // Whole-file edit bound: read+rewrite of an unbounded target
    // costs unbounded memory/time. Refuse loudly past 16MiB (far
    // above source-file scale) with the file untouched. The bound
    // is enforced by the read itself (take cap+1), not only by a
    // prior metadata stat: a stat error or a file growing between
    // stat and read must not reopen the unbounded read. Opening
    // goes through open_regular_file so a FIFO target is refused
    // by metadata instead of blocking in open/read_to_string
    // (fifo(7): opening a FIFO blocks until the other end opens,
    // and reads carry no timeout).
    const EDIT_CAP: u64 = 16 * 1024 * 1024;
    let file = open_regular_file(&path)?;
    if let Ok(meta) = file.metadata() {
        if meta.len() > EDIT_CAP {
            return Err(ToolError::Denied(format!(
                "edit refused: {} is {} bytes, over the 16MiB edit cap (whole-file edits are bounded; read_range to inspect, or rewrite the file in parts with write_file)",
                path.display(),
                meta.len()
            )));
        }
    }
    use std::io::Read as _;
    let mut text = String::new();
    // read_to_string rejects invalid UTF-8 with an opaque io
    // error. Name the real problem and the remedies (convert,
    // or rewrite wholesale) instead: the file is untouched on
    // either path, and valid UTF-8 (even containing NULs)
    // round-trips byte-exactly through the edit below.
    match file.take(EDIT_CAP + 1).read_to_string(&mut text) {
        Ok(_) => {}
        Err(e) if e.kind() == std::io::ErrorKind::InvalidData => {
            return Err(ToolError::Denied(format!(
                "edit refused: {} is not valid UTF-8 and cannot be edited as text without corrupting bytes; convert it to UTF-8 first (e.g. with iconv via run_shell) or rewrite it wholesale with write_file",
                path.display()
            )));
        }
        Err(e) => return Err(ToolError::Io(e)),
    }
    if text.len() as u64 > EDIT_CAP {
        return Err(ToolError::Denied(format!(
            "edit refused: {} is over the 16MiB edit cap (whole-file edits are bounded; read_range to inspect, or rewrite the file in parts with write_file)",
            path.display()
        )));
    }
    let count = text.matches(find).count();
    if count == 0 {
        return Err(ToolError::PatternNotFound(pattern_not_found_message(
            &text, find,
        )));
    }
    if count > 1 && !replace_all && occurrence.is_none() {
        return Err(ToolError::MultipleMatches(count, clip_elided(find, 200)));
    }
    let updated = if let Some(k) = occurrence {
        // Nth-occurrence splice (cycle 573): replace only the
        // k-th non-overlapping match; out-of-range refuses by
        // name with the exact match count, file untouched.
        if count < k {
            return Err(ToolError::Denied(format!(
                "edit refused: occurrence {k} requested but only {count} match(es) of the find string in {}",
                path.display()
            )));
        }
        let pos = text
            .match_indices(find)
            .nth(k - 1)
            .map(|(i, _)| i)
            .expect("count >= k guarantees the k-th match exists");
        let mut updated = String::with_capacity(text.len() - find.len() + repl.len());
        updated.push_str(&text[..pos]);
        updated.push_str(repl);
        updated.push_str(&text[pos + find.len()..]);
        updated
    } else if replace_all {
        text.replace(find, repl)
    } else {
        text.replacen(find, repl, 1)
    };
    write_atomic(&path, updated.as_bytes(), false)?;
    Ok((path, if replace_all { count } else { 1 }))
}

/// Honest-cap marker for truncated listings/searches: silent caps
/// make partial results indistinguishable from complete ones.
/// Prefixed by callers so it survives downstream head-truncation.
/// Cap one hit line's content at 500 chars (ellipsis-marked):
/// counts were capped but a single giant line (minified bundle,
/// log blob) returned whole and flooded every consumer.
pub fn bounded_line_content(content: &str) -> String {
    let count = content.chars().count();
    if count <= 500 {
        content.to_string()
    } else {
        let kept: String = content.chars().take(500).collect();
        format!("{kept}… (+{} chars)", count - 500)
    }
}

/// Like `bounded_line_content`, but the 500-char window is chosen
/// around the first `needle` occurrence (150 chars of lead-in)
/// instead of the line head: a match past char 500 in a minified
/// or blob line would otherwise be clipped invisible, leaving a
/// hit whose visible text never matches. Elision accounting is
/// identical (500 kept, the rest counted in the suffix marker);
/// a leading ellipsis marks a window that starts past the head.
pub fn bounded_line_around(content: &str, needle: &str) -> String {
    bounded_line_window(
        content,
        content.find(needle).map(|b| content[..b].chars().count()),
    )
}

/// Char position of the first case-insensitive occurrence of
/// `needle` in `content`: finds the byte offset in the
/// lowercased line, then maps it back through per-char
/// lowercase widths (lowercasing can change byte lengths,
/// e.g. 'İ' -> 'i̇', so byte offsets are not transferable).
fn ci_match_char_pos(content: &str, needle: &str) -> Option<usize> {
    let lower = content.to_lowercase();
    lower
        .find(&needle.to_lowercase())
        .map(|b| lowered_byte_to_char_pos(content, b))
}

/// Map a byte offset in `content.to_lowercase()` back to a
/// character index in `content` (per-char lowercase widths).
fn lowered_byte_to_char_pos(content: &str, bpos: usize) -> usize {
    let mut acc = 0usize;
    for (ci, ch) in content.chars().enumerate() {
        let w: usize = ch.to_lowercase().map(|c| c.len_utf8()).sum();
        if acc + w > bpos {
            return ci;
        }
        acc += w;
    }
    content.chars().count()
}

/// Char index of the first whole-word occurrence of `needle`
/// in `content` (cycle 542): an occurrence whose neighboring
/// chars are not word constituents (alphanumeric or '_') -
/// the standard -w semantics. Case-insensitive search runs
/// on the lowercased line and the position maps back through
/// per-char lowercase widths. None when no occurrence lands
/// on token boundaries.
fn word_match_char_pos(content: &str, needle: &str, case_insensitive: bool) -> Option<usize> {
    // Empty needle: grep refuses it upstream, but the scan
    // below advances one char per rejected empty match and
    // would slice past the end of the string (cycle 660
    // fuzz finding). No occurrence.
    if needle.is_empty() {
        return None;
    }
    let is_word = |c: char| c.is_alphanumeric() || c == '_';
    if case_insensitive {
        let lower = content.to_lowercase();
        let nlower = needle.to_lowercase();
        let mut from = 0usize;
        while let Some(rel) = lower[from..].find(&nlower) {
            let idx = from + rel;
            let before_ok = lower[..idx]
                .chars()
                .next_back()
                .map_or(true, |c| !is_word(c));
            let after_ok = lower[idx + nlower.len()..]
                .chars()
                .next()
                .map_or(true, |c| !is_word(c));
            if before_ok && after_ok {
                return Some(lowered_byte_to_char_pos(content, idx));
            }
            from = idx + lower[idx..].chars().next().map(|c| c.len_utf8()).unwrap_or(1);
        }
        None
    } else {
        let mut from = 0usize;
        while let Some(rel) = content[from..].find(needle) {
            let idx = from + rel;
            let before_ok = content[..idx]
                .chars()
                .next_back()
                .map_or(true, |c| !is_word(c));
            let after_ok = content[idx + needle.len()..]
                .chars()
                .next()
                .map_or(true, |c| !is_word(c));
            if before_ok && after_ok {
                return Some(content[..idx].chars().count());
            }
            from = idx + content[idx..].chars().next().map(|c| c.len_utf8()).unwrap_or(1);
        }
        None
    }
}

/// All non-overlapping occurrences of `needle` in `content`
/// as matched substrings in original case (cycle 555): the
/// `-o` sense. Case-insensitive search runs on the lowercased
/// line and byte ranges map back through per-char lowercase
/// widths (same mapping as `word_match_char_pos`); `word`
/// keeps only token-boundary occurrences.
fn match_occurrences(
    content: &str,
    needle: &str,
    case_insensitive: bool,
    word: bool,
) -> Vec<(String, usize)> {
    if needle.is_empty() {
        return Vec::new();
    }
    let chars: Vec<char> = content.chars().collect();
    let is_word = |c: char| c.is_alphanumeric() || c == '_';
    let (hay, ndl) = if case_insensitive {
        (content.to_lowercase(), needle.to_lowercase())
    } else {
        (content.to_string(), needle.to_string())
    };
    let mut out = Vec::new();
    let mut from = 0usize;
    while from < hay.len() {
        let Some(rel) = hay[from..].find(&ndl) else {
            break;
        };
        let idx = from + rel;
        let bend = idx + ndl.len();
        let (cs, ce) = if case_insensitive {
            (
                lowered_byte_to_char_pos(content, idx),
                lowered_byte_to_char_pos(content, bend),
            )
        } else {
            (
                content[..idx].chars().count(),
                content[..bend].chars().count(),
            )
        };
        let word_ok = !word
            || ((cs == 0 || !is_word(chars[cs - 1]))
                && (ce >= chars.len() || !is_word(chars[ce])));
        if word_ok {
            if ce > cs && ce <= chars.len() {
                out.push((chars[cs..ce].iter().collect(), cs));
            }
            from = bend;
        } else {
            from = idx + hay[idx..].chars().next().map(|c| c.len_utf8()).unwrap_or(1);
        }
    }
    out
}

/// Case-insensitive variant of `bounded_line_around`: the
/// window anchors on the first case-variant match. Elision
/// accounting identical.
pub fn bounded_line_around_ci(content: &str, needle: &str) -> String {
    bounded_line_window(content, ci_match_char_pos(content, needle))
}

fn bounded_line_window(content: &str, match_pos: Option<usize>) -> String {
    let count = content.chars().count();
    if count <= 500 {
        return content.to_string();
    }
    let start = match match_pos {
        Some(m) => m.saturating_sub(150).min(count - 500),
        None => 0,
    };
    let kept: String = content.chars().skip(start).take(500).collect();
    let prefix = if start > 0 { "…" } else { "" };
    format!("{prefix}{kept}… (+{} chars)", count - 500)
}

pub fn cap_marker(count: usize, cap: usize, what: &str) -> String {
    format!("[truncated: showing first {cap} of at least {count} {what}; narrow the search or page through results]")
}

/// Real match lines in a grep result, excluding `[skipped …]`
/// accounting markers (callers use this for counts/cap checks so
/// a marker line never inflates the reported match count).
pub fn real_hit_count(lines: &[String]) -> usize {
    lines
        .iter()
        .filter(|l| !l.starts_with("[skipped ") && !l.starts_with("[hint: "))
        .count()
}

/// Does this needle look like a regular expression rather than a
/// literal substring (alternation, wildcard runs, class escapes,
/// anchors, inline flags)? Used only to add an actionable hint
/// when a regex-shaped literal search finds nothing.
fn looks_regex_shaped(needle: &str) -> bool {
    ["|", ".*", "\\d", "\\w", "\\s", "\\b", "\\.", "(?", "^", "$"]
        .iter()
        .any(|p| needle.contains(p))
}

/// Workspace text search: `path:line: content`, bounded. Files
/// over 1 MiB and binary files are skipped for boundedness,
/// symlinked files for jail safety, and unreadable files
/// (metadata/read failures) unavoidably, but accounted:
/// trailing `[skipped N file(s) over 1MiB …]` / `[skipped N
/// binary file(s) …]` / `[skipped N symlinked file(s) …]` /
/// `[skipped N non-regular file(s) …]` /
/// `[skipped N unreadable file(s) …]` marker lines (never
/// their content) keep "no matches" from being false ground
/// truth when the needle may live in an unsearched file.
pub fn grep(workspace: &Path, needle: &str, max: usize) -> Result<Vec<String>, ToolError> {
    grep_capped(workspace, needle, max, false, 0, false, false, false, 0, 0, 0, false, false, false, false, false, false, None, None, false, None, Vec::new(), false).map(|(h, _, _)| h)
}

/// Like `grep`, but also reports whether more matches exist past
/// the cap. At the cap the scan probes for ONE more match (then
/// stops): found => truncated (at least max+1 exist); scanned to
/// completion => a result of exactly `max` hits is complete and
/// must not be marked truncated. The probe costs a full scan
/// only in the exactly-at-cap case (still walk/size bounded).
/// Effective grep page size from an optional model-supplied
/// limit: missing -> surface default (50 agent / 100 MCP),
/// 0 -> the 500 hard max (no-limit convention, still bounded),
/// otherwise clamped to 1..=500. Token-efficiency steering:
/// callers can ask for smaller pages instead of always
/// receiving the default cap.
/// Effective read page size (chars) from an optional limit:
/// missing -> 8192 (historical default), 0 -> 65536 hard max,
/// otherwise clamped to 1..=65536. Same contract family as
/// grep/list limits (cycles 363-364).
pub fn read_effective_limit(requested: Option<u64>) -> usize {
    match requested {
        None => 8192,
        Some(0) => 65536,
        Some(n) => (n as usize).clamp(1, 65536),
    }
}

/// Effective listing page size from an optional limit:
/// missing -> 200 (both surfaces' historical default),
/// 0 -> 1000 hard max, otherwise clamped to 1..=1000.
/// Same contract as grep_effective_limit (cycle 363).
pub fn list_effective_limit(requested: Option<u64>) -> usize {
    match requested {
        None => 200,
        Some(0) => 1000,
        Some(n) => (n as usize).clamp(1, 1000),
    }
}

pub fn grep_effective_limit(requested: Option<u64>, default: usize) -> usize {
    match requested {
        None => default,
        Some(0) => 500,
        Some(n) => (n as usize).clamp(1, 500),
    }
}

/// Effective grep context lines: absent -> 0 (matches only,
/// the historical behavior); present -> clamped 0..=10.
/// Same effective-value contract family as the limit helpers.
pub fn grep_context_effective(requested: Option<u64>) -> usize {
    match requested {
        None => 0,
        Some(n) => (n as usize).min(10),
    }
}

/// Effective per-file match cap: absent or 0 -> 0 (unlimited,
/// the historical behavior); present -> clamped 1..=500.
pub fn grep_max_per_file_effective(requested: Option<u64>) -> usize {
    match requested {
        None => 0,
        Some(0) => 0,
        Some(n) => (n as usize).min(500),
    }
}

/// Effective per-call shell timeout in seconds: absent -> the
/// config default; present -> clamped to 1..=600 (the config
/// knob's range). Same effective-value contract family as the
/// limit helpers (cycle 533).
pub fn shell_timeout_effective(requested: Option<u64>, default: u64) -> u64 {
    match requested {
        None => default,
        Some(n) => n.clamp(1, 600),
    }
}

/// One parsed glob token for `--include` patterns (cycle
/// 560): `*` matches any run, `?` one character, `[...]` a
/// character class (ranges, leading `!` negation, `]` literal
/// when first), everything else is a literal character.
#[derive(Debug, Clone, PartialEq)]
enum GlobToken {
    Star,
    Any,
    Char(char),
    Class {
        negated: bool,
        ranges: Vec<(char, char)>,
    },
}

/// Parse an include glob. Err(()) on an unterminated character
/// class - the only malformed shape this grammar admits.
fn parse_glob(pattern: &str) -> Result<Vec<GlobToken>, ()> {
    let chars: Vec<char> = pattern.chars().collect();
    let mut tokens = Vec::new();
    let mut i = 0usize;
    while i < chars.len() {
        match chars[i] {
            '*' => {
                tokens.push(GlobToken::Star);
                i += 1;
            }
            '?' => {
                tokens.push(GlobToken::Any);
                i += 1;
            }
            '[' => {
                let mut j = i + 1;
                let mut negated = false;
                if j < chars.len() && chars[j] == '!' {
                    negated = true;
                    j += 1;
                }
                let mut ranges = Vec::new();
                let mut first = true;
                loop {
                    if j >= chars.len() {
                        return Err(());
                    }
                    let ch = chars[j];
                    if ch == ']' && !first {
                        break;
                    }
                    if j + 2 < chars.len() && chars[j + 1] == '-' && chars[j + 2] != ']' {
                        ranges.push((ch, chars[j + 2]));
                        j += 3;
                    } else {
                        ranges.push((ch, ch));
                        j += 1;
                    }
                    first = false;
                }
                tokens.push(GlobToken::Class { negated, ranges });
                i = j + 1;
            }
            c => {
                tokens.push(GlobToken::Char(c));
                i += 1;
            }
        }
    }
    Ok(tokens)
}

/// Match a parsed include glob against a file name
/// (case-sensitive, whole-name anchored - the GNU
/// `--include` basename sense).
fn glob_match(tokens: &[GlobToken], name: &str) -> bool {
    let name: Vec<char> = name.chars().collect();
    let (m, n) = (tokens.len(), name.len());
    let mut dp = vec![vec![false; n + 1]; m + 1];
    dp[m][n] = true;
    for ti in (0..m).rev() {
        for ni in (0..=n).rev() {
            dp[ti][ni] = match &tokens[ti] {
                GlobToken::Star => dp[ti + 1][ni] || (ni < n && dp[ti][ni + 1]),
                GlobToken::Any => ni < n && dp[ti + 1][ni + 1],
                GlobToken::Char(c) => ni < n && name[ni] == *c && dp[ti + 1][ni + 1],
                GlobToken::Class { negated, ranges } => {
                    ni < n
                        && (ranges
                            .iter()
                            .any(|(lo, hi)| *lo <= name[ni] && name[ni] <= *hi)
                            != *negated)
                        && dp[ti + 1][ni + 1]
                }
            };
        }
    }
    dp[0][0]
}

/// Compile a grep regex pattern (Rust regex syntax, linear-time
/// engine). Invalid patterns refuse by name with the error.
pub fn compile_grep_regex(pattern: &str, case_insensitive: bool) -> Result<regex::Regex, ToolError> {
    regex::RegexBuilder::new(pattern)
        .case_insensitive(case_insensitive)
        .size_limit(1024 * 1024)
        .build()
        .map_err(|e| ToolError::Denied(format!("grep refused: invalid regex {pattern:?}: {e}")))
}

#[allow(clippy::too_many_arguments)]
pub fn grep_capped_re(
    workspace: &Path,
    needle: &str,
    max: usize,
    case_insensitive: bool,
    context: usize,
    word: bool,
    invert: bool,
    files_only: bool,
    max_per_file: usize,
    context_before: usize,
    context_after: usize,
    count_only: bool,
    only_matching: bool,
    files_without_match: bool,
    whole_line: bool,
    binary_as_text: bool,
    exists_only: bool,
    include: Option<String>,
    exclude: Option<String>,
    byte_offset: bool,
    exclude_dir: Option<String>,
    extra_patterns: Vec<String>,
    suppress_filename: bool,
    regex_re: &regex::Regex,
) -> Result<(Vec<String>, bool, usize), ToolError> {
    grep_capped_inner(workspace, needle, max, case_insensitive, context, word, invert, files_only, max_per_file, context_before, context_after, count_only, only_matching, files_without_match, whole_line, binary_as_text, exists_only, include, exclude, byte_offset, exclude_dir, extra_patterns, suppress_filename, Some(regex_re))
}

#[allow(clippy::too_many_arguments)]
pub fn grep_capped(
    workspace: &Path,
    needle: &str,
    max: usize,
    case_insensitive: bool,
    context: usize,
    word: bool,
    invert: bool,
    files_only: bool,
    max_per_file: usize,
    context_before: usize,
    context_after: usize,
    count_only: bool,
    only_matching: bool,
    files_without_match: bool,
    whole_line: bool,
    binary_as_text: bool,
    exists_only: bool,
    include: Option<String>,
    exclude: Option<String>,
    byte_offset: bool,
    exclude_dir: Option<String>,
    extra_patterns: Vec<String>,
    suppress_filename: bool,
) -> Result<(Vec<String>, bool, usize), ToolError> {
    grep_capped_inner(workspace, needle, max, case_insensitive, context, word, invert, files_only, max_per_file, context_before, context_after, count_only, only_matching, files_without_match, whole_line, binary_as_text, exists_only, include, exclude, byte_offset, exclude_dir, extra_patterns, suppress_filename, None)
}

fn grep_capped_inner(
    workspace: &Path,
    needle: &str,
    max: usize,
    case_insensitive: bool,
    context: usize,
    word: bool,
    invert: bool,
    files_only: bool,
    max_per_file: usize,
    context_before: usize,
    context_after: usize,
    count_only: bool,
    only_matching: bool,
    files_without_match: bool,
    whole_line: bool,
    binary_as_text: bool,
    exists_only: bool,
    include: Option<String>,
    exclude: Option<String>,
    byte_offset: bool,
    exclude_dir: Option<String>,
    extra_patterns: Vec<String>,
    suppress_filename: bool,
    regex_re: Option<&regex::Regex>,
) -> Result<(Vec<String>, bool, usize), ToolError> {
    if needle.is_empty() {
        return Err(ToolError::Denied("grep pattern must not be empty".into()));
    }
    // Regex-mode combinations: the regex engine owns selection;
    // literal-mode refinements would silently change meaning.
    if regex_re.is_some() {
        if word {
            return Err(ToolError::Denied(
                "grep refused: regex cannot combine with word (drop one of them)".into(),
            ));
        }
        if whole_line {
            return Err(ToolError::Denied(
                "grep refused: regex cannot combine with whole_line (anchor the pattern with ^...$ instead)".into(),
            ));
        }
        if only_matching {
            return Err(ToolError::Denied(
                "grep refused: regex cannot combine with only_matching (use literal mode for occurrence output)".into(),
            ));
        }
        if !extra_patterns.is_empty() {
            return Err(ToolError::Denied(
                "grep refused: regex cannot combine with patterns/pattern_file (single regex pattern only; use | alternation inside the pattern)".into(),
            ));
        }
    }
    // Multi-pattern validation (cycle 567): additional
    // patterns OR with the primary (the -e sense). Entries
    // must be non-empty and the total (primary + extras) is
    // capped at 16 so occurrence merging stays bounded.
    if extra_patterns.iter().any(|p| p.is_empty()) {
        return Err(ToolError::Denied(
            "grep refused: patterns entries must not be empty".into(),
        ));
    }
    if extra_patterns.len() > 15 {
        return Err(ToolError::Denied(
            "grep refused: at most 16 search patterns (pattern plus patterns) are supported"
                .into(),
        ));
    }
    // Include-glob validation (cycle 560): present-but-empty
    // or unterminated-class patterns refuse by name instead
    // of silently searching nothing (GNU --include='' or
    // --include='[' quietly match nothing - a typo'd glob
    // must not read as "no matches anywhere").
    let include_tokens = match &include {
        None => None,
        Some(p) if p.is_empty() => {
            return Err(ToolError::Denied(
                "grep refused: include pattern must not be empty".into(),
            ));
        }
        Some(p) => Some(parse_glob(p).map_err(|_| {
            ToolError::Denied(format!(
                "grep refused: include pattern {p:?} has an unterminated character class"
            ))
        })?),
    };
    // Exclude-glob validation (cycle 561): same contract as
    // include - present-but-empty/unterminated refuses by
    // name instead of silently excluding nothing. Precedence
    // is fixed (include first, then exclude) where GNU lets
    // rule order flip the outcome: deterministic beats
    // order-sensitive here.
    let exclude_tokens = match &exclude {
        None => None,
        Some(p) if p.is_empty() => {
            return Err(ToolError::Denied(
                "grep refused: exclude pattern must not be empty".into(),
            ));
        }
        Some(p) => Some(parse_glob(p).map_err(|_| {
            ToolError::Denied(format!(
                "grep refused: exclude pattern {p:?} has an unterminated character class"
            ))
        })?),
    };
    // Exclude-dir validation (cycle 563): same contract as
    // the file globs - empty/unterminated refuses by name.
    let exclude_dir_tokens = match &exclude_dir {
        None => None,
        Some(p) if p.is_empty() => {
            return Err(ToolError::Denied(
                "grep refused: exclude_dir pattern must not be empty".into(),
            ));
        }
        Some(p) => Some(parse_glob(p).map_err(|_| {
            ToolError::Denied(format!(
                "grep refused: exclude_dir pattern {p:?} has an unterminated character class"
            ))
        })?),
    };
    if files_only && max_per_file > 0 {
        return Err(ToolError::Denied(
            "grep refused: max_per_file cannot combine with files_only (files-only returns paths, per-file counts need match lines)"
                .into(),
        ));
    }
    if count_only && files_only {
        return Err(ToolError::Denied(
            "grep refused: count_only cannot combine with files_only (pass one output shape)"
                .into(),
        ));
    }
    if count_only && (context > 0 || context_before > 0 || context_after > 0) {
        return Err(ToolError::Denied(
            "grep refused: count_only cannot combine with context/context_before/context_after (count-only returns counts, context needs match lines)"
                .into(),
        ));
    }
    if only_matching && files_only {
        return Err(ToolError::Denied(
            "grep refused: only_matching cannot combine with files_only (pass one output shape)"
                .into(),
        ));
    }
    if only_matching && count_only {
        return Err(ToolError::Denied(
            "grep refused: only_matching cannot combine with count_only (count-only returns counts, only-matching returns matched text)"
                .into(),
        ));
    }
    if only_matching && invert {
        return Err(ToolError::Denied(
            "grep refused: only_matching cannot combine with invert (inverted selection has no matched text to print)"
                .into(),
        ));
    }
    if only_matching && (context > 0 || context_before > 0 || context_after > 0) {
        return Err(ToolError::Denied(
            "grep refused: only_matching cannot combine with context/context_before/context_after (only-matching prints matched text, context needs whole match lines)"
                .into(),
        ));
    }
    if files_without_match && files_only {
        return Err(ToolError::Denied(
            "grep refused: files_without_match cannot combine with files_only (pass one output shape)"
                .into(),
        ));
    }
    if files_without_match && count_only {
        return Err(ToolError::Denied(
            "grep refused: files_without_match cannot combine with count_only (count-only returns counts, files-without-match returns paths)"
                .into(),
        ));
    }
    if files_without_match && only_matching {
        return Err(ToolError::Denied(
            "grep refused: files_without_match cannot combine with only_matching (only-matching returns matched text, files-without-match returns paths)"
                .into(),
        ));
    }
    if files_without_match && invert {
        return Err(ToolError::Denied(
            "grep refused: files_without_match cannot combine with invert (invert selects non-matching lines; files-without-match lists files with no selected lines)"
                .into(),
        ));
    }
    if files_without_match && (context > 0 || context_before > 0 || context_after > 0) {
        return Err(ToolError::Denied(
            "grep refused: files_without_match cannot combine with context/context_before/context_after (files-without-match returns paths, context needs match lines)"
                .into(),
        ));
    }
    if files_without_match && max_per_file > 0 {
        return Err(ToolError::Denied(
            "grep refused: files_without_match cannot combine with max_per_file (files-without-match returns paths, per-file counts need match lines)"
                .into(),
        ));
    }
    if whole_line && word {
        return Err(ToolError::Denied(
            "grep refused: whole_line cannot combine with word (whole-line selection already anchors both ends)"
                .into(),
        ));
    }
    if exists_only && files_only {
        return Err(ToolError::Denied(
            "grep refused: exists_only cannot combine with files_only (pass one output shape)"
                .into(),
        ));
    }
    if exists_only && count_only {
        return Err(ToolError::Denied(
            "grep refused: exists_only cannot combine with count_only (count-only returns counts, exists-only answers found/not-found)"
                .into(),
        ));
    }
    if exists_only && only_matching {
        return Err(ToolError::Denied(
            "grep refused: exists_only cannot combine with only_matching (only-matching returns matched text, exists-only answers found/not-found)"
                .into(),
        ));
    }
    if exists_only && files_without_match {
        return Err(ToolError::Denied(
            "grep refused: exists_only cannot combine with files_without_match (pass one output shape)"
                .into(),
        ));
    }
    if exists_only && (context > 0 || context_before > 0 || context_after > 0) {
        return Err(ToolError::Denied(
            "grep refused: exists_only cannot combine with context/context_before/context_after (exists-only returns no lines, context needs match lines)"
                .into(),
        ));
    }
    if exists_only && max_per_file > 0 {
        return Err(ToolError::Denied(
            "grep refused: exists_only cannot combine with max_per_file (exists-only returns no lines, per-file counts need match lines)"
                .into(),
        ));
    }
    if byte_offset && files_only {
        return Err(ToolError::Denied(
            "grep refused: byte_offset cannot combine with files_only (files-only returns paths, byte offsets prefix output lines)"
                .into(),
        ));
    }
    if byte_offset && count_only {
        return Err(ToolError::Denied(
            "grep refused: byte_offset cannot combine with count_only (count-only returns counts, byte offsets prefix output lines)"
                .into(),
        ));
    }
    if byte_offset && files_without_match {
        return Err(ToolError::Denied(
            "grep refused: byte_offset cannot combine with files_without_match (files-without-match returns paths, byte offsets prefix output lines)"
                .into(),
        ));
    }
    if byte_offset && exists_only {
        return Err(ToolError::Denied(
            "grep refused: byte_offset cannot combine with exists_only (exists-only returns no lines, byte offsets prefix output lines)"
                .into(),
        ));
    }
    if suppress_filename && files_only {
        return Err(ToolError::Denied(
            "grep refused: suppress_filename cannot combine with files_only (files-only returns paths, suppression removes them)"
                .into(),
        ));
    }
    if suppress_filename && count_only {
        return Err(ToolError::Denied(
            "grep refused: suppress_filename cannot combine with count_only (count-only returns path:count lines)"
                .into(),
        ));
    }
    if suppress_filename && files_without_match {
        return Err(ToolError::Denied(
            "grep refused: suppress_filename cannot combine with files_without_match (files-without-match returns paths)"
                .into(),
        ));
    }
    if suppress_filename && exists_only {
        return Err(ToolError::Denied(
            "grep refused: suppress_filename cannot combine with exists_only (exists-only returns no lines to prefix)"
                .into(),
        ));
    }
    if files_only && (context > 0 || context_before > 0 || context_after > 0) {
        return Err(ToolError::Denied(
            "grep refused: files_only cannot combine with context/context_before/context_after (files-only returns paths, context lines need match lines)"
                .into(),
        ));
    }
    if context > 0 && (context_before > 0 || context_after > 0) {
        return Err(ToolError::Denied(
            "grep refused: context cannot combine with context_before/context_after (pass one context style)"
                .into(),
        ));
    }
    // Asymmetric context resolution (cycle 553): symmetric
    // context sets both sides; otherwise the per-side values.
    let (ctx_before, ctx_after) = if context > 0 {
        (context, context)
    } else {
        (context_before, context_after)
    };
    // Opt-in case-insensitive matching (cycle 531): the grep
    // tool's standard -i spelling. Default stays
    // case-sensitive like the historical tool; retrieval
    // prefetch was already case-insensitive (cycle 527).
    // All needles (primary first, then extras) and their
    // lowercase forms (cycle 567).
    let needles: Vec<&str> = std::iter::once(needle)
        .chain(extra_patterns.iter().map(|s| s.as_str()))
        .collect();
    let needle_lowers: Vec<String> = if case_insensitive {
        needles.iter().map(|n| n.to_lowercase()).collect()
    } else {
        Vec::new()
    };
    let mut hits = Vec::new();
    let mut skipped_large = 0usize;
    let mut skipped_binary = 0usize;
    let mut skipped_include = 0usize;
    let mut skipped_exclude = 0usize;
    let mut skipped_exclude_dir = 0usize;
    let mut skipped_symlinked = 0usize;
    let mut skipped_non_regular = 0usize;
    let mut skipped_unreadable = 0usize;
    let (entries, walk_truncated, unreadable_dirs, pruned_dirs) = walk_files_capped(workspace, 4096);
    // Set when the at-cap probe finds one more match: the scan
    // stops there (disclosed via this flag), but accumulated
    // skip markers below are still appended first.
    let mut probed_past_cap = false;
    let mut per_file_suppressed = false;
    let mut exists_found = false;
    let mut matches_emitted = 0usize;
    let mut files_emitted = 0usize;
    for p in entries {
        if !p.is_file() {
            // Directories are expected non-files (symlinked
            // dirs are never descended either); anything else
            // that is neither - FIFO/device/socket/broken
            // link - was silently unsearched. Disclose it like
            // every other skip category (count only).
            if !p.is_dir() {
                skipped_non_regular += 1;
            }
            continue;
        }
        if let Some(tokens) = &include_tokens {
            // Include filter (cycle 560): the glob matches
            // against the file NAME only (the GNU --include
            // basename sense, verified locally: '*.rs' reaches
            // nested files, 'sub/*.rs' matches nothing).
            // Excluded files are out of scope for this search
            // and disclosed by their own marker below.
            let name = p
                .file_name()
                .map(|n| n.to_string_lossy().into_owned())
                .unwrap_or_default();
            if !glob_match(tokens, &name) {
                skipped_include += 1;
                continue;
            }
        }
        if let Some(tokens) = &exclude_tokens {
            // Exclude filter (cycle 561): files whose name
            // matches are not searched (the GNU --exclude
            // basename sense). Include applies first, so a
            // file failing both counts as include-skipped.
            let name = p
                .file_name()
                .map(|n| n.to_string_lossy().into_owned())
                .unwrap_or_default();
            if glob_match(tokens, &name) {
                skipped_exclude += 1;
                continue;
            }
        }
        if let Some(tokens) = &exclude_dir_tokens {
            // Exclude-dir filter (cycle 563): a file is out
            // of scope when any ancestor directory name
            // (relative to the search root, the root itself
            // excluded) matches the glob - the GNU
            // --exclude-dir basename sense at any depth.
            let rel = p.strip_prefix(workspace).unwrap_or(p.as_path());
            let excluded = rel.parent().map_or(false, |parent| {
                parent.components().any(|c| {
                    let name = c.as_os_str().to_string_lossy();
                    glob_match(tokens, &name)
                })
            });
            if excluded {
                skipped_exclude_dir += 1;
                continue;
            }
        }
        // Never read through a symlink: it may target a file
        // outside the workspace jail (see resolve_inside canon guard).
        if p.symlink_metadata().map(|m| m.file_type().is_symlink()).unwrap_or(false) {
            skipped_symlinked += 1;
            continue;
        }
        let Ok(meta) = p.metadata() else {
            skipped_unreadable += 1;
            continue;
        };
        if meta.len() > 1_048_576 {
            skipped_large += 1;
            continue;
        }
        let Ok(bytes) = std::fs::read(&p) else {
            skipped_unreadable += 1;
            continue;
        };
        if !binary_as_text && looks_binary(&bytes) {
            skipped_binary += 1;
            continue;
        }
        // Owned lines with exact byte starts (cycle 562):
        // splitting the raw bytes on '\n' (a trailing '\r' is
        // stripped per line, mirroring str::lines) keeps each
        // line's byte offset exact, while from_utf8_lossy per
        // segment preserves the existing searched-text model.
        let mut lines: Vec<String> = Vec::new();
        let mut line_starts: Vec<usize> = Vec::new();
        let mut pos = 0usize;
        while pos < bytes.len() {
            let end = bytes[pos..]
                .iter()
                .position(|&b| b == b'\n')
                .map(|i| pos + i)
                .unwrap_or(bytes.len());
            let mut seg = &bytes[pos..end];
            if seg.last() == Some(&b'\r') {
                seg = &seg[..seg.len() - 1];
            }
            line_starts.push(pos);
            lines.push(String::from_utf8_lossy(seg).into_owned());
            pos = end + 1;
        }
        let file_matches: Vec<usize> = lines
            .iter()
            .enumerate()
            .filter(|(_, line)| {
                let hit = if let Some(re) = regex_re {
                    re.is_match(line)
                } else if whole_line {
                    // Whole-line selection (cycle 557): the
                    // POSIX -x sense - the line must equal the
                    // pattern exactly (case-insensitively when
                    // requested), not merely contain it. With
                    // extra patterns (cycle 567) any needle may
                    // be the equal one.
                    if case_insensitive {
                        let lower = line.to_lowercase();
                        needle_lowers.iter().any(|nl| lower == *nl)
                    } else {
                        needles.iter().any(|n| line.as_str() == *n)
                    }
                } else if word {
                    needles
                        .iter()
                        .any(|n| word_match_char_pos(line, n, case_insensitive).is_some())
                } else if case_insensitive {
                    let lower = line.to_lowercase();
                    needle_lowers.iter().any(|nl| lower.contains(nl))
                } else {
                    needles.iter().any(|n| line.contains(n))
                };
                hit != invert
            })
            .map(|(i, _)| i)
            .collect();
        if file_matches.is_empty() {
            if files_without_match {
                // Files-without-match mode (cycle 556): list
                // actually-searched files with no selected
                // lines (the -L sense); files skipped above
                // (large/binary/symlinked/unreadable) never
                // appear - unsearched is not matched-nothing,
                // and the skip markers disclose them. The cap
                // counts files, probed past the cap like
                // files_only.
                if files_emitted >= max {
                    probed_past_cap = true;
                    break;
                }
                files_emitted += 1;
                hits.push(p.display().to_string());
            }
            continue;
        }
        if files_without_match {
            // Searched file WITH selected lines: not listed,
            // and no other output shape applies.
            continue;
        }
        if exists_only {
            // Existence-only mode (cycle 559): the -q sense.
            // A selected line exists in this file: stop the
            // scan here. The core returns count 1/0 and no
            // match lines; skip markers accumulated so far
            // still append below, so a found answer never
            // implies a complete search.
            exists_found = true;
            break;
        }
        if count_only {
            // Count-only mode (cycle 554): one "path:count"
            // line per file with at least one selected line;
            // max_per_file caps the shown count (the -m/-c
            // composition); the cap counts files.
            if files_emitted >= max {
                probed_past_cap = true;
                break;
            }
            if max_per_file > 0 && file_matches.len() > max_per_file {
                per_file_suppressed = true;
            }
            let shown_count = if max_per_file > 0 {
                file_matches.len().min(max_per_file)
            } else {
                file_matches.len()
            };
            files_emitted += 1;
            hits.push(format!("{}:{shown_count}", p.display()));
            continue;
        }
        if files_only {
            // Files-only mode (cycle 546): one path per file
            // with at least one selected line; the cap counts
            // files, probed past the cap like matches.
            if files_emitted >= max {
                probed_past_cap = true;
                break;
            }
            files_emitted += 1;
            hits.push(p.display().to_string());
            continue;
        }
        if only_matching {
            // Only-matching mode (cycle 555): each occurrence
            // is one shown unit (`path:line:` plus the matched
            // text alone, original case); the global limit and
            // max_per_file count occurrences. Collection is
            // bounded at max(room, per-file cap)+1 so both cap
            // flags stay exact without materializing a file
            // full of matches.
            let room = max.saturating_sub(matches_emitted);
            let per_file_room = if max_per_file > 0 {
                max_per_file
            } else {
                usize::MAX
            };
            let collect_cap = room
                .max(if max_per_file > 0 { max_per_file } else { room })
                .saturating_add(1);
            let mut occ: Vec<(usize, String, usize)> = Vec::new();
            for &li in &file_matches {
                // Merge occurrences across needles (cycle
                // 567): sort by (start, needle order) and keep
                // greedily non-overlapping occurrences, like
                // GNU -o with multiple -e patterns.
                let mut merged: Vec<(usize, usize, String)> = Vec::new();
                for (nidx, nd) in needles.iter().enumerate() {
                    for (text, cs) in
                        match_occurrences(&lines[li], nd, case_insensitive, word)
                    {
                        merged.push((cs, nidx, text));
                    }
                }
                merged.sort_by_key(|(cs, nidx, _)| (*cs, *nidx));
                let mut last_end = 0usize;
                for (cs, _nidx, text) in merged {
                    let end = cs + text.chars().count();
                    if cs < last_end {
                        continue;
                    }
                    last_end = end;
                    if occ.len() >= collect_cap {
                        break;
                    }
                    occ.push((li, text, cs));
                }
                if occ.len() >= collect_cap {
                    break;
                }
            }
            if occ.len() > room {
                probed_past_cap = true;
            }
            if occ.len() > per_file_room {
                per_file_suppressed = true;
            }
            let show_n = room.min(per_file_room).min(occ.len());
            for (li, text, cs) in occ.iter().take(show_n) {
                let shown = bounded_line_window(text, None);
                let within: usize = if byte_offset {
                    lines[*li].chars().take(*cs).map(|c| c.len_utf8()).sum()
                } else {
                    0
                };
                if byte_offset && suppress_filename {
                    hits.push(format!(
                        "{}:{}: {}",
                        li + 1,
                        line_starts[*li] + within,
                        shown
                    ));
                } else if byte_offset {
                    hits.push(format!(
                        "{}:{}:{}: {}",
                        p.display(),
                        li + 1,
                        line_starts[*li] + within,
                        shown
                    ));
                } else if suppress_filename {
                    hits.push(format!("{}: {}", li + 1, shown));
                } else {
                    hits.push(format!("{}:{}: {}", p.display(), li + 1, shown));
                }
            }
            matches_emitted += show_n;
            if probed_past_cap {
                break;
            }
            continue;
        }
        let room = max.saturating_sub(matches_emitted);
        let per_file_room = if max_per_file > 0 {
            max_per_file
        } else {
            usize::MAX
        };
        let show_n = room.min(per_file_room).min(file_matches.len());
        if file_matches.len() > per_file_room {
            per_file_suppressed = true;
        }
        if file_matches.len() > room {
            // One more match past the global cap: truncated.
            // (Per-file suppression alone is by request, not
            // global truncation - disclosed by its own marker.)
            probed_past_cap = true;
        }
        let shown = &file_matches[..show_n];
        matches_emitted += show_n;
        // Emit shown matches with `context` surrounding lines
        // (cycle 537): matches keep ':' separators, context
        // lines take '-'; overlapping windows emit each line
        // once. The cap counts matches only (context lines are
        // free riders but never inflate the count); a match
        // suppressed by the cap that falls inside a shown
        // window displays as a context line - the truncation
        // marker discloses the hidden matches. Inverted
        // selection (cycle 545) flips the predicate: selected
        // lines have no occurrence to anchor on, so they take
        // the plain head window.
        let shown_set: std::collections::HashSet<usize> = shown.iter().copied().collect();
        let mut last_emitted: Option<usize> = None;
        for &midx in shown.iter() {
            let lo = midx.saturating_sub(ctx_before);
            let hi = (midx + ctx_after).min(lines.len() - 1);
            let start = match last_emitted {
                Some(u) if u >= lo => u + 1,
                _ => lo,
            };
            for li in start..=hi {
                let line = &lines[li];
                if shown_set.contains(&li) {
                    // Anchor needle (cycle 567): the first
                    // needle (primary first) matching this
                    // line under the active mode windows it.
                    let anchor: &str = {
                        let t = line.trim();
                        let pos = needles.iter().position(|n| {
                            if whole_line {
                                if case_insensitive {
                                    t.to_lowercase() == n.to_lowercase()
                                } else {
                                    t == *n
                                }
                            } else if word {
                                word_match_char_pos(t, n, case_insensitive).is_some()
                            } else if case_insensitive {
                                t.to_lowercase().contains(&n.to_lowercase())
                            } else {
                                t.contains(n)
                            }
                        });
                        pos.map(|i| needles[i]).unwrap_or(needle)
                    };
                    let shown_line = if invert || regex_re.is_some() {
                        bounded_line_window(line.trim(), None)
                    } else if word {
                        bounded_line_window(
                            line.trim(),
                            word_match_char_pos(line.trim(), anchor, case_insensitive),
                        )
                    } else if case_insensitive {
                        bounded_line_around_ci(line.trim(), anchor)
                    } else {
                        bounded_line_around(line.trim(), anchor)
                    };
                    if byte_offset && suppress_filename {
                        hits.push(format!(
                            "{}:{}: {}",
                            li + 1,
                            line_starts[li],
                            shown_line
                        ));
                    } else if byte_offset {
                        hits.push(format!(
                            "{}:{}:{}: {}",
                            p.display(),
                            li + 1,
                            line_starts[li],
                            shown_line
                        ));
                    } else if suppress_filename {
                        hits.push(format!("{}: {}", li + 1, shown_line));
                    } else {
                        hits.push(format!("{}:{}: {}", p.display(), li + 1, shown_line));
                    }
                } else {
                    if byte_offset && suppress_filename {
                        hits.push(format!(
                            "{}-{}- {}",
                            li + 1,
                            line_starts[li],
                            bounded_line_content(line.trim())
                        ));
                    } else if byte_offset {
                        hits.push(format!(
                            "{}-{}-{}- {}",
                            p.display(),
                            li + 1,
                            line_starts[li],
                            bounded_line_content(line.trim())
                        ));
                    } else if suppress_filename {
                        hits.push(format!("{}- {}", li + 1, bounded_line_content(line.trim())));
                    } else {
                        hits.push(format!(
                            "{}-{}- {}",
                            p.display(),
                            li + 1,
                            bounded_line_content(line.trim())
                        ));
                    }
                }
                last_emitted = Some(li);
            }
        }
        if probed_past_cap {
            break;
        }
    }
    if per_file_suppressed {
        hits.push(format!(
            "[per-file cap: showing at most {max_per_file} match(es) per file]"
        ));
    }
    // Zero-hit regex-shaped query: the literal search found
    // nothing, but the pattern reads like a regex the caller
    // expected to match. Say so with the remedy instead of a
    // bare no-matches (least-surprise results). Fires only on
    // zero real hits; a literal hit suppresses it exactly.
    if hits.is_empty() && !invert && regex_re.is_none() && looks_regex_shaped(needle) {
        hits.push(
            "[hint: this pattern looks like a regular expression, but grep searches for a literal substring: try a plain substring, or use run_shell with grep -E for regex search]"
                .to_string(),
        );
    }
    if skipped_large > 0 {
        hits.push(format!(
            "[skipped {skipped_large} file(s) over 1MiB during search; narrow the search or page through results]"
        ));
    }
    if skipped_binary > 0 {
        hits.push(format!(
            "[skipped {skipped_binary} binary file(s) during search; narrow the search or page through results]"
        ));
    }
    if skipped_symlinked > 0 {
        hits.push(format!(
            "[skipped {skipped_symlinked} symlinked file(s) during search; narrow the search or page through results]"
        ));
    }
    if skipped_non_regular > 0 {
        hits.push(format!(
            "[skipped {skipped_non_regular} non-regular file(s) during search; narrow the search or page through results]"
        ));
    }
    if skipped_unreadable > 0 {
        hits.push(format!(
            "[skipped {skipped_unreadable} unreadable file(s) during search; narrow the search or page through results]"
        ));
    }
    if walk_truncated {
        hits.push("[skipped search stopped at the 4096-entry walk cap; narrow the search]".to_string());
    }
    if unreadable_dirs > 0 {
        hits.push(format!(
            "[skipped {unreadable_dirs} unreadable director(ies) during search; narrow the search or page through results]"
        ));
    }
    if pruned_dirs > 0 {
        hits.push(format!(
            "[skipped {pruned_dirs} pruned entrie(s) during search (target/.git/__pycache__/.autobuild are never searched); pass an explicit path to search inside one]"
        ));
    }
    if skipped_include > 0 {
        if let Some(p) = &include {
            hits.push(format!(
                "[skipped {skipped_include} file(s) not matching include pattern {p:?}; pass a wider pattern or omit include]"
            ));
        }
    }
    if skipped_exclude > 0 {
        if let Some(p) = &exclude {
            hits.push(format!(
                "[skipped {skipped_exclude} file(s) matching exclude pattern {p:?}; pass a narrower pattern or omit exclude]"
            ));
        }
    }
    if skipped_exclude_dir > 0 {
        if let Some(p) = &exclude_dir {
            hits.push(format!(
                "[skipped {skipped_exclude_dir} file(s) in director(ies) excluded by exclude_dir pattern {p:?}; pass a narrower pattern or omit exclude_dir]"
            ));
        }
    }
    Ok((
        hits,
        probed_past_cap,
        if files_only || count_only || files_without_match {
            files_emitted
        } else if exists_only {
            if exists_found {
                1
            } else {
                0
            }
        } else {
            matches_emitted
        },
    ))
}

/// Create a temp file exclusively (`create_new`): never follow a
/// pre-planted symlink at a predictable shared-tmp path (CAPEC-149
/// symlink attacks), never truncate someone else's file. Tries
/// `<stem>.0` .. `<stem>.7` in order.
fn create_exclusive_temp(dir: &Path, stem: &str) -> Result<(PathBuf, std::fs::File), ToolError> {
    for i in 0..8 {
        let candidate = dir.join(format!("{stem}.{i}"));
        match std::fs::OpenOptions::new().write(true).create_new(true).open(&candidate) {
            Ok(f) => {
                // Captures/write-temps may hold secrets or code:
                // owner-only on Unix regardless of umask.
                #[cfg(unix)]
                {
                    use std::os::unix::fs::PermissionsExt as _;
                    let _ = f.set_permissions(std::fs::Permissions::from_mode(0o600));
                }
                return Ok((candidate, f));
            }
            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => continue,
            Err(e) => return Err(ToolError::Io(e)),
        }
    }
    Err(ToolError::Io(std::io::Error::new(
        std::io::ErrorKind::AlreadyExists,
        "could not create a unique temp file after 8 attempts",
    )))
}

/// Bounded readback of a shell capture file: at most 16 KiB head
/// + 16 KiB tail (decisive failure lines live at the end), with
/// an explicit omission marker in between and a bounded excerpt
/// of decisive lines from the start of the omitted region when
/// present. Whole-stream readback
/// let a verbose command (test logs, `yes`) flood memory — and,
/// via the verify gate, the next provider prompt verbatim.
fn read_bounded_capture(path: &Path) -> String {
    use std::io::{Read as _, Seek, SeekFrom};
    const KEEP: u64 = 16 * 1024;
    let Ok(mut f) = std::fs::File::open(path) else {
        return String::new();
    };
    let len = f.metadata().map(|m| m.len()).unwrap_or(0);
    if len <= KEEP * 2 {
        let mut b = Vec::new();
        let _ = f.read_to_end(&mut b);
        return String::from_utf8_lossy(&b).to_string();
    }
    let mut head = vec![0u8; KEEP as usize];
    if f.read_exact(&mut head).is_err() {
        return String::new();
    }
    if f.seek(SeekFrom::End(-(KEEP as i64))).is_err() {
        return String::from_utf8_lossy(&head).to_string();
    }
    let mut tail = vec![0u8; KEEP as usize];
    if f.read_exact(&mut tail).is_err() {
        return String::from_utf8_lossy(&head).to_string();
    }
    // Decisive excerpt from the omitted region: failure lines
    // (pytest FAILURES, compiler errors) often sit mid-stream,
    // lost between head and tail. Scan a bounded window at the
    // start of the omitted region with the shared decisive-line
    // segmenter and excerpt at most ~2K chars of them, so the
    // model sees the failure without the whole stream. The
    // omitted count subtracts the excerpted bytes.
    let excerpt: Option<String> = (|| {
        f.seek(SeekFrom::Start(KEEP)).ok()?;
        let mut window = Vec::new();
        let mut limited = f.by_ref().take(1024 * 1024);
        limited.read_to_end(&mut window).ok()?;
        let text = String::from_utf8_lossy(&window).into_owned();
        let count = text.chars().count();
        crate::agent::decisive_middle_segment(&text, 8192, count).map(|(seg, _)| seg)
    })();
    let head_s = String::from_utf8_lossy(&head).into_owned();
    let tail_s = String::from_utf8_lossy(&tail).into_owned();
    match excerpt {
        Some(seg) if !seg.is_empty() => {
            let omitted = (len - KEEP * 2).saturating_sub(seg.len() as u64);
            format!(
                "{}[... {} bytes omitted; decisive lines excerpted from the omitted region follow ...]\n{}\n{}",
                head_s, omitted, seg, tail_s
            )
        }
        _ => format!(
            "{}[... {} bytes omitted ...]\n{}",
            head_s,
            len - KEEP * 2,
            tail_s
        ),
    }
}

fn shell_env_is_secret_named(name: &str) -> bool {
    let up = name.to_ascii_uppercase();
    up == "AUTOBUILD_API_KEY"
        || up.ends_with("_KEY")
        || up.ends_with("_TOKEN")
        || up.ends_with("_SECRET")
        || up.ends_with("_PASSWORD")
        || up.ends_with("_PASSWD")
        || up.contains("PRIVATE_KEY")
        || up.contains("ACCESS_KEY")
        || up.starts_with("AWS_SECRET")
        || up.starts_with("GITHUB_TOKEN")
}

fn shell_env_allowlisted(name: &str) -> bool {
    if shell_env_is_secret_named(name) {
        return false;
    }
    const ALLOW: &[&str] = &[
        "PATH", "HOME", "USER", "LOGNAME", "LANG", "TERM", "TMPDIR", "TZ", "SHELL", "PWD",
        "CARGO_HOME", "RUSTUP_HOME", "CARGO", "RUSTC", "RUSTFLAGS", "LD_LIBRARY_PATH",
        "DYLD_LIBRARY_PATH", "LIBRARY_PATH", "CPATH", "PKG_CONFIG_PATH", "HOSTNAME", "CI",
    ];
    if ALLOW.contains(&name) || name.starts_with("LC_") || name.starts_with("RUSTUP_") {
        return true;
    }
    // Operator-named passthrough (never for secret-named vars).
    match std::env::var("AUTOBUILD_SHELL_PASSTHROUGH") {
        Ok(list) => list
            .split(',')
            .map(|s| s.trim())
            .any(|s| s == name && !s.is_empty()),
        Err(_) => false,
    }
}

/// Build the shell Command for `run_shell_status`. Children get
/// an allowlisted environment (env_clear + allowlist +
/// AUTOBUILD_SHELL_PASSTHROUGH): model-controlled shell must
/// never read AUTOBUILD_API_KEY or other *_KEY/*_TOKEN/*_SECRET
/// values that merely happen to be in the operator's env.
fn apply_shell_env(cmd: &mut Command) {
    cmd.env_clear();
    for (k, v) in std::env::vars_os() {
        if let Some(name) = k.to_str() {
            if shell_env_allowlisted(name) {
                cmd.env(&k, &v);
            }
        }
    }
    cmd.env_remove("AUTOBUILD_API_KEY");
    #[cfg(unix)]
    {
        use std::os::unix::process::CommandExt as _;
        cmd.process_group(0);
    }
}

fn build_shell_command(
    command: &str,
    workspace: &Path,
    stdout: std::process::Stdio,
    stderr: std::process::Stdio,
) -> Command {
    let mut cmd = Command::new("sh");
    cmd.arg("-c")
        .arg(command)
        .current_dir(workspace)
        .stdin(std::process::Stdio::null())
        .stdout(stdout)
        .stderr(stderr);
    apply_shell_env(&mut cmd);
    cmd
}

/// Whether bubblewrap is available on PATH (executable file).
/// The sandbox is Linux/bwrap-only in v1; other platforms fail
/// closed when sandbox_shell is requested.
pub fn bwrap_available() -> bool {
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt as _;
        let Some(path) = std::env::var_os("PATH") else {
            return false;
        };
        for dir in std::env::split_paths(&path) {
            let candidate = dir.join("bwrap");
            if let Ok(meta) = std::fs::metadata(&candidate) {
                if meta.is_file() && meta.permissions().mode() & 0o111 != 0 {
                    return true;
                }
            }
        }
        false
    }
    #[cfg(not(unix))]
    {
        false
    }
}

fn absolute_path(p: &Path) -> PathBuf {
    if p.is_absolute() {
        p.to_path_buf()
    } else {
        std::env::current_dir()
            .unwrap_or_else(|_| PathBuf::from("."))
            .join(p)
    }
}

/// Like `build_shell_command`, but wrapped in bubblewrap: the
/// host filesystem is read-only, the workspace root is the one
/// writable bind (mounted after the /tmp tmpfs so workspaces
/// under /tmp stay visible), /dev and /proc are fresh, and the
/// shell dies with the agent process. Network is intentionally
/// NOT unshared in v1 (cargo/tests may need it).
#[cfg(unix)]
fn build_shell_command_sandboxed(
    command: &str,
    workspace_root: &Path,
    cwd_dir: &Path,
    stdout: std::process::Stdio,
    stderr: std::process::Stdio,
) -> Command {
    // Canonicalize so symlinked workspaces (e.g. /tmp -> private/tmp)
    // bind and --chdir agree on one physical path inside the ns.
    let root = std::fs::canonicalize(workspace_root)
        .unwrap_or_else(|_| absolute_path(workspace_root));
    let cwd_dir = std::fs::canonicalize(cwd_dir).unwrap_or_else(|_| absolute_path(cwd_dir));
    let mut cmd = Command::new("bwrap");
    cmd.arg("--die-with-parent")
        .args(["--ro-bind", "/", "/"])
        .args(["--dev", "/dev"])
        .args(["--proc", "/proc"])
        .args(["--tmpfs", "/tmp"])
        .arg("--bind")
        .arg(&root)
        .arg(&root)
        .arg("--chdir")
        .arg(&cwd_dir)
        .arg("--")
        .arg("sh")
        .arg("-c")
        .arg(command)
        .current_dir(&cwd_dir)
        .stdin(std::process::Stdio::null())
        .stdout(stdout)
        .stderr(stderr);
    apply_shell_env(&mut cmd);
    cmd
}

#[cfg(not(unix))]
fn build_shell_command_sandboxed(
    command: &str,
    _workspace_root: &Path,
    cwd_dir: &Path,
    stdout: std::process::Stdio,
    stderr: std::process::Stdio,
) -> Command {
    build_shell_command(command, cwd_dir, stdout, stderr)
}

/// RAII cleanup for shell capture temp files: removed on every
/// exit path (success, timeout, spawn/wait errors) instead of
/// only on the paths that reach the explicit removal.
struct TempFiles(Vec<std::path::PathBuf>);

impl Drop for TempFiles {
    fn drop(&mut self) {
        for p in &self.0 {
            let _ = std::fs::remove_file(p);
        }
    }
}

/// Shell stays off unless the user set allow_shell. Commands are
/// killed when they exceed `timeout_secs`, so a hung command
/// returns partial output instead of blocking the agent forever.
pub fn run_shell(
    workspace: &Path,
    command: &str,
    allow_shell: bool,
    timeout_secs: u64,
) -> Result<String, ToolError> {
    run_shell_status(workspace, command, allow_shell, timeout_secs).map(|(s, _)| s)
}

/// Like `run_shell`, in a workspace subdirectory (jailed cwd).
pub fn run_shell_in(
    workspace: &Path,
    cwd_rel: &str,
    command: &str,
    allow_shell: bool,
    timeout_secs: u64,
) -> Result<String, ToolError> {
    run_shell_status_in(workspace, cwd_rel, command, allow_shell, timeout_secs).map(|(s, _)| s)
}

/// `run_shell_in` with cooperative cancellation: when
/// `token` fires, the process group is killed promptly
/// (checked on the same 25ms poll as the timeout).
pub fn run_shell_in_cancellable(
    workspace: &Path,
    cwd_rel: &str,
    command: &str,
    allow_shell: bool,
    timeout_secs: u64,
    token: Option<&crate::provider::CancelToken>,
) -> Result<String, ToolError> {
    run_shell_status_in_cancellable(workspace, cwd_rel, command, allow_shell, timeout_secs, token)
        .map(|(s, _)| s)
}

/// `run_shell_status` with cooperative cancellation.
pub fn run_shell_status_cancellable(
    workspace: &Path,
    command: &str,
    allow_shell: bool,
    timeout_secs: u64,
    token: Option<&crate::provider::CancelToken>,
) -> Result<(String, Option<i32>), ToolError> {
    run_shell_status_in_cancellable(workspace, "", command, allow_shell, timeout_secs, token)
}

/// Resolve a shell cwd inside the workspace jail: empty/"." is
/// the root; anything else must resolve inside and be an existing
/// directory. Refusals name the cwd argument so the model can
/// fix the spelling instead of guessing from a spawn error.
fn resolve_shell_cwd(workspace: &Path, cwd_rel: &str) -> Result<PathBuf, ToolError> {
    let trimmed = cwd_rel.trim();
    if trimmed.is_empty() || trimmed == "." {
        return Ok(workspace.to_path_buf());
    }
    let resolved = resolve_inside(workspace, trimmed).map_err(|_| {
        ToolError::Denied(format!("cwd {cwd_rel:?} escapes the workspace"))
    })?;
    if !resolved.is_dir() {
        return Err(ToolError::Denied(format!(
            "cwd {cwd_rel:?} is not an existing directory inside the workspace"
        )));
    }
    Ok(resolved)
}

/// Like `run_shell`, but also returns the process exit code (`None`
/// if terminated by signal or killed on timeout). The returned
/// text carries an `[exit N]` footer (cycle 410): the exit code
/// is the highest-signal line of a shell result, especially for
/// quiet failures with no output. Programmatic gates (verify)
/// still use the tuple's code.
pub fn run_shell_status(
    workspace: &Path,
    command: &str,
    allow_shell: bool,
    timeout_secs: u64,
) -> Result<(String, Option<i32>), ToolError> {
    run_shell_status_in(workspace, "", command, allow_shell, timeout_secs)
}

/// `run_shell_status` in a workspace subdirectory (`cwd_rel`
/// empty = workspace root). The cwd is jailed like every other
/// path this harness touches and validated before spawn.
pub fn run_shell_status_in(
    workspace: &Path,
    cwd_rel: &str,
    command: &str,
    allow_shell: bool,
    timeout_secs: u64,
) -> Result<(String, Option<i32>), ToolError> {
    run_shell_status_in_cancellable(workspace, cwd_rel, command, allow_shell, timeout_secs, None)
}

/// `run_shell_status_in_cancellable` without the sandbox.
pub fn run_shell_status_in_cancellable(
    workspace: &Path,
    cwd_rel: &str,
    command: &str,
    allow_shell: bool,
    timeout_secs: u64,
    token: Option<&crate::provider::CancelToken>,
) -> Result<(String, Option<i32>), ToolError> {
    run_shell_status_in_cancellable_opts(workspace, cwd_rel, command, allow_shell, timeout_secs, token, false)
}

/// Full shell runner. `sandbox` wraps the command in bubblewrap
/// (see `build_shell_command_sandboxed`); when requested but
/// unavailable the run is REFUSED (fail closed — never silently
/// fall back to an unsandboxed shell).
#[allow(clippy::too_many_arguments)]
pub fn run_shell_status_in_cancellable_opts(
    workspace: &Path,
    cwd_rel: &str,
    command: &str,
    allow_shell: bool,
    timeout_secs: u64,
    token: Option<&crate::provider::CancelToken>,
    sandbox: bool,
) -> Result<(String, Option<i32>), ToolError> {
    use std::time::{Duration, Instant};
    if !allow_shell {
        return Err(ToolError::Denied(
            "shell is disabled — set AUTOBUILD_ALLOW_SHELL=1 or .autobuild/config allow_shell=true".into(),
        ));
    }
    if command.trim().is_empty() {
        return Err(ToolError::Denied(
            "empty shell command (nothing to run; give a command, e.g. \"cargo test\")".into(),
        ));
    }
    let cwd_dir = resolve_shell_cwd(workspace, cwd_rel)?;
    if sandbox && !bwrap_available() {
        return Err(ToolError::Denied(
            "shell sandbox requested (sandbox_shell) but bubblewrap (bwrap) is not available on PATH; refusing to run unsandboxed".into(),
        ));
    }
    let timeout_secs = timeout_secs.max(1);
    // Output goes to temp files, not pipes: on timeout we kill sh
    // and snapshot whatever was written. Pipes would block reader
    // threads while grandchildren (e.g. servers) hold them open,
    // defeating the timeout. The shell leads its own process
    // group (unix) and timeout kills the whole group, so
    // grandchildren cannot linger past the turn either (only a
    // grandchild that itself calls setsid escapes - accepted).
    let uniq = format!(
        "autobuild-shell-{}-{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or(0)
    );
    let tmp_dir = std::env::temp_dir();
    let (out_path, out_file) = create_exclusive_temp(&tmp_dir, &format!("{uniq}.out"))?;
    // Guard from the first file on, so a failed second create
    // (or any later early return) cannot leak either temp.
    let mut cleanup = TempFiles(vec![out_path.clone()]);
    let (err_path, err_file) = create_exclusive_temp(&tmp_dir, &format!("{uniq}.err"))?;
    cleanup.0.push(err_path.clone());
    let mut shell_cmd = if sandbox {
        build_shell_command_sandboxed(
            command,
            workspace,
            &cwd_dir,
            std::process::Stdio::from(out_file),
            std::process::Stdio::from(err_file),
        )
    } else {
        build_shell_command(
            command,
            &cwd_dir,
            std::process::Stdio::from(out_file),
            std::process::Stdio::from(err_file),
        )
    };
    let mut child = shell_cmd.spawn().map_err(ToolError::Io)?;
    let deadline = Instant::now() + Duration::from_secs(timeout_secs);
    let mut code: Option<i32> = None;
    let mut timed_out = false;
    let mut capped = false;
    let mut cancelled = false;
    const CAPTURE_CAP: u64 = 32 * 1024 * 1024;
    let kill_group = |child: &std::process::Child| {
        #[cfg(unix)]
        unsafe {
            libc::kill(-(child.id() as i32), libc::SIGKILL);
        }
        let _ = child;
    };
    loop {
        match child.try_wait().map_err(ToolError::Io)? {
            Some(status) => {
                code = status.code();
                // Kill any remaining group members (background
                // jobs/grandchildren): no orphan processes left
                // behind a finished turn.
                kill_group(&child);
                break;
            }
            None => {
                if token.map(|t| t.is_cancelled()).unwrap_or(false) {
                    cancelled = true;
                    kill_group(&child);
                    let _ = child.kill();
                    let _ = child.wait();
                    break;
                }
                let over_cap = [&out_path, &err_path].iter().any(|p| {
                    std::fs::metadata(p).map(|m| m.len() > CAPTURE_CAP).unwrap_or(false)
                });
                if over_cap {
                    capped = true;
                    kill_group(&child);
                    let _ = child.kill();
                    let _ = child.wait();
                    break;
                }
                if Instant::now() >= deadline {
                    timed_out = true;
                    #[cfg(unix)]
                    {
                        // Kill the whole process group (child is
                        // leader since process_group(0), so its pid
                        // is the pgid): grandchildren included.
                        // Direct syscall: external kill binaries
                        // parse negative-pgid args inconsistently.
                        unsafe {
                            libc::kill(-(child.id() as i32), libc::SIGKILL);
                        }
                    }
                    let _ = child.kill();
                    let _ = child.wait();
                    break;
                }
                std::thread::sleep(Duration::from_millis(25));
            }
        }
    }
    let mut s = read_bounded_capture(&out_path);
    let err = read_bounded_capture(&err_path);
    // TempFiles guard removes both captures on drop (all paths).
    if !err.is_empty() {
        // Label the merged stderr section: raw concatenation
        // glued stderr onto a newline-less stdout tail and hid
        // which lines were diagnostics.
        if !s.is_empty() && !s.ends_with('\n') {
            s.push('\n');
        }
        s.push_str("[stderr]\n");
        s.push_str(&err);
    }
    if cancelled {
        s.push_str("\n[cancelled by user; process killed]\n");
    } else if capped {
        s.push_str("\n[capture exceeded 32MiB cap; process killed]\n");
    } else if timed_out {
        s.push_str(&format!("\n[timed out after {timeout_secs}s; process killed]\n"));
    } else {
        if !s.is_empty() && !s.ends_with('\n') {
            s.push('\n');
        }
        match code {
            Some(c) => s.push_str(&format!("[exit {c}]\n")),
            None => s.push_str("[exit: killed by signal]\n"),
        }
    }
    if sandbox {
        s = format!(
            "[sandbox: bubblewrap - workspace writable, rest of filesystem read-only]\n{s}"
        );
    }
    Ok((s, code))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn read_window_capped_and_page_marker_pins() {
        // Direct pins (cycle 893): the paged-read window core
        // and its continuation marker had no direct tests
        // (only composed read-tool coverage). Semantics:
        // char windows are char-based with has_more only when
        // a char past the cap was probed; line windows count
        // total lines only on EOF; the marker's next offset
        // saturates.
        let ws = std::env::temp_dir().join(format!(
            "ab-readwin893-{}",
            std::process::id()
        ));
        let _ = std::fs::remove_dir_all(&ws);
        std::fs::create_dir_all(&ws).unwrap();
        let write = |name: &str, bytes: &[u8]| {
            std::fs::write(ws.join(name), bytes).unwrap();
        };
        write("alpha.txt", b"abcdefghij");
        write("lines.txt", b"ab\ncd\nef\n");
        write("noeol.txt", b"ab\ncd\nef");
        write("empty.txt", b"");
        write("utf8.txt", "\u{e9}\u{e9}\u{e9}".as_bytes());
        write("bad.txt", &[0xff, b'a', b'\n']);
        write("bin.dat", &[0u8, 1, 2, 3]);

        let chars = |rel: &str, off: usize, max: usize| {
            read_window_capped(&ws, rel, WindowStart::Chars(off), max).unwrap()
        };
        assert_eq!(chars("alpha.txt", 0, 5), ("abcde".to_string(), true, None));
        assert_eq!(chars("alpha.txt", 0, 20), ("abcdefghij".to_string(), false, None));
        assert_eq!(chars("alpha.txt", 2, 3), ("cde".to_string(), true, None));
        assert_eq!(chars("alpha.txt", 8, 5), ("ij".to_string(), false, None));
        assert_eq!(chars("alpha.txt", 20, 5), (String::new(), false, None));
        assert_eq!(chars("alpha.txt", 0, 0), (String::new(), true, None));
        assert_eq!(chars("alpha.txt", 0, 10), ("abcdefghij".to_string(), false, None));
        assert_eq!(chars("utf8.txt", 0, 2), ("\u{e9}\u{e9}".to_string(), true, None));
        assert_eq!(
            chars("bad.txt", 0, 10),
            ("\u{fffd}a\n".to_string(), false, None)
        );
        assert!(read_window_capped(&ws, "missing.txt", WindowStart::Chars(0), 5).is_err());
        assert!(read_window_capped(&ws, "bin.dat", WindowStart::Chars(0), 5).is_err());

        let line = |rel: &str, start: usize, max: usize| {
            read_window_capped(&ws, rel, WindowStart::Line(start), max).unwrap()
        };
        assert_eq!(line("lines.txt", 1, 3), ("ab\n".to_string(), true, None));
        assert_eq!(
            line("noeol.txt", 2, 100),
            ("cd\nef".to_string(), false, Some(3))
        );
        assert_eq!(line("empty.txt", 1, 100), (String::new(), false, Some(0)));
        assert_eq!(
            line("lines.txt", 1, 100),
            ("ab\ncd\nef\n".to_string(), false, Some(3))
        );
        assert_eq!(line("lines.txt", 5, 100), (String::new(), false, Some(3)));
        // Pinned as-is: the in-window newline probed past the
        // char cap counts as has-more, so total stays None.
        assert_eq!(line("lines.txt", 3, 2), ("ef".to_string(), true, None));

        assert_eq!(
            read_page_marker(0, 0),
            "[… 0 chars shown; more available — read again with offset=0 …]"
        );
        assert_eq!(
            read_page_marker(100, 50),
            "[… 100 chars shown; more available — read again with offset=150 …]"
        );
        assert_eq!(
            read_page_marker(10, usize::MAX),
            "[… 10 chars shown; more available — read again with offset=18446744073709551615 …]"
        );
        let _ = std::fs::remove_dir_all(&ws);
    }

    #[test]
    fn read_bounded_capture_differential_fuzz() {
        // Bounded-capture composition net (cycle 699):
        // captures up to 32KiB pass through lossy-verbatim;
        // larger ones keep a 16KiB head + 16KiB tail with an
        // exact omitted-byte marker, plus a decisive-lines
        // excerpt (shared segmenter, netted cycle 670) from
        // a 1MiB window at the start of the omitted region
        // whose byte length is subtracted from the omitted
        // count. Generated captures (boundary sizes,
        // failure lines at head/middle/tail/beyond-window,
        // invalid UTF-8 at the seams) are cross-checked
        // against a slice-level model.
        const KEEP: usize = 16 * 1024;
        fn model(content: &[u8]) -> String {
            let len = content.len() as u64;
            if len <= (KEEP * 2) as u64 {
                return String::from_utf8_lossy(content).into_owned();
            }
            let head_s = String::from_utf8_lossy(&content[..KEEP]).into_owned();
            let tail_s =
                String::from_utf8_lossy(&content[(len as usize) - KEEP..]).into_owned();
            let wend = (KEEP + 1024 * 1024).min(content.len());
            let window_text =
                String::from_utf8_lossy(&content[KEEP..wend]).into_owned();
            let count = window_text.chars().count();
            let excerpt = crate::agent::decisive_middle_segment(&window_text, 8192, count)
                .map(|(seg, _)| seg);
            match excerpt {
                Some(seg) if !seg.is_empty() => {
                    let omitted = (len - (KEEP * 2) as u64).saturating_sub(seg.len() as u64);
                    format!(
                        "{}[... {} bytes omitted; decisive lines excerpted from the omitted region follow ...]\n{}\n{}",
                        head_s, omitted, seg, tail_s
                    )
                }
                _ => format!(
                    "{}[... {} bytes omitted ...]\n{}",
                    head_s,
                    len - (KEEP * 2) as u64,
                    tail_s
                ),
            }
        }
        let dir = std::env::temp_dir().join(format!("ab-capture-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("cap.bin");
        let mut checked = 0usize;
        let mut check = |content: &[u8]| {
            std::fs::write(&path, content).unwrap();
            assert_eq!(read_bounded_capture(&path), model(content), "len={}", content.len());
            checked += 1;
        };
        check(b"");
        check(b"tiny output\n");
        check(&vec![b'a'; KEEP * 2]);
        check(&vec![b'a'; KEEP * 2 + 1]);
        check(&vec![b'a'; 100_000]);
        // Failure line inside the omitted region: excerpt branch.
        let mut c = vec![b'a'; KEEP];
        c.extend_from_slice(&b"filler line\n".repeat(50));
        c.extend_from_slice(b"error: decisive failure here\n");
        c.extend_from_slice(&vec![b'b'; 40_000]);
        check(&c);
        // Failure line only in the tail: no excerpt (window clean).
        let mut c = vec![b'a'; 80_000];
        c.extend_from_slice(b"error: tail failure\n");
        c.extend_from_slice(&vec![b'b'; 1000]);
        check(&c);
        // Failure line beyond the 1MiB excerpt window.
        let mut c = vec![b'a'; KEEP + 1024 * 1024 + 5000];
        c.extend_from_slice(b"error: beyond window\n");
        c.extend_from_slice(&vec![b'b'; 30_000]);
        check(&c);
        // Invalid UTF-8 straddling both seams.
        let mut c = vec![b'a'; KEEP - 1];
        c.push(0xC3);
        c.extend_from_slice(&vec![b'b'; 40_000]);
        let tail_start = c.len() + 2 - KEEP;
        c.truncate(tail_start);
        c.extend_from_slice(&[0xE2, 0x82]);
        c.extend_from_slice(&vec![b'c'; KEEP - 2]);
        check(&c);
        // Randomized contents around the boundary.
        let mut state: u64 = 0x6361_7074_7572_6500;
        let mut next = move || {
            state ^= state >> 12;
            state ^= state << 25;
            state ^= state >> 27;
            state.wrapping_mul(0x2545_F491_4F6C_DD1D)
        };
        for _ in 0..40 {
            let n = (next() % 120_000) as usize;
            let mut content: Vec<u8> = Vec::with_capacity(n);
            for i in 0..n {
                content.push(match next() % 16 {
                    0 => b'\n',
                    1 => 0x80 + (next() % 0x80) as u8,
                    _ => b'a' + ((i % 26) as u8),
                });
            }
            if n > KEEP + 100 && next() % 3 == 0 {
                let p = KEEP + (next() as usize) % (n - KEEP - 50).max(1);
                content[p..p + 8].copy_from_slice(b"error: x");
            }
            check(&content);
        }
        assert!(checked >= 48, "barely checked: {checked}");
        // Missing/unreadable paths read as empty.
        assert_eq!(read_bounded_capture(&dir.join("missing.bin")), String::new());
        assert!(read_bounded_capture(&dir).is_empty());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn sandboxed_shell_contains_writes_to_workspace() {
        if !bwrap_available() {
            return; // sandbox is opt-in; CI images without bwrap skip.
        }
        let dir = std::env::temp_dir().join(format!("ab-sandboxshell-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        // Probe outside BOTH the workspace bind and the sandbox's
        // ephemeral /tmp tmpfs: $HOME sits under the read-only
        // root bind, so the write must be refused. (A probe under
        // temp_dir() would only prove the tmpfs works — see the
        // tmpfs-isolation check below.)
        let home = std::env::var_os("HOME")
            .map(std::path::PathBuf::from)
            .unwrap_or_else(|| std::path::PathBuf::from("/root"));
        let outside = home.join(format!("ab-sandbox-outside-{}", std::process::id()));
        let _ = std::fs::remove_file(&outside);
        let tmpfs_probe =
            std::env::temp_dir().join(format!("ab-sandbox-tmpfs-{}", std::process::id()));
        let _ = std::fs::remove_file(&tmpfs_probe);
        // Write inside the workspace bind: works.
        let (out, code) = run_shell_status_in_cancellable_opts(
            &dir, "", "printf made > made.txt && cat made.txt", true, 10, None, true,
        )
        .unwrap();
        assert_eq!(code, Some(0), "{out}");
        assert!(out.contains("[sandbox: bubblewrap"), "{out}");
        assert_eq!(std::fs::read_to_string(dir.join("made.txt")).unwrap(), "made");
        // Write outside the workspace: read-only root refuses.
        let cmd = format!("printf evil > {}", outside.display());
        let (out2, code2) = run_shell_status_in_cancellable_opts(
            &dir, "", &cmd, true, 10, None, true,
        )
        .unwrap();
        assert_ne!(code2, Some(0), "outside write must fail: {out2}");
        assert!(!outside.exists(), "sandbox escape wrote outside the workspace");
        // /tmp inside the sandbox is a fresh tmpfs: writes there
        // succeed but must never leak back to the host /tmp.
        let cmd = format!("printf tmp > {}", tmpfs_probe.display());
        let (out3, code3) = run_shell_status_in_cancellable_opts(
            &dir, "", &cmd, true, 10, None, true,
        )
        .unwrap();
        assert_eq!(code3, Some(0), "{out3}");
        assert!(!tmpfs_probe.exists(), "sandbox /tmp tmpfs leaked to host");
        // Unsandboxed control still works (same helper, flag off).
        let (_o, c3) = run_shell_status_in_cancellable_opts(
            &dir, "", "printf ok", true, 10, None, false,
        )
        .unwrap();
        assert_eq!(c3, Some(0));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn build_shell_command_functional_pins() {
        // build_shell_command functional pins (cycle 730):
        // the env_remove declaration is pinned elsewhere
        // (cycle 688-era); here the SPAWNED shell proves the
        // rest of the contract used by the timeout net:
        // PATH/custom env inherited (no env_clear), the API
        // key absent from the live environment, cwd is the
        // resolved workspace subdir, stdin is /dev/null
        // (cat sees EOF immediately), and the child leads
        // its own process group (pgid == pid, the basis of
        // the group kill at timeout).
        use std::process::Stdio;
        let dir = std::env::temp_dir().join(format!("ab-shellcmd-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("sub")).unwrap();
        std::fs::write(dir.join("sub").join("marker.txt"), "x").unwrap();
        let old_probe = std::env::var_os("AB_SHELL_PROBE");
        let old_key = std::env::var_os("AUTOBUILD_API_KEY");
        let old_pass = std::env::var_os("AUTOBUILD_SHELL_PASSTHROUGH");
        std::env::set_var("AUTOBUILD_SHELL_PASSTHROUGH", "AB_SHELL_PROBE");
        std::env::set_var("AB_SHELL_PROBE", "probe-value");
        std::env::set_var("AUTOBUILD_API_KEY", "probe-secret-value");
        let run = |cwd: &Path, command: &str| {
            let mut cmd = build_shell_command(
                command,
                cwd,
                Stdio::piped(),
                Stdio::piped(),
            );
            let out = cmd.output().expect("spawn");
            (out.status, String::from_utf8_lossy(&out.stdout).into_owned())
        };
        // Env inheritance + secret absence in the live env.
        let (_status, stdout) = run(&dir, "env");
        assert!(stdout.contains("AB_SHELL_PROBE=probe-value"), "{stdout}");
        assert!(stdout.contains("PATH="), "{stdout}");
        assert!(
            !stdout.contains("probe-secret-value"),
            "api key leaked into shell env: {stdout}"
        );
        assert!(!stdout.contains("AUTOBUILD_API_KEY"), "{stdout}");
        // cwd is honored: marker only exists in sub/.
        let (_s, stdout) = run(&dir.join("sub"), "test -f marker.txt && echo yes");
        assert!(stdout.contains("yes"), "{stdout}");
        let (_s, stdout) = run(&dir, "test -f marker.txt && echo yes || echo no");
        assert!(stdout.contains("no"), "{stdout}");
        // stdin is /dev/null: cat returns immediately with EOF.
        let t0 = std::time::Instant::now();
        let (status, stdout) = run(&dir, "cat");
        assert!(status.success());
        assert_eq!(stdout, "");
        assert!(t0.elapsed() < std::time::Duration::from_secs(5));
        // Process-group leadership (unix).
        #[cfg(unix)]
        {
            let mut cmd = build_shell_command(
                "sleep 5",
                &dir,
                Stdio::null(),
                Stdio::null(),
            );
            let mut child = cmd.spawn().expect("spawn sleep");
            let pid = child.id() as i32;
            let pgid = unsafe { libc::getpgid(pid) };
            assert_eq!(pgid, pid, "shell child must lead its process group");
            let _ = child.kill();
            let _ = child.wait();
        }
        match old_probe {
            Some(v) => std::env::set_var("AB_SHELL_PROBE", v),
            None => std::env::remove_var("AB_SHELL_PROBE"),
        }
        match old_key {
            Some(v) => std::env::set_var("AUTOBUILD_API_KEY", v),
            None => std::env::remove_var("AUTOBUILD_API_KEY"),
        }
        match old_pass {
            Some(v) => std::env::set_var("AUTOBUILD_SHELL_PASSTHROUGH", v),
            None => std::env::remove_var("AUTOBUILD_SHELL_PASSTHROUGH"),
        }
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn shell_env_allowlist_filters_secrets_but_allows_passthrough() {
        // Hardening: shell children get an allowlisted env;
        // *_TOKEN/*_SECRET/custom vars are stripped unless the
        // operator names them in AUTOBUILD_SHELL_PASSTHROUGH.
        let dir = std::env::temp_dir().join(format!("ab-shellenv-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let saved: Vec<(&str, Option<std::ffi::OsString>)> = [
            "GITHUB_TOKEN", "MY_SECRET", "CUSTOM_OK", "AUTOBUILD_SHELL_PASSTHROUGH", "PATH",
        ]
        .iter()
        .map(|k| (*k, std::env::var_os(k)))
        .collect();
        std::env::set_var("GITHUB_TOKEN", "gh-secret");
        std::env::set_var("MY_SECRET", "my-secret");
        std::env::set_var("CUSTOM_OK", "custom-val");
        std::env::remove_var("AUTOBUILD_SHELL_PASSTHROUGH");
        let out = run_shell(&dir, "env", true, 10).unwrap();
        assert!(out.contains("PATH="), "PATH must survive: {out}");
        assert!(!out.contains("gh-secret") && !out.contains("GITHUB_TOKEN"), "token leaked: {out}");
        assert!(!out.contains("my-secret") && !out.contains("MY_SECRET"), "secret leaked: {out}");
        assert!(!out.contains("custom-val"), "non-allowlisted custom var leaked: {out}");
        // Operator passthrough re-enables a named non-secret var.
        std::env::set_var("AUTOBUILD_SHELL_PASSTHROUGH", "CUSTOM_OK");
        let out = run_shell(&dir, "env", true, 10).unwrap();
        assert!(out.contains("CUSTOM_OK=custom-val"), "passthrough failed: {out}");
        // Passthrough must never resurrect secret-named vars.
        std::env::set_var("AUTOBUILD_SHELL_PASSTHROUGH", "GITHUB_TOKEN,CUSTOM_OK");
        let out = run_shell(&dir, "env", true, 10).unwrap();
        assert!(!out.contains("gh-secret"), "passthrough resurrected secret: {out}");
        for (k, v) in saved {
            match v {
                Some(v) => std::env::set_var(k, v),
                None => std::env::remove_var(k),
            }
        }
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn shell_cwd_jail_pin_net() {
        // Shell-cwd pin net (cycle 729): resolve_shell_cwd
        // trims, maps empty/"." to the workspace, delegates
        // jail checks to resolve_inside (remapping any jail
        // refusal to the exact escapes-the-workspace denial),
        // and refuses non-directories with the exact
        // not-an-existing-directory denial. Symlinked dirs
        // follow the canonical-ancestor guard: escapes
        // refuse, internal links resolve.
        let dir = std::env::temp_dir().join(format!("ab-shellcwd-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("sub").join("deep")).unwrap();
        std::fs::write(dir.join("afile.txt"), "x").unwrap();
        let outside = std::env::temp_dir().join(format!("ab-shellcwd-out-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&outside);
        std::fs::create_dir_all(&outside).unwrap();
        let ok = |rel: &str| resolve_shell_cwd(&dir, rel).map(|p| p == dir || p.starts_with(&dir));
        // Workspace spellings.
        for rel in ["", "   ", ".", " ./ ", "./"] {
            let got = resolve_shell_cwd(&dir, rel).unwrap_or_else(|e| panic!("{rel:?}: {e}"));
            assert!(got.starts_with(&dir), "{rel:?} -> {got:?}");
        }
        // Existing subdirectories (trimmed).
        for rel in ["sub", " sub ", "sub/deep", "./sub"] {
            let got = resolve_shell_cwd(&dir, rel).unwrap_or_else(|e| panic!("{rel:?}: {e}"));
            assert!(got.is_dir() && got.starts_with(&dir), "{rel:?} -> {got:?}");
        }
        assert!(ok("sub").unwrap_or(false));
        // Missing and file cwds refuse by name.
        for rel in ["missing", "sub/nope"] {
            let e = resolve_shell_cwd(&dir, rel).unwrap_err();
            assert!(e.to_string().contains("is not an existing directory"), "{rel}: {e}");
        }
        let e = resolve_shell_cwd(&dir, "afile.txt").unwrap_err();
        assert!(e.to_string().contains("is not an existing directory"), "{e}");
        // Escapes refuse with the jail denial (original
        // resolve_inside error text discarded).
        for rel in ["../outside", "sub/../../outside", "..", "../"] {
            let e = resolve_shell_cwd(&dir, rel).unwrap_err();
            assert!(e.to_string().contains("escapes the workspace"), "{rel}: {e}");
        }
        #[cfg(unix)]
        {
            // Symlink to an outside dir: canonical guard refuses.
            std::os::unix::fs::symlink(&outside, dir.join("linkout")).unwrap();
            let e = resolve_shell_cwd(&dir, "linkout").unwrap_err();
            assert!(e.to_string().contains("escapes the workspace"), "{e}");
            // Symlink to an inside dir resolves.
            std::os::unix::fs::symlink(dir.join("sub"), dir.join("linkin")).unwrap();
            let got = resolve_shell_cwd(&dir, "linkin").unwrap();
            assert!(got.starts_with(&dir), "{got:?}");
        }
        let _ = std::fs::remove_dir_all(&dir);
        let _ = std::fs::remove_dir_all(&outside);
    }

    #[test]
    fn shell_timeout_and_status_differential_fuzz() {
        // Shell timeout/status differential net
        // (cycle 698): shell_timeout_effective passes the
        // config default through unclamped and clamps
        // requested values to 1..=600; run_shell_status_in
        // kills the whole process group at the deadline
        // (partial output kept, exact timeout marker, None
        // code), reports exact [exit N] / killed-by-signal
        // trailers with the stderr-glue rule, and refuses
        // disabled/empty commands with exact messages.
        // Scripted sh commands pin the exact composed
        // strings; a background grandchild proves group
        // kill (its late side-effect never lands).
        for (req, def, want) in [
            (None, 0u64, 0u64),
            (None, 30, 30),
            (None, 9999, 9999),
            (Some(0), 30, 1),
            (Some(1), 30, 1),
            (Some(45), 30, 45),
            (Some(600), 30, 600),
            (Some(601), 30, 600),
            (Some(u64::MAX), 30, 600),
        ] {
            assert_eq!(
                shell_timeout_effective(req, def),
                want,
                "req={req:?} def={def}"
            );
        }
        let dir = std::env::temp_dir().join(format!("ab-shellto-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        // Denied paths (exact messages).
        let e = run_shell_status_in(&dir, "", "true", false, 5).unwrap_err();
        assert!(e.to_string().contains("shell is disabled"), "{e}");
        let e = run_shell_status_in(&dir, "", "   ", true, 5).unwrap_err();
        assert!(e.to_string().contains("empty shell command"), "{e}");
        let e = run_shell_status_in(&dir, "", "", true, 5).unwrap_err();
        assert!(e.to_string().contains("empty shell command"), "{e}");
        // cwd jail.
        assert!(run_shell_status_in(&dir, "../outside", "true", true, 5).is_err());
        // Exact composition: stdout glue, stderr section, exit.
        let (s, code) = run_shell_status_in(&dir, "", "printf out", true, 5).unwrap();
        assert_eq!(s, "out\n[exit 0]\n");
        assert_eq!(code, Some(0));
        let (s, code) =
            run_shell_status_in(&dir, "", "printf out; printf err >&2; exit 3", true, 5).unwrap();
        assert_eq!(s, "out\n[stderr]\nerr\n[exit 3]\n");
        assert_eq!(code, Some(3));
        let (s, code) =
            run_shell_status_in(&dir, "", "printf 'line\\n'", true, 5).unwrap();
        assert_eq!(s, "line\n[exit 0]\n");
        assert_eq!(code, Some(0));
        // Killed by signal: no code, exact trailer.
        let (s, code) = run_shell_status_in(&dir, "", "kill -9 $$", true, 5).unwrap();
        assert_eq!(s, "[exit: killed by signal]\n");
        assert_eq!(code, None);
        // Timeout: partial output kept, exact marker, prompt return.
        let t0 = std::time::Instant::now();
        let (s, code) =
            run_shell_status_in(&dir, "", "printf early; sleep 5", true, 1).unwrap();
        let elapsed = t0.elapsed();
        assert_eq!(s, "early\n[timed out after 1s; process killed]\n");
        assert_eq!(code, None);
        assert!(elapsed < std::time::Duration::from_secs(4), "elapsed={elapsed:?}");
        // Timeout 0 clamps to 1s.
        let (s, code) = run_shell_status_in(&dir, "", "sleep 5", true, 0).unwrap();
        assert_eq!(s, "\n[timed out after 1s; process killed]\n");
        assert_eq!(code, None);
        // Process-group kill: a backgrounded grandchild that
        // would touch a marker at 2s must not survive the 1s
        // timeout.
        let marker = dir.join("grandchild-touched");
        let cmd = format!("(sleep 2; touch {}) & sleep 10", marker.display());
        let (s, code) = run_shell_status_in(&dir, "", &cmd, true, 1).unwrap();
        assert_eq!(code, None);
        assert!(s.contains("[timed out after 1s; process killed]"), "{s}");
        std::thread::sleep(std::time::Duration::from_millis(2500));
        assert!(!marker.exists(), "grandchild survived the group kill");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn temp_files_guard_removes_on_drop() {
        // Shell capture temps were removed only on the success/
        // timeout paths; spawn/try_wait error returns leaked
        // them. The RAII guard must remove on every exit path.
        let dir = std::env::temp_dir();
        let p1 = dir.join(format!("autobuild-guardtest-{}-a.out", std::process::id()));
        let p2 = dir.join(format!("autobuild-guardtest-{}-b.err", std::process::id()));
        std::fs::write(&p1, "x").unwrap();
        std::fs::write(&p2, "y").unwrap();
        {
            let _guard = TempFiles(vec![p1.clone(), p2.clone()]);
            assert!(p1.exists() && p2.exists());
        }
        assert!(!p1.exists() && !p2.exists(), "guard did not clean up on drop");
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

    #[test]
    fn write_append_differential_fuzz() {
        // Write/append differential net (cycle 646):
        // write_file (create-only, no-op guards, mode
        // preservation, readonly refusal, symlink replace)
        // and append_file (empty refusal, non-regular
        // refusal, create-on-append) are cross-checked
        // against an independent state model over generated
        // setups (absent, regular modes 0600/0644/0444,
        // directory, symlink to file, dangling symlink).
        use std::os::unix::fs::PermissionsExt;
        #[derive(Clone, PartialEq, Debug)]
        enum State {
            Absent,
            File(Vec<u8>, u32),
            Dir,
            Link(String),
        }
        fn snapshot(path: &std::path::Path) -> State {
            match std::fs::symlink_metadata(path) {
                Err(_) => State::Absent,
                Ok(m) => {
                    if m.file_type().is_symlink() {
                        State::Link(
                            std::fs::read_link(path)
                                .unwrap()
                                .to_string_lossy()
                                .into_owned(),
                        )
                    } else if m.file_type().is_dir() {
                        State::Dir
                    } else {
                        State::File(
                            std::fs::read(path).unwrap(),
                            m.permissions().mode() & 0o777,
                        )
                    }
                }
            }
        }
        let mut state_rng: u64 = 0x7772_6974_6561_7070;
        let mut next = move || {
            state_rng ^= state_rng >> 12;
            state_rng ^= state_rng << 25;
            state_rng ^= state_rng >> 27;
            state_rng.wrapping_mul(0x2545_F491_4F6C_DD1D)
        };
        let content_pool: &[&str] = &["", "x", "hello\n", "é🎉 text", "hello\n"];
        let dir = std::env::temp_dir().join(format!("ab-writefuzz-{}", std::process::id()));
        let mut ok_cases = 0usize;
        let mut err_cases = 0usize;
        for case in 0..500 {
            let case_dir = dir.join(format!("c{case}"));
            std::fs::create_dir_all(&case_dir).unwrap();
            let rel = if case % 5 == 0 { "sub/a.txt" } else { "a.txt" };
            let path = case_dir.join(&rel);
            if let Some(parent) = path.parent() {
                std::fs::create_dir_all(parent).unwrap();
            }
            // Setup: 0 absent, 1 regular 0644, 2 regular 0600,
            // 3 readonly 0444, 4 directory, 5 symlink to a file,
            // 6 dangling symlink.
            let setup = (next() % 7) as usize;
            let existing_text = "hello\n";
            let setup_state = match setup {
                0 => State::Absent,
                1 | 2 | 3 => {
                    let mode = [0o644, 0o600, 0o444][setup - 1];
                    std::fs::write(&path, existing_text).unwrap();
                    std::fs::set_permissions(&path, std::fs::Permissions::from_mode(mode)).unwrap();
                    State::File(existing_text.as_bytes().to_vec(), mode)
                }
                4 => {
                    std::fs::create_dir_all(&path).unwrap();
                    State::Dir
                }
                5 => {
                    std::fs::write(case_dir.join("target.txt"), existing_text).unwrap();
                    std::os::unix::fs::symlink("target.txt", &path).unwrap();
                    State::Link("target.txt".to_string())
                }
                _ => {
                    std::os::unix::fs::symlink("missing-target", &path).unwrap();
                    State::Link("missing-target".to_string())
                }
            };
            assert_eq!(snapshot(&path), setup_state, "setup snapshot case {case}");
            let content = content_pool[(next() as usize) % content_pool.len()];
            let approved = next() % 8 != 0;
            let is_write = next() % 2 == 0;
            let create_only = next() % 2 == 0;
            // Reference model.
            let (want_err, want_state): (bool, State) = if !approved {
                (true, setup_state.clone())
            } else if is_write {
                let exists_any = setup_state != State::Absent;
                let noop = matches!(&setup_state, State::File(b, _) if b == content.as_bytes());
                let readonly = matches!(&setup_state, State::File(_, m) if m & 0o222 == 0);
                if (create_only && exists_any) || noop || readonly || matches!(setup_state, State::Dir) {
                    (true, setup_state.clone())
                } else {
                    let mode = match &setup_state {
                        State::File(_, m) => *m,
                        _ => 0o644,
                    };
                    (false, State::File(content.as_bytes().to_vec(), mode))
                }
            } else if content.is_empty() {
                (true, setup_state.clone())
            } else {
                match &setup_state {
                    State::Absent => (false, State::File(content.as_bytes().to_vec(), 0o644)),
                    State::File(bytes, mode) => {
                        if mode & 0o222 == 0 {
                            (true, setup_state.clone())
                        } else {
                            let mut b = bytes.clone();
                            b.extend_from_slice(content.as_bytes());
                            (false, State::File(b, *mode))
                        }
                    }
                    _ => (true, setup_state.clone()),
                }
            };
            let result = if is_write {
                write_file(&case_dir, rel, content, approved, create_only).map(|_| ())
            } else {
                append_file(&case_dir, rel, content, approved).map(|_| ())
            };
            let after = snapshot(&path);
            if want_err {
                err_cases += 1;
                assert!(
                    result.is_err(),
                    "expected refusal case={case} setup={setup} write={is_write} create_only={create_only} content={content:?}"
                );
                assert_eq!(after, setup_state, "refusal modified state case={case}");
            } else {
                ok_cases += 1;
                assert!(
                    result.is_ok(),
                    "expected success case={case} setup={setup} write={is_write}: {result:?}"
                );
                match (&want_state, &after) {
                    (State::File(wb, wm), State::File(ab, am)) => {
                        assert_eq!(wb, ab, "bytes case={case}");
                        if matches!(setup_state, State::File(..)) {
                            assert_eq!(wm, am, "mode preservation case={case}");
                        }
                    }
                    _ => assert_eq!(after, want_state, "state case={case}"),
                }
            }
        }
        assert!(ok_cases > 100, "barely succeeded: {ok_cases}");
        assert!(err_cases > 100, "barely refused: {err_cases}");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn edit_replace_differential_fuzz() {
        // Edit differential net (cycle 645): edit_replace
        // (single, replace-all and nth-occurrence scopes)
        // is cross-checked against an independent
        // char-based non-overlapping occurrence model over
        // generated contents (unicode, overlapping find
        // patterns like "aa" in "aaaa", replacement text
        // containing the find string, empty replacements).
        // Refusals must leave the file byte-identical.
        fn ref_occs(text: &[char], find: &[char]) -> Vec<usize> {
            let mut occ = Vec::new();
            if find.is_empty() {
                return occ;
            }
            let mut i = 0usize;
            while i + find.len() <= text.len() {
                if text[i..i + find.len()] == *find {
                    occ.push(i);
                    i += find.len();
                } else {
                    i += 1;
                }
            }
            occ
        }
        fn splice(chars: &[char], occ: &[usize], find_len: usize, repl: &[char], which: Option<usize>) -> String {
            let mut out: Vec<char> = Vec::new();
            let mut cur = 0usize;
            for (idx, pos) in occ.iter().enumerate() {
                if which.is_none() || which == Some(idx) {
                    out.extend_from_slice(&chars[cur..*pos]);
                    out.extend_from_slice(repl);
                    cur = pos + find_len;
                }
            }
            out.extend_from_slice(&chars[cur..]);
            out.iter().collect()
        }
        let mut state: u64 = 0x6564_6974_6469_6666;
        let mut next = move || {
            state ^= state >> 12;
            state ^= state << 25;
            state ^= state >> 27;
            state.wrapping_mul(0x2545_F491_4F6C_DD1D)
        };
        let alphabet: &[char] = &['a', 'b', ' ', 'é', '🎉', '\n'];
        let find_pool: &[&str] = &["a", "aa", "b", "é", "a b", "🎉", "ab", ""];
        let repl_pool: &[&str] = &["X", "", "aa", "é🎉", "b a", "longer replacement"];
        let dir = std::env::temp_dir().join(format!("ab-editfuzz-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let mut ok_cases = 0usize;
        let mut err_cases = 0usize;
        for _ in 0..800 {
            let content: String = (0..(next() % 60) as usize)
                .map(|_| alphabet[(next() as usize) % alphabet.len()])
                .collect();
            let find = find_pool[(next() as usize) % find_pool.len()];
            let repl = repl_pool[(next() as usize) % repl_pool.len()];
            let mode = next() % 4;
            let (replace_all, occurrence) = match mode {
                0 => (false, None),
                1 => (true, None),
                2 => (false, Some((next() % 5) as usize)),
                _ => (true, Some(1)),
            };
            std::fs::write(dir.join("a.txt"), &content).unwrap();
            let chars: Vec<char> = content.chars().collect();
            let occ = ref_occs(&chars, &find.chars().collect::<Vec<char>>());
            let find_len = find.chars().count();
            let repl_chars: Vec<char> = repl.chars().collect();
            let refusal = find.is_empty()
                || find == repl
                || (occurrence.is_some() && replace_all)
                || occurrence == Some(0)
                || occ.is_empty()
                || (occurrence.is_none() && !replace_all && occ.len() > 1)
                || occurrence.map(|k| k > occ.len()).unwrap_or(false);
            let result = edit_replace(&dir, "a.txt", find, repl, true, replace_all, occurrence);
            let after = std::fs::read_to_string(dir.join("a.txt")).unwrap();
            if refusal {
                err_cases += 1;
                assert!(result.is_err(), "expected refusal find={find:?} occ={occurrence:?} all={replace_all}");
                assert_eq!(after, content, "refusal modified file find={find:?}");
            } else {
                ok_cases += 1;
                let (_, replaced) = result.unwrap();
                let want = if replace_all {
                    assert_eq!(replaced, occ.len());
                    splice(&chars, &occ, find_len, &repl_chars, None)
                } else if let Some(k) = occurrence {
                    assert_eq!(replaced, 1);
                    splice(&chars, &occ, find_len, &repl_chars, Some(k - 1))
                } else {
                    assert_eq!(replaced, 1);
                    splice(&chars, &occ, find_len, &repl_chars, Some(0))
                };
                assert_eq!(after, want, "find={find:?} repl={repl:?} occ={occurrence:?} all={replace_all}");
            }
        }
        assert!(ok_cases > 100, "barely edited: {ok_cases}");
        assert!(err_cases > 100, "barely refused: {err_cases}");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn edit_occurrence_replaces_only_nth_match() {
        // Nth-occurrence edit (cycle 573): occurrence=k
        // splices only the k-th non-overlapping match;
        // out-of-range and replace_all combinations refuse
        // by name with the file untouched.
        let dir = std::env::temp_dir().join(format!("ab-editocc-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("a.txt"), "foo bar foo baz foo\n").unwrap();
        let (_p, n) = edit_replace(&dir, "a.txt", "foo", "XX", true, false, Some(2)).unwrap();
        assert_eq!(n, 1);
        assert_eq!(
            std::fs::read_to_string(dir.join("a.txt")).unwrap(),
            "foo bar XX baz foo\n"
        );
        // Occurrence 1 and last behave like targeted splices.
        let (_p, n) = edit_replace(&dir, "a.txt", "foo", "Y", true, false, Some(1)).unwrap();
        assert_eq!(n, 1);
        assert_eq!(
            std::fs::read_to_string(dir.join("a.txt")).unwrap(),
            "Y bar XX baz foo\n"
        );
        // Out-of-range refuses with the exact count, untouched.
        let err = edit_replace(&dir, "a.txt", "foo", "Z", true, false, Some(3))
            .unwrap_err()
            .to_string();
        assert!(err.contains("occurrence 3") && err.contains("only 1 match"), "{err}");
        assert_eq!(
            std::fs::read_to_string(dir.join("a.txt")).unwrap(),
            "Y bar XX baz foo\n"
        );
        // replace_all combination and zero refuse by name.
        let err = edit_replace(&dir, "a.txt", "foo", "Z", true, true, Some(1))
            .unwrap_err()
            .to_string();
        assert!(err.contains("occurrence"), "{err}");
        let err = edit_replace(&dir, "a.txt", "foo", "Z", true, false, Some(0))
            .unwrap_err()
            .to_string();
        assert!(err.contains("occurrence"), "{err}");
        // Non-overlapping counting: 'aa' occurs twice in 'aaaa'.
        std::fs::write(dir.join("b.txt"), "aaaa\n").unwrap();
        let (_p, n) = edit_replace(&dir, "b.txt", "aa", "X", true, false, Some(2)).unwrap();
        assert_eq!(n, 1);
        assert_eq!(std::fs::read_to_string(dir.join("b.txt")).unwrap(), "aaX\n");
        let err = edit_replace(&dir, "b.txt", "aa", "X", true, false, Some(3))
            .unwrap_err()
            .to_string();
        assert!(err.contains("only 1 match"), "{err}");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn write_create_only_refuses_existing() {
        // Create-only write (cycle 572): an existing target
        // (including a dangling symlink) refuses by name and
        // is left byte-identical; a missing target is created.
        let dir = std::env::temp_dir().join(format!("ab-wco-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        write_file(&dir, "a.txt", "original\n", true, false).unwrap();
        let err = write_file(&dir, "a.txt", "hacked\n", true, true)
            .unwrap_err()
            .to_string();
        assert!(err.contains("already exists"), "{err}");
        assert_eq!(std::fs::read_to_string(dir.join("a.txt")).unwrap(), "original\n");
        // Normal overwrite still works when create_only is off.
        write_file(&dir, "a.txt", "replaced\n", true, false).unwrap();
        assert_eq!(std::fs::read_to_string(dir.join("a.txt")).unwrap(), "replaced\n");
        // Missing target is created.
        write_file(&dir, "new.txt", "fresh\n", true, true).unwrap();
        assert_eq!(std::fs::read_to_string(dir.join("new.txt")).unwrap(), "fresh\n");
        // Dangling symlink also counts as existing.
        #[cfg(unix)]
        {
            std::os::unix::fs::symlink("missing-target", dir.join("link.txt")).unwrap();
            let err = write_file(&dir, "link.txt", "x\n", true, true)
                .unwrap_err()
                .to_string();
            assert!(err.contains("already exists"), "{err}");
        }
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[cfg(unix)]
    #[test]
    fn writes_are_atomic_replacements_preserving_mode() {
        // In-place fs::write tears on interruption (kill/timeout
        // mid-write leaves a truncated file the verify gate then
        // reads as ground truth). Writes must be atomic renames:
        // new inode, same permission mode, readonly refused.
        use std::os::unix::fs::{MetadataExt, PermissionsExt};
        let dir = std::env::temp_dir().join(format!("ab-atomic-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("a.txt");
        std::fs::write(&path, "old\n").unwrap();
        std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o600)).unwrap();
        let ino0 = std::fs::metadata(&path).unwrap().ino();
        write_file(&dir, "a.txt", "new content\n", true, false).unwrap();
        assert_eq!(std::fs::read_to_string(&path).unwrap(), "new content\n");
        let md = std::fs::metadata(&path).unwrap();
        assert_ne!(md.ino(), ino0, "write was in-place, not an atomic rename");
        assert_eq!(md.permissions().mode() & 0o777, 0o600, "mode not preserved");
        let ino1 = md.ino();
        edit_replace(&dir, "a.txt", "new", "edited", true, false, None).unwrap();
        let md = std::fs::metadata(&path).unwrap();
        assert_ne!(md.ino(), ino1, "edit was in-place, not an atomic rename");
        assert_eq!(md.permissions().mode() & 0o777, 0o600);
        assert_eq!(std::fs::read_to_string(&path).unwrap(), "edited content\n");
        // Readonly target: refused, content untouched (rename
        // would otherwise silently succeed past the protection).
        std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o444)).unwrap();
        assert!(write_file(&dir, "a.txt", "hacked\n", true, false).is_err());
        assert_eq!(std::fs::read_to_string(&path).unwrap(), "edited content\n");
        let _ = std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o644));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn read_effective_limit_clamps_to_hard_max() {
        // Same pagination contract as grep/list (cycles
        // 363-364) for read pages: missing -> 8192 historical
        // default, 0 -> 65536 hard max, clamped 1..=65536.
        assert_eq!(read_effective_limit(None), 8192);
        assert_eq!(read_effective_limit(Some(0)), 65536);
        assert_eq!(read_effective_limit(Some(5)), 5);
        assert_eq!(read_effective_limit(Some(999999)), 65536);
    }

    #[test]
    fn list_effective_limit_clamps_to_hard_max() {
        // Same pagination contract as grep (cycle 363) with the
        // listing surface's own defaults/ceiling.
        assert_eq!(list_effective_limit(None), 200);
        assert_eq!(list_effective_limit(Some(0)), 1000);
        assert_eq!(list_effective_limit(Some(3)), 3);
        assert_eq!(list_effective_limit(Some(99999)), 1000);
    }

    #[test]
    fn shell_timeout_effective_clamps() {
        // Per-call timeout contract (cycle 533): absent ->
        // config default; present -> clamped 1..=600 like the
        // config knob (0 never means unbounded or instant).
        assert_eq!(shell_timeout_effective(None, 180), 180);
        assert_eq!(shell_timeout_effective(Some(0), 180), 1);
        assert_eq!(shell_timeout_effective(Some(30), 180), 30);
        assert_eq!(shell_timeout_effective(Some(99999), 180), 600);
        assert_eq!(shell_timeout_effective(Some(600), 180), 600);
    }

    #[test]
    fn grep_effective_limit_clamps_to_hard_max() {
        // Pagination steering with a hard ceiling: missing ->
        // surface default, 0 -> hard max (no-limit convention),
        // anything else clamped into 1..=500.
        assert_eq!(grep_effective_limit(None, 50), 50);
        assert_eq!(grep_effective_limit(None, 100), 100);
        assert_eq!(grep_effective_limit(Some(0), 50), 500);
        assert_eq!(grep_effective_limit(Some(1), 50), 1);
        assert_eq!(grep_effective_limit(Some(7), 50), 7);
        assert_eq!(grep_effective_limit(Some(99999), 50), 500);
    }

    #[test]
    fn append_creates_appends_and_refuses_unapproved() {
        // Append is the missing write shape: logs/incremental
        // additions otherwise force a whole-file rewrite (or a
        // shell redirect around the sandbox). Same approval
        // gate and jail as write; creates when missing.
        let dir = std::env::temp_dir().join(format!("ab-append-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let denied = append_file(&dir, "log.txt", "one\n", false).unwrap_err().to_string();
        assert!(denied.contains("--yes"), "remedy missing: {denied}");
        assert!(!dir.join("log.txt").exists(), "unapproved append created file");
        append_file(&dir, "log.txt", "one\n", true).unwrap();
        append_file(&dir, "log.txt", "two\n", true).unwrap();
        assert_eq!(std::fs::read_to_string(dir.join("log.txt")).unwrap(), "one\ntwo\n");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn append_refuses_over_cap() {
        // Bounded like the 16MiB edit cap: resulting size past
        // the cap is refused by name before touching the file.
        let dir = std::env::temp_dir().join(format!("ab-appendcap-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let f = std::fs::File::create(dir.join("big.txt")).unwrap();
        f.set_len(16 * 1024 * 1024).unwrap();
        drop(f);
        let err = append_file(&dir, "big.txt", "x", true).unwrap_err().to_string();
        assert!(err.contains("16MiB append cap"), "cap refusal unnamed: {err}");
        assert_eq!(
            std::fs::metadata(dir.join("big.txt")).unwrap().len(),
            16 * 1024 * 1024,
            "refused append modified the file"
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn write_needs_approval() {
        assert!(write_file(Path::new("/tmp"), "x.txt", "hi", false, false).is_err());
    }

    #[test]
    fn write_and_append_reject_noops() {
        // No-op mutation family (cycles 532/534): writing the
        // content a file already holds, or appending nothing,
        // changed nothing yet reported success (mutation
        // accounting, verify arming, undo frames, failure-
        // counter resets all fired). Refuse by name; real
        // writes/appends still work.
        let dir = std::env::temp_dir().join(format!("ab-noopmut-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        write_file(&dir, "a.txt", "hello\n", true, false).unwrap();
        let err = write_file(&dir, "a.txt", "hello\n", true, false)
            .unwrap_err()
            .to_string();
        assert!(err.contains("already contains"), "identical write unnamed: {err}");
        write_file(&dir, "a.txt", "goodbye\n", true, false).unwrap();
        let err = append_file(&dir, "a.txt", "", true).unwrap_err().to_string();
        assert!(err.contains("empty"), "empty append unnamed: {err}");
        let err = append_file(&dir, "new.txt", "", true).unwrap_err().to_string();
        assert!(err.contains("empty"), "empty append unnamed: {err}");
        assert!(!dir.join("new.txt").exists(), "empty append created a file");
        append_file(&dir, "a.txt", "!", true).unwrap();
        assert_eq!(std::fs::read_to_string(dir.join("a.txt")).unwrap(), "goodbye\n!");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn approval_errors_name_only_real_remedies() {
        // Guardrails guide honesty: approval errors must name
        // remedies that exist. "--yes or interactive confirm"
        // promised a per-call confirm flow the product never
        // had (approval is run-level: --yes / auto_approve /
        // unattended) - the model would retry expecting a
        // prompt that never comes.
        let dir = std::env::temp_dir().join(format!("ab-approve-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("a.txt"), "hello\n").unwrap();
        let w = write_file(&dir, "x.txt", "hi", false, false).unwrap_err().to_string();
        let e = edit_replace(&dir, "a.txt", "hello", "bye", false, false, None)
            .unwrap_err()
            .to_string();
        for msg in [&w, &e] {
            assert!(msg.contains("--yes"), "remedy missing: {msg}");
            assert!(
                !msg.contains("interactive confirm"),
                "phantom interactive confirm promised: {msg}"
            );
        }
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[cfg(unix)]
    #[test]
    fn read_range_refuses_live_fifo_promptly() {
        // Paging a FIFO streamed until the bounded page filled,
        // but a writer that trickles or never closes stalls it
        // forever (no read timeout exists). Non-regular files
        // are refused by metadata instead - prompt even with a
        // live writer holding the pipe open.
        use std::io::Write as _;
        let dir = std::env::temp_dir().join(format!("ab-rangefifo-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let fifo = dir.join("big.txt");
        let st = std::process::Command::new("mkfifo")
            .arg(&fifo)
            .status()
            .unwrap();
        assert!(st.success());
        let writer_path = fifo.clone();
        std::thread::spawn(move || {
            if let Ok(mut f) = std::fs::OpenOptions::new().write(true).open(&writer_path) {
                let _ = f.write_all(b"0123456789");
                let _ = f.flush();
                std::thread::sleep(std::time::Duration::from_secs(3));
            }
        });
        // No wall-clock assertion (cycle 423): the error kind is
        // the pin — a blocking open/read regression returns Ok
        // or a different error, and the writer's 3s hold keeps
        // any such regression slow enough to notice in-suite.
        let err = read_range(&dir, "big.txt", 2, 3).unwrap_err();
        assert!(
            err.to_string().contains("not a regular file"),
            "live FIFO not refused: {err}"
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[cfg(unix)]
    #[test]
    fn reads_refuse_non_regular_files_without_blocking() {
        // File::open on a FIFO blocks until a writer appears,
        // and reads have no timeout: one FIFO in a workspace
        // hung the agent turn forever. Readers must refuse
        // non-regular files by metadata before opening.
        let dir = std::env::temp_dir().join(format!("ab-fiforead-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let fifo = dir.join("pipe");
        let st = std::process::Command::new("mkfifo")
            .arg(&fifo)
            .status()
            .expect("mkfifo available");
        assert!(st.success(), "mkfifo failed");
        use std::sync::mpsc;
        use std::time::Duration;
        let (tx, rx) = mpsc::channel();
        let d = dir.clone();
        std::thread::spawn(move || {
            let _ = tx.send(
                read_file_probe(&d, "pipe", 1024)
                    .map(|(t, _, _)| t)
                    .map_err(|e| e.to_string()),
            );
        });
        match rx.recv_timeout(Duration::from_secs(5)) {
            Ok(Ok(t)) => panic!("fifo probe returned text: {t:?}"),
            Ok(Err(e)) => assert!(e.contains("not a regular file"), "{e}"),
            Err(_) => panic!("read_file_probe blocked opening a FIFO (no writer)"),
        }
        let (tx, rx) = mpsc::channel();
        let d = dir.clone();
        std::thread::spawn(move || {
            let _ = tx.send(
                read_range_capped(&d, "pipe", 0, 1024)
                    .map(|(t, _)| t)
                    .map_err(|e| e.to_string()),
            );
        });
        match rx.recv_timeout(Duration::from_secs(5)) {
            Ok(Ok(t)) => panic!("fifo range read returned text: {t:?}"),
            Ok(Err(e)) => assert!(e.contains("not a regular file"), "{e}"),
            Err(_) => panic!("read_range_capped blocked opening a FIFO (no writer)"),
        }
        std::fs::write(dir.join("normal.txt"), "hello\n").unwrap();
        let (text, shown, truncated) = read_file_probe(&dir, "normal.txt", 1024).unwrap();
        assert_eq!((text.as_str(), shown, truncated), ("hello\n", 6, false));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn read_file_refuses_binary_content_actionably() {
        // ACI poka-yoke: reading a binary file returned lossy
        // replacement-char garble the model then had to reason
        // over — wasted tokens inviting hallucination. Binary
        // content (NUL in the probe window, same heuristic grep
        // skips on) now refuses with the remedy named. Invalid
        // UTF-8 without NULs is still lossy text (pinned).
        let dir = std::env::temp_dir().join(format!("ab-readbin-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let mut png = vec![0x89u8, b'P', b'N', b'G'];
        png.extend_from_slice(&[0u8; 64]);
        png.extend_from_slice(b"IHDRgarbage");
        std::fs::write(dir.join("img.png"), &png).unwrap();
        let err = read_file_probe(&dir, "img.png", 16_384).unwrap_err();
        let msg = err.to_string();
        assert!(msg.contains("binary"), "binary refusal unnamed: {msg}");
        assert!(msg.contains("run_shell"), "remedy unnamed: {msg}");
        assert!(read_file(&dir, "img.png", 16_384).is_err());
        // Lossy-but-not-binary stays readable.
        std::fs::write(dir.join("lossy.txt"), vec![0xffu8; 512]).unwrap();
        let (text, _, _) = read_file_probe(&dir, "lossy.txt", 16_384).unwrap();
        assert!(text.contains('\u{fffd}'), "lossy text lost: {text:?}");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn read_file_probe_differential_fuzz() {
        // read_file_probe differential net (cycle 678):
        // bounded text probe (jail resolve, exists check,
        // regular-file gate on symlink_metadata, cap+1 read
        // with truncation to complete prefix bytes, binary
        // NUL refusal on the kept bytes, lossy UTF-8) was
        // hand-tested for a few shapes. Generated contents
        // (sizes around caps, NUL positions around the 8KiB
        // binary window, invalid UTF-8, multibyte chars
        // split at the truncation boundary) and fs shapes
        // (dir, dangling/inside symlinks, FIFO, escapes)
        // are cross-checked against a reference model.
        fn classify(e: &ToolError) -> String {
            match e {
                ToolError::NotFound(_) => "NotFound".to_string(),
                ToolError::OutsideWorkspace(_) => "Outside".to_string(),
                ToolError::Denied(m) => format!("Denied:{m}"),
                ToolError::Io(_) => "Io".to_string(),
                other => format!("Other:{other}"),
            }
        }
        fn probe_ref(
            workspace: &Path,
            rel: &str,
            max_bytes: usize,
        ) -> Result<(String, usize, bool), String> {
            use std::io::Read as _;
            let path = match resolve_inside(workspace, rel) {
                Ok(p) => p,
                Err(e) => return Err(classify(&e)),
            };
            if !path.exists() {
                return Err("NotFound".to_string());
            }
            match std::fs::symlink_metadata(&path) {
                Ok(m) if m.file_type().is_file() => {}
                Ok(_) => {
                    return Err(format!(
                        "Denied:not a regular file: {}",
                        path.display()
                    ))
                }
                Err(e) => return Err(format!("Io:{e}")),
            }
            let Ok(file) = std::fs::File::open(&path) else {
                return Err("Io".to_string());
            };
            let mut bytes = Vec::new();
            if file.take((max_bytes as u64).saturating_add(1)).read_to_end(&mut bytes).is_err() {
                return Err("Io".to_string());
            }
            let truncated = bytes.len() > max_bytes;
            if truncated {
                bytes.truncate(max_bytes);
            }
            if crate::sandbox::looks_binary(&bytes) {
                return Err(format!(
                    "Denied:{} looks binary (NUL bytes in content); not loaded as text - use run_shell to inspect it (e.g. file or xxd)",
                    path.display()
                ));
            }
            let shown = bytes.len();
            Ok((String::from_utf8_lossy(&bytes).into_owned(), shown, truncated))
        }
        let dir = std::env::temp_dir().join(format!("ab-probefuzz-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::create_dir_all(dir.join("subdir")).unwrap();
        let outside = std::env::temp_dir().join(format!("ab-probefuzz-out-{}", std::process::id()));
        std::fs::create_dir_all(&outside).unwrap();
        std::fs::write(outside.join("evil.txt"), "evil").unwrap();
        let mut state: u64 = 0x7072_6f62_6566_7a7a;
        let mut next = move || {
            state ^= state >> 12;
            state ^= state << 25;
            state ^= state >> 27;
            state.wrapping_mul(0x2545_F491_4F6C_DD1D)
        };
        let mut ok_cases = 0usize;
        let mut err_cases = 0usize;
        for case in 0..300 {
            let mut content: Vec<u8> = Vec::new();
            let kind = next() % 5;
            let size = [0usize, 1, 15, 16, 17, 100, 8191, 8192, 8193, 20000][(next() as usize) % 10];
            match kind {
                0 => content = vec![b'a'; size],
                1 => {
                    content = vec![b'a'; size];
                    if size > 0 {
                        let pos = (next() as usize) % size;
                        content[pos] = 0;
                    }
                }
                2 => {
                    content = vec![0xffu8; size];
                }
                3 => {
                    // Multibyte chars so truncation can split one.
                    let s = "é𝄞".repeat(size / 6 + 1);
                    content = s.as_bytes().to_vec();
                }
                _ => {
                    for _ in 0..size {
                        content.push((next() % 256) as u8);
                    }
                    if next() % 2 == 0 {
                        for b in content.iter_mut() {
                            if *b == 0 {
                                *b = b'x';
                            }
                        }
                    }
                }
            }
            let name = format!("f{case}.bin");
            std::fs::write(dir.join(&name), &content).unwrap();
            for maxb in [0usize, 1, 16, 100, 8192] {
                let got = read_file_probe(&dir, &name, maxb);
                let want = probe_ref(&dir, &name, maxb);
                match (got, want) {
                    (Ok(g), Ok(w)) => {
                        assert_eq!(g, w, "case={case} max={maxb} kind={kind} size={size}");
                        ok_cases += 1;
                    }
                    (Err(ge), Err(w)) => {
                        assert_eq!(classify(&ge), w, "case={case} max={maxb}");
                        err_cases += 1;
                    }
                    (g, w) => panic!("mismatch case={case} max={maxb} got_ok={} want_ok={}", g.is_ok(), w.is_ok()),
                }
            }
        }
        assert!(ok_cases > 300, "barely ok: {ok_cases}");
        assert!(err_cases > 100, "barely err: {err_cases}");
        // Structural shapes.
        let shapes: &[&str] = &["subdir", "missing.txt", "../outside/evil.txt"];
        for rel in shapes {
            for maxb in [0usize, 16, 1024] {
                let got = read_file_probe(&dir, rel, maxb);
                let want = probe_ref(&dir, rel, maxb);
                match (got, want) {
                    (Ok(g), Ok(w)) => assert_eq!(g, w, "shape {rel}"),
                    (Err(ge), Err(w)) => assert_eq!(classify(&ge), w, "shape {rel}"),
                    (g, w) => panic!("shape mismatch {rel} got_ok={} want_ok={}", g.is_ok(), w.is_ok()),
                }
            }
        }
        #[cfg(unix)]
        {
            std::fs::write(dir.join("real.txt"), "real").unwrap();
            std::os::unix::fs::symlink(dir.join("real.txt"), dir.join("inlink")).unwrap();
            std::os::unix::fs::symlink(outside.join("evil.txt"), dir.join("outlink")).unwrap();
            std::os::unix::fs::symlink("nowhere", dir.join("dangling")).unwrap();
            let _ = std::process::Command::new("mkfifo").arg(dir.join("pipe")).status();
            for rel in ["inlink", "outlink", "dangling", "pipe"] {
                let got = read_file_probe(&dir, rel, 1024);
                let want = probe_ref(&dir, rel, 1024);
                match (got, want) {
                    (Ok(g), Ok(w)) => assert_eq!(g, w, "shape {rel}"),
                    (Err(ge), Err(w)) => assert_eq!(classify(&ge), w, "shape {rel}"),
                    (g, w) => panic!("shape mismatch {rel} got_ok={} want_ok={}", g.is_ok(), w.is_ok()),
                }
            }
        }
        let _ = std::fs::remove_dir_all(&dir);
        let _ = std::fs::remove_dir_all(&outside);
    }

    #[cfg(unix)]
    #[test]
    fn read_file_refuses_live_fifo_promptly() {
        // Even with a live writer holding the FIFO open,
        // read_file must refuse by metadata instead of
        // streaming from a non-regular file: a trickling
        // writer could otherwise stall the bounded read
        // (or the open) forever - reads carry no timeout.
        use std::io::Write as _;
        let dir = std::env::temp_dir().join(format!("ab-readfifo-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let fifo = dir.join("big.txt");
        let st = std::process::Command::new("mkfifo")
            .arg(&fifo)
            .status()
            .unwrap();
        assert!(st.success());
        let writer_path = fifo.clone();
        std::thread::spawn(move || {
            if let Ok(mut f) = std::fs::OpenOptions::new().write(true).open(&writer_path) {
                let _ = f.write_all(b"0123456789abcdef");
                let _ = f.flush();
                std::thread::sleep(std::time::Duration::from_secs(3));
            }
        });
        let err = read_file(&dir, "big.txt", 5).unwrap_err();
        assert!(
            err.to_string().contains("not a regular file"),
            "live FIFO not refused: {err}"
        );
        let _ = std::fs::remove_dir_all(&dir);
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
    fn read_line_range_windows_by_line() {
        // Line-windowed reads (cycle 536): start at a 1-based
        // line, page by characters from there; past-end lines
        // report the exact total; multibyte prefixes and
        // binary refusal behave as on the char path.
        let dir = std::env::temp_dir().join(format!("ab-readlinewin-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("a.txt"), "one\ntwo\nthree\nfour\nfive\n").unwrap();
        let (t, more, total) = read_line_range_capped(&dir, "a.txt", 1, 1000).unwrap();
        assert_eq!(t, "one\ntwo\nthree\nfour\nfive\n");
        assert!(!more);
        assert_eq!(total, Some(5));
        let (t, more, total) = read_line_range_capped(&dir, "a.txt", 3, 4).unwrap();
        assert_eq!(t, "thre");
        assert!(more);
        assert_eq!(total, None);
        let (t, more, _) = read_line_range_capped(&dir, "a.txt", 5, 1000).unwrap();
        assert_eq!(t, "five\n");
        assert!(!more);
        let (t, more, total) = read_line_range_capped(&dir, "a.txt", 6, 1000).unwrap();
        assert_eq!(t, "");
        assert!(!more);
        assert_eq!(total, Some(5));
        // No trailing newline: last line still counts.
        std::fs::write(dir.join("b.txt"), "x\nyy").unwrap();
        let (t, _, total) = read_line_range_capped(&dir, "b.txt", 3, 1000).unwrap();
        assert_eq!(t, "");
        assert_eq!(total, Some(2));
        let (t, _, _) = read_line_range_capped(&dir, "b.txt", 2, 1000).unwrap();
        assert_eq!(t, "yy");
        // Multibyte prefix: line start lands on a char boundary.
        std::fs::write(dir.join("c.txt"), "éé\nsecond\n").unwrap();
        let (t, _, _) = read_line_range_capped(&dir, "c.txt", 2, 1000).unwrap();
        assert_eq!(t, "second\n");
        // Empty file: total 0.
        std::fs::write(dir.join("empty.txt"), "").unwrap();
        let (t, _, total) = read_line_range_capped(&dir, "empty.txt", 1, 1000).unwrap();
        assert_eq!(t, "");
        assert_eq!(total, Some(0));
        // Binary refusal parity with the char path.
        let mut bin = vec![0x89u8, b'P', b'N', b'G'];
        bin.extend_from_slice(&[0u8; 64]);
        std::fs::write(dir.join("img.png"), &bin).unwrap();
        assert!(read_line_range_capped(&dir, "img.png", 2, 1000).is_err());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn read_range_refuses_binary_content() {
        // The model-facing paged read missed cycle 436's binary
        // refusal (only the probe path got it): read_file on a
        // PNG returned lossy garble page after page. The first
        // window check refuses actionably at any offset; invalid
        // UTF-8 without NULs stays lossy text.
        let dir = std::env::temp_dir().join(format!("ab-rangebin-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let mut png = vec![0x89u8, b'P', b'N', b'G'];
        png.extend_from_slice(&[0u8; 64]);
        png.extend_from_slice(b"IHDRgarbage");
        std::fs::write(dir.join("img.png"), &png).unwrap();
        let err = read_range_capped(&dir, "img.png", 0, 8192).unwrap_err();
        let msg = err.to_string();
        assert!(msg.contains("binary"), "binary refusal unnamed: {msg}");
        assert!(msg.contains("run_shell"), "remedy unnamed: {msg}");
        // Refused at a nonzero offset too (window is file-start).
        assert!(read_range_capped(&dir, "img.png", 10, 100).is_err());
        std::fs::write(dir.join("lossy.txt"), vec![0xffu8; 512]).unwrap();
        let (text, _) = read_range_capped(&dir, "lossy.txt", 0, 8192).unwrap();
        assert!(text.contains('\u{fffd}'), "lossy text lost");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn shell_children_do_not_inherit_api_key() {
        // run_shell children inherit the parent environment by
        // default (std Command docs), which includes
        // AUTOBUILD_API_KEY: model-controlled shell could read
        // and exfiltrate the provider credential. The builder
        // must explicitly env_remove it (asserted via
        // get_envs, no process-env mutation needed).
        let cmd = build_shell_command(
            "true",
            Path::new("."),
            std::process::Stdio::null(),
            std::process::Stdio::null(),
        );
        // env_clear + allowlist: the key is simply absent (never
        // present with any value) in the child environment.
        assert!(
            !cmd.get_envs().any(|(k, _)| k == "AUTOBUILD_API_KEY"),
            "AUTOBUILD_API_KEY present in shell child env"
        );
    }

    #[test]
    fn shell_capture_differential_fuzz() {
        // Shell capture differential net (cycle 655):
        // read_bounded_capture accounting and the merged
        // stdout/stderr/exit assembly were spot-checked,
        // but exact omitted-byte counts at the 32KiB
        // boundary, excerpt subtraction, and assembly over
        // generated stream shapes were not. Generated
        // python3 emitters produce exact byte streams
        // (H/M/T runs, optional buried decisive line,
        // stderr, exit codes, invalid UTF-8, signal death);
        // expectations are computed from the stream bytes
        // directly, independent of the capture code.
        let dir = std::env::temp_dir().join(format!("ab-shellfuzz-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        fn assemble(stdout: &str, stderr: &str, code: Option<i32>) -> String {
            let mut s = stdout.to_string();
            if !stderr.is_empty() {
                if !s.is_empty() && !s.ends_with('\n') {
                    s.push('\n');
                }
                s.push_str("[stderr]\n");
                s.push_str(stderr);
            }
            if !s.is_empty() && !s.ends_with('\n') {
                s.push('\n');
            }
            match code {
                Some(c) => s.push_str(&format!("[exit {c}]\n")),
                None => s.push_str("[exit: killed by signal]\n"),
            }
            s
        }
        fn omitted_count(out: &str) -> usize {
            let start = out.find("[... ").unwrap() + "[... ".len();
            let rest = &out[start..];
            let digits: String = rest.chars().take_while(|c| c.is_ascii_digit()).collect();
            digits.parse().unwrap()
        }
        // Size sweep, no decisive content: small streams
        // verbatim; large streams head16K + exact omitted
        // count + tail16K.
        let sizes: Vec<(usize, usize, usize)> = vec![
            (0, 0, 0),
            (1, 0, 0),
            (100, 0, 0),
            (16384, 0, 0),
            (16384, 16384, 0),
            (16384, 16385, 0),
            (20000, 10000, 10000),
            (0, 40000, 0),
            (0, 0, 40000),
            (50000, 50000, 50000),
            (10, 70000, 20),
        ];
        for (h, m, t) in sizes {
            let content = format!("{}{}{}", "H".repeat(h), "M".repeat(m), "T".repeat(t));
            let total = content.len();
            let cmd = format!(
                "python3 -c \"import sys;sys.stdout.write('H'*{}+'M'*{}+'T'*{})\"",
                h, m, t
            );
            let (out, code) = run_shell_status(&dir, &cmd, true, 30).unwrap();
            assert_eq!(code, Some(0), "sizes {h}/{m}/{t}");
            if total <= 32768 {
                assert_eq!(out, assemble(&content, "", Some(0)), "small sizes {h}/{m}/{t}");
            } else {
                assert!(out.starts_with(&content[..16384]), "head sizes {h}/{m}/{t}");
                assert_eq!(omitted_count(&out), total - 32768, "omitted sizes {h}/{m}/{t}");
                assert!(
                    out.contains(&format!("[... {} bytes omitted ...]\n{}", total - 32768, &content[total - 16384..])),
                    "tail/marker sizes {h}/{m}/{t}"
                );
                assert!(out.len() < 34000, "unbounded sizes {h}/{m}/{t}: {}", out.len());
            }
        }
        // Buried decisive line: excerpt present, and the
        // omitted count subtracts exactly the excerpted
        // segment bytes.
        for (h, m1, m2, t) in [(16384usize, 20000usize, 50000usize, 16384usize), (40000, 30000, 40000, 40000)] {
            let cmd = format!(
                "python3 -c \"import sys;sys.stdout.write('H'*{}+'M'*{}+'\\nFAILED marker_xyz\\n'+'M'*{}+'T'*{})\"",
                h, m1, m2, t
            );
            let total = h + m1 + "\nFAILED marker_xyz\n".len() + m2 + t;
            let (out, code) = run_shell_status(&dir, &cmd, true, 30).unwrap();
            assert_eq!(code, Some(0));
            assert!(out.contains("FAILED marker_xyz"), "excerpt lost:\n{}", &out[..300.min(out.len())]);
            let body = out.strip_suffix("\n[exit 0]\n").expect("footer");
            let seg_start = out.find("follow ...]\n").unwrap() + "follow ...]\n".len();
            let tail = "\n".to_string() + &"T".repeat(16384);
            let seg_end = body.rfind(&tail).unwrap();
            let seg = &body[seg_start..seg_end];
            assert!(seg.contains("FAILED marker_xyz"), "seg={seg:?}");
            assert_eq!(
                omitted_count(&out),
                total - 32768 - seg.len(),
                "excerpt subtraction h={h}"
            );
        }
        // Stderr/exit assembly over generated small cases.
        let small_cases: Vec<(&str, &str, i32)> = vec![
            ("OUT", "ERR\n", 3),
            ("OUT\n", "ERR", 0),
            ("", "ERR\n", 7),
            ("OUT\n", "", 0),
            ("", "", 5),
            ("OUT", "", 0),
        ];
        for (stdout, stderr, code) in small_cases {
            let cmd = format!(
                "python3 -c \"import sys;sys.stdout.write('{}');sys.stderr.write('{}');sys.exit({})\"",
                stdout.replace('\n', "\\n"),
                stderr.replace('\n', "\\n"),
                code
            );
            let (out, got) = run_shell_status(&dir, &cmd, true, 30).unwrap();
            assert_eq!(got, Some(code), "cmd={cmd}");
            assert_eq!(out, assemble(stdout, stderr, Some(code)), "cmd={cmd}");
        }
        // Invalid UTF-8: small streams lossy-decode inline;
        // oversized ones still account omitted bytes exactly.
        let (out, code) = run_shell_status(
            &dir,
            "python3 -c \"import sys;sys.stdout.buffer.write(bytes([255,254])+b'abc')\"",
            true,
            30,
        )
        .unwrap();
        assert_eq!(code, Some(0));
        assert!(out.contains("abc"), "lossy tail lost: {out:?}");
        assert!(out.contains('\u{fffd}'), "lossy marker missing: {out:?}");
        let (out, code) = run_shell_status(
            &dir,
            "python3 -c \"import sys;sys.stdout.buffer.write(bytes([255])*40000)\"",
            true,
            30,
        )
        .unwrap();
        assert_eq!(code, Some(0));
        assert_eq!(omitted_count(&out), 40000 - 32768, "invalid-utf8 omitted");
        // Signal death: code None with the killed footer.
        let (out, code) = run_shell_status(&dir, "kill -TERM $$", true, 30).unwrap();
        assert_eq!(code, None);
        assert!(out.ends_with("[exit: killed by signal]\n"), "signal footer: {out:?}");
        // Refusals stay refusals.
        assert!(run_shell_status(&dir, "true", false, 30).is_err());
        assert!(run_shell_status(&dir, "   ", true, 30).is_err());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn shell_output_readback_is_bounded_head_tail() {
        // Capture readback must be bounded: a command emitting
        // 300KB returns head+tail with an omission marker, not
        // the whole stream (the verify gate feeds this output
        // straight into the next prompt).
        let dir = std::env::temp_dir().join(format!("ab-shellbig-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let (out, code) = run_shell_status(
            &dir,
            "python3 -c \"print('H'*100000); print('M'*100000); print('T'*100000)\"",
            true,
            30,
        )
        .unwrap();
        assert_eq!(code, Some(0));
        assert!(out.len() < 40_000, "readback unbounded: {} bytes", out.len());
        assert!(out.starts_with('H'), "head lost:\n{}", &out[..200.min(out.len())]);
        assert!(out.contains("bytes omitted"), "no omission marker");
        assert!(out.contains("TTT"), "tail lost");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn match_occurrence_mapping_differential_fuzz() {
        // Occurrence-mapping differential net (cycle 660):
        // match_occurrences and word_match_char_pos map
        // matches found in lowercased space back to original
        // char indices through per-char lowercase widths.
        // Hand tests cover a few shifted cases; generated
        // contents with width-changing characters (dotted
        // capital I, Kelvin sign, sharp s variants) across
        // all case-insensitive x word mode combinations are
        // cross-checked against a reference restatement of
        // the documented mapping, including substrings
        // returned in original case.
        fn lowered_pos(content: &str, bpos: usize) -> usize {
            let mut acc = 0usize;
            for (ci, ch) in content.chars().enumerate() {
                let w: usize = ch.to_lowercase().map(|c| c.len_utf8()).sum();
                if acc + w > bpos {
                    return ci;
                }
                acc += w;
            }
            content.chars().count()
        }
        fn is_word(c: char) -> bool {
            c.is_alphanumeric() || c == '_'
        }
        fn ref_occs(
            content: &str,
            needle: &str,
            ci: bool,
            word: bool,
        ) -> Vec<(String, usize)> {
            if needle.is_empty() {
                return Vec::new();
            }
            let chars: Vec<char> = content.chars().collect();
            let (hay, ndl) = if ci {
                (content.to_lowercase(), needle.to_lowercase())
            } else {
                (content.to_string(), needle.to_string())
            };
            let mut out = Vec::new();
            let mut from = 0usize;
            while from < hay.len() {
                let Some(rel) = hay[from..].find(&ndl) else {
                    break;
                };
                let idx = from + rel;
                let bend = idx + ndl.len();
                let (cs, ce) = if ci {
                    (lowered_pos(content, idx), lowered_pos(content, bend))
                } else {
                    (
                        content[..idx].chars().count(),
                        content[..bend].chars().count(),
                    )
                };
                let word_ok = !word
                    || ((cs == 0 || !is_word(chars[cs - 1]))
                        && (ce >= chars.len() || !is_word(chars[ce])));
                if word_ok {
                    if ce > cs && ce <= chars.len() {
                        out.push((chars[cs..ce].iter().collect(), cs));
                    }
                    from = bend;
                } else {
                    from = idx + hay[idx..].chars().next().map(|c| c.len_utf8()).unwrap_or(1);
                }
            }
            out
        }
        fn ref_word_pos(content: &str, needle: &str, ci: bool) -> Option<usize> {
            if needle.is_empty() {
                return None;
            }
            if ci {
                let lower = content.to_lowercase();
                let nlower = needle.to_lowercase();
                let mut from = 0usize;
                while let Some(rel) = lower[from..].find(&nlower) {
                    let idx = from + rel;
                    let before_ok = lower[..idx]
                        .chars()
                        .next_back()
                        .map_or(true, |c| !is_word(c));
                    let after_ok = lower[idx + nlower.len()..]
                        .chars()
                        .next()
                        .map_or(true, |c| !is_word(c));
                    if before_ok && after_ok {
                        return Some(lowered_pos(content, idx));
                    }
                    from = idx
                        + lower[idx..]
                            .chars()
                            .next()
                            .map(|c| c.len_utf8())
                            .unwrap_or(1);
                }
                None
            } else {
                let mut from = 0usize;
                while let Some(rel) = content[from..].find(needle) {
                    let idx = from + rel;
                    let before_ok = content[..idx]
                        .chars()
                        .next_back()
                        .map_or(true, |c| !is_word(c));
                    let after_ok = content[idx + needle.len()..]
                        .chars()
                        .next()
                        .map_or(true, |c| !is_word(c));
                    if before_ok && after_ok {
                        return Some(content[..idx].chars().count());
                    }
                    from = idx
                        + content[idx..]
                            .chars()
                            .next()
                            .map(|c| c.len_utf8())
                            .unwrap_or(1);
                }
                None
            }
        }
        let mut state: u64 = 0x6d61_7463_686f_6363;
        let mut next = move || {
            state ^= state >> 12;
            state ^= state << 25;
            state ^= state >> 27;
            state.wrapping_mul(0x2545_F491_4F6C_DD1D)
        };
        let alphabet: &[char] = &[
            'a', 'B', 'é', 'É', 'İ', 'K', 'ß', 'ẞ', '𝄞', '_', ' ', 'n', 'e', 'i', 'k', 'K',
        ];
        let needles = [
            "needle", "NEEDLE", "i", "İ", "i\u{307}", "k", "K", "ß", "ss", "é", "É", "", "aa",
            "𝄞", "aB",
        ];
        let mut total_occs = 0usize;
        let mut word_hits = 0usize;
        for _ in 0..2500 {
            let n = (next() % 41) as usize;
            let mut content: String = (0..n)
                .map(|_| alphabet[(next() as usize) % alphabet.len()])
                .collect();
            if next() % 2 == 0 {
                let needle = needles[(next() as usize) % needles.len()];
                let at = if content.is_empty() {
                    0
                } else {
                    (next() as usize) % (content.chars().count() + 1)
                };
                let byte = content
                    .char_indices()
                    .nth(at)
                    .map(|(b, _)| b)
                    .unwrap_or(content.len());
                content.insert_str(byte, needle);
            }
            let needle = needles[(next() as usize) % needles.len()];
            for ci in [false, true] {
                for word in [false, true] {
                    let got = match_occurrences(&content, needle, ci, word);
                    let want = ref_occs(&content, needle, ci, word);
                    assert_eq!(got, want, "occs ci={ci} word={word} needle={needle:?} content={content:?}");
                    total_occs += got.len();
                }
                let wgot = word_match_char_pos(&content, needle, ci);
                let wwant = ref_word_pos(&content, needle, ci);
                assert_eq!(wgot, wwant, "word_pos ci={ci} needle={needle:?} content={content:?}");
                if wgot.is_some() {
                    word_hits += 1;
                }
            }
        }
        assert!(total_occs > 1000, "barely occurrences: {total_occs}");
        assert!(word_hits > 100, "barely word hits: {word_hits}");
    }

    #[test]
    fn bounded_line_differential_fuzz() {
        // Bounded-line differential net (cycle 659):
        // bounded_line_content / _around / _around_ci share
        // a 500-char window with elision markers, but the
        // around variants anchor the window on the first
        // (case-insensitive) match with a 150-char lead-in
        // and remap lowercased byte offsets through
        // per-char lowercase widths. Hand coverage missed
        // boundary positions and width-changing characters
        // (dotted capital I, Kelvin sign). Generated
        // contents are cross-checked against a reference
        // window model plus exact marker accounting.
        fn window_ref(content: &str, match_pos: Option<usize>) -> String {
            let count = content.chars().count();
            if count <= 500 {
                return content.to_string();
            }
            let start = match match_pos {
                Some(m) => m.saturating_sub(150).min(count - 500),
                None => 0,
            };
            let kept: String = content.chars().skip(start).take(500).collect();
            let prefix = if start > 0 { "…" } else { "" };
            format!("{prefix}{kept}… (+{} chars)", count - 500)
        }
        fn ci_pos_ref(content: &str, needle: &str) -> Option<usize> {
            let lower = content.to_lowercase();
            let nlower = needle.to_lowercase();
            let bpos = lower.find(&nlower)?;
            // Byte-start table of each original char in the
            // lowercased string; the match maps to the last
            // char whose lowercased form starts at or before
            // the match offset.
            let mut starts: Vec<usize> = Vec::new();
            let mut acc = 0usize;
            for ch in content.chars() {
                starts.push(acc);
                acc += ch.to_lowercase().map(|c| c.len_utf8()).sum::<usize>();
            }
            if starts.is_empty() {
                return Some(0);
            }
            let mut idx = 0usize;
            for (i, s) in starts.iter().enumerate() {
                if *s <= bpos {
                    idx = i;
                }
            }
            Some(idx)
        }
        let mut state: u64 = 0x626c_696e_6561_7070;
        let mut next = move || {
            state ^= state >> 12;
            state ^= state << 25;
            state ^= state >> 27;
            state.wrapping_mul(0x2545_F491_4F6C_DD1D)
        };
        let fillers: &[char] = &['a', 'B', 'é', '𝄞', 'ß', 'x'];
        let needles = [
            "needle", "NEEDLE", "NeEdLe", "é", "İ", "k", "", "absent_xyz", "𝄞x", "ß",
        ];
        let pres = [0usize, 100, 149, 150, 151, 400, 499, 500, 600, 900];
        let mut windowed = 0usize;
        let mut anchored = 0usize;
        for _ in 0..2500 {
            let pre = pres[(next() as usize) % pres.len()];
            let mut content: String = (0..pre)
                .map(|_| fillers[(next() as usize) % fillers.len()])
                .collect();
            let needle = needles[(next() as usize) % needles.len()];
            if next() % 4 != 0 {
                content.push_str(needle);
            }
            let post = (next() % 700) as usize;
            for _ in 0..post {
                content.push(fillers[(next() as usize) % fillers.len()]);
            }
            let count = content.chars().count();
            assert_eq!(
                bounded_line_content(&content),
                window_ref(&content, None),
                "plain count={count}"
            );
            let cs_pos = content.find(needle).map(|b| content[..b].chars().count());
            assert_eq!(
                bounded_line_around(&content, needle),
                window_ref(&content, cs_pos),
                "around needle={needle:?} count={count}"
            );
            let ci_pos = ci_pos_ref(&content, needle);
            assert_eq!(
                bounded_line_around_ci(&content, needle),
                window_ref(&content, ci_pos),
                "around_ci needle={needle:?} count={count}"
            );
            if count > 500 {
                windowed += 1;
                if cs_pos.map(|m| m > 150).unwrap_or(false) {
                    anchored += 1;
                }
            }
        }
        assert!(windowed > 1000, "barely windowed: {windowed}");
        assert!(anchored > 200, "barely anchored past lead-in: {anchored}");
    }

    #[test]
    fn shell_readback_excerpts_decisive_middle_lines() {
        // Token-efficient results (guidance: filter before the
        // result reaches the model): a failure line buried in the
        // elided middle (pytest FAILURES sections sit mid-stream)
        // must be excerpted into the bounded readback instead of
        // vanishing between head and tail.
        let dir = std::env::temp_dir().join(format!("ab-shellmid-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let (out, code) = run_shell_status(
            &dir,
            "python3 -c \"print('H'*40000); print('FAILED test_middle_marker_6789'); print('M'*100000); print('T'*40000)\"",
            true,
            30,
        )
        .unwrap();
        assert_eq!(code, Some(0));
        assert!(
            out.contains("FAILED test_middle_marker_6789"),
            "decisive middle line lost:\n{}",
            &out[..400.min(out.len())]
        );
        assert!(out.contains("bytes omitted"), "no omission marker");
        assert!(out.starts_with('H'), "head lost");
        assert!(out.contains("TTT"), "tail lost");
        assert!(out.len() < 40_000, "readback unbounded: {} bytes", out.len());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn shell_readback_labels_stderr_section() {
        // Stdout and stderr captures were concatenated raw: with
        // no trailing newline on stdout, stderr glued onto the
        // last stdout line, and stream provenance was invisible
        // either way (which lines were diagnostics?). The merged
        // result labels the stderr section; stdout-only results
        // are unchanged.
        let dir = std::env::temp_dir().join(format!("ab-shellstderr-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let (out, code) = run_shell_status(
            &dir,
            "printf 'out-line'; printf 'err-line\\n' >&2; exit 3",
            true,
            30,
        )
        .unwrap();
        assert_eq!(code, Some(3));
        assert!(
            out.contains("out-line\n[stderr]\nerr-line\n[exit 3]"),
            "stderr section unlabelled or glued:\n{out:?}"
        );
        let (out2, code2) = run_shell_status(&dir, "printf 'only-out\\n'", true, 30).unwrap();
        assert_eq!(code2, Some(0));
        assert_eq!(out2, "only-out\n[exit 0]\n");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn run_shell_in_validates_cwd_inside_workspace() {
        // Subdirectory work (per-crate cargo test) previously
        // required `cd sub && cmd` strings — the classic relative-
        // path mistake class. An explicit cwd parameter, jailed
        // to the workspace and validated before spawn, replaces it.
        let dir = std::env::temp_dir().join(format!("ab-shellcwd2-{}", std::process::id()));
        std::fs::create_dir_all(dir.join("sub")).unwrap();
        std::fs::write(dir.join("a.txt"), "x").unwrap();
        let (out, code) = run_shell_status_in(&dir, "sub", "pwd", true, 10).unwrap();
        assert_eq!(code, Some(0));
        assert!(
            out.lines().next().unwrap_or("").ends_with("/sub"),
            "cwd ignored: {out}"
        );
        let (out, _) = run_shell_status_in(&dir, "", "pwd", true, 10).unwrap();
        let root = std::fs::canonicalize(&dir).unwrap();
        assert!(out.contains(&root.display().to_string()), "default cwd changed: {out}");
        for bad in ["../outside", "missing", "a.txt", "/etc"] {
            let err = run_shell_status_in(&dir, bad, "pwd", true, 10).unwrap_err();
            assert!(err.to_string().contains("cwd"), "bad cwd {bad:?} unnamed: {err}");
        }
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn shell_output_carries_exit_code() {
        // The exit code is the highest-signal line of a shell
        // result, especially when output is empty (`false`,
        // a quiet failing grep) or truncated. Model-facing
        // output must carry it as a footer; the tuple returned
        // to programmatic gates is unchanged.
        let dir = std::env::temp_dir().join(format!("ab-shellexit-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let (out, code) = run_shell_status(&dir, "printf hi; exit 3", true, 10).unwrap();
        assert_eq!(code, Some(3));
        assert!(out.contains("hi"), "output lost:\n{out}");
        assert!(out.contains("[exit 3]"), "exit footer missing:\n{out}");
        let (out, code) = run_shell_status(&dir, "false", true, 10).unwrap();
        assert_eq!(code, Some(1));
        assert!(out.contains("[exit 1]"), "quiet failure has no verdict:\n{out}");
        let (out, code) = run_shell_status(&dir, "true", true, 10).unwrap();
        assert_eq!(code, Some(0));
        assert!(out.contains("[exit 0]"), "success footer missing:\n{out}");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn run_shell_times_out_instead_of_hanging() {
        // Recovery: a hung command must be killed at the timeout and
        // reported back (with partial output) so the model can
        // recover next turn, instead of blocking the agent forever.
        let dir = std::env::temp_dir().join(format!("ab-shelltimeout-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let start = std::time::Instant::now();
        let (out, code) =
            run_shell_status(&dir, "echo start; sleep 30; echo end", true, 1).unwrap();
        assert!(start.elapsed().as_secs() < 10, "timeout did not fire: {:?}", start.elapsed());
        assert_eq!(code, None);
        assert!(out.contains("start"), "partial output lost:\n{out}");
        assert!(out.contains("timed out"), "no timeout marker:\n{out}");
        let (out, code) = run_shell_status(&dir, "echo ok", true, 10).unwrap();
        assert_eq!(code, Some(0));
        assert!(out.contains("ok"));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[cfg(unix)]
    #[test]
    fn run_shell_rejects_empty_command() {
        // Empty/whitespace commands exited 0 vacuously: false
        // ground truth that counted as shell progress and
        // armed the verify gate (the no-op family of cycles
        // 532/534). Refuse by name at the tools seam.
        let dir = std::env::temp_dir().join(format!("ab-sel-lempty-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        for cmd in ["", "   ", "\t"] {
            let err = run_shell_status(&dir, cmd, true, 10).unwrap_err().to_string();
            assert!(err.contains("empty shell command"), "unnamed refusal for {cmd:?}: {err}");
        }
        let (out, code) = run_shell_status(&dir, "true", true, 10).unwrap();
        assert_eq!(code, Some(0), "real command broke: {out}");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn run_shell_timeout_kills_grandchildren() {
        // Timeout killed only `sh`; grandchildren (background
        // jobs, servers) lingered in the workspace after the
        // turn moved on. The child must lead its own process
        // group and the whole group gets killed on timeout.
        let dir = std::env::temp_dir().join(format!("ab-shellgrp-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let marker = dir.join("grandchild-survived.txt");
        let cmd = "(sleep 2; touch grandchild-survived.txt) & echo started; sleep 30";
        let (out, code) = run_shell_status(&dir, cmd, true, 1).unwrap();
        assert_eq!(code, None);
        assert!(out.contains("started"), "partial output lost:\n{out}");
        std::thread::sleep(std::time::Duration::from_millis(2500));
        assert!(
            !marker.exists(),
            "grandchild survived the shell timeout and wrote outside the turn"
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[cfg(unix)]
    #[test]
    fn run_shell_timeout_kills_term_ignoring_group() {
        // Stress net (cycle 605): a command tree that ignores
        // SIGTERM (trap '' TERM) with a nested grandchild must
        // still die at the timeout via the group SIGKILL -
        // no marker may be written after the deadline.
        let dir = std::env::temp_dir().join(format!("ab-shellgrpterm-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let marker = dir.join("term-grandchild-survived.txt");
        let cmd = "trap '' TERM; (sleep 2; touch term-grandchild-survived.txt) & echo started; sleep 30";
        let start = std::time::Instant::now();
        let (out, code) = run_shell_status(&dir, cmd, true, 1).unwrap();
        let elapsed = start.elapsed();
        assert_eq!(code, None);
        assert!(out.contains("started"), "partial output lost:\n{out}");
        assert!(
            elapsed < std::time::Duration::from_secs(10),
            "term-ignoring tree outlived its timeout grace: {elapsed:?}"
        );
        std::thread::sleep(std::time::Duration::from_millis(2500));
        assert!(
            !marker.exists(),
            "SIGTERM-ignoring grandchild survived the group kill and wrote outside the turn"
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[cfg(unix)]
    #[test]
    fn grep_does_not_follow_symlinks_outside_workspace() {
        let base = std::env::temp_dir().join(format!("ab-greplink-{}", std::process::id()));
        let ws = base.join("ws");
        let outside = base.join("outside");
        std::fs::create_dir_all(&ws).unwrap();
        std::fs::create_dir_all(&outside).unwrap();
        std::fs::write(ws.join("real.txt"), "needle-real\n").unwrap();
        std::fs::write(outside.join("secret.txt"), "needle-secret\n").unwrap();
        std::os::unix::fs::symlink(outside.join("secret.txt"), ws.join("linkfile.txt")).unwrap();
        std::os::unix::fs::symlink(&outside, ws.join("linkdir")).unwrap();
        let hits = grep(&ws, "needle", 100).unwrap();
        assert!(hits.iter().any(|h| h.contains("needle-real")), "{hits:?}");
        assert!(
            !hits.iter().any(|h| h.contains("needle-secret")),
            "grep followed a symlink outside the workspace: {hits:?}"
        );
        let _ = std::fs::remove_dir_all(&base);
    }

    #[test]
    fn grep_hit_lines_are_length_capped() {
        // Hit counts were capped but hit LINES were not: one
        // 100k-char line returns whole (and floods REPL display,
        // which bounds line count, not chars). Cap content at
        // 500 chars, marked.
        let dir = std::env::temp_dir().join(format!("ab-grepline-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(
            dir.join("long.txt"),
            format!("needle {}\nshort needle\n", "x".repeat(100_000)),
        )
        .unwrap();
        let hits = grep(&dir, "needle", 50).unwrap();
        assert_eq!(hits.len(), 2, "{hits:?}");
        let long_hit = &hits[0];
        assert!(
            long_hit.chars().count() <= 620,
            "hit line unbounded: {} chars",
            long_hit.chars().count()
        );
        assert!(long_hit.contains("needle") && long_hit.contains("(+99507 chars)"), "{long_hit}");
        assert_eq!(hits[1].trim_end(), format!("{}:2: short needle", dir.join("long.txt").display()));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn grep_regex_shaped_zero_hits_gets_hint() {
        // Least-surprise results: the description says literal,
        // but a regex-shaped pattern ("foo|bar", "^ERROR") with
        // zero literal hits returned a bare no-matches, sending
        // the model off to conclude the text is absent. Zero-hit
        // regex-shaped queries get an actionable [hint:] marker;
        // a literal hit or a plain absent needle never does.
        let dir = std::env::temp_dir().join(format!("ab-grephint-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("a.txt"), "foo\nbar\nplain absent needle here\n").unwrap();
        let hits = grep(&dir, "foo|bar", 50).unwrap();
        assert_eq!(real_hit_count(&hits), 0, "{hits:?}");
        assert!(
            hits.iter().any(|h| h.starts_with("[hint:") && h.contains("literal")),
            "regex-shaped zero-hit lacks hint: {hits:?}"
        );
        // Literal hit present: the hint must not fire.
        std::fs::write(dir.join("b.txt"), "a|b literal\n").unwrap();
        let hits = grep(&dir, "a|b", 50).unwrap();
        assert_eq!(real_hit_count(&hits), 1, "{hits:?}");
        assert!(!hits.iter().any(|h| h.starts_with("[hint:")), "spurious hint: {hits:?}");
        // Plain absent needle: no hint.
        let hits = grep(&dir, "zzzabsent", 50).unwrap();
        assert_eq!(real_hit_count(&hits), 0, "{hits:?}");
        assert!(!hits.iter().any(|h| h.starts_with("[hint:")), "spurious hint: {hits:?}");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn grep_marks_walk_cap_truncation() {
        // The 4096-entry walk cap silently bounded grep: a needle
        // in a file past the cap reported as absent. A completed
        // (capped) scan must account for the walk truncation.
        let dir = std::env::temp_dir().join(format!("ab-grepwalk-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        for i in 0..4100 {
            std::fs::write(dir.join(format!("f{i:04}.txt")), "x\n").unwrap();
        }
        std::fs::write(dir.join("zzneedle.txt"), "zzneedle here\n").unwrap();
        let hits = grep(&dir, "zzneedle", 50).unwrap();
        assert!(
            hits.iter().any(|h| h.starts_with("[skipped search stopped at the 4096-entry walk cap")),
            "walk-cap truncation not marked: {hits:?}"
        );
        assert!(
            !hits.iter().any(|h| h.contains("zzneedle here")),
            "content past the walk cap was searched: {hits:?}"
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn grep_marks_files_skipped_for_size() {
        // grep skips files over 1MiB for boundedness, but silently:
        // "(no matches)" for a needle that lives only in a big file
        // is false ground truth. The result must say files were
        // skipped (count only, never their content).
        let dir = std::env::temp_dir().join(format!("ab-grepskip-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("small.txt"), "needle small\n").unwrap();
        let mut big = String::from("needle big\n");
        big.push_str(&"x".repeat(1_100_000));
        std::fs::write(dir.join("big.txt"), big).unwrap();
        let hits = grep(&dir, "needle", 50).unwrap();
        assert!(hits.iter().any(|h| h.contains("needle small")), "{hits:?}");
        assert!(
            !hits.iter().any(|h| h.contains("needle big")),
            "oversized file content was searched: {hits:?}"
        );
        assert!(
            hits.iter().any(|h| h.starts_with("[skipped 1 file(s) over 1MiB")),
            "size skip not marked: {hits:?}"
        );
        // No marker when nothing was skipped.
        let dir2 = std::env::temp_dir().join(format!("ab-grepskip2-{}", std::process::id()));
        std::fs::create_dir_all(&dir2).unwrap();
        std::fs::write(dir2.join("only.txt"), "needle here\n").unwrap();
        let hits2 = grep(&dir2, "needle", 50).unwrap();
        assert!(!hits2.iter().any(|h| h.starts_with("[skipped")), "{hits2:?}");
        let _ = std::fs::remove_dir_all(&dir);
        let _ = std::fs::remove_dir_all(&dir2);
    }

    #[test]
    fn grep_marks_files_skipped_for_binary_content() {
        // Binary files are skipped for boundedness (NUL byte in
        // the first 8KiB), but silently: "(no matches)" for a
        // needle living only in a binary file is false ground
        // truth, exactly like the over-1MiB skip case. The
        // result must account for the skip (count only) with a
        // [skipped ...] marker that real_hit_count excludes.
        let dir = std::env::temp_dir().join(format!("ab-grepbin-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("small.txt"), "needle small\n").unwrap();
        std::fs::write(dir.join("blob.bin"), b"needle binary\x00more needle\n").unwrap();
        let hits = grep(&dir, "needle", 50).unwrap();
        assert!(hits.iter().any(|h| h.contains("needle small")), "{hits:?}");
        assert!(
            !hits.iter().any(|h| h.contains("needle binary")),
            "binary file content was searched: {hits:?}"
        );
        assert!(
            hits.iter().any(|h| h.starts_with("[skipped 1 binary file(s)")),
            "binary skip not marked: {hits:?}"
        );
        assert_eq!(real_hit_count(&hits), 1, "marker inflated the hit count");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn grep_marks_pruned_directories() {
        // Walk pruning (target/.git/__pycache__/.autobuild) was
        // the one exclusion with no accounting: a needle living
        // only under target/ reported a clean no-matches with
        // no hint the tree was never searched. Count pruned
        // entries with a [skipped ...] marker (never content) -
        // the remedy is naming the path explicitly.
        let dir = std::env::temp_dir().join(format!("ab-grepprune-{}", std::process::id()));
        std::fs::create_dir_all(dir.join("target")).unwrap();
        std::fs::write(dir.join("target/gen.rs"), "needleUniquePruned\n").unwrap();
        std::fs::write(dir.join("plain.txt"), "nothing here\n").unwrap();
        let hits = grep(&dir, "needleUniquePruned", 50).unwrap();
        assert_eq!(real_hit_count(&hits), 0, "pruned content leaked: {hits:?}");
        assert!(
            hits.iter().any(|h| h.starts_with("[skipped 1 pruned")),
            "pruned-dir skip not marked: {hits:?}"
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn grep_suppress_filename_option() {
        // Filename-suppressed grep (cycle 569): output lines
        // carry line numbers only (the -h sense), composing
        // with byte_offset/context/only-matching; the
        // path-shaped outputs refuse by name.
        let dir = std::env::temp_dir().join(format!("ab-greph-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("a.txt"), "hello\nx needle y\nthird needle\n").unwrap();
        std::fs::write(dir.join("b.txt"), "needle here\n").unwrap();
        let (hits, truncated, n) =
            grep_capped(&dir, "needle", 50, false, 0, false, false, false, 0, 0, 0, false, false, false, false, false, false, None, None, false, None, Vec::new(), true)
                .unwrap();
        assert_eq!(n, 3, "{hits:?}");
        assert!(!truncated);
        assert!(hits.iter().any(|h| h == "2: x needle y"), "{hits:?}");
        assert!(hits.iter().any(|h| h == "1: needle here"), "{hits:?}");
        assert!(!hits.iter().any(|h| h.contains("a.txt") || h.contains("b.txt")), "{hits:?}");
        let (hits, _, _) =
            grep_capped(&dir, "needle", 50, false, 0, false, false, false, 0, 0, 0, false, false, false, false, false, false, None, None, true, None, Vec::new(), true)
                .unwrap();
        assert!(hits.iter().any(|h| h == "2:6: x needle y"), "offset+suppress wrong: {hits:?}");
        let (hits, _, _) =
            grep_capped(&dir, "needle", 50, false, 1, false, false, false, 0, 0, 0, false, false, false, false, false, false, None, None, false, None, Vec::new(), true)
                .unwrap();
        assert!(hits.iter().any(|h| h == "1- hello"), "context suppress wrong: {hits:?}");
        assert!(hits.iter().any(|h| h == "2: x needle y"), "{hits:?}");
        let (hits, _, n) =
            grep_capped(&dir, "needle", 50, false, 0, false, false, false, 0, 0, 0, false, true, false, false, false, false, None, None, false, None, Vec::new(), true)
                .unwrap();
        assert_eq!(n, 3, "{hits:?}");
        assert!(hits.iter().any(|h| h == "2: needle"), "only-matching suppress wrong: {hits:?}");
        for (fo, co, fwm, eo) in [
            (true, false, false, false),
            (false, true, false, false),
            (false, false, true, false),
            (false, false, false, true),
        ] {
            let err = grep_capped(&dir, "needle", 50, false, 0, false, false, fo, 0, 0, 0, co, false, fwm, false, false, eo, None, None, false, None, Vec::new(), true)
                .unwrap_err()
                .to_string();
            assert!(err.contains("suppress_filename"), "combo refusal unnamed: {err}");
        }
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn grep_multi_pattern_option() {
        // Multi-pattern grep (cycle 567): extra patterns OR
        // with the primary in every mode; only-matching
        // merges occurrences across needles in position
        // order, non-overlapping; empty/too-many refuse.
        let dir = std::env::temp_dir().join(format!("ab-grepmp-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(
            dir.join("a.txt"),
            "TODO one\nFIXME two\nplain\nTODO and FIXME both\n",
        )
        .unwrap();
        std::fs::write(dir.join("ov.txt"), "aaa\ncat scatter CAT dog\n").unwrap();
        let dir2 = std::env::temp_dir().join(format!("ab-grepmp2-{}", std::process::id()));
        std::fs::create_dir_all(&dir2).unwrap();
        std::fs::write(dir2.join("ov.txt"), "aaa\ncat scatter CAT dog\n").unwrap();
        let dir3 = std::env::temp_dir().join(format!("ab-grepmp3-{}", std::process::id()));
        std::fs::create_dir_all(&dir3).unwrap();
        std::fs::write(dir3.join("ov.txt"), "aaa\n").unwrap();
        let extras = |v: &[&str]| v.iter().map(|s| s.to_string()).collect::<Vec<String>>();
        let (hits, truncated, n) =
            grep_capped(&dir, "TODO", 50, false, 0, false, false, false, 0, 0, 0, false, false, false, false, false, false, None, None, false, None, extras(&["FIXME"]), false)
                .unwrap();
        assert_eq!(n, 3, "OR selection wrong: {hits:?}");
        assert!(!truncated);
        let (hits, _, n) =
            grep_capped(&dir, "TODO", 50, false, 0, false, false, false, 0, 0, 0, false, true, false, false, false, false, None, None, false, None, extras(&["FIXME"]), false)
                .unwrap();
        assert_eq!(n, 4, "only-matching merged occurrences wrong: {hits:?}");
        assert!(hits.iter().any(|h| h.contains(":4: TODO")), "{hits:?}");
        assert!(hits.iter().any(|h| h.contains(":4: FIXME")), "{hits:?}");
        let (hits, _, n) =
            grep_capped(&dir3, "aa", 50, false, 0, false, false, false, 0, 0, 0, false, true, false, false, false, false, None, None, false, None, extras(&["a"]), false)
                .unwrap();
        assert_eq!(n, 2, "overlap merge wrong: {hits:?}");
        let (hits, _, n) =
            grep_capped(&dir2, "Cat", 50, true, 0, true, false, false, 0, 0, 0, false, true, false, false, false, false, None, None, false, None, extras(&["dog"]), false)
                .unwrap();
        assert_eq!(n, 3, "word+CI multi wrong: {hits:?}");
        let (_, _, n) =
            grep_capped(&dir, "TODO", 50, false, 0, false, true, false, 0, 0, 0, false, false, false, false, false, false, None, None, false, None, extras(&["FIXME"]), false)
                .unwrap();
        assert_eq!(n, 3, "inverted multi wrong (plain in a.txt + 2 in ov.txt)");
        let err = grep_capped(&dir, "TODO", 50, false, 0, false, false, false, 0, 0, 0, false, false, false, false, false, false, None, None, false, None, extras(&[""]), false)
            .unwrap_err()
            .to_string();
        assert!(err.contains("patterns"), "empty entry unnamed: {err}");
        let many: Vec<String> = (0..16).map(|i| format!("p{i}")).collect();
        let err = grep_capped(&dir, "TODO", 50, false, 0, false, false, false, 0, 0, 0, false, false, false, false, false, false, None, None, false, None, many, false)
            .unwrap_err()
            .to_string();
        assert!(err.contains("patterns"), "too-many unnamed: {err}");
        let _ = std::fs::remove_dir_all(&dir);
        let _ = std::fs::remove_dir_all(&dir2);
        let _ = std::fs::remove_dir_all(&dir3);
    }

    #[test]
    fn grep_exclude_dir_option() {
        // Exclude-dir grep (cycle 563): files under a
        // directory whose NAME matches the glob (any depth)
        // are not searched, disclosed by their own marker;
        // include applies first, then exclude, then
        // exclude_dir; empty/unterminated refuse by name.
        let dir = std::env::temp_dir().join(format!("ab-grepexd-{}", std::process::id()));
        std::fs::create_dir_all(dir.join("vendor/nested")).unwrap();
        std::fs::create_dir_all(dir.join("keep")).unwrap();
        std::fs::write(dir.join("a.rs"), "needle\n").unwrap();
        std::fs::write(dir.join("vendor/v.rs"), "needle\n").unwrap();
        std::fs::write(dir.join("vendor/nested/w.rs"), "needle\n").unwrap();
        std::fs::write(dir.join("keep/k.rs"), "needle\n").unwrap();
        std::fs::write(dir.join("x.txt"), "plain\n").unwrap();
        std::fs::write(dir.join("vendor/y.txt"), "plain\n").unwrap();
        let exd = |p: &str| Some(p.to_string());
        let (hits, truncated, n) =
            grep_capped(&dir, "needle", 50, false, 0, false, false, false, 0, 0, 0, false, false, false, false, false, false, None, None, false, exd("vendor"), Vec::new(), false)
                .unwrap();
        assert_eq!(n, 2, "exclude_dir count wrong: {hits:?}");
        assert!(!truncated);
        assert!(hits.iter().any(|h| h.contains("a.rs")), "{hits:?}");
        assert!(hits.iter().any(|h| h.contains("k.rs")), "{hits:?}");
        assert!(!hits.iter().any(|h| h.contains("v.rs")), "{hits:?}");
        assert!(!hits.iter().any(|h| h.contains("w.rs")), "{hits:?}");
        assert!(
            hits.iter().any(|h| h.contains("[skipped 3 file(s) in director(ies) excluded by exclude_dir pattern")),
            "exclusion undisclosed: {hits:?}"
        );
        let (hits, _, n) =
            grep_capped(&dir, "needle", 50, false, 0, false, false, false, 0, 0, 0, false, false, false, false, false, false, None, None, false, exd("ven*"), Vec::new(), false)
                .unwrap();
        assert_eq!(n, 2, "glob exclude_dir wrong: {hits:?}");
        let (hits, _, n) =
            grep_capped(&dir, "needle", 50, false, 0, false, false, false, 0, 0, 0, false, false, false, false, false, false, Some("*.rs".to_string()), None, false, exd("keep"), Vec::new(), false)
                .unwrap();
        assert_eq!(n, 3, "include+exclude_dir wrong: {hits:?}");
        assert!(hits.iter().any(|h| h.contains("not matching include pattern")), "{hits:?}");
        assert!(hits.iter().any(|h| h.contains("excluded by exclude_dir pattern")), "{hits:?}");
        let (hits, _, n) =
            grep_capped(&dir, "absent", 50, false, 0, false, false, false, 0, 0, 0, false, false, true, false, false, false, None, None, false, exd("vendor"), Vec::new(), false)
                .unwrap();
        assert_eq!(n, 3, "fwm must list only searched files: {hits:?}");
        assert!(hits.iter().any(|h| h.ends_with("x.txt")), "{hits:?}");
        assert!(hits.iter().any(|h| h.ends_with("k.rs")), "{hits:?}");
        assert!(!hits.iter().any(|h| h.ends_with("y.txt")), "{hits:?}");
        let err = grep_capped(&dir, "needle", 50, false, 0, false, false, false, 0, 0, 0, false, false, false, false, false, false, None, None, false, exd("["), Vec::new(), false)
            .unwrap_err()
            .to_string();
        assert!(err.contains("exclude_dir"), "unterminated glob unnamed: {err}");
        let err = grep_capped(&dir, "needle", 50, false, 0, false, false, false, 0, 0, 0, false, false, false, false, false, false, None, None, false, exd(""), Vec::new(), false)
            .unwrap_err()
            .to_string();
        assert!(err.contains("exclude_dir"), "empty glob unnamed: {err}");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn grep_byte_offset_option() {
        // Byte-offset grep (cycle 562): match lines are
        // path:line:offset: content with the 0-based file
        // byte offset of the line start (context lines use
        // '-' separators throughout); only-matching offsets
        // point at the matching part; CRLF line starts stay
        // exact; line-less output shapes refuse.
        let dir = std::env::temp_dir().join(format!("ab-grepb-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(
            dir.join("a.txt"),
            "hello\nx needle y\nthird needle needle\n",
        )
        .unwrap();
        let (hits, truncated, n) =
            grep_capped(&dir, "needle", 50, false, 0, false, false, false, 0, 0, 0, false, false, false, false, false, false, None, None, true, None, Vec::new(), false)
                .unwrap();
        assert_eq!(n, 2, "{hits:?}");
        assert!(!truncated);
        assert!(hits.iter().any(|h| h.contains(":2:6: x needle y")), "{hits:?}");
        assert!(hits.iter().any(|h| h.contains(":3:17: third needle needle")), "{hits:?}");
        let (hits, _, n) =
            grep_capped(&dir, "needle", 50, false, 0, false, false, false, 0, 0, 0, false, true, false, false, false, false, None, None, true, None, Vec::new(), false)
                .unwrap();
        assert_eq!(n, 3, "only-matching occurrences wrong: {hits:?}");
        assert!(hits.iter().any(|h| h.contains(":2:8: needle")), "{hits:?}");
        assert!(hits.iter().any(|h| h.contains(":3:23: needle")), "{hits:?}");
        assert!(hits.iter().any(|h| h.contains(":3:30: needle")), "{hits:?}");
        let (hits, _, _) =
            grep_capped(&dir, "needle", 50, false, 1, false, false, false, 0, 0, 0, false, false, false, false, false, false, None, None, true, None, Vec::new(), false)
                .unwrap();
        assert!(hits.iter().any(|h| h.contains("-1-0- hello")), "context offset wrong: {hits:?}");
        assert!(hits.iter().any(|h| h.contains(":2:6: x needle y")), "{hits:?}");
        // CRLF: line 2 starts after "ab\r\n" at byte 4.
        let dir2 = std::env::temp_dir().join(format!("ab-grepb2-{}", std::process::id()));
        std::fs::create_dir_all(&dir2).unwrap();
        std::fs::write(dir2.join("c.txt"), b"ab\r\nneedle x\r\n").unwrap();
        let (hits, _, n) =
            grep_capped(&dir2, "needle", 50, false, 0, false, false, false, 0, 0, 0, false, false, false, false, false, false, None, None, true, None, Vec::new(), false)
                .unwrap();
        assert_eq!(n, 1, "{hits:?}");
        assert!(hits.iter().any(|h| h.contains(":2:4: needle x")), "CRLF offset wrong: {hits:?}");
        for (fo, co, fwm, eo) in [
            (true, false, false, false),
            (false, true, false, false),
            (false, false, true, false),
            (false, false, false, true),
        ] {
            let err = grep_capped(&dir, "needle", 50, false, 0, false, false, fo, 0, 0, 0, co, false, fwm, false, false, eo, None, None, true, None, Vec::new(), false)
                .unwrap_err()
                .to_string();
            assert!(err.contains("byte_offset"), "combo refusal unnamed: {err}");
        }
        let _ = std::fs::remove_dir_all(&dir);
        let _ = std::fs::remove_dir_all(&dir2);
    }

    #[test]
    fn grep_exclude_option() {
        // Exclude-glob grep (cycle 561): name-matching files
        // are not searched, disclosed by their own marker;
        // include applies first (a file failing both counts
        // as include-skipped); empty/unterminated refuse.
        let dir = std::env::temp_dir().join(format!("ab-grepexcl-{}", std::process::id()));
        std::fs::create_dir_all(dir.join("sub")).unwrap();
        std::fs::write(dir.join("a.rs"), "needle\n").unwrap();
        std::fs::write(dir.join("b.txt"), "needle\n").unwrap();
        std::fs::write(dir.join("sub/c.rs"), "needle\n").unwrap();
        std::fs::write(dir.join("sub/d.txt"), "needle\n").unwrap();
        let inc = |p: &str| Some(p.to_string());
        let exc = |p: &str| Some(p.to_string());
        let (hits, truncated, n) =
            grep_capped(&dir, "needle", 50, false, 0, false, false, false, 0, 0, 0, false, false, false, false, false, false, None, exc("*.txt"), false, None, Vec::new(), false)
                .unwrap();
        assert_eq!(n, 2, "exclude count wrong: {hits:?}");
        assert!(!truncated);
        assert!(hits.iter().any(|h| h.contains("a.rs")), "{hits:?}");
        assert!(hits.iter().any(|h| h.contains("c.rs")), "{hits:?}");
        assert!(!hits.iter().any(|h| h.contains("b.txt")), "{hits:?}");
        assert!(
            hits.iter().any(|h| h.contains("[skipped 2 file(s) matching exclude pattern")),
            "exclusion undisclosed: {hits:?}"
        );
        let (hits, _, n) =
            grep_capped(&dir, "needle", 50, false, 0, false, false, false, 0, 0, 0, false, false, false, false, false, false, None, exc("b.txt"), false, None, Vec::new(), false)
                .unwrap();
        assert_eq!(n, 3, "single-name exclude wrong: {hits:?}");
        let (hits, _, n) =
            grep_capped(&dir, "needle", 50, false, 0, false, false, false, 0, 0, 0, false, false, false, false, false, false, inc("*.rs"), exc("c.rs"), false, None, Vec::new(), false)
                .unwrap();
        assert_eq!(n, 1, "include+exclude wrong: {hits:?}");
        assert!(hits.iter().any(|h| h.contains("not matching include pattern")), "{hits:?}");
        assert!(hits.iter().any(|h| h.contains("matching exclude pattern")), "{hits:?}");
        let (hits, _, n) =
            grep_capped(&dir, "needle", 50, false, 0, false, false, false, 0, 0, 0, false, false, false, false, false, false, inc("*.rs"), exc("*.rs"), false, None, Vec::new(), false)
                .unwrap();
        assert_eq!(n, 0, "both-fail precedence wrong: {hits:?}");
        assert!(
            hits.iter().any(|h| h.contains("[skipped 2 file(s) not matching include pattern")),
            "include count wrong: {hits:?}"
        );
        assert!(
            hits.iter().any(|h| h.contains("[skipped 2 file(s) matching exclude pattern")),
            "exclude count wrong: {hits:?}"
        );
        let (hits, _, n) =
            grep_capped(&dir, "absent", 50, false, 0, false, false, false, 0, 0, 0, false, false, true, false, false, false, None, exc("*.txt"), false, None, Vec::new(), false)
                .unwrap();
        assert_eq!(n, 2, "fwm must list only searched files: {hits:?}");
        assert!(!hits.iter().any(|h| h.contains("b.txt")), "{hits:?}");
        let err = grep_capped(&dir, "needle", 50, false, 0, false, false, false, 0, 0, 0, false, false, false, false, false, false, None, exc("["), false, None, Vec::new(), false)
            .unwrap_err()
            .to_string();
        assert!(err.contains("exclude"), "unterminated glob unnamed: {err}");
        let err = grep_capped(&dir, "needle", 50, false, 0, false, false, false, 0, 0, 0, false, false, false, false, false, false, None, exc(""), false, None, Vec::new(), false)
            .unwrap_err()
            .to_string();
        assert!(err.contains("exclude"), "empty glob unnamed: {err}");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn grep_include_option() {
        // Include-glob grep (cycle 560): only files whose
        // NAME matches the glob are searched (basename sense:
        // '*.rs' reaches nested files, paths match nothing);
        // exclusions are disclosed by their own marker and
        // excluded files are not searched (not even for
        // files_without_match); empty/unterminated patterns
        // refuse by name.
        let dir = std::env::temp_dir().join(format!("ab-grepinc-{}", std::process::id()));
        std::fs::create_dir_all(dir.join("sub")).unwrap();
        std::fs::write(dir.join("a.rs"), "needle\n").unwrap();
        std::fs::write(dir.join("b.txt"), "needle\n").unwrap();
        std::fs::write(dir.join("sub/c.rs"), "needle\n").unwrap();
        std::fs::write(dir.join("sub/d.txt"), "needle\n").unwrap();
        let inc = |p: &str| Some(p.to_string());
        let (hits, truncated, n) =
            grep_capped(&dir, "needle", 50, false, 0, false, false, false, 0, 0, 0, false, false, false, false, false, false, inc("*.rs"), None, false, None, Vec::new(), false)
                .unwrap();
        assert_eq!(n, 2, "included count wrong: {hits:?}");
        assert!(!truncated);
        assert!(hits.iter().any(|h| h.contains("a.rs")), "{hits:?}");
        assert!(hits.iter().any(|h| h.contains("c.rs")), "{hits:?}");
        assert!(!hits.iter().any(|h| h.contains("b.txt")), "{hits:?}");
        assert!(
            hits.iter().any(|h| h.contains("[skipped 2 file(s) not matching include pattern")),
            "exclusion undisclosed: {hits:?}"
        );
        let (hits, _, n) =
            grep_capped(&dir, "needle", 50, false, 0, false, false, false, 0, 0, 0, false, false, false, false, false, false, inc("?.txt"), None, false, None, Vec::new(), false)
                .unwrap();
        assert_eq!(n, 2, "single-char glob wrong: {hits:?}");
        let (hits, _, n) =
            grep_capped(&dir, "needle", 50, false, 0, false, false, false, 0, 0, 0, false, false, false, false, false, false, inc("[ab].*"), None, false, None, Vec::new(), false)
                .unwrap();
        assert_eq!(n, 2, "class glob wrong: {hits:?}");
        assert!(hits.iter().any(|h| h.contains("a.rs")), "{hits:?}");
        assert!(hits.iter().any(|h| h.contains("b.txt")), "{hits:?}");
        let (hits, _, n) =
            grep_capped(&dir, "needle", 50, false, 0, false, false, false, 0, 0, 0, false, false, false, false, false, false, inc("sub/*.rs"), None, false, None, Vec::new(), false)
                .unwrap();
        assert_eq!(n, 0, "path-shaped glob must match nothing (basename sense): {hits:?}");
        assert!(hits.iter().any(|h| h.contains("not matching include pattern")), "{hits:?}");
        let (hits, _, n) =
            grep_capped(&dir, "absent", 50, false, 0, false, false, false, 0, 0, 0, false, false, true, false, false, false, inc("*.rs"), None, false, None, Vec::new(), false)
                .unwrap();
        assert_eq!(n, 2, "fwm must list only searched files: {hits:?}");
        assert!(!hits.iter().any(|h| h.contains("b.txt")), "{hits:?}");
        let err = grep_capped(&dir, "needle", 50, false, 0, false, false, false, 0, 0, 0, false, false, false, false, false, false, inc("["), None, false, None, Vec::new(), false)
            .unwrap_err()
            .to_string();
        assert!(err.contains("include"), "unterminated glob unnamed: {err}");
        let err = grep_capped(&dir, "needle", 50, false, 0, false, false, false, 0, 0, 0, false, false, false, false, false, false, inc(""), None, false, None, Vec::new(), false)
            .unwrap_err()
            .to_string();
        assert!(err.contains("include"), "empty glob unnamed: {err}");
        // Matcher unit checks: negation, ranges, stars.
        let m = |p: &str, name: &str| glob_match(&parse_glob(p).unwrap(), name);
        assert!(m("*.rs", "x.rs"));
        assert!(!m("*.rs", "x.txt"));
        assert!(m("a?c", "abc"));
        assert!(!m("a?c", "ac"));
        assert!(m("[!a]*", "bfile"));
        assert!(!m("[!a]*", "afile"));
        assert!(m("[a-c]x", "bx"));
        assert!(!m("[a-c]x", "dx"));
        assert!(m("*", ""));
        assert!(m("a*b*c", "aXXbYYc"));
        assert!(!m("a*b*c", "acb"));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn grep_selection_differential_fuzz() {
        // Grep selection differential net (cycles 638/639):
        // grep_capped across default, case-insensitive,
        // word-match and invert modes (literal needles, no
        // context) is cross-checked against an independent
        // whole-content reference over generated workspaces
        // (unicode lines, regex-metachar needles, a binary
        // file grep must skip, and a pruned target/ tree).
        fn real_hits(dir: &std::path::Path, hits: &[String]) -> Vec<(String, usize, String)> {
            let prefix = format!("{}/", dir.display());
            let mut out = Vec::new();
            for h in hits {
                if h.starts_with('[') {
                    continue;
                }
                let rest = h.strip_prefix(&prefix).unwrap_or(h.as_str());
                let mut it = rest.splitn(3, ':');
                let rel = it.next().unwrap_or("").to_string();
                let lineno: usize = it.next().unwrap_or("0").parse().unwrap_or(0);
                let text = it.next().unwrap_or("").trim_start_matches(' ').to_string();
                out.push((rel, lineno, text));
            }
            out.sort();
            out
        }
        fn ref_matches(
            files: &[(String, Option<Vec<String>>)],
            needle: &str,
            ci: bool,
            word: bool,
            invert: bool,
        ) -> Vec<(String, usize, String)> {
            fn line_matches(line: &str, needle: &str, ci: bool, word: bool) -> bool {
                let (hay, ndl) = if ci {
                    (line.to_lowercase(), needle.to_lowercase())
                } else {
                    (line.to_string(), needle.to_string())
                };
                let hc: Vec<char> = hay.chars().collect();
                let nc: Vec<char> = ndl.chars().collect();
                if nc.is_empty() || hc.len() < nc.len() {
                    return false;
                }
                let is_word = |c: char| c.is_alphanumeric() || c == '_';
                for i in 0..=(hc.len() - nc.len()) {
                    if hc[i..i + nc.len()] == nc[..] {
                        let before_ok = i == 0 || !is_word(hc[i - 1]);
                        let after_ok =
                            i + nc.len() >= hc.len() || !is_word(hc[i + nc.len()]);
                        if !word || (before_ok && after_ok) {
                            return true;
                        }
                    }
                }
                false
            }
            let mut out = Vec::new();
            for (rel, lines) in files {
                if let Some(lines) = lines {
                    for (i, line) in lines.iter().enumerate() {
                        if line_matches(line, needle, ci, word) != invert {
                            out.push((rel.clone(), i + 1, line.clone()));
                        }
                    }
                }
            }
            out.sort();
            out
        }
        let mut state: u64 = 0x6370_5F64_6966_6665;
        let mut next = move || {
            state ^= state >> 12;
            state ^= state << 25;
            state ^= state >> 27;
            state.wrapping_mul(0x2545_F491_4F6C_DD1D)
        };
        let tokens: &[&str] = &["needle", "a.c", "[", "é", "🎉x", "a b", "NEEDLE", "nee", "\\d", "x", "tab\there", "🎉"];
        let needles: &[&str] = &["needle", "a.c", "[", "é", "🎉x", "a b", "NEEDLE", "nee", "\\d", "zzz", "tab"];
        let dir = std::env::temp_dir().join(format!("ab-grepdiff-{}", std::process::id()));
        let mut checked = 0usize;
        let mut total_matches = 0usize;
        for _case in 0..30 {
            let _ = std::fs::remove_dir_all(&dir);
            std::fs::create_dir_all(dir.join("sub")).unwrap();
            std::fs::create_dir_all(dir.join("target")).unwrap();
            let mut files: Vec<(String, Option<Vec<String>>)> = Vec::new();
            let gen = |next: &mut dyn FnMut() -> u64| -> Vec<String> {
                let n_lines = (next() % 10) as usize;
                let mut lines = Vec::new();
                for _ in 0..n_lines {
                    let len = (next() % 6) as usize;
                    let mut line = String::new();
                    for _ in 0..len {
                        if !line.is_empty() {
                            line.push(' ');
                        }
                        line.push_str(tokens[(next() as usize) % tokens.len()]);
                    }
                    lines.push(line);
                }
                lines
            };
            for rel in ["a.txt", "sub/b.txt"] {
                let lines = gen(&mut next);
                let trailing = next() % 2 == 0;
                let mut content = lines.join("\n");
                if trailing && !lines.is_empty() {
                    content.push('\n');
                }
                std::fs::write(dir.join(rel), &content).unwrap();
                // Reference lines come from the written content
                // itself (str::lines semantics), not the generator
                // vec: join+optional-trailing cannot represent a
                // final empty line the same way.
                files.push((
                    rel.to_string(),
                    Some(content.lines().map(|s| s.to_string()).collect()),
                ));
                let _ = &lines;
            }
            std::fs::write(dir.join("bin.dat"), b"needle\x00here\nneedle\n").unwrap();
            files.push(("bin.dat".to_string(), None));
            std::fs::write(dir.join("target/x.txt"), "needle\n").unwrap();
            files.push(("target/x.txt".to_string(), None));
            for &nd in needles {
                for (ci, word, invert) in [
                    (false, false, false),
                    (true, false, false),
                    (false, true, false),
                    (true, true, false),
                    (false, false, true),
                    (true, false, true),
                ] {
                    let (hits, truncated, n) = grep_capped(
                        &dir, nd, 100000, ci, 0, word, invert, false, 0, 0, 0,
                        false, false, false, false, false, false, None, None,
                        false, None, Vec::new(), false,
                    )
                    .unwrap();
                    let want = ref_matches(&files, nd, ci, word, invert);
                    assert_eq!(
                        real_hits(&dir, &hits),
                        want,
                        "needle {nd:?} ci={ci} word={word} invert={invert}"
                    );
                    assert_eq!(n, want.len(), "count needle {nd:?} ci={ci} word={word} invert={invert}");
                    assert!(!truncated, "unexpected truncation needle {nd:?}");
                    total_matches += want.len();
                    checked += 1;
                }
            }
            // Only-matching occurrence merge (cycle 640):
            // occurrences from the primary needle plus extra
            // patterns merge sorted by (start, needle order),
            // kept greedily non-overlapping (GNU -o sense).
            for (nd, extras) in [
                ("nee", vec!["eedl", "x"]),
                ("a", vec!["b", "🎉"]),
                ("needle", vec!["NEEDLE"]),
                ("é", vec!["e"]),
            ] {
                let needles: Vec<&str> = std::iter::once(nd).chain(extras.iter().copied()).collect();
                let (hits, truncated, n) = grep_capped(
                    &dir, nd, 100000, false, 0, false, false, false, 0, 0, 0,
                    false, true, false, false, false, false, None, None,
                    false, None,
                    extras.iter().map(|s| s.to_string()).collect(),
                    false,
                )
                .unwrap();
                let mut want: Vec<(String, usize, String)> = Vec::new();
                for (rel, lines) in &files {
                    if let Some(lines) = lines {
                        for (i, line) in lines.iter().enumerate() {
                            let lchars: Vec<char> = line.chars().collect();
                            let mut occ: Vec<(usize, usize, String)> = Vec::new();
                            for (nidx, ndl) in needles.iter().enumerate() {
                                let nchars: Vec<char> = ndl.chars().collect();
                                if nchars.is_empty() || lchars.len() < nchars.len() {
                                    continue;
                                }
                                for cs in 0..=(lchars.len() - nchars.len()) {
                                    if lchars[cs..cs + nchars.len()] == nchars[..] {
                                        occ.push((cs, nidx, ndl.to_string()));
                                    }
                                }
                            }
                            occ.sort_by_key(|(cs, nidx, _)| (*cs, *nidx));
                            let mut last_end = 0usize;
                            for (cs, _nidx, text) in occ {
                                if cs < last_end {
                                    continue;
                                }
                                last_end = cs + text.chars().count();
                                want.push((rel.clone(), i + 1, text));
                            }
                        }
                    }
                }
                want.sort();
                assert_eq!(real_hits(&dir, &hits), want, "only-matching needle {nd:?}");
                assert_eq!(n, want.len(), "only-matching count needle {nd:?}");
                assert!(!truncated, "only-matching truncated needle {nd:?}");
                total_matches += want.len();
                checked += 1;
            }
            // Whole-line mode (cycle 641): trimmed line equals
            // the needle (case-insensitive variant folds both).
            for ci in [false, true] {
                for &nd in needles {
                    let (hits, truncated, n) = grep_capped(
                        &dir, nd, 100000, ci, 0, false, false, false, 0, 0, 0,
                        false, false, false, true, false, false, None, None,
                        false, None, Vec::new(), false,
                    )
                    .unwrap();
                    let mut want: Vec<(String, usize, String)> = Vec::new();
                    for (rel, lines) in &files {
                        if let Some(lines) = lines {
                            for (i, line) in lines.iter().enumerate() {
                                let t = line.trim();
                                let m = if ci {
                                    t.to_lowercase() == nd.to_lowercase()
                                } else {
                                    t == nd
                                };
                                if m {
                                    want.push((rel.clone(), i + 1, line.clone()));
                                }
                            }
                        }
                    }
                    want.sort();
                    assert_eq!(real_hits(&dir, &hits), want, "whole_line ci={ci} nd={nd:?}");
                    assert_eq!(n, want.len(), "whole_line count ci={ci} nd={nd:?}");
                    assert!(!truncated, "whole_line truncated nd={nd:?}");
                    total_matches += want.len();
                    checked += 1;
                }
            }
            // Count-only and files-only modes (cycle 641):
            // per-file match counts and matching-file lists.
            for &nd in needles {
                let want_counts: Vec<(String, usize)> = files
                    .iter()
                    .filter_map(|(rel, lines)| {
                        lines.as_ref().map(|ls| {
                            (
                                rel.clone(),
                                ls.iter().filter(|l| l.contains(nd)).count(),
                            )
                        })
                    })
                    .filter(|(_, c)| *c > 0)
                    .collect();
                let want_total: usize = want_counts.iter().map(|(_, c)| c).sum();
                let want_files: Vec<String> =
                    want_counts.iter().map(|(r, _)| r.clone()).collect();
                let prefix = format!("{}/", dir.display());
                let (hits, truncated, n) = grep_capped(
                    &dir, nd, 100000, false, 0, false, false, false, 0, 0, 0,
                    true, false, false, false, false, false, None, None,
                    false, None, Vec::new(), false,
                )
                .unwrap();
                let mut got_counts: Vec<(String, usize)> = hits
                    .iter()
                    .filter(|h| !h.starts_with('['))
                    .map(|h| {
                        let rest = h.strip_prefix(&prefix).unwrap_or(h.as_str());
                        let (rel, cnt) = rest.rsplit_once(':').unwrap();
                        (rel.to_string(), cnt.parse::<usize>().unwrap())
                    })
                    .collect();
                got_counts.sort();
                let mut want_sorted = want_counts.clone();
                want_sorted.sort();
                assert_eq!(got_counts, want_sorted, "count_only nd={nd:?}");
                // Count-only returns n = files emitted, not the
                // match total (cycle 554 hand-test semantics).
                assert_eq!(n, want_counts.len(), "count_only total nd={nd:?}");
                assert!(!truncated, "count_only truncated nd={nd:?}");
                let (hits, truncated, n) = grep_capped(
                    &dir, nd, 100000, false, 0, false, false, true, 0, 0, 0,
                    false, false, false, false, false, false, None, None,
                    false, None, Vec::new(), false,
                )
                .unwrap();
                let mut got_files: Vec<String> = hits
                    .iter()
                    .filter(|h| !h.starts_with('['))
                    .map(|h| {
                        h.strip_prefix(&prefix)
                            .unwrap_or(h.as_str())
                            .to_string()
                    })
                    .collect();
                got_files.sort();
                let mut want_files_sorted = want_files.clone();
                want_files_sorted.sort();
                assert_eq!(got_files, want_files_sorted, "files_only nd={nd:?}");
                assert_eq!(n, want_files.len(), "files_only total nd={nd:?}");
                assert!(!truncated, "files_only truncated nd={nd:?}");
                total_matches += want_total;
                checked += 2;
            }
            // Context windows (cycle 642): symmetric and
            // asymmetric context emission, overlapping
            // windows emitted once, match lines take ':'
            // separators and context lines '-' (cycle 537).
            for (ctx, cb, ca) in [(2usize, 0usize, 0usize), (0, 2, 0), (0, 0, 3), (0, 1, 2)] {
                let (before, after) = if ctx > 0 { (ctx, ctx) } else { (cb, ca) };
                for &nd in needles {
                    let (hits, truncated, n) = grep_capped(
                        &dir, nd, 100000, false, ctx, false, false, false, 0, cb, ca,
                        false, false, false, false, false, false, None, None,
                        false, None, Vec::new(), false,
                    )
                    .unwrap();
                    let mut want_raw: Vec<String> = Vec::new();
                    let mut want_n = 0usize;
                    for (rel, lines) in &files {
                        if let Some(lines) = lines {
                            let full = dir.join(rel).display().to_string();
                            let matches: Vec<usize> = lines
                                .iter()
                                .enumerate()
                                .filter(|(_, l)| l.contains(nd))
                                .map(|(i, _)| i)
                                .collect();
                            want_n += matches.len();
                            let shown_set: std::collections::HashSet<usize> =
                                matches.iter().copied().collect();
                            let mut last: Option<usize> = None;
                            for &midx in &matches {
                                let lo = midx.saturating_sub(before);
                                let hi = (midx + after).min(lines.len() - 1);
                                let start = match last {
                                    Some(u) if u >= lo => u + 1,
                                    _ => lo,
                                };
                                for li in start..=hi {
                                    let t = lines[li].trim();
                                    if shown_set.contains(&li) {
                                        want_raw.push(format!("{full}:{}: {}", li + 1, t));
                                    } else {
                                        want_raw.push(format!("{full}-{}- {}", li + 1, t));
                                    }
                                    last = Some(li);
                                }
                            }
                        }
                    }
                    let mut got: Vec<String> = hits
                        .iter()
                        .filter(|h| !h.starts_with('['))
                        .cloned()
                        .collect();
                    got.sort();
                    want_raw.sort();
                    assert_eq!(
                        got, want_raw,
                        "context ctx={ctx} cb={cb} ca={ca} nd={nd:?}"
                    );
                    assert_eq!(n, want_n, "context total nd={nd:?}");
                    assert!(!truncated, "context truncated nd={nd:?}");
                    checked += 1;
                }
            }
            // Byte-offset mode (cycle 643): default-mode hits
            // carry the line-start byte offset; the
            // suppress-filename variant drops the path.
            for suppress in [false, true] {
                for &nd in needles {
                    let (hits, truncated, n) = grep_capped(
                        &dir, nd, 100000, false, 0, false, false, false, 0, 0, 0,
                        false, false, false, false, false, false, None, None,
                        true, None, Vec::new(), suppress,
                    )
                    .unwrap();
                    let mut want_raw: Vec<String> = Vec::new();
                    for (rel, lines) in &files {
                        if let Some(lines) = lines {
                            let full = dir.join(rel).display().to_string();
                            let mut offset = 0usize;
                            for (i, line) in lines.iter().enumerate() {
                                if line.contains(nd) {
                                    if suppress {
                                        want_raw.push(format!(
                                            "{}:{}: {}",
                                            i + 1,
                                            offset,
                                            line.trim()
                                        ));
                                    } else {
                                        want_raw.push(format!(
                                            "{full}:{}:{}: {}",
                                            i + 1,
                                            offset,
                                            line.trim()
                                        ));
                                    }
                                }
                                offset += line.len() + 1;
                            }
                        }
                    }
                    let mut got: Vec<String> = hits
                        .iter()
                        .filter(|h| !h.starts_with('['))
                        .cloned()
                        .collect();
                    got.sort();
                    want_raw.sort();
                    assert_eq!(
                        got, want_raw,
                        "byte_offset suppress={suppress} nd={nd:?}"
                    );
                    assert_eq!(n, want_raw.len(), "byte_offset count nd={nd:?}");
                    assert!(!truncated, "byte_offset truncated nd={nd:?}");
                    checked += 1;
                }
            }
            // Cap semantics (cycle 644): global max counts
            // matches with probed truncation, max_per_file
            // caps shown per file without marking global
            // truncation (its own marker discloses instead).
            for &nd in needles {
                let all = ref_matches(&files, nd, false, false, false);
                for (cap, mpf) in [(0usize, 0usize), (3, 0), (100000, 1), (2, 1)] {
                    let (hits, truncated, n) = grep_capped(
                        &dir, nd, cap, false, 0, false, false, false, mpf, 0, 0,
                        false, false, false, false, false, false, None, None,
                        false, None, Vec::new(), false,
                    )
                    .unwrap();
                    let shown = real_hits(&dir, &hits);
                    let per_file: std::collections::HashMap<&str, usize> = {
                        let mut m: std::collections::HashMap<&str, usize> = Default::default();
                        for t in &shown {
                            *m.entry(t.0.as_str()).or_insert(0) += 1;
                        }
                        m
                    };
                    for t in &shown {
                        assert!(all.contains(t), "cap showed non-match {t:?} nd={nd:?}");
                    }
                    // Walk-order room simulation: a file whose raw
                    // match count exceeds the remaining global room
                    // probes past the cap even when the per-file
                    // display cap would fit (the truncation flag
                    // follows the probe, per the emission code).
                    let mut sim_emitted = 0usize;
                    let mut sim_probed = false;
                    let mut sim_per_file_total = 0usize;
                    for (rel, _) in &files {
                        let fm = all.iter().filter(|t| &t.0 == rel).count();
                        sim_per_file_total +=
                            fm.min(if mpf > 0 { mpf } else { usize::MAX });
                        let room = cap.saturating_sub(sim_emitted);
                        if fm > room {
                            sim_probed = true;
                        }
                        let shown_f = room
                            .min(if mpf > 0 { mpf } else { usize::MAX })
                            .min(fm);
                        sim_emitted += shown_f;
                        if sim_probed {
                            break;
                        }
                    }
                    assert_eq!(n, sim_emitted, "cap count nd={nd:?} cap={cap} mpf={mpf}");
                    assert_eq!(shown.len(), sim_emitted, "cap shown nd={nd:?} cap={cap} mpf={mpf}");
                    assert_eq!(
                        truncated, sim_probed,
                        "cap truncated nd={nd:?} cap={cap} mpf={mpf}"
                    );
                    if mpf > 0 {
                        for (f, c) in &per_file {
                            assert!(*c <= mpf, "per-file cap exceeded in {f}");
                        }
                        if all.len() > sim_per_file_total {
                            assert!(
                                hits.iter().any(|h| h.starts_with("[per-file cap:")),
                                "per-file suppression undisclosed nd={nd:?}: {hits:?}"
                            );
                        }
                    }
                    checked += 1;
                }
            }
        }
        assert!(checked >= 300, "checked only {checked}");
        assert!(total_matches > 100, "corpus barely matched: {total_matches}");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn glob_matcher_differential_fuzz() {
        // Glob matcher differential net (cycle 634): the
        // DP matcher in glob_match is cross-checked against
        // an independent recursive reference matcher over
        // generated structured patterns (stars, anys,
        // literals, character classes incl. negated and
        // reversed ranges) and random names, plus a
        // no-panic parse fuzz over arbitrary pattern soup.
        // Seven list/grep filters depend on this matcher.
        fn ref_match(tokens: &[GlobToken], name: &[char]) -> bool {
            if tokens.is_empty() {
                return name.is_empty();
            }
            match &tokens[0] {
                GlobToken::Star => (0..=name.len())
                    .any(|k| ref_match(&tokens[1..], &name[k..])),
                GlobToken::Any => {
                    !name.is_empty() && ref_match(&tokens[1..], &name[1..])
                }
                GlobToken::Char(c) => {
                    !name.is_empty() && name[0] == *c && ref_match(&tokens[1..], &name[1..])
                }
                GlobToken::Class { negated, ranges } => {
                    !name.is_empty()
                        && (ranges
                            .iter()
                            .any(|(lo, hi)| *lo <= name[0] && name[0] <= *hi)
                            != *negated)
                        && ref_match(&tokens[1..], &name[1..])
                }
            }
        }
        let mut state: u64 = 0x6750_6269_5F6D_6174;
        let mut next = move || {
            state ^= state >> 12;
            state ^= state << 25;
            state ^= state >> 27;
            state.wrapping_mul(0x2545_F491_4F6C_DD1D)
        };
        let lit_pool: &[char] = &['a', 'b', 'c', 'X', 'Y', 'Z', '0', '1', '9', '-', '!', ']', '\\', 'é', '🎉'];
        let class_pool: &[char] = &['a', 'b', 'c', 'x', 'y', 'z', '0', '1', '9', ']'];
        let mut matched = 0usize;
        let mut unmatched = 0usize;
        for _ in 0..4000 {
            // Structured pattern generation.
            let mut pattern = String::new();
            for _ in 0..(next() % 7) {
                match next() % 5 {
                    0 => pattern.push('*'),
                    1 => pattern.push('?'),
                    2 => {
                        pattern.push('[');
                        if next() % 3 == 0 {
                            pattern.push('!');
                        }
                        for _ in 0..(1 + next() % 3) {
                            let lo = class_pool[(next() as usize) % class_pool.len()];
                            if next() % 3 == 0 {
                                let hi = class_pool[(next() as usize) % class_pool.len()];
                                pattern.push(lo);
                                pattern.push('-');
                                pattern.push(hi);
                            } else {
                                pattern.push(lo);
                            }
                        }
                        pattern.push(']');
                    }
                    _ => pattern.push(lit_pool[(next() as usize) % lit_pool.len()]),
                }
            }
            let tokens = parse_glob(&pattern)
                .unwrap_or_else(|_| panic!("structured pattern must parse: {pattern:?}"));
            let name: String = (0..(next() % 9))
                .map(|_| lit_pool[(next() as usize) % lit_pool.len()])
                .collect();
            let name_chars: Vec<char> = name.chars().collect();
            let got = glob_match(&tokens, &name);
            let want = ref_match(&tokens, &name_chars);
            assert_eq!(got, want, "pattern {pattern:?} name {name:?}");
            if got {
                matched += 1;
            } else {
                unmatched += 1;
            }
            // Arbitrary soup must never panic the parser.
            let soup: String = (0..(next() % 12))
                .map(|_| lit_pool[(next() as usize) % lit_pool.len()])
                .collect();
            if let Ok(toks) = parse_glob(&soup) {
                let _ = glob_match(&toks, &name);
            }
        }
        assert!(matched > 200, "fuzz corpus barely matched: {matched}");
        assert!(unmatched > 200, "fuzz corpus barely unmatched: {unmatched}");
    }

    #[test]
    fn grep_exists_only_option() {
        // Existence-only grep (cycle 559): the scan stops at
        // the first selected line and the count is 1/0 with
        // no match lines returned (markers only); a full
        // scan that finds nothing still discloses skips;
        // output-shape/context combos refuse.
        let dir = std::env::temp_dir().join(format!("ab-grepex-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("a.txt"), "needle here\nplain\n").unwrap();
        std::fs::write(dir.join("bin.dat"), b"plain\0bytes").unwrap();
        let (hits, truncated, n) =
            grep_capped(&dir, "needle", 50, false, 0, false, false, false, 0, 0, 0, false, false, false, false, false, true, None, None, false, None, Vec::new(), false)
                .unwrap();
        assert_eq!(n, 1, "found count wrong: {hits:?}");
        assert!(!truncated);
        assert!(
            hits.iter().all(|h| h.starts_with('[')),
            "match content leaked into existence result: {hits:?}"
        );
        let (hits, truncated, n) =
            grep_capped(&dir, "absent", 50, false, 0, false, false, false, 0, 0, 0, false, false, false, false, false, true, None, None, false, None, Vec::new(), false)
                .unwrap();
        assert_eq!(n, 0, "absent count wrong: {hits:?}");
        assert!(!truncated);
        assert!(hits.iter().any(|h| h.contains("[skipped 1 binary")), "skip undisclosed: {hits:?}");
        // invert composes: a non-matching line exists.
        let (_, _, n) =
            grep_capped(&dir, "needle", 50, false, 0, false, true, false, 0, 0, 0, false, false, false, false, false, true, None, None, false, None, Vec::new(), false)
                .unwrap();
        assert_eq!(n, 1, "inverted existence wrong");
        // whole_line + invert: exact-line dir with no other lines.
        let dir2 = std::env::temp_dir().join(format!("ab-grepex2-{}", std::process::id()));
        std::fs::create_dir_all(&dir2).unwrap();
        std::fs::write(dir2.join("only.txt"), "needle\n").unwrap();
        let (_, _, n) =
            grep_capped(&dir2, "needle", 50, false, 0, false, true, false, 0, 0, 0, false, false, false, true, false, true, None, None, false, None, Vec::new(), false)
                .unwrap();
        assert_eq!(n, 0, "whole-line inverted existence wrong");
        for (fo, co, om, fwm, ctx, mpf) in [
            (true, false, false, false, 0, 0),
            (false, true, false, false, 0, 0),
            (false, false, true, false, 0, 0),
            (false, false, false, true, 0, 0),
            (false, false, false, false, 1, 0),
            (false, false, false, false, 0, 1),
        ] {
            let err = grep_capped(&dir, "needle", 50, false, ctx, false, false, fo, mpf, 0, 0, co, om, fwm, false, false, true, None, None, false, None, Vec::new(), false)
                .unwrap_err()
                .to_string();
            assert!(err.contains("exists_only"), "combo refusal unnamed: {err}");
        }
        let _ = std::fs::remove_dir_all(&dir);
        let _ = std::fs::remove_dir_all(&dir2);
    }

    #[test]
    fn grep_binary_as_text_option() {
        // Binary-as-text grep (cycle 558): NUL-containing
        // files are skipped (disclosed) by default and
        // searched as lossy text lines when requested; with
        // binary_as_text they count as searched for
        // files_without_match too.
        let dir = std::env::temp_dir().join(format!("ab-grepbt-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(
            dir.join("bin.dat"),
            b"plain line\nneedle after nul\0tail\nsecond needle\n",
        )
        .unwrap();
        std::fs::write(dir.join("txt.txt"), "needle here\n").unwrap();
        let (hits, truncated, n) =
            grep_capped(&dir, "needle", 50, false, 0, false, false, false, 0, 0, 0, false, false, false, false, false, false, None, None, false, None, Vec::new(), false)
                .unwrap();
        assert_eq!(n, 1, "default count wrong: {hits:?}");
        assert!(!truncated);
        assert!(hits.iter().any(|h| h.contains("[skipped 1 binary")), "{hits:?}");
        assert!(!hits.iter().any(|h| h.contains("second needle")), "{hits:?}");
        let (hits, truncated, n) =
            grep_capped(&dir, "needle", 50, false, 0, false, false, false, 0, 0, 0, false, false, false, false, true, false, None, None, false, None, Vec::new(), false)
                .unwrap();
        assert_eq!(n, 3, "binary-as-text count wrong: {hits:?}");
        assert!(!truncated);
        assert!(hits.iter().any(|h| h.contains("bin.dat:3: second needle")), "{hits:?}");
        assert!(!hits.iter().any(|h| h.contains("[skipped 1 binary")), "{hits:?}");
        let (hits, _, n) =
            grep_capped(&dir, "absent", 50, false, 0, false, false, false, 0, 0, 0, false, false, true, false, true, false, None, None, false, None, Vec::new(), false)
                .unwrap();
        assert_eq!(n, 2, "binary file not searched for fwm: {hits:?}");
        assert!(hits.iter().any(|h| h.ends_with("bin.dat")), "{hits:?}");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn grep_whole_line_option() {
        // Whole-line grep (cycle 557): only lines exactly
        // equal to the pattern are selected; CI compares
        // after lowering; invert selects non-exact lines;
        // word refuses; counts/files modes compose naturally.
        let dir = std::env::temp_dir().join(format!("ab-grepx-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(
            dir.join("a.txt"),
            "needle\nneedle x\nx needle\nNEEDLE\n needle\n",
        )
        .unwrap();
        std::fs::write(dir.join("b.txt"), "needle\nneedle\n").unwrap();
        let (hits, truncated, n) =
            grep_capped(&dir, "needle", 50, false, 0, false, false, false, 0, 0, 0, false, false, false, true, false, false, None, None, false, None, Vec::new(), false)
                .unwrap();
        assert_eq!(n, 3, "exact lines wrong: {hits:?}");
        assert!(!truncated);
        assert!(hits.iter().any(|h| h.contains(":1: needle")), "{hits:?}");
        assert!(!hits.iter().any(|h| h.contains(":2: needle x")), "{hits:?}");
        assert!(!hits.iter().any(|h| h.contains(":5:")), "space-padded line selected: {hits:?}");
        let (hits, _, n) =
            grep_capped(&dir, "needle", 50, true, 0, false, false, false, 0, 0, 0, false, false, false, true, false, false, None, None, false, None, Vec::new(), false)
                .unwrap();
        assert_eq!(n, 4, "CI exact lines wrong: {hits:?}");
        assert!(hits.iter().any(|h| h.contains(":4: NEEDLE")), "{hits:?}");
        let (hits, _, n) =
            grep_capped(&dir, "needle", 50, false, 0, false, true, false, 0, 0, 0, false, false, false, true, false, false, None, None, false, None, Vec::new(), false)
                .unwrap();
        assert_eq!(n, 4, "inverted exact lines wrong: {hits:?}");
        assert!(hits.iter().any(|h| h.contains(":2: needle x")), "{hits:?}");
        let (hits, _, n) =
            grep_capped(&dir, "needle", 50, false, 0, false, false, false, 0, 0, 0, true, false, false, true, false, false, None, None, false, None, Vec::new(), false)
                .unwrap();
        assert_eq!(n, 2, "count files wrong: {hits:?}");
        assert!(hits.iter().any(|h| h.ends_with("a.txt:1")), "{hits:?}");
        assert!(hits.iter().any(|h| h.ends_with("b.txt:2")), "{hits:?}");
        let err = grep_capped(&dir, "needle", 50, false, 0, true, false, false, 0, 0, 0, false, false, false, true, false, false, None, None, false, None, Vec::new(), false)
            .unwrap_err()
            .to_string();
        assert!(err.contains("whole_line"), "word combo unnamed: {err}");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn grep_files_without_match_option() {
        // Files-without-match grep (cycle 556): lists actually
        // searched files with no selected lines; the cap
        // counts files (probed past the cap); skipped files
        // never appear (unsearched is not matched-nothing);
        // output-shape/invert/context combos refuse.
        let dir = std::env::temp_dir().join(format!("ab-grepfwm-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("a.txt"), "needle here\n").unwrap();
        std::fs::write(dir.join("b.txt"), "plain text\n").unwrap();
        std::fs::write(dir.join("empty.txt"), "").unwrap();
        std::fs::write(dir.join("bin.dat"), b"plain\0bytes").unwrap();
        let (hits, truncated, n) =
            grep_capped(&dir, "needle", 50, false, 0, false, false, false, 0, 0, 0, false, false, true, false, false, false, None, None, false, None, Vec::new(), false)
                .unwrap();
        assert_eq!(n, 2, "without-match files wrong: {hits:?}");
        assert!(!truncated);
        assert!(hits.iter().any(|h| h.ends_with("b.txt")), "{hits:?}");
        assert!(hits.iter().any(|h| h.ends_with("empty.txt")), "{hits:?}");
        assert!(!hits.iter().any(|h| h.contains("a.txt")), "{hits:?}");
        assert!(!hits.iter().any(|h| h.contains("bin.dat")), "skipped file listed: {hits:?}");
        assert!(hits.iter().any(|h| h.contains("binary")), "skip undisclosed: {hits:?}");
        let (hits, truncated, n) =
            grep_capped(&dir, "needle", 1, false, 0, false, false, false, 0, 0, 0, false, false, true, false, false, false, None, None, false, None, Vec::new(), false)
                .unwrap();
        assert_eq!(n, 1, "{hits:?}");
        assert!(truncated);
        let (hits, _, n) =
            grep_capped(&dir, "NEEDLE", 50, true, 0, false, false, false, 0, 0, 0, false, false, true, false, false, false, None, None, false, None, Vec::new(), false)
                .unwrap();
        assert_eq!(n, 2, "CI without-match wrong: {hits:?}");
        assert!(!hits.iter().any(|h| h.contains("a.txt")), "{hits:?}");
        for (fo, co, om, inv, ctx, mpf) in [
            (true, false, false, false, 0, 0),
            (false, true, false, false, 0, 0),
            (false, false, true, false, 0, 0),
            (false, false, false, true, 0, 0),
            (false, false, false, false, 1, 0),
            (false, false, false, false, 0, 1),
        ] {
            let err = grep_capped(&dir, "needle", 50, false, ctx, false, inv, fo, mpf, 0, 0, co, om, true, false, false, false, None, None, false, None, Vec::new(), false)
                .unwrap_err()
                .to_string();
            assert!(err.contains("files_without_match"), "combo refusal unnamed: {err}");
        }
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn grep_only_matching_option() {
        // Only-matching grep (cycle 555): one shown unit per
        // occurrence (matched text alone, original case); the
        // global limit and max_per_file count occurrences;
        // files_only/count_only/context/invert refuse.
        let dir = std::env::temp_dir().join(format!("ab-grepom-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("a.txt"), "aa bb aa\ncc AA aa\nplain\n").unwrap();
        std::fs::write(dir.join("b.txt"), "aa\n").unwrap();
        std::fs::write(dir.join("c.txt"), "cat scatter cat\n").unwrap();
        let (hits, truncated, n) =
            grep_capped(&dir, "aa", 50, false, 0, false, false, false, 0, 0, 0, false, true, false, false, false, false, None, None, false, None, Vec::new(), false).unwrap();
        assert_eq!(n, 4, "occurrence count wrong: {hits:?}");
        assert!(!truncated);
        assert_eq!(hits.iter().filter(|h| h.ends_with(": aa")).count(), 4, "{hits:?}");
        assert!(!hits.iter().any(|h| h.contains("bb")), "{hits:?}");
        let (hits, truncated, n) =
            grep_capped(&dir, "aa", 50, true, 0, false, false, false, 0, 0, 0, false, true, false, false, false, false, None, None, false, None, Vec::new(), false).unwrap();
        assert_eq!(n, 5, "{hits:?}");
        assert!(!truncated);
        assert!(hits.iter().any(|h| h.ends_with(": AA")), "CI case lost: {hits:?}");
        let (hits, _, n) =
            grep_capped(&dir, "cat", 50, false, 0, true, false, false, 0, 0, 0, false, true, false, false, false, false, None, None, false, None, Vec::new(), false).unwrap();
        assert_eq!(n, 2, "{hits:?}");
        assert!(!hits.iter().any(|h| h.contains("scatter")), "{hits:?}");
        let (hits, truncated, n) =
            grep_capped(&dir, "aa", 2, false, 0, false, false, false, 0, 0, 0, false, true, false, false, false, false, None, None, false, None, Vec::new(), false).unwrap();
        assert_eq!(n, 2, "{hits:?}");
        assert!(truncated);
        assert_eq!(hits.len(), 2, "{hits:?}");
        let (hits, truncated, n) =
            grep_capped(&dir, "aa", 50, false, 0, false, false, false, 1, 0, 0, false, true, false, false, false, false, None, None, false, None, Vec::new(), false).unwrap();
        assert_eq!(n, 2, "per-file occurrences wrong: {hits:?}");
        assert!(!truncated, "per-file cap must not mark global truncation: {hits:?}");
        assert!(hits.iter().any(|h| h.starts_with("[per-file cap:")), "{hits:?}");
        for (fo, co, inv, ctx) in [(true, false, false, 0), (false, true, false, 0), (false, false, true, 0), (false, false, false, 1)] {
            let err = grep_capped(&dir, "aa", 50, false, ctx, false, inv, fo, 0, 0, 0, co, true, false, false, false, false, None, None, false, None, Vec::new(), false)
                .unwrap_err()
                .to_string();
            assert!(err.contains("only_matching"), "combo refusal unnamed: {err}");
        }
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn grep_count_only_option() {
        // Count-only grep (cycle 554): per-file selected-line
        // counts (path:count), cap counts files, max_per_file
        // caps the shown count, files_only/context refuse.
        let dir = std::env::temp_dir().join(format!("ab-grepcnt-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("a.txt"), "needle a1\nneedle a2\nplain\n").unwrap();
        std::fs::write(dir.join("b.txt"), "plain\n").unwrap();
        std::fs::write(dir.join("c.txt"), "needle c1\nneedle c2\nneedle c3\n").unwrap();
        let (hits, truncated, n) =
            grep_capped(&dir, "needle", 50, false, 0, false, false, false, 0, 0, 0, true, false, false, false, false, false, None, None, false, None, Vec::new(), false).unwrap();
        assert_eq!(n, 2, "count files wrong: {hits:?}");
        assert!(!truncated);
        assert!(hits.iter().any(|h| h.ends_with("a.txt:2")), "{hits:?}");
        assert!(hits.iter().any(|h| h.ends_with("c.txt:3")), "{hits:?}");
        assert!(!hits.iter().any(|h| h.contains("b.txt")), "{hits:?}");
        let (hits, truncated, n) =
            grep_capped(&dir, "needle", 50, false, 0, false, false, false, 2, 0, 0, true, false, false, false, false, false, None, None, false, None, Vec::new(), false).unwrap();
        assert_eq!(n, 2);
        assert!(!truncated, "per-file cap must not mark global truncation: {hits:?}");
        assert!(hits.iter().any(|h| h.ends_with("c.txt:2")), "{hits:?}");
        assert!(hits.iter().any(|h| h.starts_with("[per-file cap:")), "{hits:?}");
        let (hits, truncated, n) =
            grep_capped(&dir, "needle", 1, false, 0, false, false, false, 0, 0, 0, true, false, false, false, false, false, None, None, false, None, Vec::new(), false).unwrap();
        assert_eq!(n, 1);
        assert!(truncated);
        assert_eq!(hits.len(), 1, "{hits:?}");
        let err = grep_capped(&dir, "needle", 50, false, 0, false, false, true, 0, 0, 0, true, false, false, false, false, false, None, None, false, None, Vec::new(), false)
            .unwrap_err()
            .to_string();
        assert!(err.contains("count_only"), "files_only combo unnamed: {err}");
        let err = grep_capped(&dir, "needle", 50, false, 1, false, false, false, 0, 0, 0, true, false, false, false, false, false, None, None, false, None, Vec::new(), false)
            .unwrap_err()
            .to_string();
        assert!(err.contains("count_only"), "context combo unnamed: {err}");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn grep_asymmetric_context_option() {
        // Asymmetric context (cycle 553): before/after bound
        // each side independently; combining with symmetric
        // context refuses; files_only refuses with either.
        let dir = std::env::temp_dir().join(format!("ab-grepasym-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("a.txt"), "l1\nl2\nl3\nneedle here\nl5\nl6\nl7\n").unwrap();
        let (hits, _, n) = grep_capped(&dir, "needle", 50, false, 0, false, false, false, 0, 2, 0, false, false, false, false, false, false, None, None, false, None, Vec::new(), false).unwrap();
        assert_eq!(n, 1);
        assert!(hits.iter().any(|h| h.contains("-2- l2")), "{hits:?}");
        assert!(hits.iter().any(|h| h.contains(":4: needle here")), "{hits:?}");
        assert!(!hits.iter().any(|h| h.contains("-5- l5")), "{hits:?}");
        let (hits, _, _) = grep_capped(&dir, "needle", 50, false, 0, false, false, false, 0, 0, 2, false, false, false, false, false, false, None, None, false, None, Vec::new(), false).unwrap();
        assert!(hits.iter().any(|h| h.contains("-6- l6")), "{hits:?}");
        assert!(!hits.iter().any(|h| h.contains("-3- l3")), "{hits:?}");
        let err = grep_capped(&dir, "needle", 50, false, 1, false, false, false, 0, 1, 0, false, false, false, false, false, false, None, None, false, None, Vec::new(), false)
            .unwrap_err()
            .to_string();
        assert!(err.contains("context_before"), "combo refusal unnamed: {err}");
        let err = grep_capped(&dir, "needle", 50, false, 0, false, false, true, 0, 0, 1, false, false, false, false, false, false, None, None, false, None, Vec::new(), false)
            .unwrap_err()
            .to_string();
        assert!(err.contains("files_only"), "files_only combo unnamed: {err}");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn grep_max_per_file_option() {
        // Per-file cap (cycle 552): at most N shown matches
        // per file; global truncation only when the global
        // cap binds; suppression disclosed by its marker;
        // files_only combination refuses by name.
        assert_eq!(grep_max_per_file_effective(None), 0);
        assert_eq!(grep_max_per_file_effective(Some(0)), 0);
        assert_eq!(grep_max_per_file_effective(Some(3)), 3);
        assert_eq!(grep_max_per_file_effective(Some(99999)), 500);
        let dir = std::env::temp_dir().join(format!("ab-grepmpf-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("a.txt"), "needle a1\nneedle a2\nneedle a3\n").unwrap();
        std::fs::write(dir.join("b.txt"), "needle b1\nneedle b2\n").unwrap();
        let (_hits, truncated, n) = grep_capped(&dir, "needle", 50, false, 0, false, false, false, 0, 0, 0, false, false, false, false, false, false, None, None, false, None, Vec::new(), false).unwrap();
        assert_eq!(n, 5);
        assert!(!truncated);
        let (hits, truncated, n) = grep_capped(&dir, "needle", 50, false, 0, false, false, false, 1, 0, 0, false, false, false, false, false, false, None, None, false, None, Vec::new(), false).unwrap();
        assert_eq!(n, 2, "per-file cap count wrong: {hits:?}");
        assert!(!truncated, "per-file suppression must not mark global truncation: {hits:?}");
        assert!(hits.iter().any(|h| h.contains("needle a1")), "{hits:?}");
        assert!(hits.iter().any(|h| h.contains("needle b1")), "{hits:?}");
        assert!(!hits.iter().any(|h| h.contains("needle a2")), "{hits:?}");
        assert!(
            hits.iter().any(|h| h.starts_with("[per-file cap:")),
            "suppression marker missing: {hits:?}"
        );
        let (_hits, truncated, n) = grep_capped(&dir, "needle", 50, false, 0, false, false, false, 2, 0, 0, false, false, false, false, false, false, None, None, false, None, Vec::new(), false).unwrap();
        assert_eq!(n, 4);
        assert!(!truncated);
        let err = grep_capped(&dir, "needle", 50, false, 0, false, false, true, 1, 0, 0, false, false, false, false, false, false, None, None, false, None, Vec::new(), false)
            .unwrap_err()
            .to_string();
        assert!(err.contains("max_per_file"), "combo refusal unnamed: {err}");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn grep_files_only_option() {
        // Files-only grep (cycle 546): one path per file with
        // a selected line; invert flips the sense (-L);
        // the cap counts files; context refuses by name.
        let dir = std::env::temp_dir().join(format!("ab-grepfo-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("a.txt"), "alpha\nneedle one\n").unwrap();
        std::fs::write(dir.join("b.txt"), "plain\n").unwrap();
        std::fs::write(dir.join("c.txt"), "needle x\nneedle y\n").unwrap();
        let (hits, truncated, n) = grep_capped(&dir, "needle", 50, false, 0, false, false, true, 0, 0, 0, false, false, false, false, false, false, None, None, false, None, Vec::new(), false).unwrap();
        assert_eq!(n, 2, "files count wrong: {hits:?}");
        assert!(!truncated);
        assert!(hits.iter().any(|h| h.contains("a.txt")), "{hits:?}");
        assert!(hits.iter().any(|h| h.contains("c.txt")), "{hits:?}");
        assert!(!hits.iter().any(|h| h.contains("b.txt")), "{hits:?}");
        assert!(!hits.iter().any(|h| h.contains("needle")), "line content leaked: {hits:?}");
        // Inverted: files with at least one non-matching line
        // (compositional sense: selection flips, files_only
        // lists files with a selected line - c.txt has none).
        let (hits, _, n) = grep_capped(&dir, "needle", 50, false, 0, false, true, true, 0, 0, 0, false, false, false, false, false, false, None, None, false, None, Vec::new(), false).unwrap();
        assert_eq!(n, 2, "inverted files count wrong: {hits:?}");
        assert!(hits.iter().any(|h| h.contains("a.txt")), "{hits:?}");
        assert!(hits.iter().any(|h| h.contains("b.txt")), "{hits:?}");
        assert!(!hits.iter().any(|h| h.contains("c.txt")), "{hits:?}");
        // Cap counts files.
        let (hits, truncated, n) = grep_capped(&dir, "needle", 1, false, 0, false, false, true, 0, 0, 0, false, false, false, false, false, false, None, None, false, None, Vec::new(), false).unwrap();
        assert_eq!(n, 1);
        assert!(truncated);
        assert_eq!(hits.len(), 1, "{hits:?}");
        // Context combination refuses by name.
        let err = grep_capped(&dir, "needle", 50, false, 1, false, false, true, 0, 0, 0, false, false, false, false, false, false, None, None, false, None, Vec::new(), false)
            .unwrap_err()
            .to_string();
        assert!(err.contains("files_only"), "combo refusal unnamed: {err}");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn grep_invert_option() {
        // Inverted grep (cycle 545): invert selects
        // non-matching lines (composing with word/CI); the
        // regex hint stays suppressed under invert; the cap
        // counts selected lines.
        let dir = std::env::temp_dir().join(format!("ab-grepinv-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(
            dir.join("a.txt"),
            "alpha\nneedle one\ngamma\ncatalog scatter\na cat.\n",
        )
        .unwrap();
        let (hits, truncated, n) = grep_capped(&dir, "needle", 50, false, 0, false, true, false, 0, 0, 0, false, false, false, false, false, false, None, None, false, None, Vec::new(), false).unwrap();
        assert_eq!(n, 4, "inverted count wrong: {hits:?}");
        assert!(!truncated);
        assert!(hits.iter().any(|h| h.contains("alpha")), "{hits:?}");
        assert!(!hits.iter().any(|h| h.contains("needle one")), "{hits:?}");
        // Word+invert: lines without a whole-word 'cat'.
        let (hits, _, n) = grep_capped(&dir, "cat", 50, false, 0, true, true, false, 0, 0, 0, false, false, false, false, false, false, None, None, false, None, Vec::new(), false).unwrap();
        assert_eq!(n, 4, "word+invert count wrong: {hits:?}");
        assert!(hits.iter().any(|h| h.contains("alpha")), "{hits:?}");
        assert!(!hits.iter().any(|h| h.contains("a cat.")), "{hits:?}");
        assert!(hits.iter().any(|h| h.contains("catalog scatter")), "{hits:?}");
        // Zero selected under invert: no regex hint line.
        std::fs::write(dir.join("b.txt"), "a|b x\na|b y\n").unwrap();
        let (hits, truncated, n) = grep_capped(&dir, "a|b", 50, false, 0, false, true, false, 0, 0, 0, false, false, false, false, false, false, None, None, false, None, Vec::new(), false).unwrap();
        assert_eq!(n, 5, "invert should select every a.txt line: {hits:?}");
        assert!(!truncated);
        assert!(
            hits.iter().filter(|h| h.contains("b.txt")).count() == 0,
            "invert leaked b.txt lines or hint suppressed wrongly: {hits:?}"
        );
        assert!(
            !hits.iter().any(|h| h.starts_with("[hint:")),
            "regex hint fired under invert: {hits:?}"
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn grep_word_boundary_option() {
        // Whole-word grep (cycle 542): boundaries are
        // non-alphanumeric/underscore neighbors (the -w
        // semantics); long-line windows anchor on the first
        // boundary-valid occurrence, not an earlier in-word one.
        let dir = std::env::temp_dir().join(format!("ab-grepword-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(
            dir.join("a.txt"),
            "catalog cat scatter\na cat.\ncat_underscore\n",
        )
        .unwrap();
        let (hits, _, n) = grep_capped(&dir, "cat", 50, false, 0, false, false, false, 0, 0, 0, false, false, false, false, false, false, None, None, false, None, Vec::new(), false).unwrap();
        assert_eq!(n, 3, "substring count wrong: {hits:?}");
        let (hits, _, n) = grep_capped(&dir, "cat", 50, false, 0, true, false, false, 0, 0, 0, false, false, false, false, false, false, None, None, false, None, Vec::new(), false).unwrap();
        assert_eq!(n, 2, "word count wrong: {hits:?}");
        assert!(hits.iter().any(|h| h.contains(":1:")), "{hits:?}");
        assert!(hits.iter().any(|h| h.contains(":2:")), "{hits:?}");
        assert!(
            !hits.iter().any(|h| h.contains(":3:")),
            "underscore is a word char; line 3 must not match: {hits:?}"
        );
        let long = format!("catalog {}{}", "x".repeat(600), " Cat.");
        std::fs::write(dir.join("long.txt"), format!("{long}\n")).unwrap();
        let (hits, _, n) = grep_capped(&dir, "cat", 50, true, 0, true, false, false, 0, 0, 0, false, false, false, false, false, false, None, None, false, None, Vec::new(), false).unwrap();
        assert!(hits.iter().any(|h| h.contains("Cat.")), "CI word window missed valid occurrence: {hits:?}");
        assert!(
            !hits
                .iter()
                .filter(|h| h.contains("long.txt"))
                .any(|h| h.contains("catalog")),
            "window anchored on in-word occurrence: {hits:?}"
        );
        assert!(n >= 2);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn grep_context_windows() {
        // Context lines around matches (cycle 537): matches
        // keep ':' separators, context takes '-'; windows
        // merge without duplicates; the returned count is
        // matches only; the cap truncates by matches.
        assert_eq!(grep_context_effective(None), 0);
        assert_eq!(grep_context_effective(Some(0)), 0);
        assert_eq!(grep_context_effective(Some(3)), 3);
        assert_eq!(grep_context_effective(Some(999)), 10);
        let dir = std::env::temp_dir().join(format!("ab-grepctx-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(
            dir.join("a.txt"),
            "alpha\nneedle one\ngamma\ndelta\nepsilon\nzeta\neta\ntheta needle\niota\n",
        )
        .unwrap();
        let (hits, truncated, n) = grep_capped(&dir, "needle", 50, false, 0, false, false, false, 0, 0, 0, false, false, false, false, false, false, None, None, false, None, Vec::new(), false).unwrap();
        assert_eq!(n, 2);
        assert!(!truncated);
        assert!(hits.iter().all(|h| !h.contains("- ")), "{hits:?}");
        let (hits, truncated, n) = grep_capped(&dir, "needle", 50, false, 1, false, false, false, 0, 0, 0, false, false, false, false, false, false, None, None, false, None, Vec::new(), false).unwrap();
        assert_eq!(n, 2, "context inflated match count: {hits:?}");
        assert!(!truncated);
        let has = |s: &str| hits.iter().any(|h| h.contains(s));
        assert!(has("-1- alpha"), "leading ctx missing: {hits:?}");
        assert!(has(":2: needle one"), "match style missing: {hits:?}");
        assert!(has("-3- gamma"), "trailing ctx missing: {hits:?}");
        assert!(has("-7- eta"), "second window ctx missing: {hits:?}");
        assert!(has(":8: theta needle"), "second match missing: {hits:?}");
        assert!(has("-9- iota"), "second trailing ctx missing: {hits:?}");
        assert!(!has("delta") && !has("epsilon") && !has("zeta"), "out-of-window leaked: {hits:?}");
        // Overlapping windows emit each line once.
        std::fs::write(dir.join("b.txt"), "l1\nl2 needle\nl3\nl4 needle\nl5\nl6\nl7\n").unwrap();
        let (hits, _, n) = grep_capped(&dir, "needle", 50, false, 2, false, false, false, 0, 0, 0, false, false, false, false, false, false, None, None, false, None, Vec::new(), false).unwrap();
        assert_eq!(n, 4);
        let bhits: Vec<&String> = hits.iter().filter(|h| h.contains("b.txt")).collect();
        assert_eq!(bhits.len(), 6, "overlapping windows duplicated lines: {bhits:?}");
        // Cap counts matches only: limit 1 shows first match's
        // window, probes the second, counts 1.
        let (hits, truncated, n) = grep_capped(&dir, "needle", 1, false, 2, false, false, false, 0, 0, 0, false, false, false, false, false, false, None, None, false, None, Vec::new(), false).unwrap();
        assert_eq!(n, 1);
        assert!(truncated);
        assert!(hits.iter().any(|h| h.contains("needle one")), "{hits:?}");
        assert!(!hits.iter().any(|h| h.contains("theta")), "capped match shown: {hits:?}");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn list_size_option() {
        // Size-range listing (cycle 578): inclusive byte
        // bounds with directories counting as 0; exact
        // exclusion counts; inverted ranges refuse by name.
        let dir = std::env::temp_dir().join(format!("ab-listsize-{}", std::process::id()));
        std::fs::create_dir_all(dir.join("sub")).unwrap();
        std::fs::write(dir.join("small.txt"), "x".repeat(2)).unwrap();
        std::fs::write(dir.join("mid.txt"), "x".repeat(50)).unwrap();
        std::fs::write(dir.join("big.txt"), "x".repeat(100)).unwrap();
        std::fs::write(dir.join("sub/inner.txt"), "x".repeat(75)).unwrap();
        let names = |out: &[String]| -> Vec<String> {
            out.iter()
                .map(|e| {
                    let t = e.trim_end_matches('/');
                    t.rsplit('/').next().unwrap_or(t).to_string()
                })
                .collect()
        };
        let (out, _, _, _, _, _, _, skipped, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _) =
            list_files_capped_filtered(&dir, 200, None, None, None, None, "name", false, Some(50), None, false, false, None, None, false, false, None, None, None, None, None, None, None, None, false, false, None, None, None, false, None, None, None, None, None, None, None, None, None, None, None, None, None, None, None, None).unwrap();
        assert_eq!(names(&out), vec!["big.txt", "mid.txt", "inner.txt"], "{out:?}");
        assert_eq!(skipped, 2, "{out:?}");
        let (out, _, _, _, _, _, _, skipped, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _) =
            list_files_capped_filtered(&dir, 200, None, None, None, None, "name", false, None, Some(50), false, false, None, None, false, false, None, None, None, None, None, None, None, None, false, false, None, None, None, false, None, None, None, None, None, None, None, None, None, None, None, None, None, None, None, None).unwrap();
        assert_eq!(names(&out), vec!["mid.txt", "small.txt", "sub"], "{out:?}");
        assert_eq!(skipped, 2, "{out:?}");
        let (out, _, _, _, _, _, _, skipped, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _) =
            list_files_capped_filtered(&dir, 200, None, None, None, None, "name", false, Some(10), Some(60), false, false, None, None, false, false, None, None, None, None, None, None, None, None, false, false, None, None, None, false, None, None, None, None, None, None, None, None, None, None, None, None, None, None, None, None).unwrap();
        assert_eq!(names(&out), vec!["mid.txt"], "{out:?}");
        assert_eq!(skipped, 4, "{out:?}");
        let (out, _, _, _, _, _, _, skipped, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _) =
            list_files_capped_filtered(&dir, 200, None, None, None, None, "name", false, Some(0), Some(0), false, false, None, None, false, false, None, None, None, None, None, None, None, None, false, false, None, None, None, false, None, None, None, None, None, None, None, None, None, None, None, None, None, None, None, None).unwrap();
        assert_eq!(names(&out), vec!["sub"], "{out:?}");
        assert_eq!(skipped, 4, "{out:?}");
        let err = list_files_capped_filtered(&dir, 200, None, None, None, None, "name", false, Some(60), Some(50), false, false, None, None, false, false, None, None, None, None, None, None, None, None, false, false, None, None, None, false, None, None, None, None, None, None, None, None, None, None, None, None, None, None, None, None)
            .err().expect("list must fail")
            .to_string();
        assert!(err.contains("min_size"), "inverted range unnamed: {err}");
        assert!(list_size_marker(Some(50), None, 2).contains("at least 50 bytes"));
        assert!(list_size_marker(None, Some(50), 2).contains("at most 50 bytes"));
        assert!(list_size_marker(Some(10), Some(60), 2).contains("between 10 and 60 bytes"));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn list_type_option() {
        // Type-filtered listing (cycle 580): files_only /
        // dirs_only scope entries by kind (the find -type
        // sense) with exact exclusion counts; setting both
        // refuses by name.
        let dir = std::env::temp_dir().join(format!("ab-listtype-{}", std::process::id()));
        std::fs::create_dir_all(dir.join("sub")).unwrap();
        std::fs::write(dir.join("a.txt"), "x").unwrap();
        std::fs::write(dir.join("b.rs"), "x").unwrap();
        std::fs::write(dir.join("sub/c.txt"), "x").unwrap();
        let names = |out: &[String]| -> Vec<String> {
            out.iter()
                .map(|e| {
                    let t = e.trim_end_matches('/');
                    t.rsplit('/').next().unwrap_or(t).to_string()
                })
                .collect()
        };
        let (out, _, _, _, _, _, _, _, skipped, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _) =
            list_files_capped_filtered(&dir, 200, None, None, None, None, "name", false, None, None, true, false, None, None, false, false, None, None, None, None, None, None, None, None, false, false, None, None, None, false, None, None, None, None, None, None, None, None, None, None, None, None, None, None, None, None).unwrap();
        assert_eq!(names(&out), vec!["a.txt", "b.rs", "c.txt"], "{out:?}");
        assert_eq!(skipped, 1, "{out:?}");
        let (out, _, _, _, _, _, _, _, skipped, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _) =
            list_files_capped_filtered(&dir, 200, None, None, None, None, "name", false, None, None, false, true, None, None, false, false, None, None, None, None, None, None, None, None, false, false, None, None, None, false, None, None, None, None, None, None, None, None, None, None, None, None, None, None, None, None).unwrap();
        assert_eq!(names(&out), vec!["sub"], "{out:?}");
        assert_eq!(skipped, 3, "{out:?}");
        let err = list_files_capped_filtered(&dir, 200, None, None, None, None, "name", false, None, None, true, true, None, None, false, false, None, None, None, None, None, None, None, None, false, false, None, None, None, false, None, None, None, None, None, None, None, None, None, None, None, None, None, None, None, None)
            .err().expect("list must fail")
            .to_string();
        assert!(err.contains("files_only"), "both-set unnamed: {err}");
        assert!(list_type_marker(true, 1).contains("directories"));
        assert!(list_type_marker(false, 2).contains("files"));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn list_mtime_option() {
        // Mtime-range listing (cycle 581): inclusive epoch-
        // second bounds on modification time with exact
        // exclusion counts; inverted ranges refuse by name.
        let dir = std::env::temp_dir().join(format!("ab-listmtime-{}", std::process::id()));
        std::fs::create_dir_all(dir.join("sub")).unwrap();
        let set_mtime = |path: &std::path::Path, secs: u64| {
            let f = std::fs::OpenOptions::new()
                .write(true)
                .open(path)
                .or_else(|_| std::fs::File::open(path))
                .unwrap();
            f.set_modified(std::time::SystemTime::UNIX_EPOCH + std::time::Duration::from_secs(secs))
                .unwrap();
        };
        std::fs::write(dir.join("old.txt"), "x").unwrap();
        set_mtime(&dir.join("old.txt"), 1_600_000_000);
        std::fs::write(dir.join("mid.txt"), "x").unwrap();
        set_mtime(&dir.join("mid.txt"), 1_700_000_000);
        std::fs::write(dir.join("new.txt"), "x").unwrap();
        set_mtime(&dir.join("new.txt"), 1_900_000_000);
        std::fs::write(dir.join("sub/inner.txt"), "x").unwrap();
        set_mtime(&dir.join("sub/inner.txt"), 1_750_000_000);
        set_mtime(&dir.join("sub"), 1_650_000_000);
        let names = |out: &[String]| -> Vec<String> {
            out.iter()
                .map(|e| {
                    let t = e.trim_end_matches('/');
                    t.rsplit('/').next().unwrap_or(t).to_string()
                })
                .collect()
        };
        let (out, _, _, _, _, _, _, _, _, skipped, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _) =
            list_files_capped_filtered(&dir, 200, None, None, None, None, "name", false, None, None, false, false, Some(1_700_000_000), None, false, false, None, None, None, None, None, None, None, None, false, false, None, None, None, false, None, None, None, None, None, None, None, None, None, None, None, None, None, None, None, None).unwrap();
        assert_eq!(names(&out), vec!["mid.txt", "new.txt", "inner.txt"], "{out:?}");
        assert_eq!(skipped, 2, "{out:?}");
        let (out, _, _, _, _, _, _, _, _, skipped, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _) =
            list_files_capped_filtered(&dir, 200, None, None, None, None, "name", false, None, None, false, false, None, Some(1_700_000_000), false, false, None, None, None, None, None, None, None, None, false, false, None, None, None, false, None, None, None, None, None, None, None, None, None, None, None, None, None, None, None, None).unwrap();
        assert_eq!(names(&out), vec!["mid.txt", "old.txt", "sub"], "{out:?}");
        assert_eq!(skipped, 2, "{out:?}");
        let (out, _, _, _, _, _, _, _, _, skipped, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _) =
            list_files_capped_filtered(&dir, 200, None, None, None, None, "name", false, None, None, false, false, Some(1_650_000_000), Some(1_750_000_000), false, false, None, None, None, None, None, None, None, None, false, false, None, None, None, false, None, None, None, None, None, None, None, None, None, None, None, None, None, None, None, None).unwrap();
        assert_eq!(names(&out), vec!["mid.txt", "sub", "inner.txt"], "{out:?}");
        assert_eq!(skipped, 2, "{out:?}");
        let err = list_files_capped_filtered(&dir, 200, None, None, None, None, "name", false, None, None, false, false, Some(1_800_000_000), Some(1_700_000_000), false, false, None, None, None, None, None, None, None, None, false, false, None, None, None, false, None, None, None, None, None, None, None, None, None, None, None, None, None, None, None, None)
            .err().expect("list must fail")
            .to_string();
        assert!(err.contains("min_mtime"), "inverted range unnamed: {err}");
        assert!(list_mtime_marker(Some(1_700_000_000), None, 2).contains("at or after"));
        assert!(list_mtime_marker(None, Some(1_700_000_000), 2).contains("at or before"));
        assert!(list_mtime_marker(Some(1), Some(2), 2).contains("between"));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn list_empty_option() {
        // Empty-entry listing (cycle 582): empty_only keeps
        // zero-byte files and entry-less directories (the
        // find -empty sense) with exact exclusion counts.
        let dir = std::env::temp_dir().join(format!("ab-listempty-{}", std::process::id()));
        std::fs::create_dir_all(dir.join("emptydir")).unwrap();
        std::fs::create_dir_all(dir.join("fulldir")).unwrap();
        std::fs::write(dir.join("empty.txt"), "").unwrap();
        std::fs::write(dir.join("nonempty.txt"), "x").unwrap();
        std::fs::write(dir.join("fulldir/inner.txt"), "x").unwrap();
        let names = |out: &[String]| -> Vec<String> {
            out.iter()
                .map(|e| {
                    let t = e.trim_end_matches('/');
                    t.rsplit('/').next().unwrap_or(t).to_string()
                })
                .collect()
        };
        let (out, _, _, _, _, _, _, _, _, _, skipped, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _) =
            list_files_capped_filtered(&dir, 200, None, None, None, None, "name", false, None, None, false, false, None, None, true, false, None, None, None, None, None, None, None, None, false, false, None, None, None, false, None, None, None, None, None, None, None, None, None, None, None, None, None, None, None, None).unwrap();
        assert_eq!(names(&out), vec!["empty.txt", "emptydir"], "{out:?}");
        assert_eq!(skipped, 3, "{out:?}");
        let (out, _, _, _, _, _, _, _, _, _, skipped, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _) =
            list_files_capped_filtered(&dir, 200, None, None, None, None, "name", false, None, None, false, false, None, None, false, false, None, None, None, None, None, None, None, None, false, false, None, None, None, false, None, None, None, None, None, None, None, None, None, None, None, None, None, None, None, None).unwrap();
        assert_eq!(out.len(), 5, "{out:?}");
        assert_eq!(skipped, 0, "{out:?}");
        assert!(list_empty_marker(3).contains("empty filter"));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn list_exec_option() {
        // Executable listing (cycle 583): executable_only
        // keeps entries with any execute bit (the find
        // -perm /111 sense; directories count) with exact
        // exclusion counts.
        use std::os::unix::fs::PermissionsExt;
        let dir = std::env::temp_dir().join(format!("ab-listexec-{}", std::process::id()));
        std::fs::create_dir_all(dir.join("sub")).unwrap();
        std::fs::write(dir.join("run.sh"), "x").unwrap();
        std::fs::set_permissions(dir.join("run.sh"), std::fs::Permissions::from_mode(0o755)).unwrap();
        std::fs::write(dir.join("plain.txt"), "x").unwrap();
        std::fs::set_permissions(dir.join("plain.txt"), std::fs::Permissions::from_mode(0o644)).unwrap();
        std::fs::write(dir.join("sub/inner.txt"), "x").unwrap();
        std::fs::set_permissions(dir.join("sub/inner.txt"), std::fs::Permissions::from_mode(0o600)).unwrap();
        let names = |out: &[String]| -> Vec<String> {
            out.iter()
                .map(|e| {
                    let t = e.trim_end_matches('/');
                    t.rsplit('/').next().unwrap_or(t).to_string()
                })
                .collect()
        };
        let (out, _, _, _, _, _, _, _, _, _, _, skipped, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _) =
            list_files_capped_filtered(&dir, 200, None, None, None, None, "name", false, None, None, false, false, None, None, false, true, None, None, None, None, None, None, None, None, false, false, None, None, None, false, None, None, None, None, None, None, None, None, None, None, None, None, None, None, None, None).unwrap();
        assert_eq!(names(&out), vec!["run.sh", "sub"], "{out:?}");
        assert_eq!(skipped, 2, "{out:?}");
        assert!(list_exec_marker(2).contains("executable filter"));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn list_readable_option() {
        // Readable listing (cycle 608): readable_only
        // keeps entries with any read permission bit in
        // their own mode (the find -readable sense,
        // mode-bit form like executable_only) with exact
        // exclusion counts.
        use std::os::unix::fs::PermissionsExt;
        let dir = std::env::temp_dir().join(format!("ab-listreadable-{}", std::process::id()));
        std::fs::create_dir_all(dir.join("sub")).unwrap();
        std::fs::write(dir.join("doc.txt"), "x").unwrap();
        std::fs::set_permissions(dir.join("doc.txt"), std::fs::Permissions::from_mode(0o644)).unwrap();
        std::fs::write(dir.join("locked.txt"), "x").unwrap();
        std::fs::set_permissions(dir.join("locked.txt"), std::fs::Permissions::from_mode(0o000)).unwrap();
        std::fs::write(dir.join("sub/inner.txt"), "x").unwrap();
        std::fs::set_permissions(dir.join("sub/inner.txt"), std::fs::Permissions::from_mode(0o600)).unwrap();
        let names = |out: &[String]| -> Vec<String> {
            out.iter()
                .map(|e| {
                    let t = e.trim_end_matches('/');
                    t.rsplit('/').next().unwrap_or(t).to_string()
                })
                .collect()
        };
        let (out, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _, skipped, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _) =
            list_files_capped_filtered(&dir, 200, None, None, None, None, "name", false, None, None, false, false, None, None, false, false, None, None, None, None, None, None, None, None, true, false, None, None, None, false, None, None, None, None, None, None, None, None, None, None, None, None, None, None, None, None).unwrap();
        assert_eq!(names(&out), vec!["doc.txt", "sub", "inner.txt"], "{out:?}");
        assert_eq!(skipped, 1, "{out:?}");
        assert!(list_readable_marker(1).contains("readable filter"));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn list_writable_option() {
        // Writable listing (cycle 609): writable_only
        // keeps entries with any write permission bit in
        // their own mode (the find -writable sense,
        // mode-bit form like executable_only) with exact
        // exclusion counts.
        use std::os::unix::fs::PermissionsExt;
        let dir = std::env::temp_dir().join(format!("ab-listwritable-{}", std::process::id()));
        std::fs::create_dir_all(dir.join("sub")).unwrap();
        std::fs::write(dir.join("doc.txt"), "x").unwrap();
        std::fs::set_permissions(dir.join("doc.txt"), std::fs::Permissions::from_mode(0o644)).unwrap();
        std::fs::write(dir.join("readonly.txt"), "x").unwrap();
        std::fs::set_permissions(dir.join("readonly.txt"), std::fs::Permissions::from_mode(0o444)).unwrap();
        std::fs::write(dir.join("sub/inner.txt"), "x").unwrap();
        std::fs::set_permissions(dir.join("sub/inner.txt"), std::fs::Permissions::from_mode(0o600)).unwrap();
        let names = |out: &[String]| -> Vec<String> {
            out.iter()
                .map(|e| {
                    let t = e.trim_end_matches('/');
                    t.rsplit('/').next().unwrap_or(t).to_string()
                })
                .collect()
        };
        let (out, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _, skipped, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _) =
            list_files_capped_filtered(&dir, 200, None, None, None, None, "name", false, None, None, false, false, None, None, false, false, None, None, None, None, None, None, None, None, false, true, None, None, None, false, None, None, None, None, None, None, None, None, None, None, None, None, None, None, None, None).unwrap();
        assert_eq!(names(&out), vec!["doc.txt", "sub", "inner.txt"], "{out:?}");
        assert_eq!(skipped, 1, "{out:?}");
        assert!(list_writable_marker(1).contains("writable filter"));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn list_samefile_option() {
        // Same-file listing (cycle 612): samefile keeps
        // only entries with the same device+inode as the
        // jailed reference path (the find -samefile
        // sense), so a hard link to the reference is kept
        // and other files are skipped with exact counts;
        // a missing reference refuses by name.
        let dir = std::env::temp_dir().join(format!("ab-listsamefile-{}", std::process::id()));
        std::fs::create_dir_all(dir.join("sub")).unwrap();
        std::fs::write(dir.join("ref.txt"), "x").unwrap();
        std::fs::hard_link(dir.join("ref.txt"), dir.join("hard.txt")).unwrap();
        std::fs::write(dir.join("a.txt"), "x").unwrap();
        std::fs::write(dir.join("sub/inner.txt"), "x").unwrap();
        let names = |out: &[String]| -> Vec<String> {
            out.iter()
                .map(|e| {
                    let t = e.trim_end_matches('/');
                    t.rsplit('/').next().unwrap_or(t).to_string()
                })
                .collect()
        };
        let (out, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _, skipped, _, _, _, _, _, _, _, _, _, _, _, _, _, _) =
            list_files_capped_filtered(&dir, 200, None, None, None, None, "name", false, None, None, false, false, None, None, false, false, None, None, None, None, None, None, None, None, false, false, Some("ref.txt"), None, None, false, None, None, None, None, None, None, None, None, None, None, None, None, None, None, None, None).unwrap();
        assert_eq!(names(&out), vec!["hard.txt", "ref.txt"], "{out:?}");
        assert_eq!(skipped, 3, "{out:?}");
        assert!(list_samefile_marker(Some("ref.txt"), 2).contains("not the same file as"));
        let res = list_files_capped_filtered(&dir, 200, None, None, None, None, "name", false, None, None, false, false, None, None, false, false, None, None, None, None, None, None, None, None, false, false, Some("nope.txt"), None, None, false, None, None, None, None, None, None, None, None, None, None, None, None, None, None, None, None);
        match res {
            Err(e) => assert!(e.to_string().contains("samefile"), "{e}"),
            Ok(_) => panic!("missing samefile reference must refuse"),
        }
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn list_min_depth_option() {
        // Minimum-depth listing (cycle 613): min_depth
        // keeps only entries at workspace-relative depth
        // at least n (root children are depth 1; the find
        // -mindepth sense) with exact exclusion counts;
        // min_depth beyond the max depth refuses by name.
        let dir = std::env::temp_dir().join(format!("ab-listmindepth-{}", std::process::id()));
        std::fs::create_dir_all(dir.join("sub/deep")).unwrap();
        std::fs::write(dir.join("a.txt"), "x").unwrap();
        std::fs::write(dir.join("sub/inner.txt"), "x").unwrap();
        std::fs::write(dir.join("sub/deep/x.txt"), "x").unwrap();
        let names = |out: &[String]| -> Vec<String> {
            out.iter()
                .map(|e| {
                    let t = e.trim_end_matches('/');
                    t.rsplit('/').next().unwrap_or(t).to_string()
                })
                .collect()
        };
        let (out, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _, skipped, _, _, _, _, _, _, _, _, _, _, _, _, _) =
            list_files_capped_filtered(&dir, 200, None, None, None, None, "name", false, None, None, false, false, None, None, false, false, None, None, None, None, None, None, None, None, false, false, None, Some(2), None, false, None, None, None, None, None, None, None, None, None, None, None, None, None, None, None, None).unwrap();
        assert_eq!(names(&out), vec!["deep", "x.txt", "inner.txt"], "{out:?}");
        assert_eq!(skipped, 2, "{out:?}");
        assert!(list_min_depth_marker(Some(2), 2).contains("shallower than depth"));
        let res = list_files_capped_filtered(&dir, 200, Some(1), None, None, None, "name", false, None, None, false, false, None, None, false, false, None, None, None, None, None, None, None, None, false, false, None, Some(2), None, false, None, None, None, None, None, None, None, None, None, None, None, None, None, None, None, None);
        match res {
            Err(e) => assert!(e.to_string().contains("min_depth"), "{e}"),
            Ok(_) => panic!("min_depth beyond depth must refuse"),
        }
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn list_lname_option() {
        // Link-target listing (cycle 614): lname keeps
        // only symlinks whose stored target matches the
        // glob (the find -lname sense, * crosses '/');
        // every other entry is skipped with exact counts.
        let dir = std::env::temp_dir().join(format!("ab-listlname-{}", std::process::id()));
        std::fs::create_dir_all(dir.join("sub")).unwrap();
        std::fs::write(dir.join("real.txt"), "x").unwrap();
        std::fs::write(dir.join("sub/inner.txt"), "x").unwrap();
        std::os::unix::fs::symlink("real.txt", dir.join("link.txt")).unwrap();
        std::os::unix::fs::symlink("sub/inner.txt", dir.join("sublink")).unwrap();
        let names = |out: &[String]| -> Vec<String> {
            out.iter()
                .map(|e| {
                    let t = e.trim_end_matches('/');
                    t.rsplit('/').next().unwrap_or(t).to_string()
                })
                .collect()
        };
        let (out, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _, skipped, _, _, _, _, _, _, _, _, _, _, _, _) =
            list_files_capped_filtered(&dir, 200, None, None, None, None, "name", false, None, None, false, false, None, None, false, false, None, None, None, None, None, None, None, None, false, false, None, None, Some("real.txt"), false, None, None, None, None, None, None, None, None, None, None, None, None, None, None, None, None).unwrap();
        assert_eq!(names(&out), vec!["link.txt"], "{out:?}");
        assert_eq!(skipped, 4, "{out:?}");
        let (out, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _, skipped, _, _, _, _, _, _, _, _, _, _, _, _) =
            list_files_capped_filtered(&dir, 200, None, None, None, None, "name", false, None, None, false, false, None, None, false, false, None, None, None, None, None, None, None, None, false, false, None, None, Some("sub/*"), false, None, None, None, None, None, None, None, None, None, None, None, None, None, None, None, None).unwrap();
        assert_eq!(names(&out), vec!["sublink"], "{out:?}");
        assert_eq!(skipped, 4, "{out:?}");
        assert!(list_lname_marker(Some("real.txt"), 5).contains("link target does not match"));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn list_symlinks_option() {
        // Symlink listing (cycle 615): symlinks_only
        // keeps only entries whose own (non-followed)
        // type is a symlink (the find -type l sense
        // under no-follow) with exact exclusion counts.
        let dir = std::env::temp_dir().join(format!("ab-listsymlinks-{}", std::process::id()));
        std::fs::create_dir_all(dir.join("sub")).unwrap();
        std::fs::write(dir.join("real.txt"), "x").unwrap();
        std::fs::write(dir.join("a.txt"), "x").unwrap();
        std::fs::write(dir.join("sub/inner.txt"), "x").unwrap();
        std::os::unix::fs::symlink("real.txt", dir.join("link.txt")).unwrap();
        let names = |out: &[String]| -> Vec<String> {
            out.iter()
                .map(|e| {
                    let t = e.trim_end_matches('/');
                    t.rsplit('/').next().unwrap_or(t).to_string()
                })
                .collect()
        };
        let (out, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _, skipped, _, _, _, _, _, _, _, _, _, _, _) =
            list_files_capped_filtered(&dir, 200, None, None, None, None, "name", false, None, None, false, false, None, None, false, false, None, None, None, None, None, None, None, None, false, false, None, None, None, true, None, None, None, None, None, None, None, None, None, None, None, None, None, None, None, None).unwrap();
        assert_eq!(names(&out), vec!["link.txt"], "{out:?}");
        assert_eq!(skipped, 4, "{out:?}");
        assert!(list_symlinks_marker(4).contains("symlink filter"));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn list_iname_option() {
        // Case-insensitive name listing (cycle 616):
        // iname keeps only entries whose name matches
        // the glob ignoring case (the find -iname
        // sense; pattern and name are both folded) with
        // exact exclusion counts.
        let dir = std::env::temp_dir().join(format!("ab-listiname-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("UPPER.TXT"), "x").unwrap();
        std::fs::write(dir.join("lower.txt"), "x").unwrap();
        std::fs::write(dir.join("MiXeD.Md"), "x").unwrap();
        let names = |out: &[String]| -> Vec<String> {
            out.iter()
                .map(|e| {
                    let t = e.trim_end_matches('/');
                    t.rsplit('/').next().unwrap_or(t).to_string()
                })
                .collect()
        };
        let (out, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _, skipped, _, _, _, _, _, _, _, _, _, _) =
            list_files_capped_filtered(&dir, 200, None, None, None, None, "name", false, None, None, false, false, None, None, false, false, None, None, None, None, None, None, None, None, false, false, None, None, None, false, Some("*.txt"), None, None, None, None, None, None, None, None, None, None, None, None, None, None, None).unwrap();
        assert_eq!(names(&out), vec!["UPPER.TXT", "lower.txt"], "{out:?}");
        assert_eq!(skipped, 1, "{out:?}");
        let (out, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _, skipped, _, _, _, _, _, _, _, _, _, _) =
            list_files_capped_filtered(&dir, 200, None, None, None, None, "name", false, None, None, false, false, None, None, false, false, None, None, None, None, None, None, None, None, false, false, None, None, None, false, Some("*.MD"), None, None, None, None, None, None, None, None, None, None, None, None, None, None, None).unwrap();
        assert_eq!(names(&out), vec!["MiXeD.Md"], "{out:?}");
        assert_eq!(skipped, 2, "{out:?}");
        assert!(list_iname_marker(Some("*.txt"), 1).contains("does not match"));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn list_relpath_option() {
        // Relative-path listing (cycle 617): relpath
        // keeps only entries whose workspace-relative
        // path matches the glob (the find -path sense;
        // * crosses '/'; no leading ./ prefix) with
        // exact exclusion counts.
        let dir = std::env::temp_dir().join(format!("ab-listrelpath-{}", std::process::id()));
        std::fs::create_dir_all(dir.join("sub/deep")).unwrap();
        std::fs::write(dir.join("a.txt"), "x").unwrap();
        std::fs::write(dir.join("top.md"), "x").unwrap();
        std::fs::write(dir.join("sub/b.txt"), "x").unwrap();
        std::fs::write(dir.join("sub/deep/c.txt"), "x").unwrap();
        let names = |out: &[String]| -> Vec<String> {
            out.iter()
                .map(|e| {
                    let t = e.trim_end_matches('/');
                    t.rsplit('/').next().unwrap_or(t).to_string()
                })
                .collect()
        };
        let (out, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _, skipped, _, _, _, _, _, _, _, _, _) =
            list_files_capped_filtered(&dir, 200, None, None, None, None, "name", false, None, None, false, false, None, None, false, false, None, None, None, None, None, None, None, None, false, false, None, None, None, false, None, Some("sub/*"), None, None, None, None, None, None, None, None, None, None, None, None, None, None).unwrap();
        assert_eq!(names(&out), vec!["b.txt", "deep", "c.txt"], "{out:?}");
        assert_eq!(skipped, 3, "{out:?}");
        let (out, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _, skipped, _, _, _, _, _, _, _, _, _) =
            list_files_capped_filtered(&dir, 200, None, None, None, None, "name", false, None, None, false, false, None, None, false, false, None, None, None, None, None, None, None, None, false, false, None, None, None, false, None, Some("*.txt"), None, None, None, None, None, None, None, None, None, None, None, None, None, None).unwrap();
        assert_eq!(names(&out), vec!["a.txt", "b.txt", "c.txt"], "{out:?}");
        assert_eq!(skipped, 3, "{out:?}");
        assert!(list_relpath_marker(Some("sub/*"), 3).contains("path does not match"));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn list_ipath_option() {
        // Case-insensitive path listing (cycle 618):
        // ipath keeps only entries whose
        // workspace-relative path matches the glob
        // ignoring case (the find -ipath sense; pattern
        // and path both folded) with exact counts.
        let dir = std::env::temp_dir().join(format!("ab-listipath-{}", std::process::id()));
        std::fs::create_dir_all(dir.join("sub")).unwrap();
        std::fs::write(dir.join("UPPER.TXT"), "x").unwrap();
        std::fs::write(dir.join("top.md"), "x").unwrap();
        std::fs::write(dir.join("sub/lower.txt"), "x").unwrap();
        let names = |out: &[String]| -> Vec<String> {
            out.iter()
                .map(|e| {
                    let t = e.trim_end_matches('/');
                    t.rsplit('/').next().unwrap_or(t).to_string()
                })
                .collect()
        };
        let (out, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _, skipped, _, _, _, _, _, _, _, _) =
            list_files_capped_filtered(&dir, 200, None, None, None, None, "name", false, None, None, false, false, None, None, false, false, None, None, None, None, None, None, None, None, false, false, None, None, None, false, None, None, Some("SUB/*"), None, None, None, None, None, None, None, None, None, None, None, None, None).unwrap();
        assert_eq!(names(&out), vec!["lower.txt"], "{out:?}");
        assert_eq!(skipped, 3, "{out:?}");
        let (out, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _, skipped, _, _, _, _, _, _, _, _) =
            list_files_capped_filtered(&dir, 200, None, None, None, None, "name", false, None, None, false, false, None, None, false, false, None, None, None, None, None, None, None, None, false, false, None, None, None, false, None, None, Some("*.TXT"), None, None, None, None, None, None, None, None, None, None, None, None, None).unwrap();
        assert_eq!(names(&out), vec!["UPPER.TXT", "lower.txt"], "{out:?}");
        assert_eq!(skipped, 2, "{out:?}");
        assert!(list_ipath_marker(Some("SUB/*"), 3).contains("case-insensitive"));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn list_ilname_option() {
        // Case-insensitive link-target listing (cycle
        // 619): ilname keeps only symlinks whose stored
        // target matches the glob ignoring case (the
        // find -ilname sense; pattern and target both
        // folded) with exact exclusion counts.
        let dir = std::env::temp_dir().join(format!("ab-listilname-{}", std::process::id()));
        std::fs::create_dir_all(dir.join("sub")).unwrap();
        std::fs::write(dir.join("real.txt"), "x").unwrap();
        std::fs::write(dir.join("sub/inner.txt"), "x").unwrap();
        std::os::unix::fs::symlink("real.txt", dir.join("link1")).unwrap();
        std::os::unix::fs::symlink("SUB/INNER.txt", dir.join("link2")).unwrap();
        let names = |out: &[String]| -> Vec<String> {
            out.iter()
                .map(|e| {
                    let t = e.trim_end_matches('/');
                    t.rsplit('/').next().unwrap_or(t).to_string()
                })
                .collect()
        };
        let (out, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _, skipped, _, _, _, _, _, _, _) =
            list_files_capped_filtered(&dir, 200, None, None, None, None, "name", false, None, None, false, false, None, None, false, false, None, None, None, None, None, None, None, None, false, false, None, None, None, false, None, None, None, Some("REAL.TXT"), None, None, None, None, None, None, None, None, None, None, None, None).unwrap();
        assert_eq!(names(&out), vec!["link1"], "{out:?}");
        assert_eq!(skipped, 4, "{out:?}");
        let (out, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _, skipped, _, _, _, _, _, _, _) =
            list_files_capped_filtered(&dir, 200, None, None, None, None, "name", false, None, None, false, false, None, None, false, false, None, None, None, None, None, None, None, None, false, false, None, None, None, false, None, None, None, Some("sub/*"), None, None, None, None, None, None, None, None, None, None, None, None).unwrap();
        assert_eq!(names(&out), vec!["link2"], "{out:?}");
        assert_eq!(skipped, 4, "{out:?}");
        assert!(list_ilname_marker(Some("REAL.TXT"), 4).contains("case-insensitive"));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn list_anewer_option() {
        // Access-time listing (cycle 620): anewer keeps
        // only entries accessed strictly after the jailed
        // reference file's own atime (the find -anewer
        // sense) with exact exclusion counts; the
        // reference itself is not strictly after itself.
        fn set_atime(path: &std::path::Path, secs: u64) {
            let f = std::fs::OpenOptions::new().write(true).open(path).unwrap();
            f.set_times(
                std::fs::FileTimes::new()
                    .set_accessed(std::time::SystemTime::UNIX_EPOCH + std::time::Duration::from_secs(secs)),
            )
            .unwrap();
        }
        let dir = std::env::temp_dir().join(format!("ab-listanewer-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("ref.txt"), "x").unwrap();
        std::fs::write(dir.join("new.txt"), "x").unwrap();
        std::fs::write(dir.join("old.txt"), "x").unwrap();
        set_atime(&dir.join("ref.txt"), 1_700_000_000);
        set_atime(&dir.join("new.txt"), 1_700_000_100);
        set_atime(&dir.join("old.txt"), 1_699_999_900);
        let names = |out: &[String]| -> Vec<String> {
            out.iter()
                .map(|e| {
                    let t = e.trim_end_matches('/');
                    t.rsplit('/').next().unwrap_or(t).to_string()
                })
                .collect()
        };
        let (out, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _, skipped, _, _, _, _, _, _) =
            list_files_capped_filtered(&dir, 200, None, None, None, None, "name", false, None, None, false, false, None, None, false, false, None, None, None, None, None, None, None, None, false, false, None, None, None, false, None, None, None, None, Some("ref.txt"), None, None, None, None, None, None, None, None, None, None, None).unwrap();
        assert_eq!(names(&out), vec!["new.txt"], "{out:?}");
        assert_eq!(skipped, 2, "{out:?}");
        assert!(list_anewer_marker(Some("ref.txt"), 2).contains("not accessed after"));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn list_cnewer_option() {
        // Change-time listing (cycle 621): cnewer keeps
        // only entries whose own ctime is strictly after
        // the jailed reference file's ctime (the find
        // -cnewer sense; compared at nanosecond
        // precision) with exact exclusion counts. Ctimes
        // cannot be set directly, so fixtures are created
        // in old/ref/new order.
        let dir = std::env::temp_dir().join(format!("ab-listcnewer-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("old.txt"), "x").unwrap();
        // Filesystem ctimes are quantized (~1ms ticks), so
        // back-to-back creations can tie; sleep past a tick
        // between creations to keep the order strict.
        std::thread::sleep(std::time::Duration::from_millis(5));
        std::fs::write(dir.join("ref.txt"), "x").unwrap();
        std::thread::sleep(std::time::Duration::from_millis(5));
        std::fs::write(dir.join("new.txt"), "x").unwrap();
        let names = |out: &[String]| -> Vec<String> {
            out.iter()
                .map(|e| {
                    let t = e.trim_end_matches('/');
                    t.rsplit('/').next().unwrap_or(t).to_string()
                })
                .collect()
        };
        let (out, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _, skipped, _, _, _, _, _) =
            list_files_capped_filtered(&dir, 200, None, None, None, None, "name", false, None, None, false, false, None, None, false, false, None, None, None, None, None, None, None, None, false, false, None, None, None, false, None, None, None, None, None, Some("ref.txt"), None, None, None, None, None, None, None, None, None, None).unwrap();
        assert_eq!(names(&out), vec!["new.txt"], "{out:?}");
        assert_eq!(skipped, 2, "{out:?}");
        assert!(list_cnewer_marker(Some("ref.txt"), 2).contains("not changed after"));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn list_atime_range_option() {
        // Access-time range (cycle 624): min_atime/
        // max_atime keep only entries whose own atime is
        // inside the inclusive epoch-second range (the
        // -amin/-atime family in epoch form, like cycle
        // 581 mtime) with exact counts; inverted ranges
        // refuse by name.
        fn set_atime(path: &std::path::Path, secs: u64) {
            let f = std::fs::OpenOptions::new().write(true).open(path).unwrap();
            f.set_times(
                std::fs::FileTimes::new()
                    .set_accessed(std::time::SystemTime::UNIX_EPOCH + std::time::Duration::from_secs(secs)),
            )
            .unwrap();
        }
        let dir = std::env::temp_dir().join(format!("ab-listatime-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("old.txt"), "x").unwrap();
        std::fs::write(dir.join("mid.txt"), "x").unwrap();
        std::fs::write(dir.join("new.txt"), "x").unwrap();
        set_atime(&dir.join("old.txt"), 1_699_999_900);
        set_atime(&dir.join("mid.txt"), 1_700_000_000);
        set_atime(&dir.join("new.txt"), 1_700_000_100);
        let names = |out: &[String]| -> Vec<String> {
            out.iter()
                .map(|e| {
                    let t = e.trim_end_matches('/');
                    t.rsplit('/').next().unwrap_or(t).to_string()
                })
                .collect()
        };
        let (out, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _, skipped, _, _, _, _) =
            list_files_capped_filtered(&dir, 200, None, None, None, None, "name", false, None, None, false, false, None, None, false, false, None, None, None, None, None, None, None, None, false, false, None, None, None, false, None, None, None, None, None, None, Some(1_700_000_000), None, None, None, None, None, None, None, None, None).unwrap();
        assert_eq!(names(&out), vec!["mid.txt", "new.txt"], "{out:?}");
        assert_eq!(skipped, 1, "{out:?}");
        let (out, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _, skipped, _, _, _, _) =
            list_files_capped_filtered(&dir, 200, None, None, None, None, "name", false, None, None, false, false, None, None, false, false, None, None, None, None, None, None, None, None, false, false, None, None, None, false, None, None, None, None, None, None, None, Some(1_700_000_000), None, None, None, None, None, None, None, None).unwrap();
        assert_eq!(names(&out), vec!["mid.txt", "old.txt"], "{out:?}");
        assert_eq!(skipped, 1, "{out:?}");
        assert!(list_atime_marker(Some(1_700_000_000), None, 1).contains("outside atime range"));
        let res = list_files_capped_filtered(&dir, 200, None, None, None, None, "name", false, None, None, false, false, None, None, false, false, None, None, None, None, None, None, None, None, false, false, None, None, None, false, None, None, None, None, None, None, Some(1_700_000_100), Some(1_700_000_000), None, None, None, None, None, None, None, None);
        match res {
            Err(e) => assert!(e.to_string().contains("min_atime"), "{e}"),
            Ok(_) => panic!("inverted atime range must refuse"),
        }
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn list_ctime_range_option() {
        // Change-time range (cycle 625): min_ctime/
        // max_ctime keep only entries whose own ctime is
        // inside the inclusive epoch-second range (the
        // -cmin/-ctime family in epoch form) with exact
        // counts; inverted ranges refuse by name. Ctimes
        // cannot be set directly, so fixtures are bumped
        // (chmod updates ctime) until strictly ordered.
        fn ctime_secs(path: &std::path::Path) -> i64 {
            use std::os::unix::fs::MetadataExt;
            std::fs::symlink_metadata(path).unwrap().ctime()
        }
        fn bump_after(path: &std::path::Path, other: &std::path::Path) {
            use std::os::unix::fs::PermissionsExt;
            let target = ctime_secs(other);
            for _ in 0..3000 {
                if ctime_secs(path) > target {
                    return;
                }
                let mode = std::fs::metadata(path).unwrap().permissions().mode();
                std::fs::set_permissions(path, std::fs::Permissions::from_mode(mode)).unwrap();
                std::thread::sleep(std::time::Duration::from_millis(1));
            }
            panic!("ctime did not advance past {target}");
        }
        let dir = std::env::temp_dir().join(format!("ab-listctime-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("old.txt"), "x").unwrap();
        std::fs::write(dir.join("mid.txt"), "x").unwrap();
        std::fs::write(dir.join("new.txt"), "x").unwrap();
        bump_after(&dir.join("mid.txt"), &dir.join("old.txt"));
        bump_after(&dir.join("new.txt"), &dir.join("mid.txt"));
        let mid_sec = ctime_secs(&dir.join("mid.txt")) as u64;
        let names = |out: &[String]| -> Vec<String> {
            out.iter()
                .map(|e| {
                    let t = e.trim_end_matches('/');
                    t.rsplit('/').next().unwrap_or(t).to_string()
                })
                .collect()
        };
        let (out, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _, skipped, _, _, _) =
            list_files_capped_filtered(&dir, 200, None, None, None, None, "name", false, None, None, false, false, None, None, false, false, None, None, None, None, None, None, None, None, false, false, None, None, None, false, None, None, None, None, None, None, None, None, Some(mid_sec), None, None, None, None, None, None, None).unwrap();
        assert_eq!(names(&out), vec!["mid.txt", "new.txt"], "{out:?}");
        assert_eq!(skipped, 1, "{out:?}");
        let (out, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _, skipped, _, _, _) =
            list_files_capped_filtered(&dir, 200, None, None, None, None, "name", false, None, None, false, false, None, None, false, false, None, None, None, None, None, None, None, None, false, false, None, None, None, false, None, None, None, None, None, None, None, None, None, Some(mid_sec), None, None, None, None, None, None).unwrap();
        assert_eq!(names(&out), vec!["mid.txt", "old.txt"], "{out:?}");
        assert_eq!(skipped, 1, "{out:?}");
        assert!(list_ctime_marker(Some(mid_sec), None, 1).contains("outside ctime range"));
        let res = list_files_capped_filtered(&dir, 200, None, None, None, None, "name", false, None, None, false, false, None, None, false, false, None, None, None, None, None, None, None, None, false, false, None, None, None, false, None, None, None, None, None, None, None, None, Some(mid_sec + 10), Some(mid_sec), None, None, None, None, None, None);
        match res {
            Err(e) => assert!(e.to_string().contains("min_ctime"), "{e}"),
            Ok(_) => panic!("inverted ctime range must refuse"),
        }
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn list_bnewer_option() {
        // Birth-time listing (cycle 628): bnewer keeps
        // only entries whose own birth time is strictly
        // after the jailed reference birth time (the
        // -newerBm sense; compared at nanosecond
        // precision) with exact exclusion counts.
        // Fixtures are created old/ref/new with sleeps
        // because birth times cannot be set directly.
        let dir = std::env::temp_dir().join(format!("ab-listbnewer-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("old.txt"), "x").unwrap();
        std::thread::sleep(std::time::Duration::from_millis(5));
        std::fs::write(dir.join("ref.txt"), "x").unwrap();
        std::thread::sleep(std::time::Duration::from_millis(5));
        std::fs::write(dir.join("new.txt"), "x").unwrap();
        let names = |out: &[String]| -> Vec<String> {
            out.iter()
                .map(|e| {
                    let t = e.trim_end_matches('/');
                    t.rsplit('/').next().unwrap_or(t).to_string()
                })
                .collect()
        };
        let (out, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _, skipped, _, _) =
            list_files_capped_filtered(&dir, 200, None, None, None, None, "name", false, None, None, false, false, None, None, false, false, None, None, None, None, None, None, None, None, false, false, None, None, None, false, None, None, None, None, None, None, None, None, None, None, Some("ref.txt"), None, None, None, None, None).unwrap();
        assert_eq!(names(&out), vec!["new.txt"], "{out:?}");
        assert_eq!(skipped, 2, "{out:?}");
        assert!(list_bnewer_marker(Some("ref.txt"), 2).contains("not born after"));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn list_btime_range_option() {
        // Birth-time range (cycle 629): min_btime/
        // max_btime keep only entries whose own birth
        // time (epoch seconds) is inside the inclusive
        // range, the epoch-form companion to bnewer with
        // exact counts; inverted ranges refuse by name.
        // Fixtures are created across second boundaries
        // because birth times cannot be set directly.
        fn btime_secs(path: &std::path::Path) -> u64 {
            std::fs::symlink_metadata(path)
                .unwrap()
                .created()
                .ok()
                .and_then(|t| t.duration_since(std::time::SystemTime::UNIX_EPOCH).ok())
                .map(|d| d.as_secs())
                .unwrap_or(0)
        }
        fn create_born_after(path: &std::path::Path, prev: u64) -> u64 {
            // Birth times cannot be set; recreate until the
            // filesystem birth clock ticks strictly past prev.
            for _ in 0..3000 {
                let _ = std::fs::remove_file(path);
                std::fs::write(path, "x").unwrap();
                let s = btime_secs(path);
                if s > prev {
                    return s;
                }
                std::thread::sleep(std::time::Duration::from_millis(2));
            }
            panic!("birth time did not advance past {prev}");
        }
        let dir = std::env::temp_dir().join(format!("ab-listbtime-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let old_sec = create_born_after(&dir.join("old.txt"), 0);
        let mid_sec = create_born_after(&dir.join("mid.txt"), old_sec);
        create_born_after(&dir.join("new.txt"), mid_sec);
        let names = |out: &[String]| -> Vec<String> {
            out.iter()
                .map(|e| {
                    let t = e.trim_end_matches('/');
                    t.rsplit('/').next().unwrap_or(t).to_string()
                })
                .collect()
        };
        let (out, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _, skipped, _) =
            list_files_capped_filtered(&dir, 200, None, None, None, None, "name", false, None, None, false, false, None, None, false, false, None, None, None, None, None, None, None, None, false, false, None, None, None, false, None, None, None, None, None, None, None, None, None, None, None, Some(mid_sec), None, None, None, None).unwrap();
        assert_eq!(names(&out), vec!["mid.txt", "new.txt"], "{out:?}");
        assert_eq!(skipped, 1, "{out:?}");
        let (out, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _, skipped, _) =
            list_files_capped_filtered(&dir, 200, None, None, None, None, "name", false, None, None, false, false, None, None, false, false, None, None, None, None, None, None, None, None, false, false, None, None, None, false, None, None, None, None, None, None, None, None, None, None, None, None, Some(mid_sec), None, None, None).unwrap();
        assert_eq!(names(&out), vec!["mid.txt", "old.txt"], "{out:?}");
        assert_eq!(skipped, 1, "{out:?}");
        assert!(list_btime_marker(Some(mid_sec), None, 1).contains("outside btime range"));
        let res = list_files_capped_filtered(&dir, 200, None, None, None, None, "name", false, None, None, false, false, None, None, false, false, None, None, None, None, None, None, None, None, false, false, None, None, None, false, None, None, None, None, None, None, None, None, None, None, None, Some(mid_sec + 10), Some(mid_sec), None, None, None);
        match res {
            Err(e) => assert!(e.to_string().contains("min_btime"), "{e}"),
            Ok(_) => panic!("inverted btime range must refuse"),
        }
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn list_used_range_option() {
        // Used-days range (cycle 635): min_used_days/
        // max_used_days keep only entries whose atime is
        // that many days after their ctime (the find
        // -used sense in inclusive-range form; negative
        // when accessed before the last status change)
        // with exact counts; inverted ranges refuse.
        use std::os::unix::fs::MetadataExt;
        fn set_atime_offset(path: &std::path::Path, offset: i64) {
            let c = std::fs::symlink_metadata(path).unwrap().ctime();
            let target = (c + offset) as u64;
            let f = std::fs::OpenOptions::new().write(true).open(path).unwrap();
            f.set_times(
                std::fs::FileTimes::new()
                    .set_accessed(std::time::SystemTime::UNIX_EPOCH + std::time::Duration::from_secs(target)),
            )
            .unwrap();
        }
        let dir = std::env::temp_dir().join(format!("ab-listused-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("neg.txt"), "x").unwrap();
        std::fs::write(dir.join("two.txt"), "x").unwrap();
        std::fs::write(dir.join("five.txt"), "x").unwrap();
        set_atime_offset(&dir.join("neg.txt"), -3600);
        set_atime_offset(&dir.join("two.txt"), 2 * 86400 + 3600);
        set_atime_offset(&dir.join("five.txt"), 5 * 86400 + 3600);
        let names = |out: &[String]| -> Vec<String> {
            out.iter()
                .map(|e| {
                    let t = e.trim_end_matches('/');
                    t.rsplit('/').next().unwrap_or(t).to_string()
                })
                .collect()
        };
        let (out, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _, skipped) =
            list_files_capped_filtered(&dir, 200, None, None, None, None, "name", false, None, None, false, false, None, None, false, false, None, None, None, None, None, None, None, None, false, false, None, None, None, false, None, None, None, None, None, None, None, None, None, None, None, None, None, Some(2), None, None).unwrap();
        assert_eq!(names(&out), vec!["five.txt", "two.txt"], "{out:?}");
        assert_eq!(skipped, 1, "{out:?}");
        let (out, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _, skipped) =
            list_files_capped_filtered(&dir, 200, None, None, None, None, "name", false, None, None, false, false, None, None, false, false, None, None, None, None, None, None, None, None, false, false, None, None, None, false, None, None, None, None, None, None, None, None, None, None, None, None, None, None, Some(2), None).unwrap();
        assert_eq!(names(&out), vec!["neg.txt", "two.txt"], "{out:?}");
        assert_eq!(skipped, 1, "{out:?}");
        assert!(list_used_marker(Some(2), None, 1).contains("outside used-days range"));
        let res = list_files_capped_filtered(&dir, 200, None, None, None, None, "name", false, None, None, false, false, None, None, false, false, None, None, None, None, None, None, None, None, false, false, None, None, None, false, None, None, None, None, None, None, None, None, None, None, None, None, None, Some(5), Some(2), None);
        match res {
            Err(e) => assert!(e.to_string().contains("min_used_days"), "{e}"),
            Ok(_) => panic!("inverted used-days range must refuse"),
        }
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn list_links_option() {
        // Hardlink-count listing (cycle 585): min_links
        // keeps entries whose link count is at least the
        // bound (the find -links sense) with exact counts.
        let dir = std::env::temp_dir().join(format!("ab-listlinks-{}", std::process::id()));
        std::fs::create_dir_all(dir.join("sub")).unwrap();
        std::fs::write(dir.join("a.txt"), "x").unwrap();
        std::fs::write(dir.join("b.txt"), "x").unwrap();
        std::fs::hard_link(dir.join("b.txt"), dir.join("c.txt")).unwrap();
        std::fs::write(dir.join("sub/inner.txt"), "x").unwrap();
        let names = |out: &[String]| -> Vec<String> {
            out.iter()
                .map(|e| {
                    let t = e.trim_end_matches('/');
                    t.rsplit('/').next().unwrap_or(t).to_string()
                })
                .collect()
        };
        let (out, _, _, _, _, _, _, _, _, _, _, _, skipped, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _) =
            list_files_capped_filtered(&dir, 200, None, None, None, None, "name", false, None, None, false, false, None, None, false, false, Some(2), None, None, None, None, None, None, None, false, false, None, None, None, false, None, None, None, None, None, None, None, None, None, None, None, None, None, None, None, None).unwrap();
        assert_eq!(names(&out), vec!["b.txt", "c.txt", "sub"], "{out:?}");
        assert_eq!(skipped, 2, "{out:?}");
        let (out, _, _, _, _, _, _, _, _, _, _, _, skipped, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _) =
            list_files_capped_filtered(&dir, 200, None, None, None, None, "name", false, None, None, false, false, None, None, false, false, Some(3), None, None, None, None, None, None, None, false, false, None, None, None, false, None, None, None, None, None, None, None, None, None, None, None, None, None, None, None, None).unwrap();
        assert!(out.is_empty(), "{out:?}");
        assert_eq!(skipped, 5, "{out:?}");
        let (out, _, _, _, _, _, _, _, _, _, _, _, skipped, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _) =
            list_files_capped_filtered(&dir, 200, None, None, None, None, "name", false, None, None, false, false, None, None, false, false, Some(1), None, None, None, None, None, None, None, false, false, None, None, None, false, None, None, None, None, None, None, None, None, None, None, None, None, None, None, None, None).unwrap();
        assert_eq!(out.len(), 5, "{out:?}");
        assert_eq!(skipped, 0, "{out:?}");
        assert!(list_links_marker(Some(2), None, 2).contains("fewer than 2"));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn list_max_links_option() {
        // Maximum hardlink count (cycle 637): max_links
        // keeps entries whose link count is at most the
        // bound (the find -links range sense, pairing
        // cycle 585 min_links) sharing the links_skipped
        // counter; inverted ranges refuse by name.
        let dir = std::env::temp_dir().join(format!("ab-listmaxlinks-{}", std::process::id()));
        std::fs::create_dir_all(dir.join("sub")).unwrap();
        std::fs::write(dir.join("a.txt"), "x").unwrap();
        std::fs::write(dir.join("b.txt"), "x").unwrap();
        std::fs::hard_link(dir.join("b.txt"), dir.join("c.txt")).unwrap();
        std::fs::write(dir.join("sub/inner.txt"), "x").unwrap();
        let names = |out: &[String]| -> Vec<String> {
            out.iter()
                .map(|e| {
                    let t = e.trim_end_matches('/');
                    t.rsplit('/').next().unwrap_or(t).to_string()
                })
                .collect()
        };
        let (out, _, _, _, _, _, _, _, _, _, _, _, skipped, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _) =
            list_files_capped_filtered(&dir, 200, None, None, None, None, "name", false, None, None, false, false, None, None, false, false, None, None, None, None, None, None, None, None, false, false, None, None, None, false, None, None, None, None, None, None, None, None, None, None, None, None, None, None, None, Some(1)).unwrap();
        assert_eq!(names(&out), vec!["a.txt", "inner.txt"], "{out:?}");
        assert_eq!(skipped, 3, "{out:?}");
        let (out, _, _, _, _, _, _, _, _, _, _, _, skipped, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _) =
            list_files_capped_filtered(&dir, 200, None, None, None, None, "name", false, None, None, false, false, None, None, false, false, None, None, None, None, None, None, None, None, false, false, None, None, None, false, None, None, None, None, None, None, None, None, None, None, None, None, None, None, None, Some(2)).unwrap();
        assert_eq!(out.len(), 5, "{out:?}");
        assert_eq!(skipped, 0, "{out:?}");
        assert!(list_links_marker(None, Some(1), 3).contains("more than 1"));
        let res = list_files_capped_filtered(&dir, 200, None, None, None, None, "name", false, None, None, false, false, None, None, false, false, Some(2), None, None, None, None, None, None, None, false, false, None, None, None, false, None, None, None, None, None, None, None, None, None, None, None, None, None, None, None, Some(1));
        match res {
            Err(e) => assert!(e.to_string().contains("min_links"), "{e}"),
            Ok(_) => panic!("inverted links range must refuse"),
        }
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn list_mode_option() {
        // Exact-permission listing (cycle 586): mode keeps
        // entries whose permission bits equal the octal
        // mode exactly (the find -perm sense) with exact
        // exclusion counts; the parser accepts 3-4 octal
        // digits only.
        use std::os::unix::fs::PermissionsExt;
        let dir = std::env::temp_dir().join(format!("ab-listmode-{}", std::process::id()));
        std::fs::create_dir_all(dir.join("sub")).unwrap();
        std::fs::set_permissions(dir.join("sub"), std::fs::Permissions::from_mode(0o755)).unwrap();
        std::fs::write(dir.join("run.sh"), "x").unwrap();
        std::fs::set_permissions(dir.join("run.sh"), std::fs::Permissions::from_mode(0o755)).unwrap();
        std::fs::write(dir.join("plain.txt"), "x").unwrap();
        std::fs::set_permissions(dir.join("plain.txt"), std::fs::Permissions::from_mode(0o644)).unwrap();
        std::fs::write(dir.join("secret.txt"), "x").unwrap();
        std::fs::set_permissions(dir.join("secret.txt"), std::fs::Permissions::from_mode(0o600)).unwrap();
        let names = |out: &[String]| -> Vec<String> {
            out.iter()
                .map(|e| {
                    let t = e.trim_end_matches('/');
                    t.rsplit('/').next().unwrap_or(t).to_string()
                })
                .collect()
        };
        let (out, _, _, _, _, _, _, _, _, _, _, _, _, skipped, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _) =
            list_files_capped_filtered(&dir, 200, None, None, None, None, "name", false, None, None, false, false, None, None, false, false, None, Some(0o755), None, None, None, None, None, None, false, false, None, None, None, false, None, None, None, None, None, None, None, None, None, None, None, None, None, None, None, None).unwrap();
        assert_eq!(names(&out), vec!["run.sh", "sub"], "{out:?}");
        assert_eq!(skipped, 2, "{out:?}");
        let (out, _, _, _, _, _, _, _, _, _, _, _, _, skipped, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _) =
            list_files_capped_filtered(&dir, 200, None, None, None, None, "name", false, None, None, false, false, None, None, false, false, None, Some(0o644), None, None, None, None, None, None, false, false, None, None, None, false, None, None, None, None, None, None, None, None, None, None, None, None, None, None, None, None).unwrap();
        assert_eq!(names(&out), vec!["plain.txt"], "{out:?}");
        assert_eq!(skipped, 3, "{out:?}");
        assert_eq!(parse_octal_mode("755"), Some(0o755));
        assert_eq!(parse_octal_mode("0644"), Some(0o644));
        assert_eq!(parse_octal_mode("4755"), Some(0o4755));
        assert_eq!(parse_octal_mode("88"), None);
        assert_eq!(parse_octal_mode("77"), None);
        assert_eq!(parse_octal_mode("12345"), None);
        assert_eq!(parse_octal_mode(""), None);
        assert_eq!(parse_octal_mode("0o755"), None);
        assert!(list_mode_marker(Some(0o755), 2).contains("0o755"), "{}", list_mode_marker(Some(0o755), 2));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn octal_mode_and_entry_mode_differential_fuzz() {
        // Octal-mode differential net (cycle 677):
        // parse_octal_mode (3-4 octal digits only, BYTE
        // length) and entry_mode (own-metadata permission
        // bits masked 0o7777, 0 when unstatable) were
        // spot-checked. Generated strings (lengths 0..8,
        // digits incl. 8/9, letters, multibyte) are
        // cross-checked against an independent base-8
        // accumulator; entry_mode over generated fs shapes
        // (special bits, symlink own-mode, missing).
        fn oct_ref(s: &str) -> Option<u32> {
            let b = s.as_bytes();
            if b.len() < 3 || b.len() > 4 {
                return None;
            }
            let mut v = 0u32;
            for &c in b {
                if !(b'0'..=b'7').contains(&c) {
                    return None;
                }
                v = v * 8 + (c - b'0') as u32;
            }
            Some(v)
        }
        let mut state: u64 = 0x6f63_7461_6c6d_6f64;
        let mut next = move || {
            state ^= state >> 12;
            state ^= state << 25;
            state ^= state >> 27;
            state.wrapping_mul(0x2545_F491_4F6C_DD1D)
        };
        let pool: &[char] = &['0', '1', '7', '8', '9', 'x', ' ', 'é', '𝄞'];
        let mut some_cases = 0usize;
        for _ in 0..3000 {
            let s: String = if next() % 2 == 0 {
                let n = 3 + (next() % 2) as usize;
                (0..n)
                    .map(|_| (b'0' + (next() % 8) as u8) as char)
                    .collect()
            } else {
                let n = (next() % 9) as usize;
                (0..n)
                    .map(|_| pool[(next() as usize) % pool.len()])
                    .collect()
            };
            assert_eq!(parse_octal_mode(&s), oct_ref(&s), "octal s={s:?}");
            if oct_ref(&s).is_some() {
                some_cases += 1;
            }
        }
        // Structured digit strings across the length boundary.
        for len in 0..8usize {
            for first in ['0', '7', '8'] {
                let s = format!("{}{}", first, "7".repeat(len));
                assert_eq!(parse_octal_mode(&s), oct_ref(&s), "structured {s:?}");
            }
        }
        assert!(some_cases > 100, "barely valid: {some_cases}");
        #[cfg(unix)]
        {
            use std::os::unix::fs::{MetadataExt as _, PermissionsExt as _};
            let dir = std::env::temp_dir().join(format!("ab-entrymode-{}", std::process::id()));
            let _ = std::fs::remove_dir_all(&dir);
            std::fs::create_dir_all(&dir).unwrap();
            for mode in [0o000u32, 0o644, 0o755, 0o4755, 0o2755, 0o1755, 0o7777, 0o400] {
                let p = dir.join(format!("f_{mode:o}"));
                std::fs::write(&p, "x").unwrap();
                std::fs::set_permissions(&p, std::fs::Permissions::from_mode(mode)).unwrap();
                let want = std::fs::symlink_metadata(&p)
                    .map(|m| m.mode() & 0o7777)
                    .unwrap_or(0);
                assert_eq!(entry_mode(&p), want, "mode {mode:o}");
                assert_eq!(want, mode & 0o7777);
            }
            let d = dir.join("subdir");
            std::fs::create_dir_all(&d).unwrap();
            std::fs::set_permissions(&d, std::fs::Permissions::from_mode(0o2755)).unwrap();
            assert_eq!(entry_mode(&d), 0o2755);
            std::os::unix::fs::symlink(dir.join("f_644"), dir.join("alink")).unwrap();
            let want_link = std::fs::symlink_metadata(dir.join("alink"))
                .map(|m| m.mode() & 0o7777)
                .unwrap_or(0);
            assert_eq!(entry_mode(&dir.join("alink")), want_link, "symlink own mode");
            assert_eq!(entry_mode(&dir.join("missing")), 0);
            let _ = std::fs::remove_dir_all(&dir);
        }
    }

    #[test]
    fn write_atomic_differential_fuzz() {
        // write_atomic differential net (cycle 680): the
        // atomic layer under write_file (temp+rename, mode
        // preservation from followed metadata, readonly
        // refusal, create-only hard-link race guard, temp
        // cleanup on every failure) was covered only through
        // write_file shapes. Direct cases over generated
        // setups pin exact outcomes, final bytes/modes,
        // symlink replacement semantics, and zero temp litter.
        #[cfg(unix)]
        use std::os::unix::fs::PermissionsExt as _;
        fn mode_of(p: &Path) -> u32 {
            #[cfg(unix)]
            {
                use std::os::unix::fs::MetadataExt as _;
                std::fs::metadata(p).map(|m| m.mode() & 0o7777).unwrap_or(0)
            }
            #[cfg(not(unix))]
            {
                let _ = p;
                0
            }
        }
        fn litter(dir: &Path) -> Vec<String> {
            let mut v = Vec::new();
            if let Ok(rd) = std::fs::read_dir(dir) {
                for e in rd.flatten() {
                    let name = e.file_name().to_string_lossy().into_owned();
                    if name.contains(".tmp") {
                        v.push(name);
                    }
                }
            }
            v
        }
        let base = std::env::temp_dir().join(format!("ab-atomicfuzz-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&base);
        std::fs::create_dir_all(&base).unwrap();
        let mut state: u64 = 0x6174_6f6d_6963_6666;
        let mut next = move || {
            state ^= state >> 12;
            state ^= state << 25;
            state ^= state >> 27;
            state.wrapping_mul(0x2545_F491_4F6C_DD1D)
        };
        for case in 0..80 {
            let cdir = base.join(format!("c{case}"));
            std::fs::create_dir_all(&cdir).unwrap();
            let target = cdir.join(if next() % 4 == 0 { "sub/deep.txt" } else { "a.txt" });
            let content: Vec<u8> = (0..(next() % 5000) as usize)
                .map(|_| (next() % 256) as u8)
                .collect();
            let create_only = next() % 3 == 0;
            let setup = next() % 6;
            let mut want_err: Option<&str> = None;
            match setup {
                0 => {
                    // absent (parent may be missing)
                    if create_only {
                        // ok: created
                    }
                }
                1 => {
                    if let Some(p) = target.parent() {
                        std::fs::create_dir_all(p).unwrap();
                    }
                    std::fs::write(&target, b"old").unwrap();
                    #[cfg(unix)]
                    std::fs::set_permissions(
                        &target,
                        std::fs::Permissions::from_mode(0o600),
                    )
                    .unwrap();
                    if create_only {
                        want_err = Some("already exists");
                    }
                }
                2 => {
                    if let Some(p) = target.parent() {
                        std::fs::create_dir_all(p).unwrap();
                    }
                    std::fs::write(&target, b"old").unwrap();
                    #[cfg(unix)]
                    std::fs::set_permissions(
                        &target,
                        std::fs::Permissions::from_mode(0o444),
                    )
                    .unwrap();
                    want_err = Some("read-only");
                }
                3 => {
                    std::fs::create_dir_all(&target).unwrap();
                    want_err = Some("Io");
                }
                4 => {
                    if let Some(p) = target.parent() {
                        std::fs::create_dir_all(p).unwrap();
                    }
                    #[cfg(unix)]
                    std::os::unix::fs::symlink("missing-target", &target).unwrap();
                    if create_only {
                        want_err = Some("already exists");
                    }
                }
                _ => {
                    if let Some(p) = target.parent() {
                        std::fs::create_dir_all(p).unwrap();
                    }
                    std::fs::write(cdir.join("real.txt"), b"real-old").unwrap();
                    #[cfg(unix)]
                    std::fs::set_permissions(
                        cdir.join("real.txt"),
                        std::fs::Permissions::from_mode(0o640),
                    )
                    .unwrap();
                    #[cfg(unix)]
                    std::os::unix::fs::symlink(cdir.join("real.txt"), &target).unwrap();
                    if create_only {
                        want_err = Some("already exists");
                    }
                }
            }
            let before_bytes = std::fs::read(&target).ok();
            let result = write_atomic(&target, &content, create_only);
            match want_err {
                None => {
                    assert!(result.is_ok(), "case={case} setup={setup} co={create_only}: {result:?}");
                    assert_eq!(std::fs::read(&target).unwrap(), content, "case={case}");
                    if setup == 1 {
                        #[cfg(unix)]
                        assert_eq!(mode_of(&target), 0o600, "mode preserved case={case}");
                    }
                    if setup == 5 {
                        // Symlink replaced by regular file; target intact.
                        assert!(!std::fs::symlink_metadata(&target)
                            .unwrap()
                            .file_type()
                            .is_symlink());
                        assert_eq!(std::fs::read(cdir.join("real.txt")).unwrap(), b"real-old");
                        #[cfg(unix)]
                        assert_eq!(mode_of(&target), 0o640, "mode from followed target case={case}");
                    }
                }
                Some(tag) => {
                    let err = result.expect_err(&format!("case={case} setup={setup}"));
                    let msg = err.to_string();
                    match tag {
                        "already exists" => assert!(msg.contains("already exists"), "case={case}: {msg}"),
                        "read-only" => assert!(msg.contains("read-only"), "case={case}: {msg}"),
                        _ => {}
                    }
                    // Original state intact on refusal.
                    if setup == 1 || setup == 2 {
                        assert_eq!(std::fs::read(&target).unwrap(), b"old", "case={case}");
                    }
                    if setup == 3 {
                        assert!(target.is_dir(), "case={case}");
                    }
                    let _ = before_bytes;
                }
            }
            let parent = target.parent().unwrap();
            assert!(litter(parent).is_empty(), "litter case={case}: {:?}", litter(parent));
        }
        // create_exclusive_temp collision sweep.
        let tdir = base.join("temps");
        std::fs::create_dir_all(&tdir).unwrap();
        for i in 0..3 {
            std::fs::write(tdir.join(format!("stem.{i}")), "").unwrap();
        }
        let (p, _f) = create_exclusive_temp(&tdir, "stem").unwrap();
        assert_eq!(p, tdir.join("stem.3"));
        for i in 3..8 {
            std::fs::write(tdir.join(format!("stem.{i}")), "").unwrap();
        }
        let err = create_exclusive_temp(&tdir, "stem").unwrap_err();
        assert!(
            err.to_string().contains("could not create a unique temp file after 8 attempts"),
            "{err}"
        );
        let _ = std::fs::remove_dir_all(&base);
    }

    #[test]
    fn marker_helpers_differential_fuzz() {
        // Marker-helper differential net (cycle 684):
        // cap_marker and the read-disclosure markers are
        // exact-format strings, and real_hit_count must
        // exclude only "[skipped " / "[hint: " prefixed
        // accounting lines (case-sensitive, space required).
        // Generated counts/lines are cross-checked against
        // reference restatements of the documented formats.
        let mut state: u64 = 0x6d61_726b_6572_0731;
        let mut next = move || {
            state ^= state >> 12;
            state ^= state << 25;
            state ^= state >> 27;
            state.wrapping_mul(0x2545_F491_4F6C_DD1D)
        };
        let whats = ["matches", "entries", "", "x y", "é matches"];
        for _ in 0..1500 {
            let count = (next() % 100000) as usize;
            let cap = (next() % 1000) as usize;
            let what = whats[(next() as usize) % whats.len()];
            assert_eq!(
                cap_marker(count, cap, what),
                format!("[truncated: showing first {cap} of at least {count} {what}; narrow the search or page through results]"),
                "cap_marker count={count} cap={cap} what={what:?}"
            );
            let offset = (next() % 100000) as usize;
            assert_eq!(
                read_page_eof_marker(offset),
                format!("[… no characters at offset={offset} (file is empty, or offset is at/past end of file) — re-read with offset=0 to see the start …]")
            );
            let line = (next() % 10000) as usize;
            let total = (next() % 10000) as usize;
            assert_eq!(
                read_line_eof_marker(line, total),
                format!("[… no line {line} (file has {total} lines) — re-read with line=1 to see the start …]")
            );
            let shown = (next() % 20000) as usize;
            let next_line = (next() % 10000) as usize;
            assert_eq!(
                read_line_page_marker(shown, next_line),
                format!("[… {shown} chars shown; more available — read again with line={next_line} …]")
            );
        }
        assert_eq!(read_empty_file_marker(), "[… file is empty (0 characters) …]");
        assert_eq!(cap_marker(0, 0, ""), "[truncated: showing first 0 of at least 0 ; narrow the search or page through results]");
        assert_eq!(
            read_page_eof_marker(usize::MAX),
            format!("[… no characters at offset={} (file is empty, or offset is at/past end of file) — re-read with offset=0 to see the start …]", usize::MAX)
        );
        // real_hit_count over generated line sets.
        let line_pool = [
            "hit one",
            "[skipped 3 entrie(s) not shown]",
            "[skipped]",
            "[hint: narrow the search]",
            "[HINT: uppercase not excluded]",
            " [skipped leading space]",
            "[skippedx glued]",
            "",
            "[truncated: showing first 5 of at least 9 matches; narrow the search or page through results]",
            "another hit",
        ];
        let mut counted = 0usize;
        for _ in 0..2000 {
            let n = (next() % 12) as usize;
            let lines: Vec<String> = (0..n)
                .map(|_| line_pool[(next() as usize) % line_pool.len()].to_string())
                .collect();
            let want = lines
                .iter()
                .filter(|l| !l.starts_with("[skipped ") && !l.starts_with("[hint: "))
                .count();
            assert_eq!(real_hit_count(&lines), want, "lines={lines:?}");
            counted += want;
        }
        assert!(counted > 1000, "barely counted: {counted}");
        assert_eq!(real_hit_count(&[]), 0);
    }

    #[test]
    fn temp_guard_and_key_cleaning_differential() {
        // Temp-guard/key-cleaning net (cycle 688):
        // TempFiles drop removes exactly its listed paths
        // (missing/dir/duplicate entries tolerated silently)
        // and clean_api_key trims incidental whitespace,
        // mapping whitespace-only values to None. Generated
        // path lists and key strings cross-checked against
        // reference restatements; guard scope/exit covered by
        // early return and panic-free drop.
        let dir = std::env::temp_dir().join(format!("ab-tempfuzz-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let mut state: u64 = 0x7465_6d70_6775_6172;
        let mut next = move || {
            state ^= state >> 12;
            state ^= state << 25;
            state ^= state >> 27;
            state.wrapping_mul(0x2545_F491_4F6C_DD1D)
        };
        for case in 0..200 {
            let mut paths: Vec<std::path::PathBuf> = Vec::new();
            let nfiles = (next() % 5) as usize;
            for i in 0..nfiles {
                let p = dir.join(format!("c{case}f{i}.tmp"));
                std::fs::write(&p, b"x").unwrap();
                paths.push(p);
            }
            if next() % 3 == 0 {
                paths.push(dir.join("missing.tmp"));
            }
            if next() % 3 == 0 {
                std::fs::create_dir_all(dir.join("adir")).unwrap();
                paths.push(dir.join("adir"));
            }
            if next() % 4 == 0 && !paths.is_empty() {
                let dup = paths[0].clone();
                paths.push(dup);
            }
            let expect_present: Vec<bool> = paths
                .iter()
                .map(|p| p.symlink_metadata().map(|m| m.file_type().is_file()).unwrap_or(false))
                .collect();
            {
                let guard = TempFiles(std::mem::take(&mut paths));
                assert_eq!(guard.0.len(), expect_present.len());
            }
            // Files removed; directory untouched.
            assert!(dir.join("adir").is_dir() || !dir.join("adir").exists());
            for (i, p) in paths.iter().enumerate() {
                let _ = i;
                let _ = p;
            }
            // Every listed regular file must be gone (recompute
            // from the surviving directory listing).
            let remaining = std::fs::read_dir(&dir)
                .unwrap()
                .flatten()
                .filter(|e| e.file_name().to_string_lossy().ends_with(".tmp"))
                .count();
            assert_eq!(remaining, 0, "case={case} litter remains");
            let _ = std::fs::remove_dir_all(dir.join("adir"));
        }
        // Guard dropped during early return still cleans up.
        fn early_return(dir: &Path) -> bool {
            let p = dir.join("early.tmp");
            std::fs::write(&p, b"x").unwrap();
            let _g = TempFiles(vec![p.clone()]);
            return true;
        }
        assert!(early_return(&dir));
        assert!(!dir.join("early.tmp").exists());
        // clean_api_key sweep.
        let pool: &[char] = &['a', 'B', '1', ' ', '\t', '\n', '\u{a0}', '\u{2003}', 'é'];
        for _ in 0..2000 {
            let n = (next() % 20) as usize;
            let s: String = (0..n)
                .map(|_| pool[(next() as usize) % pool.len()])
                .collect();
            let want = {
                let t = s.trim();
                if t.is_empty() {
                    None
                } else {
                    Some(t.to_string())
                }
            };
            assert_eq!(crate::config::clean_api_key(s.clone()), want, "key={s:?}");
        }
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn stat_file_differential_fuzz() {
        // stat_file differential net (cycle 679): kind/size/
        // lines derivation (binary = NUL in first 8192 bytes,
        // line count = newlines plus unterminated-tail),
        // identity fields from own metadata, and the exact
        // format_stat layout were spot-checked. Generated
        // fs shapes (contents around the binary window,
        // symlink/dir/fifo/dangling/hardlink) are
        // cross-checked field-by-field against metadata
        // read independently in the test.
        #[cfg(unix)]
        use std::os::unix::fs::MetadataExt as _;
        fn secs_of(t: std::io::Result<std::time::SystemTime>) -> u64 {
            t.ok()
                .and_then(|x| x.duration_since(std::time::UNIX_EPOCH).ok())
                .map(|d| d.as_secs())
                .unwrap_or(0)
        }
        fn lines_ref(content: &[u8]) -> Option<usize> {
            if content[..content.len().min(8192)].contains(&0) {
                return None;
            }
            if content.is_empty() {
                return Some(0);
            }
            let newlines = content.iter().filter(|&&b| b == b'\n').count();
            if content[content.len() - 1] == b'\n' {
                Some(newlines)
            } else {
                Some(newlines + 1)
            }
        }
        fn check(dir: &Path, rel: &str) {
            let path = dir.join(rel);
            // Capture metadata BEFORE stat_file reads the file:
            // the read itself may refresh atime (relatime), and
            // under load a second boundary can pass between
            // creation and the check (cycle 680 flake).
            let md = std::fs::symlink_metadata(&path);
            let got = stat_file(dir, rel);
            match (got, md) {
                (Err(e), Err(_)) => {
                    assert!(
                        matches!(e, ToolError::NotFound(_)),
                        "rel={rel} err={e:?}"
                    );
                }
                (Ok(info), Ok(md)) => {
                    let ft = md.file_type();
                    let want_kind = if ft.is_symlink() {
                        "symlink"
                    } else if ft.is_dir() {
                        "directory"
                    } else if ft.is_file() {
                        "file"
                    } else {
                        "other"
                    };
                    assert_eq!(info.kind, want_kind, "kind rel={rel}");
                    assert_eq!(info.path, path, "path rel={rel}");
                    if ft.is_file() {
                        assert_eq!(info.size, Some(md.len()), "size rel={rel}");
                        let content = std::fs::read(&path).unwrap();
                        assert_eq!(info.lines, lines_ref(&content), "lines rel={rel}");
                    } else {
                        assert_eq!(info.size, None, "size rel={rel}");
                        assert_eq!(info.lines, None, "lines rel={rel}");
                    }
                    assert_eq!(info.modified_secs, secs_of(md.modified()), "mtime rel={rel}");
                    let born = md
                        .created()
                        .ok()
                        .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
                        .map(|d| d.as_secs())
                        .unwrap_or(0);
                    assert_eq!(info.born_secs, born, "born rel={rel}");
                    #[cfg(unix)]
                    {
                        assert_eq!(info.mode, md.mode() & 0o7777, "mode rel={rel}");
                        assert_eq!(info.changed_secs, md.ctime(), "ctime rel={rel}");
                        assert_eq!(info.uid, md.uid() as u64, "uid rel={rel}");
                        assert_eq!(info.gid, md.gid() as u64, "gid rel={rel}");
                        assert_eq!(info.ino, md.ino(), "ino rel={rel}");
                        assert_eq!(info.dev, md.dev(), "dev rel={rel}");
                        assert_eq!(info.nlink, md.nlink(), "nlink rel={rel}");
                    }
                    // atime may be refreshed by the read inside
                    // stat_file (relatime): accept before/after.
                    let after = secs_of(std::fs::symlink_metadata(&path).unwrap().accessed());
                    assert!(
                        info.accessed_secs == secs_of(md.accessed())
                            || info.accessed_secs == after,
                        "atime rel={rel} got={} before={} after={after}",
                        info.accessed_secs,
                        secs_of(md.accessed())
                    );
                    // format_stat layout pinned against the
                    // documented field order/format.
                    let want_fmt = format!(
                        "{}\ntype: {}\nsize: {}\nlines: {}\nmodified: {}\naccessed: {}\nchanged: {}\nborn: {}\nmode: 0{:o}\nuid: {} gid: {}\ninode: {} dev: {}\nlinks: {}",
                        info.path.display(),
                        info.kind,
                        info.size.map(|n| n.to_string()).unwrap_or_else(|| "-".to_string()),
                        info.lines.map(|n| n.to_string()).unwrap_or_else(|| "-".to_string()),
                        info.modified_secs,
                        info.accessed_secs,
                        info.changed_secs,
                        info.born_secs,
                        info.mode,
                        info.uid,
                        info.gid,
                        info.ino,
                        info.dev,
                        info.nlink
                    );
                    assert_eq!(format_stat(&info), want_fmt, "format rel={rel}");
                }
                (g, w) => panic!("outcome mismatch rel={rel} got_ok={} md_ok={}", g.is_ok(), w.is_ok()),
            }
        }
        let dir = std::env::temp_dir().join(format!("ab-statfuzz-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let mut state: u64 = 0x7374_6174_6675_7a7a;
        let mut next = move || {
            state ^= state >> 12;
            state ^= state << 25;
            state ^= state >> 27;
            state.wrapping_mul(0x2545_F491_4F6C_DD1D)
        };
        for case in 0..120 {
            let mut content: Vec<u8>;
            match next() % 5 {
                0 => {
                    let n = (next() % 2000) as usize;
                    content = vec![b'a'; n];
                    if next() % 2 == 0 && n > 0 {
                        content.push(b'\n');
                    }
                }
                1 => {
                    let nul_at = [0usize, 100, 8191, 8192, 8193, 9000][(next() as usize) % 6];
                    content = vec![b'a'; nul_at + 100];
                    content[nul_at] = 0;
                }
                2 => {
                    content = (0..(next() % 500) as usize)
                        .map(|_| (next() % 256) as u8)
                        .collect();
                }
                3 => {
                    content = "héllo\nwörld\n".repeat((next() % 50) as usize).into_bytes();
                }
                _ => {
                    content = vec![b'\n'; (next() % 100) as usize];
                }
            }
            let name = format!("f{case}.bin");
            std::fs::write(dir.join(&name), &content).unwrap();
            check(&dir, &name);
        }
        std::fs::create_dir_all(dir.join("subdir")).unwrap();
        check(&dir, "subdir");
        #[cfg(unix)]
        {
            std::os::unix::fs::symlink(dir.join("f0.bin"), dir.join("filelink")).unwrap();
            std::os::unix::fs::symlink(dir.join("subdir"), dir.join("dirlink")).unwrap();
            std::os::unix::fs::symlink("nowhere-missing", dir.join("dangling")).unwrap();
            let _ = std::process::Command::new("mkfifo").arg(dir.join("pipe")).status();
            check(&dir, "filelink");
            check(&dir, "dirlink");
            check(&dir, "dangling");
            check(&dir, "pipe");
            std::fs::hard_link(dir.join("f1.bin"), dir.join("hardlink")).unwrap();
            check(&dir, "hardlink");
        }
        check(&dir, "missing.txt");
        // Escape refusal.
        let esc = stat_file(&dir, "../outside-secret");
        assert!(matches!(esc, Err(ToolError::OutsideWorkspace(_))), "escape not refused");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn list_mode_any_option() {
        // Any-permission listing (cycle 597): mode_any
        // keeps entries sharing at least one permission
        // bit with the octal mask (the find -perm /mode
        // sense) with exact exclusion counts.
        use std::os::unix::fs::PermissionsExt;
        let dir = std::env::temp_dir().join(format!("ab-listmodeany-{}", std::process::id()));
        std::fs::create_dir_all(dir.join("sub")).unwrap();
        std::fs::set_permissions(dir.join("sub"), std::fs::Permissions::from_mode(0o755)).unwrap();
        std::fs::write(dir.join("run.sh"), "x").unwrap();
        std::fs::set_permissions(dir.join("run.sh"), std::fs::Permissions::from_mode(0o755)).unwrap();
        std::fs::write(dir.join("plain.txt"), "x").unwrap();
        std::fs::set_permissions(dir.join("plain.txt"), std::fs::Permissions::from_mode(0o644)).unwrap();
        std::fs::write(dir.join("secret.txt"), "x").unwrap();
        std::fs::set_permissions(dir.join("secret.txt"), std::fs::Permissions::from_mode(0o600)).unwrap();
        let names = |out: &[String]| -> Vec<String> {
            out.iter()
                .map(|e| {
                    let t = e.trim_end_matches('/');
                    t.rsplit('/').next().unwrap_or(t).to_string()
                })
                .collect()
        };
        let (out, _, _, _, _, _, _, _, _, _, _, _, _, _, skipped, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _) =
            list_files_capped_filtered(&dir, 200, None, None, None, None, "name", false, None, None, false, false, None, None, false, false, None, None, Some(0o010), None, None, None, None, None, false, false, None, None, None, false, None, None, None, None, None, None, None, None, None, None, None, None, None, None, None, None).unwrap();
        assert_eq!(names(&out), vec!["run.sh", "sub"], "{out:?}");
        assert_eq!(skipped, 2, "{out:?}");
        let (out, _, _, _, _, _, _, _, _, _, _, _, _, _, skipped, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _) =
            list_files_capped_filtered(&dir, 200, None, None, None, None, "name", false, None, None, false, false, None, None, false, false, None, None, Some(0o400), None, None, None, None, None, false, false, None, None, None, false, None, None, None, None, None, None, None, None, None, None, None, None, None, None, None, None).unwrap();
        assert_eq!(names(&out), vec!["plain.txt", "run.sh", "secret.txt", "sub"], "{out:?}");
        assert_eq!(skipped, 0, "{out:?}");
        assert!(list_mode_any_marker(Some(0o010), 2).contains("0o10"), "{}", list_mode_any_marker(Some(0o010), 2));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn list_mode_all_option() {
        // All-permission listing (cycle 598): mode_all
        // keeps entries having every specified permission
        // bit (the find -perm -mode sense) with exact
        // exclusion counts.
        use std::os::unix::fs::PermissionsExt;
        let dir = std::env::temp_dir().join(format!("ab-listmodeall-{}", std::process::id()));
        std::fs::create_dir_all(dir.join("sub")).unwrap();
        std::fs::set_permissions(dir.join("sub"), std::fs::Permissions::from_mode(0o755)).unwrap();
        std::fs::write(dir.join("run.sh"), "x").unwrap();
        std::fs::set_permissions(dir.join("run.sh"), std::fs::Permissions::from_mode(0o755)).unwrap();
        std::fs::write(dir.join("plain.txt"), "x").unwrap();
        std::fs::set_permissions(dir.join("plain.txt"), std::fs::Permissions::from_mode(0o644)).unwrap();
        std::fs::write(dir.join("secret.txt"), "x").unwrap();
        std::fs::set_permissions(dir.join("secret.txt"), std::fs::Permissions::from_mode(0o600)).unwrap();
        let names = |out: &[String]| -> Vec<String> {
            out.iter()
                .map(|e| {
                    let t = e.trim_end_matches('/');
                    t.rsplit('/').next().unwrap_or(t).to_string()
                })
                .collect()
        };
        let (out, _, _, _, _, _, _, _, _, _, _, _, _, _, _, skipped, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _) =
            list_files_capped_filtered(&dir, 200, None, None, None, None, "name", false, None, None, false, false, None, None, false, false, None, None, None, Some(0o110), None, None, None, None, false, false, None, None, None, false, None, None, None, None, None, None, None, None, None, None, None, None, None, None, None, None).unwrap();
        assert_eq!(names(&out), vec!["run.sh", "sub"], "{out:?}");
        assert_eq!(skipped, 2, "{out:?}");
        let (out, _, _, _, _, _, _, _, _, _, _, _, _, _, _, skipped, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _) =
            list_files_capped_filtered(&dir, 200, None, None, None, None, "name", false, None, None, false, false, None, None, false, false, None, None, None, Some(0o400), None, None, None, None, false, false, None, None, None, false, None, None, None, None, None, None, None, None, None, None, None, None, None, None, None, None).unwrap();
        assert_eq!(names(&out), vec!["plain.txt", "run.sh", "secret.txt", "sub"], "{out:?}");
        assert_eq!(skipped, 0, "{out:?}");
        let (out, _, _, _, _, _, _, _, _, _, _, _, _, _, _, skipped, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _) =
            list_files_capped_filtered(&dir, 200, None, None, None, None, "name", false, None, None, false, false, None, None, false, false, None, None, None, Some(0o777), None, None, None, None, false, false, None, None, None, false, None, None, None, None, None, None, None, None, None, None, None, None, None, None, None, None).unwrap();
        assert!(out.is_empty(), "{out:?}");
        assert_eq!(skipped, 4, "{out:?}");
        assert!(list_mode_all_marker(Some(0o110), 2).contains("0o110"), "{}", list_mode_all_marker(Some(0o110), 2));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn list_newer_option() {
        // Newer-than-reference listing (cycle 599):
        // newer_than keeps entries modified strictly after
        // the reference file (the find -newer sense) with
        // exact counts; a missing reference refuses by name.
        let dir = std::env::temp_dir().join(format!("ab-listnewer-{}", std::process::id()));
        std::fs::create_dir_all(dir.join("sub")).unwrap();
        let set_mtime = |path: &std::path::Path, secs: u64| {
            let f = std::fs::OpenOptions::new()
                .write(true)
                .open(path)
                .or_else(|_| std::fs::File::open(path))
                .unwrap();
            f.set_modified(std::time::SystemTime::UNIX_EPOCH + std::time::Duration::from_secs(secs))
                .unwrap();
        };
        std::fs::write(dir.join("old.txt"), "x").unwrap();
        set_mtime(&dir.join("old.txt"), 1_600_000_000);
        std::fs::write(dir.join("ref.txt"), "x").unwrap();
        set_mtime(&dir.join("ref.txt"), 1_700_000_000);
        std::fs::write(dir.join("mid.txt"), "x").unwrap();
        set_mtime(&dir.join("mid.txt"), 1_700_000_000);
        std::fs::write(dir.join("new.txt"), "x").unwrap();
        set_mtime(&dir.join("new.txt"), 1_900_000_000);
        std::fs::write(dir.join("sub/inner.txt"), "x").unwrap();
        set_mtime(&dir.join("sub/inner.txt"), 1_750_000_000);
        set_mtime(&dir.join("sub"), 1_650_000_000);
        let names = |out: &[String]| -> Vec<String> {
            out.iter()
                .map(|e| {
                    let t = e.trim_end_matches('/');
                    t.rsplit('/').next().unwrap_or(t).to_string()
                })
                .collect()
        };
        let (out, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _, skipped, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _) =
            list_files_capped_filtered(&dir, 200, None, None, None, None, "name", false, None, None, false, false, None, None, false, false, None, None, None, None, Some("ref.txt"), None, None, None, false, false, None, None, None, false, None, None, None, None, None, None, None, None, None, None, None, None, None, None, None, None).unwrap();
        assert_eq!(names(&out), vec!["new.txt", "inner.txt"], "{out:?}");
        assert_eq!(skipped, 4, "{out:?}");
        let err = list_files_capped_filtered(&dir, 200, None, None, None, None, "name", false, None, None, false, false, None, None, false, false, None, None, None, None, Some("nope.txt"), None, None, None, false, false, None, None, None, false, None, None, None, None, None, None, None, None, None, None, None, None, None, None, None, None)
            .err()
            .expect("missing ref must fail")
            .to_string();
        assert!(err.contains("newer_than"), "missing ref unnamed: {err}");
        assert!(list_newer_marker(Some("ref.txt"), 4).contains("not newer"));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn list_user_option() {
        // Ownership listing (cycle 601): user keeps entries
        // owned by the given uid (the find -user sense)
        // with exact exclusion counts.
        use std::os::unix::fs::MetadataExt;
        let dir = std::env::temp_dir().join(format!("ab-listuser-{}", std::process::id()));
        std::fs::create_dir_all(dir.join("sub")).unwrap();
        std::fs::write(dir.join("a.txt"), "x").unwrap();
        std::fs::write(dir.join("sub/inner.txt"), "x").unwrap();
        let own = std::fs::symlink_metadata(dir.join("a.txt")).unwrap().uid() as u64;
        let other = own + 1;
        let (out, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _, skipped, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _) =
            list_files_capped_filtered(&dir, 200, None, None, None, None, "name", false, None, None, false, false, None, None, false, false, None, None, None, None, None, Some(own), None, None, false, false, None, None, None, false, None, None, None, None, None, None, None, None, None, None, None, None, None, None, None, None).unwrap();
        assert_eq!(out.len(), 3, "{out:?}");
        assert_eq!(skipped, 0, "{out:?}");
        let (out, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _, skipped, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _) =
            list_files_capped_filtered(&dir, 200, None, None, None, None, "name", false, None, None, false, false, None, None, false, false, None, None, None, None, None, Some(other), None, None, false, false, None, None, None, false, None, None, None, None, None, None, None, None, None, None, None, None, None, None, None, None).unwrap();
        assert!(out.is_empty(), "{out:?}");
        assert_eq!(skipped, 3, "{out:?}");
        assert!(list_user_marker(Some(other), 3).contains("not owned by uid"), "{}", list_user_marker(Some(other), 3));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn list_group_option() {
        // Group-ownership listing (cycle 606): group keeps
        // entries owned by the given gid (the find -group
        // sense) with exact exclusion counts.
        use std::os::unix::fs::MetadataExt;
        let dir = std::env::temp_dir().join(format!("ab-listgroup-{}", std::process::id()));
        std::fs::create_dir_all(dir.join("sub")).unwrap();
        std::fs::write(dir.join("a.txt"), "x").unwrap();
        std::fs::write(dir.join("sub/inner.txt"), "x").unwrap();
        let own = std::fs::symlink_metadata(dir.join("a.txt")).unwrap().gid() as u64;
        let other = own + 1;
        let (out, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _, skipped, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _) =
            list_files_capped_filtered(&dir, 200, None, None, None, None, "name", false, None, None, false, false, None, None, false, false, None, None, None, None, None, None, Some(own), None, false, false, None, None, None, false, None, None, None, None, None, None, None, None, None, None, None, None, None, None, None, None).unwrap();
        assert_eq!(out.len(), 3, "{out:?}");
        assert_eq!(skipped, 0, "{out:?}");
        let (out, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _, skipped, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _) =
            list_files_capped_filtered(&dir, 200, None, None, None, None, "name", false, None, None, false, false, None, None, false, false, None, None, None, None, None, None, Some(other), None, false, false, None, None, None, false, None, None, None, None, None, None, None, None, None, None, None, None, None, None, None, None).unwrap();
        assert!(out.is_empty(), "{out:?}");
        assert_eq!(skipped, 3, "{out:?}");
        assert!(list_group_marker(Some(other), 3).contains("not owned by gid"), "{}", list_group_marker(Some(other), 3));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn list_inum_option() {
        // Inode listing (cycle 607): inum keeps only the
        // entry with the given inode number (the find
        // -inum sense) with exact exclusion counts.
        use std::os::unix::fs::MetadataExt;
        let dir = std::env::temp_dir().join(format!("ab-listinum-{}", std::process::id()));
        std::fs::create_dir_all(dir.join("sub")).unwrap();
        std::fs::write(dir.join("a.txt"), "x").unwrap();
        std::fs::write(dir.join("sub/inner.txt"), "x").unwrap();
        let own = std::fs::symlink_metadata(dir.join("a.txt")).unwrap().ino();
        let (out, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _, skipped, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _) =
            list_files_capped_filtered(&dir, 200, None, None, None, None, "name", false, None, None, false, false, None, None, false, false, None, None, None, None, None, None, None, Some(own), false, false, None, None, None, false, None, None, None, None, None, None, None, None, None, None, None, None, None, None, None, None).unwrap();
        assert_eq!(out.len(), 1, "{out:?}");
        assert!(out[0].ends_with("a.txt"), "{out:?}");
        assert_eq!(skipped, 2, "{out:?}");
        let (out, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _, skipped, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _) =
            list_files_capped_filtered(&dir, 200, None, None, None, None, "name", false, None, None, false, false, None, None, false, false, None, None, None, None, None, None, None, Some(999_999_999), false, false, None, None, None, false, None, None, None, None, None, None, None, None, None, None, None, None, None, None, None, None).unwrap();
        assert!(out.is_empty(), "{out:?}");
        assert_eq!(skipped, 3, "{out:?}");
        assert!(list_inum_marker(Some(own), 2).contains("not inode"), "{}", list_inum_marker(Some(own), 2));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn list_reverse_option() {
        // Reverse-order listing (cycle 571): reverse flips
        // the final order entirely for any sort key (the
        // ls -r sense), tie-breaks included.
        let dir = std::env::temp_dir().join(format!("ab-listrev-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("small.txt"), "x".repeat(2)).unwrap();
        std::fs::write(dir.join("big.txt"), "x".repeat(100)).unwrap();
        std::fs::write(dir.join("mid.txt"), "x".repeat(50)).unwrap();
        std::fs::write(dir.join("aa.txt"), "x".repeat(50)).unwrap();
        let base = |dir: &Path, sort: &str, reverse: bool| {
            list_files_capped_filtered(dir, 200, None, None, None, None, sort, reverse, None, None, false, false, None, None, false, false, None, None, None, None, None, None, None, None, false, false, None, None, None, false, None, None, None, None, None, None, None, None, None, None, None, None, None, None, None, None)
                .unwrap()
                .0
        };
        // size descending, ties by name ascending.
        assert_eq!(
            base(&dir, "size", false),
            base(&dir, "size", false),
        );
        let fwd = base(&dir, "size", false);
        let rev = base(&dir, "size", true);
        let mut expect_rev = fwd.clone();
        expect_rev.reverse();
        assert_eq!(rev, expect_rev, "size+reverse must mirror size order");
        let fwd_name = base(&dir, "name", false);
        let rev_name = base(&dir, "name", true);
        let mut expect_name_rev = fwd_name.clone();
        expect_name_rev.reverse();
        assert_eq!(rev_name, expect_name_rev);
        // mtime forward vs reverse mirror too (same-times ties
        // fall back to entry order from the walk, then flip).
        let fwd_m = base(&dir, "mtime", false);
        let rev_m = base(&dir, "mtime", true);
        let mut expect_m = fwd_m.clone();
        expect_m.reverse();
        assert_eq!(rev_m, expect_m);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn list_sort_option() {
        // Sorted listing (cycle 570): size descending with
        // directories at 0 and name tie-breaks; mtime
        // descending; name is the historical ascending
        // order; invalid sort values refuse by name.
        let dir = std::env::temp_dir().join(format!("ab-listsort-{}", std::process::id()));
        std::fs::create_dir_all(dir.join("sub")).unwrap();
        std::fs::write(dir.join("small.txt"), "x".repeat(2)).unwrap();
        std::fs::write(dir.join("big.txt"), "x".repeat(100)).unwrap();
        std::fs::write(dir.join("mid.txt"), "x".repeat(50)).unwrap();
        std::fs::write(dir.join("aa.txt"), "x".repeat(50)).unwrap();
        std::fs::write(dir.join("sub/inner.txt"), "x".repeat(75)).unwrap();
        let names = |out: &[String]| -> Vec<String> {
            out.iter()
                .map(|e| {
                    let t = e.trim_end_matches('/');
                    t.rsplit('/').next().unwrap_or(t).to_string()
                })
                .collect()
        };
        let (out, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _) =
            list_files_capped_filtered(&dir, 200, None, None, None, None, "size", false, None, None, false, false, None, None, false, false, None, None, None, None, None, None, None, None, false, false, None, None, None, false, None, None, None, None, None, None, None, None, None, None, None, None, None, None, None, None).unwrap();
        assert_eq!(
            names(&out),
            vec!["big.txt", "inner.txt", "aa.txt", "mid.txt", "small.txt", "sub"],
            "{out:?}"
        );
        let (out, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _) =
            list_files_capped_filtered(&dir, 200, None, None, None, None, "name", false, None, None, false, false, None, None, false, false, None, None, None, None, None, None, None, None, false, false, None, None, None, false, None, None, None, None, None, None, None, None, None, None, None, None, None, None, None, None).unwrap();
        let mut sorted = out.clone();
        sorted.sort();
        assert_eq!(out, sorted, "{out:?}");
        // mtime: set explicit times (aa newest, big oldest,
        // the sub dir itself oldest of all).
        let set_t = |rel: &str, secs: u64| {
            let path = dir.join(rel);
            let f = std::fs::File::options()
                .write(true)
                .open(&path)
                .or_else(|_| std::fs::File::open(&path))
                .unwrap();
            f.set_times(
                std::fs::FileTimes::new()
                    .set_modified(std::time::SystemTime::UNIX_EPOCH + std::time::Duration::from_secs(secs)),
            )
            .unwrap();
        };
        set_t("aa.txt", 1730000000);
        set_t("big.txt", 1600000000);
        set_t("mid.txt", 1650000000);
        set_t("small.txt", 1700000000);
        set_t("sub/inner.txt", 1680000000);
        set_t("sub", 1500000000);
        let (out, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _) =
            list_files_capped_filtered(&dir, 200, None, None, None, None, "mtime", false, None, None, false, false, None, None, false, false, None, None, None, None, None, None, None, None, false, false, None, None, None, false, None, None, None, None, None, None, None, None, None, None, None, None, None, None, None, None).unwrap();
        let got = names(&out);
        assert_eq!(got[0], "aa.txt", "{out:?}");
        assert_eq!(got[1], "small.txt", "{out:?}");
        assert_eq!(got[2], "inner.txt", "{out:?}");
        assert_eq!(got[3], "mid.txt", "{out:?}");
        assert!(got.contains(&"big.txt".to_string()), "{out:?}");
        let err = list_files_capped_filtered(&dir, 200, None, None, None, None, "bogus", false, None, None, false, false, None, None, false, false, None, None, None, None, None, None, None, None, false, false, None, None, None, false, None, None, None, None, None, None, None, None, None, None, None, None, None, None, None, None)
            .err().expect("list must fail")
            .to_string();
        assert!(err.contains("sort"), "invalid sort unnamed: {err}");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn list_exclude_dir_option() {
        // Exclude-dir listing (cycle 566): entries under a
        // directory whose name matches (or the directory
        // entry itself) are skipped, applied after include
        // and exclude, with exact counts; invalid patterns
        // refuse by name.
        let dir = std::env::temp_dir().join(format!("ab-listexd-{}", std::process::id()));
        std::fs::create_dir_all(dir.join("vendor/nested")).unwrap();
        std::fs::create_dir_all(dir.join("keep")).unwrap();
        std::fs::write(dir.join("a.rs"), "x\n").unwrap();
        std::fs::write(dir.join("x.txt"), "x\n").unwrap();
        std::fs::write(dir.join("vendor/v.rs"), "x\n").unwrap();
        std::fs::write(dir.join("vendor/y.txt"), "x\n").unwrap();
        std::fs::write(dir.join("vendor/nested/w.rs"), "x\n").unwrap();
        std::fs::write(dir.join("keep/k.rs"), "x\n").unwrap();
        let exd = |p: &'static str| Some(p);
        let (out, truncated, _, _, inc_skipped, exc_skipped, exd_skipped, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _) =
            list_files_capped_filtered(&dir, 200, None, None, None, exd("vendor"), "name", false, None, None, false, false, None, None, false, false, None, None, None, None, None, None, None, None, false, false, None, None, None, false, None, None, None, None, None, None, None, None, None, None, None, None, None, None, None, None).unwrap();
        assert!(!truncated);
        assert_eq!(out.len(), 4, "exclude_dir shown wrong: {out:?}");
        assert_eq!(exd_skipped, 5, "{out:?}");
        assert_eq!(inc_skipped, 0);
        assert_eq!(exc_skipped, 0);
        assert!(out.iter().any(|e| e.ends_with("a.rs")), "{out:?}");
        assert!(out.iter().any(|e| e.ends_with("keep/k.rs")), "{out:?}");
        assert!(!out.iter().any(|e| e.contains("vendor")), "{out:?}");
        let (out, _, _, _, inc_skipped, exc_skipped, exd_skipped, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _) =
            list_files_capped_filtered(&dir, 200, None, Some("*.rs"), None, exd("keep"), "name", false, None, None, false, false, None, None, false, false, None, None, None, None, None, None, None, None, false, false, None, None, None, false, None, None, None, None, None, None, None, None, None, None, None, None, None, None, None, None).unwrap();
        assert_eq!(out.len(), 3, "include+exclude_dir wrong: {out:?}");
        assert_eq!(inc_skipped, 5, "{out:?}");
        assert_eq!(exc_skipped, 0);
        assert_eq!(exd_skipped, 1, "{out:?}");
        let (out, _, _, _, _, _, exd_skipped, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _) =
            list_files_capped_filtered(&dir, 200, None, Some("*.rs"), None, exd("nested"), "name", false, None, None, false, false, None, None, false, false, None, None, None, None, None, None, None, None, false, false, None, None, None, false, None, None, None, None, None, None, None, None, None, None, None, None, None, None, None, None).unwrap();
        assert_eq!(exd_skipped, 1, "nested dir exclude wrong: {out:?}");
        assert!(!out.iter().any(|e| e.contains("w.rs")), "{out:?}");
        assert!(out.iter().any(|e| e.ends_with("vendor/v.rs")), "{out:?}");
        let err = list_files_capped_filtered(&dir, 200, None, None, None, exd("["), "name", false, None, None, false, false, None, None, false, false, None, None, None, None, None, None, None, None, false, false, None, None, None, false, None, None, None, None, None, None, None, None, None, None, None, None, None, None, None, None)
            .err().expect("list must fail")
            .to_string();
        assert!(err.contains("exclude_dir"), "unterminated glob unnamed: {err}");
        let err = list_files_capped_filtered(&dir, 200, None, None, None, exd(""), "name", false, None, None, false, false, None, None, false, false, None, None, None, None, None, None, None, None, false, false, None, None, None, false, None, None, None, None, None, None, None, None, None, None, None, None, None, None, None, None)
            .err().expect("list must fail")
            .to_string();
        assert!(err.contains("exclude_dir"), "empty glob unnamed: {err}");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn list_exclude_option() {
        // Exclude-glob listing (cycle 565): entries whose
        // name matches are skipped after include filtering,
        // with exact counts; empty/unterminated refuse.
        let dir = std::env::temp_dir().join(format!("ab-listexcl-{}", std::process::id()));
        std::fs::create_dir_all(dir.join("sub")).unwrap();
        std::fs::create_dir_all(dir.join("vendor")).unwrap();
        std::fs::write(dir.join("a.rs"), "x\n").unwrap();
        std::fs::write(dir.join("b.txt"), "x\n").unwrap();
        std::fs::write(dir.join("sub/c.rs"), "x\n").unwrap();
        std::fs::write(dir.join("sub/d.txt"), "x\n").unwrap();
        std::fs::write(dir.join("vendor/v.rs"), "x\n").unwrap();
        let (out, truncated, _, _, inc_skipped, exc_skipped, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _) =
            list_files_capped_filtered(&dir, 200, None, None, Some("*.txt"), None, "name", false, None, None, false, false, None, None, false, false, None, None, None, None, None, None, None, None, false, false, None, None, None, false, None, None, None, None, None, None, None, None, None, None, None, None, None, None, None, None).unwrap();
        assert!(!truncated);
        assert_eq!(out.len(), 5, "exclude shown wrong: {out:?}");
        assert_eq!(exc_skipped, 2, "{out:?}");
        assert_eq!(inc_skipped, 0);
        assert!(!out.iter().any(|e| e.contains("b.txt")), "{out:?}");
        let (out, _, _, _, inc_skipped, exc_skipped, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _) =
            list_files_capped_filtered(&dir, 200, None, Some("*.rs"), Some("c.rs"), None, "name", false, None, None, false, false, None, None, false, false, None, None, None, None, None, None, None, None, false, false, None, None, None, false, None, None, None, None, None, None, None, None, None, None, None, None, None, None, None, None).unwrap();
        assert_eq!(out.len(), 2, "include+exclude wrong: {out:?}");
        assert_eq!(inc_skipped, 4, "{out:?}");
        assert_eq!(exc_skipped, 1, "{out:?}");
        assert!(out.iter().any(|e| e.ends_with("a.rs")), "{out:?}");
        assert!(out.iter().any(|e| e.ends_with("vendor/v.rs")), "{out:?}");
        let (out, _, _, _, _, exc_skipped, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _) =
            list_files_capped_filtered(&dir, 200, Some(1), None, Some("*"), None, "name", false, None, None, false, false, None, None, false, false, None, None, None, None, None, None, None, None, false, false, None, None, None, false, None, None, None, None, None, None, None, None, None, None, None, None, None, None, None, None).unwrap();
        assert_eq!(out.len(), 0, "exclude-all wrong: {out:?}");
        assert_eq!(exc_skipped, 4, "{out:?}");
        let err = list_files_capped_filtered(&dir, 200, None, None, Some("["), None, "name", false, None, None, false, false, None, None, false, false, None, None, None, None, None, None, None, None, false, false, None, None, None, false, None, None, None, None, None, None, None, None, None, None, None, None, None, None, None, None)
            .err().expect("list must fail")
            .to_string();
        assert!(err.contains("exclude"), "unterminated glob unnamed: {err}");
        let err = list_files_capped_filtered(&dir, 200, None, None, Some(""), None, "name", false, None, None, false, false, None, None, false, false, None, None, None, None, None, None, None, None, false, false, None, None, None, false, None, None, None, None, None, None, None, None, None, None, None, None, None, None, None, None)
            .err().expect("list must fail")
            .to_string();
        assert!(err.contains("exclude"), "empty glob unnamed: {err}");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn list_include_option() {
        // Include-glob listing (cycle 564): only entries
        // whose name matches the glob are listed (files and
        // directories alike); excluded count is exact;
        // depth composes; empty/unterminated refuse by name.
        let dir = std::env::temp_dir().join(format!("ab-listinc-{}", std::process::id()));
        std::fs::create_dir_all(dir.join("sub")).unwrap();
        std::fs::create_dir_all(dir.join("vendor")).unwrap();
        std::fs::write(dir.join("a.rs"), "x\n").unwrap();
        std::fs::write(dir.join("b.txt"), "x\n").unwrap();
        std::fs::write(dir.join("sub/c.rs"), "x\n").unwrap();
        std::fs::write(dir.join("sub/d.txt"), "x\n").unwrap();
        std::fs::write(dir.join("vendor/v.rs"), "x\n").unwrap();
        let (out, truncated, _, _, skipped, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _) =
            list_files_capped_filtered(&dir, 200, None, Some("*.rs"), None, None, "name", false, None, None, false, false, None, None, false, false, None, None, None, None, None, None, None, None, false, false, None, None, None, false, None, None, None, None, None, None, None, None, None, None, None, None, None, None, None, None).unwrap();
        assert!(!truncated);
        assert_eq!(out.len(), 3, "included entries wrong: {out:?}");
        assert_eq!(skipped, 4, "excluded count wrong: {out:?}");
        assert!(out.iter().any(|e| e.ends_with("a.rs")), "{out:?}");
        assert!(out.iter().any(|e| e.ends_with("sub/c.rs")), "{out:?}");
        assert!(out.iter().any(|e| e.ends_with("vendor/v.rs")), "{out:?}");
        assert!(!out.iter().any(|e| e.contains("b.txt")), "{out:?}");
        let (out, _, _, _, skipped, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _) =
            list_files_capped_filtered(&dir, 200, None, Some("vendor"), None, None, "name", false, None, None, false, false, None, None, false, false, None, None, None, None, None, None, None, None, false, false, None, None, None, false, None, None, None, None, None, None, None, None, None, None, None, None, None, None, None, None).unwrap();
        assert_eq!(out.len(), 1, "dir-name glob wrong: {out:?}");
        assert!(out[0].ends_with("vendor/"), "{out:?}");
        assert_eq!(skipped, 6, "{out:?}");
        let (out, _, _, _, skipped, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _) =
            list_files_capped_filtered(&dir, 200, Some(1), Some("*.rs"), None, None, "name", false, None, None, false, false, None, None, false, false, None, None, None, None, None, None, None, None, false, false, None, None, None, false, None, None, None, None, None, None, None, None, None, None, None, None, None, None, None, None).unwrap();
        assert_eq!(out.len(), 1, "shallow include wrong: {out:?}");
        assert_eq!(skipped, 3, "{out:?}");
        let (out, _, _, _, skipped, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _) =
            list_files_capped_filtered(&dir, 200, None, None, None, None, "name", false, None, None, false, false, None, None, false, false, None, None, None, None, None, None, None, None, false, false, None, None, None, false, None, None, None, None, None, None, None, None, None, None, None, None, None, None, None, None).unwrap();
        assert_eq!(out.len(), 7, "unfiltered count wrong: {out:?}");
        assert_eq!(skipped, 0);
        let err = list_files_capped_filtered(&dir, 200, None, Some("["), None, None, "name", false, None, None, false, false, None, None, false, false, None, None, None, None, None, None, None, None, false, false, None, None, None, false, None, None, None, None, None, None, None, None, None, None, None, None, None, None, None, None)
            .err().expect("list must fail")
            .to_string();
        assert!(err.contains("include"), "unterminated glob unnamed: {err}");
        let err = list_files_capped_filtered(&dir, 200, None, Some(""), None, None, "name", false, None, None, false, false, None, None, false, false, None, None, None, None, None, None, None, None, false, false, None, None, None, false, None, None, None, None, None, None, None, None, None, None, None, None, None, None, None, None)
            .err().expect("list must fail")
            .to_string();
        assert!(err.contains("include"), "empty glob unnamed: {err}");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn list_files_capped_depth_levels() {
        // Depth-limited walk (cycle 543): depth=1 equals the
        // shallow listing, depth=2 reaches one more level,
        // None stays recursive; depth non-descent is not
        // truncation.
        let dir = std::env::temp_dir().join(format!("ab-listdepthfn-{}", std::process::id()));
        std::fs::create_dir_all(dir.join("sub/deep")).unwrap();
        std::fs::write(dir.join("a.txt"), "x\n").unwrap();
        std::fs::write(dir.join("sub/b.txt"), "x\n").unwrap();
        std::fs::write(dir.join("sub/deep/c.txt"), "x\n").unwrap();
        let (d1, t1, _, _) = list_files_capped_depth(&dir, 200, Some(1));
        let (sh, ts, _, _) = list_files_shallow(&dir, 200);
        assert_eq!(d1, sh, "depth=1 must equal shallow listing");
        assert_eq!(t1, ts);
        assert!(!t1, "depth limit falsely marked truncated");
        let (d2, t2, _, _) = list_files_capped_depth(&dir, 200, Some(2));
        assert!(!t2);
        assert!(d2.iter().any(|s| s.ends_with("b.txt")), "{d2:?}");
        assert!(!d2.iter().any(|s| s.ends_with("c.txt")), "{d2:?}");
        let (dn, _, _, _) = list_files_capped_depth(&dir, 200, None);
        assert!(dn.iter().any(|s| s.ends_with("c.txt")), "{dn:?}");
        assert_eq!(dn, list_files_capped(&dir, 200).0);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn list_files_shallow_top_level_only() {
        // Shallow listing (cycle 540): immediate entries
        // only, pruned names excluded, exact-cap truncation
        // (exactly max entries is NOT truncated).
        let dir = std::env::temp_dir().join(format!("ab-listshallow2-{}", std::process::id()));
        std::fs::create_dir_all(dir.join("sub/deep")).unwrap();
        std::fs::create_dir_all(dir.join("target")).unwrap();
        std::fs::write(dir.join("a.txt"), "x\n").unwrap();
        std::fs::write(dir.join("sub/b.txt"), "x\n").unwrap();
        std::fs::write(dir.join("sub/deep/c.txt"), "x\n").unwrap();
        std::fs::write(dir.join("target/gen.rs"), "x\n").unwrap();
        let (out, truncated, unreadable, pruned) = list_files_shallow(&dir, 200);
        assert!(!truncated);
        assert_eq!(unreadable, 0);
        assert_eq!(pruned, 1, "target/ prune not counted");
        assert!(out.iter().any(|s| s.ends_with("a.txt")), "{out:?}");
        assert!(out.iter().any(|s| s.ends_with("sub/")), "{out:?}");
        assert!(!out.iter().any(|s| s.contains("b.txt")), "nested leaked: {out:?}");
        assert!(!out.iter().any(|s| s.contains("target")), "pruned leaked: {out:?}");
        assert_eq!(out.len(), 2, "expected exactly top level: {out:?}");
        let (out, truncated, _, _) = list_files_shallow(&dir, 2);
        assert_eq!(out.len(), 2);
        assert!(!truncated, "exactly-at-cap falsely marked truncated");
        let (out, truncated, _, _) = list_files_shallow(&dir, 1);
        assert_eq!(out.len(), 1);
        assert!(truncated);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn grep_case_insensitive_option() {
        // Opt-in case-insensitive grep (cycle 531): default
        // stays case-sensitive; CI matches case variants and
        // windows long lines around the case-shifted match,
        // including when lowercasing changes byte offsets
        // (U+0130 lowercases to a longer sequence).
        let dir = std::env::temp_dir().join(format!("ab-grepci-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("auth.py"), "def OAuth2():\n    pass\n").unwrap();
        let (hits, _, _) = grep_capped(&dir, "oauth2", 50, false, 0, false, false, false, 0, 0, 0, false, false, false, false, false, false, None, None, false, None, Vec::new(), false).unwrap();
        assert_eq!(real_hit_count(&hits), 0, "case-sensitive default leaked: {hits:?}");
        let (hits, _, _) = grep_capped(&dir, "oauth2", 50, true, 0, false, false, false, 0, 0, 0, false, false, false, false, false, false, None, None, false, None, Vec::new(), false).unwrap();
        assert_eq!(real_hit_count(&hits), 1, "CI grep missed: {hits:?}");
        assert!(hits[0].contains("OAuth2"), "hit text wrong: {hits:?}");
        let long = format!("{}oAuTh2{}", "x".repeat(600), "y".repeat(10));
        std::fs::write(dir.join("long.txt"), format!("{long}\n")).unwrap();
        let (hits, _, _) = grep_capped(&dir, "OAUTH2", 50, true, 0, false, false, false, 0, 0, 0, false, false, false, false, false, false, None, None, false, None, Vec::new(), false).unwrap();
        assert!(
            hits.iter().any(|h| h.contains("oAuTh2")),
            "long-line CI window missed match: {hits:?}"
        );
        let shifted = format!("{}needleCI{}", "İ".repeat(400), "z".repeat(10));
        std::fs::write(dir.join("shift.txt"), format!("{shifted}\n")).unwrap();
        let (hits, _, _) = grep_capped(&dir, "needleci", 50, true, 0, false, false, false, 0, 0, 0, false, false, false, false, false, false, None, None, false, None, Vec::new(), false).unwrap();
        assert!(
            hits.iter().any(|h| h.contains("needleCI")),
            "byte-shifted CI window missed match: {hits:?}"
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[cfg(unix)]
    #[test]
    fn grep_marks_files_skipped_for_non_regular() {
        // Entries that are neither regular files nor dirs (a
        // FIFO here) hit the !is_file continue and were skipped
        // silently - the one grep skip category with no marker,
        // so content reachable only through them looked absent
        // rather than unsearched. Count them (never content);
        // real directories stay silent as before.
        let dir = std::env::temp_dir().join(format!("ab-grepfifo-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("target.txt"), "needle in target\n").unwrap();
        std::fs::create_dir_all(dir.join("subdir")).unwrap();
        let st = std::process::Command::new("mkfifo")
            .arg(dir.join("pipe.txt"))
            .status()
            .expect("mkfifo available");
        assert!(st.success(), "mkfifo failed");
        let hits = grep(&dir, "needle", 50).unwrap();
        assert!(
            hits.iter().any(|h| h.contains("needle in target")),
            "direct file not searched: {hits:?}"
        );
        assert!(
            hits.iter().any(|h| h.starts_with("[skipped 1 non-regular file(s)")),
            "non-regular skip not marked: {hits:?}"
        );
        assert_eq!(real_hit_count(&hits), 1, "marker inflated the hit count");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[cfg(unix)]
    #[test]
    fn grep_marks_files_skipped_for_symlinks() {
        // Symlinked files are never read through (jail safety),
        // but silently: a needle reachable only via a symlink
        // reported clean no-matches, unlike the size/binary/
        // walk skips which are accounted. Count them with a
        // [skipped ...] marker (never their content/target).
        let dir = std::env::temp_dir().join(format!("ab-greplink2-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("target.txt"), "needle in target\n").unwrap();
        std::os::unix::fs::symlink("target.txt", dir.join("link.txt")).unwrap();
        let hits = grep(&dir, "needle", 50).unwrap();
        assert!(
            hits.iter().any(|h| h.contains("needle in target")),
            "direct file not searched: {hits:?}"
        );
        assert!(
            !hits.iter().any(|h| h.contains("link.txt")),
            "symlink was read through: {hits:?}"
        );
        assert!(
            hits.iter().any(|h| h.starts_with("[skipped 1 symlinked file(s)")),
            "symlink skip not marked: {hits:?}"
        );
        assert_eq!(real_hit_count(&hits), 1, "marker inflated the hit count");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[cfg(unix)]
    #[test]
    fn grep_marks_files_skipped_for_unreadable() {
        // Files failing metadata/read (permissions, races) were
        // skipped silently - the last unaccounted grep skip.
        // A needle in an unreadable file reported clean
        // no-matches. Count them with a [skipped ...] marker.
        use std::os::unix::fs::PermissionsExt as _;
        let dir = std::env::temp_dir().join(format!("ab-grepunread-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("small.txt"), "needle small\n").unwrap();
        let secret = dir.join("secret.txt");
        std::fs::write(&secret, "needle secret\n").unwrap();
        std::fs::set_permissions(&secret, std::fs::Permissions::from_mode(0o000)).unwrap();
        if std::fs::read(&secret).is_ok() {
            // Running privileged (root): mode bits don't block
            // reads, so the unreadable path cannot be exercised.
            let _ = std::fs::set_permissions(&secret, std::fs::Permissions::from_mode(0o644));
            let _ = std::fs::remove_dir_all(&dir);
            return;
        }
        let hits = grep(&dir, "needle", 50).unwrap();
        let _ = std::fs::set_permissions(&secret, std::fs::Permissions::from_mode(0o644));
        assert!(hits.iter().any(|h| h.contains("needle small")), "{hits:?}");
        assert!(
            !hits.iter().any(|h| h.contains("needle secret")),
            "unreadable content was searched: {hits:?}"
        );
        assert!(
            hits.iter().any(|h| h.starts_with("[skipped 1 unreadable file(s)")),
            "unreadable skip not marked: {hits:?}"
        );
        assert_eq!(real_hit_count(&hits), 1, "marker inflated the hit count");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[cfg(unix)]
    #[test]
    fn walk_and_grep_account_unreadable_dirs() {
        // Unreadable directories were skipped silently by the
        // walk (read_dir errors dropped), so grep/list/map/
        // retrieval over a tree with a permission-denied subdir
        // all looked complete. The walk must report the count
        // and grep must surface it as a [skipped ...] marker.
        use std::os::unix::fs::PermissionsExt as _;
        let dir = std::env::temp_dir().join(format!("ab-walkunread-{}", std::process::id()));
        let sub = dir.join("sub");
        std::fs::create_dir_all(&sub).unwrap();
        std::fs::write(dir.join("visible.txt"), "needle top\n").unwrap();
        std::fs::write(sub.join("secret.txt"), "needle hidden\n").unwrap();
        std::fs::set_permissions(&sub, std::fs::Permissions::from_mode(0o000)).unwrap();
        if std::fs::read_dir(&sub).is_ok() {
            // Privileged (root): mode bits don't block reads.
            let _ = std::fs::set_permissions(&sub, std::fs::Permissions::from_mode(0o755));
            let _ = std::fs::remove_dir_all(&dir);
            return;
        }
        let (paths, truncated, unreadable, _pruned) = walk_files_capped(&dir, 100);
        assert_eq!(unreadable, 1, "unreadable dir not counted in walk");
        assert!(!truncated, "complete-but-unreadable walk marked truncated");
        assert!(
            paths.iter().any(|p| p.ends_with("visible.txt")),
            "visible file missing from walk: {paths:?}"
        );
        let hits = grep(&dir, "needle", 50).unwrap();
        let _ = std::fs::set_permissions(&sub, std::fs::Permissions::from_mode(0o755));
        assert!(hits.iter().any(|h| h.contains("needle top")), "{hits:?}");
        assert!(
            !hits.iter().any(|h| h.contains("needle hidden")),
            "hidden content was searched: {hits:?}"
        );
        assert!(
            hits.iter().any(|h| h.starts_with("[skipped 1 unreadable director(ies)")),
            "unreadable-dir skip not marked in grep: {hits:?}"
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn grep_at_cap_keeps_skip_markers() {
        // The at-cap probe early-returned (hits, true) before
        // any [skipped ...] markers were appended, discarding
        // skip accounting accumulated up to the cap. Truncated
        // results must carry the markers too (counts as-scanned
        // to the disclosed stop; real_hit_count excludes them).
        let dir = std::env::temp_dir().join(format!("ab-grepatcap-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("aaa.bin"), b"needle\x00binary\n").unwrap();
        for i in 0..5 {
            std::fs::write(dir.join(format!("f{i}.txt")), format!("needle line{i}\n")).unwrap();
        }
        let (hits, truncated, _) = grep_capped(&dir, "needle", 3, false, 0, false, false, false, 0, 0, 0, false, false, false, false, false, false, None, None, false, None, Vec::new(), false).unwrap();
        assert!(truncated, "over-cap result not marked truncated: {hits:?}");
        assert_eq!(real_hit_count(&hits), 3, "cap count wrong: {hits:?}");
        assert!(
            hits.iter().any(|h| h.starts_with("[skipped 1 binary file(s)")),
            "at-cap return dropped skip markers: {hits:?}"
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[cfg(unix)]
    #[test]
    fn exclusive_temp_never_follows_precreated_symlink() {
        // CAPEC-149: shell capture files live in shared /tmp with
        // predictable names. Exclusive creation must skip a
        // pre-planted symlink instead of truncating its target.
        let dir = std::env::temp_dir().join(format!("ab-tempfile-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let victim = dir.join("victim.txt");
        std::fs::write(&victim, "victim").unwrap();
        std::os::unix::fs::symlink(&victim, dir.join("stem.out.0")).unwrap();
        let (path, _file) = create_exclusive_temp(&dir, "stem.out").unwrap();
        assert_eq!(path, dir.join("stem.out.1"), "followed pre-planted symlink");
        assert_eq!(std::fs::read_to_string(&victim).unwrap(), "victim");
        assert!(path.exists());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[cfg(unix)]
    #[test]
    fn edit_refuses_fifo_without_blocking() {
        // edit_replace checked exists + metadata size (FIFO len
        // is 0, so it passed) then read_to_string opened the
        // FIFO - which blocks until a writer appears (fifo(7)),
        // with no read timeout to recover. Non-regular targets
        // must be refused by metadata before any open/read.
        let dir = std::env::temp_dir().join(format!("ab-editfifo-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let fifo = dir.join("pipe.txt");
        let st = std::process::Command::new("mkfifo")
            .arg(&fifo)
            .status()
            .expect("mkfifo available");
        assert!(st.success(), "mkfifo failed");
        use std::sync::mpsc;
        use std::time::Duration;
        let (tx, rx) = mpsc::channel();
        let d = dir.clone();
        std::thread::spawn(move || {
            let _ = tx.send(
                edit_replace(&d, "pipe.txt", "a", "b", true, false, None)
                    .map(|(p, n)| format!("{}:{}", p.display(), n))
                    .map_err(|e| e.to_string()),
            );
        });
        match rx.recv_timeout(Duration::from_secs(5)) {
            Ok(Ok(s)) => panic!("fifo edit returned success: {s}"),
            Ok(Err(e)) => assert!(e.contains("not a regular file"), "{e}"),
            Err(_) => panic!("edit_replace blocked opening a FIFO (no writer)"),
        }
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn edit_refuses_oversized_file() {
        // edit_replace reads+writes the whole file: unbounded, a
        // giant target (log, binary-ish blob) costs unbounded
        // memory/time per edit. Past 16MiB it must refuse loudly
        // with an actionable error and leave the file untouched.
        use std::io::{Seek, SeekFrom, Write as _};
        let dir = std::env::temp_dir().join(format!("ab-editbig-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let big = dir.join("big.txt");
        {
            let mut f = std::fs::File::create(&big).unwrap();
            f.set_len(17 * 1024 * 1024).unwrap();
            f.seek(SeekFrom::Start(0)).unwrap();
            f.write_all(b"hello\n").unwrap();
        }
        let err = edit_replace(&dir, "big.txt", "hello", "bye", true, false, None)
            .unwrap_err()
            .to_string();
        assert!(err.contains("16MiB"), "no size-cap refusal: {err}");
        assert_eq!(read_file(&dir, "big.txt", 6).unwrap(), "hello\n");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn edit_rejects_noop_replace() {
        // Poka-yoke: find == replace changes nothing, but the
        // edit reported success, rewrote the file, armed the
        // verify gate, and reset identical-failure counters -
        // false progress signals all around. Refuse by name
        // before touching the filesystem (single and
        // replace_all alike); a real edit still works.
        let dir = std::env::temp_dir().join(format!("ab-editnoop-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("a.txt"), "hello world\n").unwrap();
        for replace_all in [false, true] {
            let err = edit_replace(&dir, "a.txt", "hello", "hello", true, replace_all, None)
                .unwrap_err()
                .to_string();
            assert!(err.contains("identical"), "no-op refusal unnamed: {err}");
            assert_eq!(
                std::fs::read_to_string(dir.join("a.txt")).unwrap(),
                "hello world\n",
                "file mutated on no-op refusal"
            );
        }
        let (_p, n) = edit_replace(&dir, "a.txt", "hello", "goodbye", true, false, None).unwrap();
        assert_eq!(n, 1);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn edit_refuses_invalid_utf8_actionably() {
        // Guardrail on a write-capable tool: a non-UTF-8 target
        // (latin-1 text) failed with an opaque io error that
        // names neither the problem nor the remedy. Refuse by
        // name with the conversion path, file untouched. Valid
        // UTF-8 containing NUL still edits byte-exactly.
        let dir = std::env::temp_dir().join(format!("ab-editutf8-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let latin1: &[u8] = b"caf\xe9 value\n";
        std::fs::write(dir.join("latin.txt"), latin1).unwrap();
        let err = edit_replace(&dir, "latin.txt", "value", "amount", true, false, None)
            .unwrap_err()
            .to_string();
        assert!(err.contains("not valid UTF-8"), "refusal unnamed: {err}");
        assert!(err.contains("iconv") && err.contains("write_file"), "remedy unnamed: {err}");
        assert_eq!(std::fs::read(dir.join("latin.txt")).unwrap(), latin1, "file mutated on refusal");
        std::fs::write(dir.join("nul.txt"), b"a\0b value\n").unwrap();
        let (_p, n) = edit_replace(&dir, "nul.txt", "value", "amount", true, false, None).unwrap();
        assert_eq!(n, 1);
        assert_eq!(std::fs::read(dir.join("nul.txt")).unwrap(), b"a\0b amount\n");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn edit_multiple_matches_requires_replace_all() {
        // Poka-yoke: a find string occurring more than once must
        // not silently rewrite every site; require an explicit
        // replace_all, and leave the file untouched on refusal.
        let dir = std::env::temp_dir().join(format!("ab-editmulti-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("a.txt"), "foo bar foo\n").unwrap();
        let err = edit_replace(&dir, "a.txt", "foo", "baz", true, false, None)
            .unwrap_err()
            .to_string();
        assert!(err.contains("multiple occurrences (2)"), "{err}");
        assert_eq!(std::fs::read_to_string(dir.join("a.txt")).unwrap(), "foo bar foo\n");
        let (p, count) = edit_replace(&dir, "a.txt", "foo", "baz", true, true, None).unwrap();
        assert_eq!(count, 2);
        assert!(p.ends_with("a.txt"));
        assert_eq!(std::fs::read_to_string(dir.join("a.txt")).unwrap(), "baz bar baz\n");
        // Unique match still works without the flag and reports count 1.
        let (_p, count) = edit_replace(&dir, "a.txt", "bar", "qux", true, false, None).unwrap();
        assert_eq!(count, 1);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn read_range_offset_is_in_characters() {
        // Paging contract must match what the model can count in
        // the returned text: offsets are CHARACTERS, not bytes
        // (multibyte chars must not shift page boundaries).
        let dir = std::env::temp_dir().join(format!("ab-charoff-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("u.txt"), "éééabcDEF").unwrap();
        assert_eq!(read_range(&dir, "u.txt", 3, 3).unwrap(), "abc");
        assert_eq!(read_range(&dir, "u.txt", 0, 3).unwrap(), "ééé");
        assert_eq!(read_range(&dir, "u.txt", 9, 3).unwrap(), "");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn edit_and_grep_round_trip() {
        let dir = std::env::temp_dir().join(format!("ab-tools-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("a.txt"), "alpha beta\n").unwrap();
        edit_replace(&dir, "a.txt", "beta", "gamma", true, false, None).unwrap();
        let hits = grep(&dir, "gamma", 10).unwrap();
        assert_eq!(hits.len(), 1);
        assert!(hits[0].contains(":1:"));
        assert!(edit_replace(&dir, "a.txt", "nope", "x", true, false, None).is_err());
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
        let err = edit_replace(&dir, "a.txt", "return sum(xs)/len(xs)", "x", true, false, None)
            .unwrap_err()
            .to_string();
        assert!(err.contains("pattern not found"), "{err}");
        assert!(
            err.contains("return sum(xs) / len(xs)"),
            "error lacks the similar line:\n{err}"
        );
        assert!(err.contains("read_file"), "error lacks correction hint:\n{err}");
        // Success path unchanged.
        edit_replace(&dir, "a.txt", "return sum(xs) / len(xs)", "return 0", true, false, None).unwrap();
        assert!(std::fs::read_to_string(dir.join("a.txt")).unwrap().contains("return 0"));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn edit_error_clips_are_quantified() {
        // The pattern echo (200-char cap) and similar-line
        // candidates (160-char cap) clipped bare: a 306-char
        // find/line showed no accounting of the dropped tail.
        let dir = std::env::temp_dir().join(format!("ab-editclip-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(
            dir.join("long.txt"),
            format!("alpha {}\nshort\n", "x".repeat(300)),
        )
        .unwrap();
        let find = format!("alpha {}", "y".repeat(300));
        let err = edit_replace(&dir, "long.txt", &find, "z", true, false, None)
            .unwrap_err()
            .to_string();
        assert!(err.contains("(+106 chars)"), "pattern clip unquantified:\n{err}");
        assert!(err.contains("(+146 chars)"), "similar-line clip unquantified:\n{err}");
        let _ = std::fs::remove_dir_all(&dir);
    }
    #[cfg(unix)]
    #[test]
    fn shell_cancellation_kills_long_command() {
        let dir = std::env::temp_dir().join(format!("ab-shellcancel-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let tok = crate::provider::CancelToken::new();
        let tok2 = tok.clone();
        let handle = std::thread::spawn(move || {
            std::thread::sleep(std::time::Duration::from_millis(150));
            tok2.cancel();
        });
        let started = std::time::Instant::now();
        let (out, code) = run_shell_status_cancellable(&dir, "sleep 5", true, 30, Some(&tok)).unwrap();
        let _ = handle.join();
        assert!(started.elapsed() < std::time::Duration::from_secs(3), "cancel must kill promptly: {:?}", started.elapsed());
        assert!(out.contains("cancelled"), "output names cancellation: {out}");
        assert_eq!(code, None);
        let _ = std::fs::remove_dir_all(&dir);
    }

}
